use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// VANILLA: `server/network/ServerGamePacketListenerImpl.java` `handleAttack`:
/// `if (... && target != this.player)` else disconnects with
/// `Component.translatable("multiplayer.disconnect.invalid_entity_attacked")`.
/// EXPECT: sending `ServerboundAttackPacket(player.entity())` disconnects with
///   `multiplayer.disconnect.invalid_entity_attacked`.
/// DETECTS: self-damage exploit or silently ignoring self-attack packets.
#[tokio::test(start_paused = true)]
async fn attacking_self_entity_id_disconnects_with_invalid_entity() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("SelfHit").await;
    let mark = a.mark();
    a.send(out::attack(a.entity()));
    s.tick(3).await;
    let ev = a.events_since(mark);
    let dc = ev.iter().any(|e| match &e.pkt {
        Cb::Disconnect { reason } => reason
            .plain()
            .contains("multiplayer.disconnect.invalid_entity_attacked"),
        _ => false,
    });
    assert!(
        dc,
        "attacking self must disconnect with multiplayer.disconnect.invalid_entity_attacked; closed={:?}\n{}",
        a.st().closed,
        fmt_events(&ev)
    );
}

/// VANILLA: `ServerGamePacketListenerImpl.handleContainerClick` checks
/// `if (!this.player.isSpectator() && !this.player.isDeadOrDying())`, and dead
/// players cannot modify world blocks.
/// EXPECT: while dead (before sending `PERFORM_RESPAWN`), container clicks and
///   instant-break `START_DESTROY_BLOCK` on a torch do not mutate inventory or blocks.
/// DETECTS: ghost interactions by dead players before respawn.
#[tokio::test(start_paused = true)]
async fn container_click_and_block_break_while_dead_are_ignored() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Ghost").await;
    s.fixture_inventory(&a, &[(36, "stone", 4)]).await;
    s.fixture_block([2, 64, 0], "torch", &[]).await;
    s.tick(1).await;

    // Kill player via fall (climb to y=90, descend in 2-block steps).
    let mut y = 64.0_f64;
    while y < 90.0 {
        y = (y + 4.0).min(90.0);
        a.send_all(vec![
            out::move_pos([0.5, y, 0.5], false),
            out::client_tick_end(),
        ]);
        s.tick(1).await;
    }
    while y > 64.0 {
        y = (y - 2.0).max(64.0);
        a.send_all(vec![
            out::move_pos([0.5, y, 0.5], y <= 64.0),
            out::client_tick_end(),
        ]);
        s.tick(1).await;
    }
    s.until(&a, 10, "dead", |st| st.health.is_some_and(|h| h.0 <= 0.0))
        .await;

    let inv_state = a.st().inventory_state;
    a.send(out::container_click(
        0,
        inv_state,
        36,
        0,
        out::PICKUP,
        &[],
        None,
    ));
    a.send(out::player_action(
        out::START_DESTROY_BLOCK,
        [2, 64, 0],
        4,
        1,
    ));
    s.settle().await;
    s.tick(3).await;

    assert_eq!(
        a.st().block([2, 64, 0]),
        Some(vanilla::default_state("torch")),
        "dead player must not break torch"
    );
    assert!(
        a.st().cursor.is_empty(),
        "dead player click must not pick up item onto cursor"
    );
    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePlayerAction` (`SWAP_ITEM_WITH_OFFHAND`
/// = ordinal 7): swaps mainhand & offhand and calls `this.player.stopUsingItem()`.
/// EXPECT: starting to draw a bow, sending `SWAP_ITEM_WITH_OFFHAND`, waiting, and
///   sending `RELEASE_USE_ITEM` swaps the bow to offhand and does NOT fire an arrow.
/// DETECTS: bow remaining active across hand swap or firing an arrow after swap.
#[tokio::test(start_paused = true)]
async fn swap_offhand_cancels_active_item_use() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Swapper").await;
    s.fixture_inventory(&a, &[(36, "bow", 1), (9, "arrow", 2)])
        .await;
    let mark = a.mark();

    a.send(out::use_item(0, 1, 0.0, 0.0));
    s.settle().await;
    s.tick(10).await;
    a.send(out::player_action(
        out::SWAP_ITEM_WITH_OFFHAND,
        [0; 3],
        0,
        2,
    ));
    s.settle().await;
    s.tick(12).await;
    a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 3));
    s.settle().await;
    s.tick(3).await;

    let ev = a.events_since(mark);
    let arrow_kind = vanilla::entity_type("arrow");
    assert!(
        !ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow_kind)),
        "swapping bow to offhand must cancel draw and never fire an arrow:\n{}",
        fmt_events(&ev)
    );
    let st = a.st();
    assert!(
        st.inventory[36].is_empty(),
        "mainhand must be empty after swap"
    );
    assert_eq!(
        st.inventory[45].name(),
        "bow",
        "offhand must hold bow after swap"
    );
    assert_eq!(st.inventory[9].count, 2, "arrows must be untouched");
    drop(st);
    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleContainerClose` for an unopened
