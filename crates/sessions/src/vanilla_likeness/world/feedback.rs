use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb};

/// VANILLA: `BlockItem.place` (`unz/net/minecraft/world/item/BlockItem.java:93-95`)
/// plays `placedState.getSoundType().getPlaceSound()` at `SoundSource.BLOCKS` (4),
/// volume `(soundType.getVolume() + 1.0F) / 2.0F` and pitch `soundType.getPitch() * 0.8F`,
/// centered at the placed block (`(pos + 0.5) * 8`). `level.playSound(player, ...)`
/// delivers the sound to nearby observers excluding `player`.
/// EXPECT: placing `stone` emits `block.stone.place` in source `BLOCKS` (4) with
/// volume `1.0`, pitch `0.8` at `(pos + 0.5) * 8` to an observer.
/// DETECTS: silent block placement, wrong sound source/volume/pitch, or wrong fixed-point coords.
#[tokio::test(start_paused = true)]
async fn block_placement_plays_vanilla_block_place_sound_at_block_center() {
    let server = Server::start(Spec::survival()).await;
    let placer = server.join("Placer").await;
    let watcher = server.join("Watcher").await;
    server.fixture_inventory(&placer, &[(36, "stone", 1)]).await;
    let target = [2, 64, 0];
    let mark = watcher.mark();
    placer.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    server
        .until(&watcher, 8, "placed stone observed", |state| {
            state
                .block(target)
                .is_some_and(|b| b == vanilla::default_state("stone"))
        })
        .await;
    server.settle().await;
    let events = watcher.events_since(mark);
    let place_sound = vanilla::sound("block.stone.place");
    let matching: Vec<_> = events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                sound,
                inline,
                source,
                pos,
                volume,
                pitch,
                ..
            } if *sound == place_sound
                || inline.as_deref() == Some("minecraft:block.stone.place") =>
            {
                Some((*source, *pos, *volume, *pitch))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        matching.len(),
        1,
        "expected one block.stone.place sound:\n{}",
        fmt_events(&events)
    );
    let (source, pos, volume, pitch) = matching[0];
    assert_eq!(source, 4, "SoundSource.BLOCKS ordinal must be 4");
    assert_eq!(
        pos,
        [2 * 8 + 4, 64 * 8 + 4, 4],
        "sound position must be (pos + 0.5) * 8"
    );
    assert!(
        (volume - 1.0).abs() < 1e-3,
        "expected volume 1.0, got {volume}"
    );
    assert!(
        (pitch - 0.8).abs() < 1e-3,
        "expected pitch 0.8, got {pitch}"
    );
    placer.assert_healthy();
    watcher.assert_healthy();
}

