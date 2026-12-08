//! Loaded-client gating of serverbound Play handlers (World residual pass,
//! slice `edge_wres_net`). Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/network/ServerGamePacketListenerImpl.java`:
//!   `hasClientLoaded()` (2544) is `!waitingForRespawn &&
//!   clientLoadedTimeoutTimer <= 0`; the constructor (294) calls
//!   `restartClientLoadTimerAfterRespawn` (timer 60, 2563-2566);
//!   `handleAcceptPlayerLoad` (578) → `markClientLoaded` (timer 0);
//!   `tickClientLoadTimeout` (2548) decrements it once per player tick
//!   (`server/level/ServerPlayer.java` `tick`, 666).
//! - Gated handlers, whole body inside `if (this.hasClientLoaded())`:
//!   `handleUseItemOn` (1557: `ackBlockChangesUpTo` is INSIDE the gate, so
//!   an unloaded client gets no BlockChangedAck), `handleUseItem` (1636,
//!   same), `handlePlayerCommand` (1982), `handleSpectatorAction` (2167,
//!   `&& isSpectator()`), `handleMovePlayer` (1242, position/rotation).
//!   `handlePlayerInput` (435-442) is split: `setLastClientInput` runs
//!   always, `resetLastActionTime` and `setShiftKeyDown` only when loaded.
//! - The stored last input is not re-applied on load: `setShiftKeyDown` has
//!   no other caller, and `Player.getDesiredPose` reads `isShiftKeyDown()`
//!   (shared flag 1), never `lastClientInput`.
//!
//! STOCK DRIVER: `edge_wres_net_support` module docs (unfrozen server at 4
//! TPS, console tick boundaries). Each unloaded phase lasts far fewer than
//! the 60 player ticks of the timeout (15 s at 4 TPS).
use super::edge_chunks_support::chunk_of;
use super::edge_move_support::{FLAG_SHIFT, FLAG_SPRINT, POSE_CROUCHING};
use super::edge_waudit_net_support::{cameras, spectator_action};
use super::edge_wres_net_support::*;
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::harness::{Client, fmt_events};
use crate::vanilla_likeness::vanilla;

/// `ServerboundPlayerCommandPacket.Action.START_SPRINTING` (ordinal 1).
const START_SPRINTING: i32 = 1;
/// `Input.STREAM_CODEC` shift bit.
const INPUT_SHIFT: u8 = 32;
/// A block far out of interaction range (sentinel target).
const FAR: [i32; 3] = [0, 63, 1000];

/// Joins `name` without PlayerLoaded and waits for its position.
async fn join_unloaded(b: &Backend, name: &str) -> Client {
    let c = b.join_with(name, unloaded()).await;
    wait_state(b, &c, "unloaded join: entity and position", |st| {
        st.entity != 0 && st.position.is_some() && st.pending_teleport.is_none()
    })
    .await;
    assert!(!c.st().loaded_sent, "test design: PlayerLoaded withheld");
    c
}

/// The floor block east of the player (y - 1, x + 1).
fn floor_east(c: &Client) -> [i32; 3] {
    let p = c.position();
    [
        p[0].floor() as i32 + 1,
        p[1].floor() as i32 - 1,
        p[2].floor() as i32,
    ]
}