/// or wrong container ID does not crash, disconnect, or corrupt player inventory.
/// EXPECT: sending `container_close(99)` keeps connection healthy and inventory intact.
/// DETECTS: panics, disconnects, or inventory resets on stale `ContainerClose`.
#[tokio::test(start_paused = true)]
async fn closing_nonexistent_container_window_does_not_corrupt_inventory() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Closer").await;
    s.fixture_inventory(&a, &[(36, "diamond", 3)]).await;
    a.send(out::container_close(99));
    s.tick(3).await;
    let slot36 = a.st().inventory[36].clone();
    assert_eq!((slot36.name(), slot36.count), ("diamond", 3));
    a.assert_healthy();
}

/// VANILLA: `ServerPlayerGameMode.handleBlockBreakAction`: `ABORT_DESTROY_BLOCK`
/// (action 2) clears `isDestroyingBlock` and broadcasts `destroyBlockProgress(..., -1)`;
/// a subsequent `STOP_DESTROY_BLOCK` (action 3) must NOT destroy the block.
/// EXPECT: starting on stone (`n = 5` with diamond_pickaxe), ticking 5 ticks,
///   sending `ABORT_DESTROY_BLOCK`, then sending `STOP_DESTROY_BLOCK` leaves stone
///   intact and resets block destruction progress to `-1`.
/// DETECTS: `STOP` succeeding after `ABORT` or lingering destruction cracks.
#[tokio::test(start_paused = true)]
async fn mining_abort_then_stop_does_not_destroy_block() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Aborter").await;
    let w = s.join("Watcher").await;
    s.fixture_inventory(&a, &[(36, "diamond_pickaxe", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    w.move_to([0.5, 64.0, 3.5], true);
    s.tick(1).await;
    let pos = [2, 64, 0];
    s.fixture_block(pos, "stone", &[]).await;
    s.tick(1).await;

    let mark_w = w.mark();
    a.send(out::player_action(out::START_DESTROY_BLOCK, pos, 4, 1));
    s.settle().await;
    s.tick(5).await;
    a.send(out::player_action(out::ABORT_DESTROY_BLOCK, pos, 4, 2));
    s.settle().await;
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, pos, 4, 3));
    s.settle().await;
    s.tick(2).await;

    assert_eq!(
        a.st().block(pos),
        Some(vanilla::default_state("stone")),
        "STOP after ABORT must not destroy stone"
    );
    let ev_w = w.events_since(mark_w);
    assert!(
        ev_w.iter().any(
            |e| matches!(e.pkt, Cb::BlockDestruction { pos: p, progress: -1, .. } if p == pos)
        ),
        "ABORT must broadcast BlockDestruction progress -1 to watcher:\n{}",
        fmt_events(&ev_w)
    );
    a.assert_healthy();
    w.assert_healthy();
}

/// VANILLA: `ServerPlayerGameMode.handleBlockBreakAction`: `CHANGE_DESTROY_DIRECTION`
/// (action 1 in 26.3) updates `destroyDirection = direction` WITHOUT resetting
/// `destroyProgressStart` or `isDestroyingBlock`.
/// VANILLA: `ServerGamePacketListenerImpl.handlePlayerAction` with
/// `Action.CHANGE_DESTROY_DIRECTION` (ordinal 1) calls
/// `ServerPlayerGameMode.changeDestroyDirection` / updates direction without
/// resetting `destroyProgressStart` (unlike `START_DESTROY_BLOCK`).
/// EXPECT: mining stone (`diamond_pickaxe` p = 8/1.5/30 = 0.1778, `n = 3` ticks):
///   `START(WEST)` -> `tick(2)` -> `CHANGE_DESTROY_DIRECTION(UP)` -> `tick(1)` ->
///   `STOP(UP)` totals 3 ticks (`(3+1)*p = 0.711 >= 0.7`, breaks stone), whereas
///   resetting `destroyProgressStart` at `CHANGE` gives only `tick(1)` (`2*p = 0.356 < 0.7`).
/// DETECTS: `CHANGE_DESTROY_DIRECTION` resetting mining progress or treated as ABORT.
#[tokio::test(start_paused = true)]
async fn change_destroy_direction_updates_mining_face_without_resetting_progress() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Shifter").await;
    s.fixture_inventory(&a, &[(36, "diamond_pickaxe", 1)]).await;
    let spawn = a.position();
    a.move_to(spawn, true);
    s.tick(1).await;
    let pos = [2, spawn[1].floor() as i32, 0];
    s.fixture_block(pos, "stone", &[]).await;
    s.tick(1).await;

    let mark = a.mark();
    a.send(out::player_action(out::START_DESTROY_BLOCK, pos, 4, 1)); // WEST
    s.settle().await;
    s.tick(2).await;
    a.send(out::player_action(out::CHANGE_DESTROY_DIRECTION, pos, 1, 2)); // UP
    s.settle().await;
    s.tick(1).await;
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, pos, 1, 3));
    s.settle().await;
    s.tick(1).await;

    assert_eq!(
        a.st().block(pos),
        Some(0),
        "CHANGE_DESTROY_DIRECTION must not reset mining progress:\n{}",
        fmt_events(&a.events_since(mark))
    );
    a.assert_healthy();
}
