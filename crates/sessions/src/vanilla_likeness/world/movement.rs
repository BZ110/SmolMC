use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{AutoReply, Server, Spec, fmt_events};

/// VANILLA: `server/network/ServerGamePacketListenerImpl.java` `tick`:
/// `clientIsFloating` is set when `oyDist >= -0.03125D` with no blocks around
/// and `!mayfly`; after `++aboveGroundTickCount > getMaximumFlyingTicks(player)`
/// (`80` ticks at default `0.08` gravity), the server calls
/// `disconnect(Component.translatable("multiplayer.disconnect.flying"))`.
/// EXPECT: a survival player hovering 3 blocks above ground for 85 ticks is
///   disconnected with `multiplayer.disconnect.flying`.
/// DETECTS: missing anti-flight kick or infinite hovering in survival.
#[tokio::test(start_paused = true)]
async fn survival_player_hovering_above_ground_kicked_for_flying_after_80_ticks() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Hoverer").await;
    let mark = a.mark();

    let base_y = a.position()[1];
    // Move up 3 blocks cleanly in 1 step, then hover at base_y + 3.0 (on_ground=false) each tick.
    a.send_all(vec![
        out::move_pos([0.5, base_y + 3.0, 0.5], false),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    for t in 1..=85 {
        if a.st().closed.is_some() {
            assert!(
                t > 80,
                "survival hovering kicked prematurely at tick {t} (vanilla > 80)"
            );
            break;
        }
        a.send_all(vec![
            out::move_pos([0.5, base_y + 3.0, 0.5], false),
            out::client_tick_end(),
        ]);
        s.tick(1).await;
    }

    let ev = a.events_since(mark);
    let kicked = ev.iter().any(|e| match &e.pkt {
        Cb::Disconnect { reason } => reason.plain().contains("multiplayer.disconnect.flying"),
        _ => false,
    });
    assert!(
        kicked,
        "survival player hovering 85 ticks must disconnect with multiplayer.disconnect.flying; closed={:?}\n{}",
        a.st().closed,
        fmt_events(&ev)
    );
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePlayerPositionChange` checks
/// `isEntityCollidingWithAnythingNew(level, player, oldAABB, targetX, targetY, targetZ)`
/// and teleports the player back to `(startX, startY, startZ)` on collision.
/// EXPECT: sending a position move directly inside a 2-high solid stone wall at
///   `[2, 64..=65, 0]` triggers a corrective `Cb::PlayerPosition` back outside the wall.
/// DETECTS: wall clipping / missing server-side block collision enforcement.
#[tokio::test(start_paused = true)]
async fn survival_player_moving_into_solid_wall_is_corrected_by_teleport() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Clipper").await;
    s.fixture_block([2, 64, 0], "stone", &[]).await;
    s.fixture_block([2, 65, 0], "stone", &[]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    a.send_all(vec![
        out::move_pos([2.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.settle().await;
    s.tick(2).await;

    let ev = a.events_since(mark);
    let corrected = ev.iter().find_map(|e| match e.pkt {
        Cb::PlayerPosition { pos, .. } => Some(pos),
        _ => None,
    });
    assert!(
        corrected.is_some_and(|p| p[0] < 1.8),
        "moving into solid stone at x=2 must be corrected back to x < 1.8, got {corrected:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePlayerAbilities` sets
/// `abilities.flying = packet.isFlying() && abilities.mayfly`. In survival
/// (`mayfly == false`), a client-sent `ServerboundPlayerAbilitiesPacket(flying=true)`
/// cannot enable flight.
/// EXPECT: sending `out::player_abilities(true)` in survival does not grant
///   flying (`PlayerAbilities` flags bit `0x02` remains `0` if echoed, or server
///   still rejects/resets flight).
/// DETECTS: trusting client `PlayerAbilities` packet to fly in survival.
#[tokio::test(start_paused = true)]
async fn survival_player_cannot_enable_flying_via_player_abilities_packet() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("CheatFly").await;
    let mark = a.mark();

    a.send(out::player_abilities(true));
    s.tick(2).await;
    // Also verify hovering still triggers flying kick rather than exempting player as "flying".
    a.send_all(vec![
        out::move_pos([0.5, 67.0, 0.5], false),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    for _ in 0..85 {
        if a.st().closed.is_some() {
            break;
        }
        a.send_all(vec![
            out::move_pos([0.5, 67.0, 0.5], false),
            out::client_tick_end(),
        ]);
        s.tick(1).await;
    }

    let ev = a.events_since(mark);
    let granted = ev
        .iter()
        .any(|e| matches!(e.pkt, Cb::PlayerAbilities { flags, .. } if flags & 0x02 != 0));
    assert!(
        !granted,
        "survival player must never receive flying ability flag"
    );
    assert!(
        ev.iter().any(|e| match &e.pkt {
            Cb::Disconnect { reason } => reason.plain().contains("multiplayer.disconnect.flying"),
            _ => false,
        }),
        "survival player who sent PlayerAbilities(flying=true) must still be kicked for floating:\n{}",
        fmt_events(&ev)
    );
}

/// VANILLA: a valid `0.2`-block horizontal step (`<= 10.0` blocks/tick, no wall)
/// is accepted without corrective `PlayerPosition` and replicates to an observer
/// via `MoveEntity` / `EntityPositionSync`.
/// EXPECT: observer sees player A move from `z=0.5` to `z=0.7` with zero rubberband.
/// DETECTS: false-positive anti-cheat teleports or dropped observer movement deltas.
#[tokio::test(start_paused = true)]
async fn relative_position_step_replicates_delta_to_observer() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Mover").await;
    let b = s.join("Observer").await;
    a.move_to([0.5, 64.0, 0.5], true);
    b.move_to([3.5, 64.0, 0.5], true);
    s.tick(2).await;

    let mark_a = a.mark();
    a.send_all(vec![
        out::move_pos([0.5, 64.0, 0.7], true),
        out::client_tick_end(),
    ]);
    s.tick(3).await;

    let ev_a = a.events_since(mark_a);
    assert!(
        !ev_a
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. })),
        "valid 0.2-block step triggered unexpected teleport:\n{}",
        fmt_events(&ev_a)
    );
    let obs_pos = b.st().entities.get(&a.entity()).map(|e| e.pos);
    assert!(
        obs_pos.is_some_and(|p| (p[2] - 0.7).abs() <= 0.02),
        "observer expected Mover at z=0.7, got {obs_pos:?}"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleAcceptTeleportPacket` checks
/// `packet.id() == this.awaitingTeleport`; a mismatched teleport ID leaves
/// `awaitingTeleport` pending, so `updateAwaitingTeleport` still resends on
/// movement after tick 20.
/// EXPECT: sending `accept_teleport(initial_id + 99, ...)` does NOT clear the
///   pending teleport, and moving at tick 21 triggers a resend.
/// DETECTS: accepting any `AcceptTeleportation` packet without checking its ID.
#[tokio::test(start_paused = true)]
async fn teleport_confirm_with_wrong_id_does_not_clear_pending_teleport() {
    let s = Server::start(Spec::survival()).await;
    let a = s
        .connect(
            "Mismatch",
            AutoReply {
                teleport: false,
                ..AutoReply::default()
            },
        )
        .await;
    s.until(&a, 200, "initial teleport received", |st| {
        st.pending_teleport.is_some()
    })
    .await;
    a.send(out::player_loaded());
    s.settle().await;
    let (tp_id, pos, rot) = {
        let st = a.st();
        (
            st.pending_teleport.unwrap(),
            st.position.unwrap(),
            st.rotation,
        )
    };
    let mark = a.mark();
    a.send(out::accept_teleport(tp_id + 99, pos, rot.0, rot.1));
    s.tick(20).await;
    let before_21 = a.events_since(mark);
    assert!(
        !before_21
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. })),
        "pending teleport must not resend before age > 20:\n{}",
        fmt_events(&before_21)
    );
    s.tick(1).await;
    a.send_all(vec![out::move_pos(pos, true), out::client_tick_end()]);
    s.settle().await;
    s.tick(2).await;

    let ev = a.events_since(mark);
    let resent = ev
        .iter()
        .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. }));
    assert!(
        resent,
        "wrong teleport ack ID {} must not clear pending teleport {tp_id}; expected resend after tick 20:\n{}",
        tp_id + 99,
        fmt_events(&ev)
    );
    a.assert_healthy();
}