/// VANILLA: `handleUseItemOn` (module docs): the sequence ack and the
///   placement are both inside the loaded gate; the placement then sends
///   BlockUpdate for the clicked and adjacent positions.
/// EXPECT: before PlayerLoaded a stone placement on the floor east of the
///   player sends no BlockChangedAck and no block (air stays) within 3
///   ticks; after PlayerLoaded the same placement (new sequence) is acked
///   with exactly that sequence and the stone appears.
/// DETECTS: unloaded placement, sequence acked while unloaded (ack outside
///   the gate), the earlier packet replayed on load.
async fn use_item_on_ignored_until_loaded(b: &Backend) {
    const P: &str = "WresLoadUio";
    begin(b).await;
    let c = join_unloaded(b, P).await;
    hold(b, &c, P, "stone", 4).await;
    align(b).await;
    let floor = floor_east(&c);
    let above = [floor[0], floor[1] + 1, floor[2]];
    let m = c.mark();
    send(
        b,
        &c,
        vec![out::use_item_on(0, floor, 1, [0.5, 1.0, 0.5], false, 501)],
    )
    .await;
    ticks(b, 3).await;
    settle(b).await;
    let ev = c.events_since(m);
    assert!(
        acks(&ev).is_empty(),
        "unloaded UseItemOn must not be acked:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        c.st().block(above),
        Some(0),
        "unloaded UseItemOn must not place stone at {above:?}"
    );
    send(b, &c, vec![out::player_loaded()]).await;
    ticks(b, 1).await;
    let m = c.mark();
    send(
        b,
        &c,
        vec![out::use_item_on(0, floor, 1, [0.5, 1.0, 0.5], false, 502)],
    )
    .await;
    ticks(b, 3).await;
    settle(b).await;
    let ev = c.events_since(m);
    assert_eq!(
        acks(&ev),
        vec![502],
        "loaded UseItemOn ack:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        c.st().block(above),
        Some(vanilla::default_state("stone")),
        "loaded UseItemOn places stone at {above:?}"
    );
    end(b).await;
    c.assert_healthy();
}

/// VANILLA: `handleUseItem` (module docs): `ackBlockChangesUpTo(sequence)`
///   is the first statement inside the loaded gate, before the empty-hand
///   check, so an empty-handed use is acked only when loaded.
/// EXPECT: unloaded UseItem (seq 601) → no ack within 3 ticks; after
///   PlayerLoaded, UseItem (seq 602) → acks exactly [602].
/// DETECTS: ack outside the gate, unloaded use handled.
async fn use_item_ignored_until_loaded(b: &Backend) {
    const P: &str = "WresLoadUse";
    begin(b).await;
    let c = join_unloaded(b, P).await;
    align(b).await;
    let m = c.mark();
    send(b, &c, vec![out::use_item(0, 601, 0.0, 0.0)]).await;
    ticks(b, 3).await;
    settle(b).await;
    let ev = c.events_since(m);
    assert!(
        acks(&ev).is_empty(),
        "unloaded UseItem must not be acked:\n{}",
        fmt_events(&ev)
    );
    send(b, &c, vec![out::player_loaded()]).await;
    ticks(b, 1).await;
    let m = c.mark();
    send(b, &c, vec![out::use_item(0, 602, 0.0, 0.0)]).await;
    ticks(b, 3).await;
    settle(b).await;
    let ev = c.events_since(m);
    assert_eq!(
        acks(&ev),
        vec![602],
        "loaded UseItem ack:\n{}",
        fmt_events(&ev)
    );
    end(b).await;
    c.assert_healthy();
}

/// VANILLA: `handlePlayerCommand` (module docs) → START_SPRINTING →
///   `Entity.setSprinting` (shared flag 3, 0x08), sent to the player itself
///   by `ServerEntity.sendDirtyEntityData` (`broadcastAndSend`).
/// EXPECT: unloaded START_SPRINTING: no sprint flag within 3 ticks; after
///   PlayerLoaded and 2 more ticks still none (not replayed); a new
///   START_SPRINTING sets it within 3 ticks.
/// DETECTS: unloaded command applied, command queued and applied on load.
async fn player_command_ignored_until_loaded(b: &Backend) {
    const P: &str = "WresLoadCmd";
    begin(b).await;
    let c = join_unloaded(b, P).await;
    align(b).await;
    let id = c.entity();
    send(b, &c, vec![out::player_command(id, START_SPRINTING, 0)]).await;
    ticks(b, 3).await;
    settle(b).await;
    assert_eq!(
        self_flags(&c) & FLAG_SPRINT,
        0,
        "unloaded START_SPRINTING applied"
    );
    send(b, &c, vec![out::player_loaded()]).await;
    ticks(b, 2).await;
    settle(b).await;
    assert_eq!(
        self_flags(&c) & FLAG_SPRINT,
        0,
        "START_SPRINTING replayed on load"
    );
    send(b, &c, vec![out::player_command(id, START_SPRINTING, 0)]).await;
    ticks(b, 3).await;
    settle(b).await;
    assert_eq!(
        self_flags(&c) & FLAG_SPRINT,
        FLAG_SPRINT,
        "loaded START_SPRINTING must set the sprint flag (0x08)"
    );
    end(b).await;
    c.assert_healthy();
}

