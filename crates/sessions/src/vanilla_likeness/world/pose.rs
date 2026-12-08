use crate::vanilla_likeness::harness::packets::{MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Server, Spec, fmt_events};

async fn tracked_player() -> (Server, Client, Client, i32) {
    let server = Server::start(Spec::survival()).await;
    let viewer = server.join("Viewer").await;
    let player = server.join("Mover").await;
    let id = player.entity();
    server
        .until(&viewer, 10, "mover paired to viewer", |state| {
            state.entities.contains_key(&id)
        })
        .await;
    (server, player, viewer, id)
}

fn metadata(viewer: &Client, player: i32, index: u8) -> Option<MetaValue> {
    viewer
        .st()
        .entities
        .get(&player)
        .expect("tracked player")
        .meta
        .get(&index)
        .cloned()
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePlayerInput` delegates
/// shift to `Entity.setShiftKeyDown` (shared flag bit 1). `Player.updatePlayerPose`
/// chooses CROUCHING (5) from `Pose` in an open space with shift and no flight.
/// `ServerEntity` sends dirty entity data, with shared flags at 0 and pose at 6.
/// EXPECT: the observer sees both crouch values on press, then both reset
/// on release. The viewer's own pose is independent.
/// DETECTS: pose-only or flag-only crouch, stuck crouch, and wrong recipients.
#[tokio::test(start_paused = true)]
async fn shift_sets_and_clears_crouching_flag_and_pose_for_observer() {
    let (server, player, viewer, id) = tracked_player().await;
    let mark = viewer.mark();
    player.send(out::player_input(1 << 5));
    server.settle().await;
    server.tick(3).await;
    assert_eq!(
        metadata(&viewer, id, 0),
        Some(MetaValue::Byte(1 << 1)),
        "shift flag:\n{}",
        fmt_events(&viewer.events_since(mark))
    );
    assert_eq!(
        metadata(&viewer, id, 6),
        Some(MetaValue::Pose(5)),
        "crouch pose:\n{}",
        fmt_events(&viewer.events_since(mark))
    );
    player.send(out::player_input(0));
    server.settle().await;
    server.tick(3).await;
    assert_eq!(metadata(&viewer, id, 0), Some(MetaValue::Byte(0)));
    assert_eq!(metadata(&viewer, id, 6), Some(MetaValue::Pose(0)));
    assert_ne!(viewer.st().self_meta.get(&6), Some(&MetaValue::Pose(5)));
    player.assert_healthy();
    viewer.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePlayerCommand` dispatches
/// START_SPRINTING/STOP_SPRINTING to `LivingEntity.setSprinting`, which in
/// turn sets `Entity` shared flag bit 3 and changes the movement modifier.
/// EXPECT: a stationary player switching sprint on then off sends the bit
/// transitions to the observer without needing a second position packet.
/// DETECTS: ignored sprint start/stop, a requirement for redundant movement,
/// and confusion with the crouch or swimming flags.
#[tokio::test(start_paused = true)]
async fn sprint_command_changes_tracked_flags_without_movement() {
    let (server, player, viewer, id) = tracked_player().await;
    let mark = viewer.mark();
    player.send(out::player_command(id, out::START_SPRINTING, 0));
    server.settle().await;
    server.tick(3).await;
    assert_eq!(
        metadata(&viewer, id, 0),
        Some(MetaValue::Byte(1 << 3)),
        "sprint flag:\n{}",
        fmt_events(&viewer.events_since(mark))
    );
    player.send(out::player_command(id, out::STOP_SPRINTING, 0));
    server.settle().await;
    server.tick(3).await;
    assert_eq!(
        metadata(&viewer, id, 0),
        Some(MetaValue::Byte(0)),
        "sprint flag after stop:\n{}",
        fmt_events(&viewer.events_since(mark))
    );
    player.assert_healthy();
    viewer.assert_healthy();
}
