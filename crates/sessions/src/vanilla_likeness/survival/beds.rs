use super::*;

const BED_FOOT: [i32; 3] = [2, 64, 0];
const BED_HEAD: [i32; 3] = [2, 64, -1];

async fn place_bed(s: &Server, a: &Client) {
    s.fixture_inventory(a, &[(36, "white_bed", 1)]).await;
    // Look north (yaw 180) so BedBlock faces north: foot at [2,64,0], head at [2,64,-1].
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 180.0, 0.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    s.settle().await;
    s.until(a, 8, "white_bed placed", |st| {
        st.block(BED_FOOT)
            .is_some_and(|id| vanilla::describe_state(id).starts_with("white_bed["))
    })
    .await;
}

/// VANILLA: `world/level/block/AbstractBedBlock.java` `useWithoutItem` +
/// `world/attribute/BedRule.java` `CAN_SLEEP_WHEN_DARK` + `ServerPlayer.java`
/// `startSleepInBed`: during daytime (`time = 6000`), interacting with a bed
/// sets respawn position AND calls `sendOverlayMessage(Component.translatable("block.minecraft.bed.no_sleep"))`.
/// PATH: `ServerGamePacketListenerImpl.handleUseItemOn` → `AbstractBedBlock.useWithoutItem` →
///   `ServerPlayer.startSleepInBed` → `setRespawnPosition` + `sendOverlayMessage`.
/// EXPECT: `SystemChat { overlay: true }` with key `block.minecraft.bed.no_sleep`,
///   and dying afterward respawns near the bed.
/// DETECTS: missing `block.minecraft.bed.no_sleep` overlay message, not setting
///   respawn on daytime click.
#[tokio::test(start_paused = true)]
async fn daytime_bed_interaction_sets_respawn_and_sends_no_sleep_overlay() {
    let (s, a) = setup().await;
    s.fixture_time(6000, true).await;
    place_bed(&s, &a).await;

    let mark = a.mark();
    a.send(out::use_item_on(
        0,
        BED_FOOT,
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(2).await;

    let ev = a.events_since(mark);
    let overlay_keys: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: true,
            } => Some(text.plain()),
            _ => None,
        })
        .collect();
    assert!(
        overlay_keys
            .iter()
            .any(|k| k.contains("block.minecraft.bed.no_sleep")),
        "vanilla daytime bed click sends overlay block.minecraft.bed.no_sleep, got {overlay_keys:?}\n{}",
        ctx(&ev)
    );

    // Die via fall and verify respawn near [2, 64, 0] rather than [0.5, 64, 0.5].
    let _ = fall(&s, &a, 90.0, [0.5, 64.0, 0.5], 2.0, true).await;
    s.until(&a, 10, "died", |st| st.health.is_some_and(|h| h.0 <= 0.0))
        .await;
    let rmark = a.mark();
    a.send(out::client_command(0));
    s.until(&a, 15, "respawn teleport", |st| {
        st.events[rmark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
    })
    .await;
    let pos = a.position();
    assert!(
        (pos[0] - 2.5).abs() <= 2.0 && (pos[2] - 0.5).abs() <= 2.5,
        "expected respawn near bed [2.5, 64, 0.5], got {pos:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `ServerPlayer.startSleepInBed` at night (`time = 13000`): sets
/// `Pose.SLEEPING` (2) and `LivingEntity.SLEEPING_POS_ID` (index 14 = `Some(head_pos)`),
/// increments `sleepCounter` to `SLEEP_DURATION = 100` (`Player.tick`), and
/// `ServerLevel.tick` skips time to morning (`0` mod `24000`) and wakes player.
/// The skip additionally requires `areEnoughSleeping` (`ServerLevel.java:350-352`):
/// `sleepersNeeded = max(1, ceil(active * pct / 100.0F))`
/// (`SleepStatus.java:26-28`). With the two players of this fixture at the
/// default pct 100 that is 2 — one sleeper can NEVER skip, so the rule is
/// set to 50 (needed = `max(1, ceil(1.0)) = 1`) to make the 100-tick skip
/// reachable while keeping the observer. (The previous default-pct setup
/// asserted a skip vanilla cannot produce; red at baseline
/// shard-mir8vxbd, re-derived per this citation.)
/// EXPECT: observer sees `Pose::SLEEPING` (`2`) and `OptPos(Some(_))`, and
///   after 100 ticks the world time skips to morning (`< 12541` mod 24000) and
///   pose returns to `STANDING` (`0`).
/// DETECTS: instant sleep skip instead of 100-tick vanilla sleep duration,
///   missing `Pose.SLEEPING` / `SLEEPING_POS_ID` metadata.
#[tokio::test(start_paused = true)]
async fn nighttime_bed_interaction_enters_sleeping_pose_and_skips_after_100_ticks() {
    let (s, a, b) = setup_two().await;
    // One sleeper must satisfy `areEnoughSleeping`: pct 50 → needed 1.
    s.grant_operator(&a).await;
    s.command_feedback(
        &a,
        "gamerule players_sleeping_percentage 50",
        "commands.gamerule.set[players_sleeping_percentage,50]",
        5,
    )
    .await;
    s.fixture_time(13_000, false).await;
    place_bed(&s, &a).await;

    let mark_b = b.mark();
    let mark_a = a.mark();
    a.send(out::use_item_on(
        0,
        BED_FOOT,
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(2).await;

    let ev_b = b.events_since(mark_b);
    let poses = meta(&ev_b, a.entity(), 6);
    assert!(
        poses.iter().any(|(_, v)| matches!(v, MetaValue::Pose(2))),
        "expected Pose.SLEEPING (2) in observer metadata, got {poses:?}\n{}",
        ctx(&ev_b)
    );
    let sleep_pos = meta(&ev_b, a.entity(), 14);
    assert!(
        sleep_pos.iter().any(
            |(_, v)| matches!(v, MetaValue::OptPos(Some(p)) if *p == BED_FOOT || *p == BED_HEAD)
        ),
        "expected SLEEPING_POS_ID (14) OptPos(Some(bed)) in observer metadata, got {sleep_pos:?}"
    );

    // Must NOT skip before 100 ticks (check at 50 ticks).
    s.tick(48).await;
    let mid_time = a
        .events_since(mark_a)
        .into_iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::SetTime { clocks, .. } if !clocks.is_empty() => Some(clocks[0].1),
            _ => None,
        });
    assert!(
        mid_time.is_none_or(|t| (t % 24_000) >= 13_000),
        "sleep skipped before 100 ticks: time={mid_time:?}"
    );

    // By tick 105, morning skip must have happened.
    s.tick(55).await;
    let end_ev = a.events_since(mark_a);
    let end_time = end_ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::SetTime { clocks, .. } if !clocks.is_empty() => Some(clocks[0].1),
        _ => None,
    });
    assert!(
        end_time.is_some_and(|t| (t % 24_000) < 1000),
        "expected morning time (<1000 mod 24000) after 100-tick sleep, got {end_time:?}"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `server/players/PlayerList.java` `respawn`: when the player's
/// saved respawn block is missing or obstructed, sends
/// `ClientboundGameEventPacket(NO_RESPAWN_BLOCK_AVAILABLE = 0, 0.0F)` and falls
/// back to world spawn.
/// EXPECT: after setting respawn at bed, breaking the bed, dying, and sending
///   `PERFORM_RESPAWN`, the client receives `GameEvent { event: 0, param: 0.0 }`
///   and respawns at `[0.5, 64.0, 0.5]`.
/// DETECTS: missing `NO_RESPAWN_BLOCK_AVAILABLE` game event or respawning at
///   destroyed bed.
#[tokio::test(start_paused = true)]
async fn broken_bed_respawn_sends_no_respawn_block_available_game_event() {
    let (s, a) = setup().await;
    place_bed(&s, &a).await;
    a.send(out::use_item_on(
        0,
        BED_FOOT,
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(1).await;

    // Break the bed before dying.
    s.fixture_inventory(&a, &[(36, "diamond_axe", 1)]).await;
    a.send(out::player_action(out::START_DESTROY_BLOCK, BED_FOOT, 1, 3));
    s.settle().await;
    s.tick(1).await;
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, BED_FOOT, 1, 4));
    s.settle().await;
    s.until(&a, 8, "bed broken", |st| st.block(BED_FOOT) == Some(0))
        .await;

    let _ = fall(&s, &a, 90.0, [0.5, 64.0, 0.5], 2.0, true).await;
    s.until(&a, 10, "died", |st| st.health.is_some_and(|h| h.0 <= 0.0))
        .await;
    let mark = a.mark();
    a.send(out::client_command(0));
    s.until(&a, 15, "respawn teleport", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
    })
    .await;
    s.tick(1).await;

    let ev = a.events_since(mark);
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::GameEvent { event: 0, param } if param == 0.0)),
        "vanilla broken-bed respawn sends GameEvent(NO_RESPAWN_BLOCK_AVAILABLE=0, 0.0):\n{}",
        ctx(&ev)
    );
    let pos = a.position();
    assert!(
        (pos[0] - 0.5).abs() <= 1.0 && (pos[2] - 0.5).abs() <= 1.0,
        "expected fallback to world spawn [0.5, 64.0, 0.5], got {pos:?}"
    );
    a.assert_healthy();
}