/// VANILLA: `ChestBlockEntity` (`unz/net/minecraft/world/level/block/entity/ChestBlockEntity.java`)
/// triggers `BlockEvent(b0=1, b1=1)` + `block.chest.open` (`SoundSource.BLOCKS=4`,
/// volume `0.5F`, pitch `0.9..=1.0`) when opener count goes `0 -> 1`, and
/// `BlockEvent(b0=1, b1=0)` + `block.chest.close` when opener count goes `1 -> 0`.
/// EXPECT: opening then closing a chest emits both `BlockEvent` transitions and
/// both chest sounds.
/// DETECTS: silent chests or omitted lid-animation `BlockEvent`s.
#[tokio::test(start_paused = true)]
async fn chest_open_and_close_play_chest_sounds_and_block_event() {
    let server = Server::start(Spec::survival()).await;
    let player = server.join("Opener").await;
    let chest_pos = [2, 64, 0];
    server.fixture_inventory(&player, &[(36, "chest", 1)]).await;
    player.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        0,
    ));
    server
        .until(&player, 8, "placed chest block", |state| {
            state
                .block(chest_pos)
                .is_some_and(|id| vanilla::describe_state(id).starts_with("chest["))
        })
        .await;

    let open_mark = player.mark();
    player.send(out::use_item_on(0, chest_pos, 4, [0.0, 0.5, 0.5], false, 1));
    server
        .until(&player, 8, "chest screen opened", |state| {
            state.window.is_some()
        })
        .await;
    let window = player.st().window.unwrap().0;
    server.tick(2).await;
    let open_events = player.events_since(open_mark);
    let chest_block = vanilla::block_id("chest");
    let open_sound = vanilla::sound("block.chest.open");
    assert!(
        open_events.iter().any(|e| matches!(
            e.pkt,
            Cb::BlockEvent { pos, b0: 1, b1: 1, block } if pos == chest_pos && block == chest_block
        )),
        "expected BlockEvent(b0=1, b1=1) on chest open:\n{}",
        fmt_events(&open_events)
    );
    assert!(
        open_events.iter().any(|e| matches!(
            &e.pkt,
            Cb::Sound { sound, inline, source: 4, pos, volume, .. }
                if (*sound == open_sound || inline.as_deref() == Some("minecraft:block.chest.open"))
                    && *pos == [2 * 8 + 4, 64 * 8 + 4, 4]
                    && (*volume - 0.5).abs() < 1e-3
        )),
        "expected block.chest.open sound at chest center:\n{}",
        fmt_events(&open_events)
    );

    let close_mark = player.mark();
    player.send(out::container_close(window));
    server.settle().await;
    server.tick(2).await;
    let close_events = player.events_since(close_mark);
    let close_sound = vanilla::sound("block.chest.close");
    assert!(
        close_events.iter().any(|e| matches!(
            e.pkt,
            Cb::BlockEvent { pos, b0: 1, b1: 0, block } if pos == chest_pos && block == chest_block
        )),
        "expected BlockEvent(b0=1, b1=0) on chest close:\n{}",
        fmt_events(&close_events)
    );
    assert!(
        close_events.iter().any(|e| matches!(
            &e.pkt,
            Cb::Sound { sound, inline, source: 4, pos, volume, .. }
                if (*sound == close_sound || inline.as_deref() == Some("minecraft:block.chest.close"))
                    && *pos == [2 * 8 + 4, 64 * 8 + 4, 4]
                    && (*volume - 0.5).abs() < 1e-3
        )),
        "expected block.chest.close sound at chest center:\n{}",
        fmt_events(&close_events)
    );
    player.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePunch` calls
/// `player.swing(InteractionHand.MAIN_HAND, swingAnimation, false)`, sending
/// `ClientboundSwingAnimationPacket(entityId, hand=0, SwingAnimation(WHACK=1, duration=6))`
/// to tracking observers and not to the swinging player.
/// EXPECT: `Watcher` receives a strictly decoded `SwingAnimation` wire packet
/// (`entity_id`, `hand=0`, `type=1`, `duration=6`) while `Actor` receives none.
/// DETECTS: malformed 26.3 `SwingAnimation` codec fields or self-echoed punch swings.
#[tokio::test(start_paused = true)]
async fn punch_broadcasts_valid_26_3_swing_animation_wire_payload_to_observer() {
    let server = Server::start(Spec::survival()).await;
    let actor = server.join("Actor").await;
    let watcher = server.join("Watcher").await;
    let actor_id = actor.entity();
    server
        .until(&watcher, 10, "actor paired", |state| {
            state.entities.contains_key(&actor_id)
        })
        .await;

    let marks = (actor.mark(), watcher.mark());
    actor.send(out::punch());
    server.settle().await;
    server.tick(2).await;

    let actor_swings = actor
        .events_since(marks.0)
        .iter()
        .filter(|e| e.id == cb::SWING_ANIMATION)
        .count();
    assert_eq!(
        actor_swings, 0,
        "swing with sendToSwingingEntity=false must not echo to actor"
    );

    let watcher_events = watcher.events_since(marks.1);
    let swings: Vec<_> = watcher_events
        .iter()
        .filter(|e| e.id == cb::SWING_ANIMATION)
        .collect();
    assert_eq!(
        swings.len(),
        1,
        "expected one SwingAnimation packet to watcher:\n{}",
        fmt_events(&watcher_events)
    );
    let mut r = Rd::new(&swings[0].raw);
    assert_eq!(r.varint().unwrap(), actor_id);
    assert_eq!(r.varint().unwrap(), 0, "InteractionHand.MAIN_HAND = 0");
    assert_eq!(r.varint().unwrap(), 1, "SwingAnimationType.WHACK = 1");
    assert_eq!(
        r.varint().unwrap(),
        6,
        "default SwingAnimation duration = 6"
    );
    r.finish().unwrap();
    actor.assert_healthy();
    watcher.assert_healthy();
}

/// VANILLA: Title, subtitle, titles animation, actionbar, scoreboard objective,
/// display objective, score, and bossbar clientbound packets must match vanilla
/// 26.3 wire codecs (`ClientboundSetTitleTextPacket`, `SetSubtitleText`,
/// `SetTitlesAnimation`, `SetActionBarText`, `SetObjective`, `SetDisplayObjective`,
/// `SetScore`, `BossEvent`).
/// EXPECT: invoking `Service` UI control methods sends strictly decodable 26.3
/// packets matching all supplied texts, timings, scores, and bossbar ops.
/// DETECTS: protocol 777 wire drift in scoreboard `NumberFormat`, bossbar op payloads,
/// or title/actionbar text encoding.
#[tokio::test(start_paused = true)]
async fn service_ui_packets_decode_cleanly_as_vanilla_26_3() {
    let server = Server::start(Spec::survival()).await;
    server.service.enable_control().expect("enable_control");
    let viewer = server.join("Viewer").await;
    let id = viewer.entity();
    let uuid = viewer.uuid();
    let world = server.service.default_world().unwrap();

    let mark = viewer.mark();
    server
        .service
        .send_title(id, uuid, "Hello".into(), "Sub".into(), 5, 20, 5)
        .await
        .expect("send_title");
    server
        .service
        .send_actionbar(id, uuid, "Bar".into())
        .await
        .expect("send_actionbar");
    server
        .service
        .set_scoreboard(world, "Board".into(), vec![("Alpha".into(), 42)])
        .await
        .expect("set_scoreboard");
    server
        .service
        .set_bossbar(world, "boss1".into(), "Dragon".into(), 0.75, 0, 0, false)
        .await
        .expect("set_bossbar add");
    server.tick(2).await;
    server
        .service
        .set_bossbar(world, "boss1".into(), String::new(), 0.0, 0, 0, true)
        .await
        .expect("set_bossbar remove");
    server.tick(2).await;

    let events = viewer.events_since(mark);
    assert!(
        events.iter().any(|e| matches!(
            e.pkt,
            Cb::SetTitlesAnimation {
                fade_in: 5,
                stay: 20,
                fade_out: 5
            }
        )),
        "missing SetTitlesAnimation:\n{}",
        fmt_events(&events)
    );
    assert!(
        events.iter().any(|e| matches!(
            &e.pkt,
            Cb::SetTitleText { text } if text.plain() == "Hello"
        )),
        "missing SetTitleText:\n{}",
        fmt_events(&events)
    );
    assert!(
        events.iter().any(|e| matches!(
            &e.pkt,
            Cb::SetSubtitleText { text } if text.plain() == "Sub"
        )),
        "missing SetSubtitleText:\n{}",
        fmt_events(&events)
    );
    assert!(
        events.iter().any(|e| matches!(
            &e.pkt,
            Cb::SetActionBarText { text } if text.plain() == "Bar"
        )),
        "missing SetActionBarText:\n{}",
        fmt_events(&events)
    );
    assert!(
        events.iter().any(|e| matches!(
            &e.pkt,
            Cb::SetObjective { method: 0, display: Some(d), .. } if d.plain() == "Board"
        )),
        "missing SetObjective add:\n{}",
        fmt_events(&events)
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(&e.pkt, Cb::SetDisplayObjective { slot: 1, .. })),
        "missing SetDisplayObjective sidebar(1):\n{}",
        fmt_events(&events)
    );
    assert!(
        events.iter().any(|e| matches!(
            &e.pkt,
            Cb::SetScore { owner, score: 42, .. } if owner == "Alpha"
        )),
        "missing SetScore Alpha=42:\n{}",
        fmt_events(&events)
    );
    assert!(
        events.iter().any(|e| matches!(
            &e.pkt,
            Cb::BossEvent { op: 0, name: Some(n), progress: Some(p), .. }
                if n.plain() == "Dragon" && (*p - 0.75).abs() < 1e-4
        )),
        "missing BossEvent add:\n{}",
        fmt_events(&events)
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(&e.pkt, Cb::BossEvent { op: 1, .. })),
        "missing BossEvent remove:\n{}",
        fmt_events(&events)
    );
    viewer.assert_healthy();
}