/// VANILLA: `handlePlayerInput` (module docs): shift is applied
///   (`setShiftKeyDown`, shared flag 1, 0x02) only when loaded; the next
///   player tick's `Player.updatePlayerPose` then picks CROUCHING (5) from
///   `isShiftKeyDown()`.
/// EXPECT: unloaded PlayerInput(shift): neither flag nor CROUCHING within 3
///   ticks; after PlayerLoaded and 2 ticks still neither (the stored
///   `lastClientInput` is not applied); a new PlayerInput(shift) gives the
///   flag and CROUCHING within 3 ticks.
/// DETECTS: unloaded shift applied, input applied late from
///   `lastClientInput`.
async fn player_input_shift_ignored_until_loaded(b: &Backend) {
    const P: &str = "WresLoadIn";
    begin(b).await;
    let c = join_unloaded(b, P).await;
    align(b).await;
    send(b, &c, vec![out::player_input(INPUT_SHIFT)]).await;
    ticks(b, 3).await;
    settle(b).await;
    assert_eq!(
        (self_flags(&c) & FLAG_SHIFT, self_pose(&c)),
        (0, 0),
        "unloaded shift input: (shift flag, pose)"
    );
    send(b, &c, vec![out::player_loaded()]).await;
    ticks(b, 2).await;
    settle(b).await;
    assert_eq!(
        (self_flags(&c) & FLAG_SHIFT, self_pose(&c)),
        (0, 0),
        "stored shift input applied on load: (shift flag, pose)"
    );
    send(b, &c, vec![out::player_input(INPUT_SHIFT)]).await;
    ticks(b, 3).await;
    settle(b).await;
    assert_eq!(
        (self_flags(&c) & FLAG_SHIFT, self_pose(&c)),
        (FLAG_SHIFT, POSE_CROUCHING),
        "loaded shift input: (shift flag, pose)"
    );
    end(b).await;
    c.assert_healthy();
}

/// VANILLA: `handleSpectatorAction` (2165-2182): `hasClientLoaded() &&
///   isSpectator()`; a pickable target inside the border and within
///   `isWithinEntityInteractionRange(bbox, 3.0)` becomes the camera
///   (`ServerPlayer.setCamera` → `ClientboundSetCameraPacket`).
/// EXPECT: an unloaded spectator's SpectatorAction for a survival player
///   standing on the same spawn point gives no SetCamera within 3 ticks;
///   after PlayerLoaded the same request gives SetCamera(target) within 3
///   ticks.
/// DETECTS: unloaded spectate honoured.
async fn spectator_action_ignored_until_loaded(b: &Backend) {
    const T: &str = "WresLoadTgt";
    const S: &str = "WresLoadSpec";
    begin(b).await;
    let t = b.join(T).await;
    wait_state(b, &t, "target joined", |st| st.position.is_some()).await;
    let s = join_unloaded(b, S).await;
    spectator(b, &s, S).await;
    wait_state(b, &s, "spectator mode", |st| st.game_mode == Some(3)).await;
    align(b).await;
    let m = s.mark();
    send(b, &s, vec![spectator_action(Some(t.entity()))]).await;
    ticks(b, 3).await;
    settle(b).await;
    let ev = s.events_since(m);
    assert!(
        cameras(&ev).is_empty(),
        "unloaded SpectatorAction gave a camera:\n{}",
        fmt_events(&ev)
    );
    send(b, &s, vec![out::player_loaded()]).await;
    ticks(b, 1).await;
    let m = s.mark();
    send(b, &s, vec![spectator_action(Some(t.entity()))]).await;
    ticks(b, 3).await;
    settle(b).await;
    let ev = s.events_since(m);
    assert_eq!(
        cameras(&ev),
        vec![t.entity()],
        "loaded SpectatorAction camera:\n{}",
        fmt_events(&ev)
    );
    end(b).await;
    s.assert_healthy();
    t.assert_healthy();
}

/// VANILLA: module docs. The timer is 60 when `placeNewPlayer` creates the
///   listener (it also sends the join SetTime full sync with the current
///   game time G0, `PlayerList.sendLevelInfo`) and loses one per player
///   tick from the first tick after that. A packet handled before player
///   tick k has seen k - 1 decrements: tick 60 is the first that sees the
///   client loaded (timer 0).
/// PATH (stock): the join is handled at the start of some tick N before
///   its level tick, so the full sync carries G0 = game time of tick N - 1;
///   the boundary reply with game time G follows G - G0 player ticks.
///   (SmolMC: Login at virtual tick L, decrements at L+1 ..= L+60, as in
///   `edge_session_misc::load_timeout_boundary`.)
/// EXPECT: a move of +1 x plus a far UseItemOn sent after 59 player ticks:
///   the watcher still sees the old position and no BlockChangedAck
///   arrives; sent after 60: the watcher sees the new position and the
///   sequence is acked.
/// DETECTS: a 59- or 61-tick timeout, counting from the first tick end,
///   timer counted in level ticks.
async fn load_timeout_boundary(b: &Backend, after: u64) {
    const W: &str = "WresLoadWatch";
    const S: &str = "WresLoadEdge";
    begin(b).await;
    let w = b.join(W).await;
    wait_state(b, &w, "watcher joined", |st| st.position.is_some()).await;
    let s = b.join_with(S, unloaded()).await;
    wait_state(b, &s, "subject position", |st| {
        st.entity != 0 && st.position.is_some()
    })
    .await;
    let id = s.entity();
    wait_state(b, &w, "watcher tracks subject", |st| {
        st.entities.contains_key(&id)
    })
    .await;
    let p = w.st().entities[&id].pos;
    let to = [p[0] + 1.0, p[1], p[2]];
    assert_eq!(chunk_of(to[0]), chunk_of(p[0]), "test design: same chunk");
    match b {
        Backend::Stock(_) => {
            let g0 = first_game_time(&s.events_since(0)).expect("join SetTime full sync");
            stock_until_game_time(b, g0 + after).await;
        }
        Backend::SmolMc(srv) => {
            let login = s
                .events_since(0)
                .iter()
                .find(|e| matches!(e.pkt, Cb::Login { .. }))
                .expect("Login")
                .tick;
            let at = login + after;
            assert!(
                srv.now() <= at,
                "test design: setup took until tick {}",
                srv.now()
            );
            srv.tick(at - srv.now()).await;
        }
    }
    let m = s.mark();
    send(
        b,
        &s,
        vec![
            out::move_pos(to, true),
            out::client_tick_end(),
            out::use_item_on(0, FAR, 1, [0.5, 1.0, 0.5], false, 700 + after as i32),
        ],
    )
    .await;
    ticks(b, 3).await;
    settle(b).await;
    let seen = w.st().entities.get(&id).map(|e| e.pos);
    let got_acks = acks(&s.events_since(m));
    end(b).await;
    if after < 60 {
        assert_eq!(
            seen,
            Some(p),
            "move handled after {after} player ticks must be ignored"
        );
        assert!(
            got_acks.is_empty(),
            "UseItemOn after {after} player ticks acked: {got_acks:?}"
        );
    } else {
        assert_eq!(
            seen,
            Some(to),
            "move handled after {after} player ticks must apply"
        );
        assert_eq!(
            got_acks,
            vec![700 + after as i32],
            "UseItemOn after {after} player ticks"
        );
    }
    s.assert_healthy();
    w.assert_healthy();
}

dual_with! {
    use_item_on_is_ignored_and_unacked_until_player_loaded
        => use_item_on_ignored_until_loaded() [StockOptions::default()];
    use_item_is_unacked_until_player_loaded
        => use_item_ignored_until_loaded() [StockOptions::default()];
    player_command_sprint_is_ignored_until_player_loaded_and_not_replayed
        => player_command_ignored_until_loaded() [StockOptions::default()];
    player_input_shift_is_ignored_until_player_loaded_and_not_replayed
        => player_input_shift_ignored_until_loaded() [StockOptions::default()];
    spectator_action_is_ignored_until_player_loaded
        => spectator_action_ignored_until_loaded() [StockOptions::default()];
    move_and_use_item_on_after_59_player_ticks_are_ignored
        => load_timeout_boundary(59) [StockOptions::default()];
    move_and_use_item_on_after_60_player_ticks_are_applied
        => load_timeout_boundary(60) [StockOptions::default()];
}
