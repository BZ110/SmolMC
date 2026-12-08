use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;

/// VANILLA: `ServerGamePacketListenerImpl.removePlayerFromWorld` sends
/// `multiplayer.player.left` before calling `PlayerList.remove`, which
/// broadcasts PlayerInfoRemove. `ServerLevel` stops tracking the removed
/// entity and `ServerEntity.removePairing` sends RemoveEntities.
/// EXPECT: the witness receives a personalized leave message, the departing
/// identity is removed from the player list, and the entity is untracked.
/// DETECTS: silent quit, wrong UUID and ghost player entities.
#[tokio::test(start_paused = true)]
async fn quit_broadcasts_leave_and_removes_player_from_view_and_list() {
    let server = Server::start(Spec::survival()).await;
    let watcher = server.join("Watcher").await;
    let player = server.join("Leaver").await;
    let id = player.entity();
    let uuid = player.uuid();
    server
        .until(&watcher, 10, "remote player paired", |state| {
            state.entities.contains_key(&id)
        })
        .await;
    let mark = watcher.mark();
    player.disconnect().await;
    server.tick(4).await;
    let events = watcher.events_since(mark);
    let removed: Vec<_> = events
        .iter()
        .filter(|event| matches!(&event.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)))
        .collect();
    assert_eq!(
        removed.len(),
        1,
        "one entity removal for #{id}:\n{}",
        fmt_events(&events)
    );
    let list: Vec<_> = events
        .iter()
        .filter(|event| event.id == cb::PLAYER_INFO_REMOVE)
        .collect();
    assert_eq!(
        list.len(),
        1,
        "one player-list removal:\n{}",
        fmt_events(&events)
    );
    // `ClientboundPlayerInfoRemovePacket.STREAM_CODEC`: VarInt list + UUIDs.
    let mut payload = Rd::new(&list[0].raw);
    assert_eq!(payload.varint().unwrap(), 1, "only the leaving player");
    assert_eq!(
        payload.uuid().unwrap(),
        uuid,
        "departing player's profile UUID"
    );
    payload.finish().unwrap();
    let notices: Vec<_> = events.iter().filter(|event| matches!(&event.pkt, Cb::SystemChat { text, overlay: false } if text.plain() == "multiplayer.player.left[Leaver]")).collect();
    assert_eq!(
        notices.len(),
        1,
        "translated leave announcement:\n{}",
        fmt_events(&events)
    );
    assert!(
        notices[0].seq < list[0].seq,
        "leave message must precede player-list removal"
    );
    watcher.assert_healthy();
}

/// VANILLA: `server/commands/ListPlayersCommand.java` registers `/list`
/// without a permission requirement and calls `CommandSourceStack.sendSuccess`
/// with `broadcastToAdmins=false`, passing online count, max and player names.
/// EXPECT: an ordinary caller gets one translated count/list with both online
/// names. Its peer sees no copy of that command result.
/// DETECTS: omitted public command, missing players and broadcast of private replies.
#[tokio::test(start_paused = true)]
async fn list_reports_both_players_only_to_non_operator_caller() {
    let server = Server::start(Spec::survival()).await;
    let caller = server.join("Caller").await;
    let peer = server.join("Peer").await;
    let marks = (caller.mark(), peer.mark());
    caller.send(out::chat_command("list"));
    server.settle().await;
    server.tick(2).await;
    let events = caller.events_since(marks.0);
    let results: Vec<_> = events
        .iter()
        .filter_map(|event| match &event.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } if text.plain().starts_with("commands.list.players[") => Some(text.plain()),
            _ => None,
        })
        .collect();
    assert_eq!(
        results.len(),
        1,
        "one translated command response:\n{}",
        fmt_events(&events)
    );
    assert!(
        results[0].starts_with("commands.list.players[2,")
            && results[0].contains("Caller")
            && results[0].contains("Peer"),
        "online count and names: {results:?}"
    );
    let peer_events = peer.events_since(marks.1);
    assert!(!peer_events.iter().any(|event| matches!(&event.pkt, Cb::SystemChat { text, .. } if text.plain().starts_with("commands.list.players["))), "command response sent to peer:\n{}", fmt_events(&peer_events));
    caller.assert_healthy();
    peer.assert_healthy();
}

/// VANILLA: `server/commands/TimeCommand.java` requires GAMEMASTERS on its
/// root. `Commands.finishParsing` reports `command.unknown.command` and a
/// context component with `command.context.here` for a non-operator.
/// EXPECT: that ordered error pair, no clock change and no disconnection.
/// DETECTS: granting the operator command, hiding the parse error, or
/// broadcasting a clock update after rejecting the command.
#[tokio::test(start_paused = true)]
async fn non_operator_time_set_is_unknown_and_does_not_change_clock() {
    let server = Server::start(Spec::survival()).await;
    let caller = server.join("Caller").await;
    let mark = caller.mark();
    caller.send(out::chat_command("time set 15000"));
    server.settle().await;
    server.tick(2).await;
    let events = caller.events_since(mark);
    let replies: Vec<_> = events
        .iter()
        .filter_map(|event| match &event.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } => Some(text.plain()),
            _ => None,
        })
        .collect();
    assert_eq!(
        replies.len(),
        2,
        "one parse error plus location context:\n{}",
        fmt_events(&events)
    );
    assert_eq!(replies[0], "command.unknown.command");
    assert!(
        replies[1].contains("time set 15000") && replies[1].contains("command.context.here"),
        "command context: {replies:?}"
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(&event.pkt, Cb::SetTime { clocks, .. } if !clocks.is_empty())),
        "a rejected clock command produced a clock change"
    );
    caller.assert_healthy();
}

/// VANILLA: `ServerPlayerGameMode.incrementDestroyProgress` calls
/// `ServerLevel.destroyBlockProgress(breakerId, pos, stage)` ->
/// `ClientboundBlockDestructionPacket` to players other than `breakerId` within
/// 32 blocks (`distSq < 1024`), and `Block.spawnDestroyParticles` emits
/// `LevelEvent 2001` (`PARTICLES_AND_SOUND_DESTROY_BLOCK`) with `data = Block.getId(state)`.
/// EXPECT: while `Breaker` mines stone with an iron pickaxe, nearby `Watcher`
/// sees progressive `BlockDestruction` stages `0..=9` and `LevelEvent 2001`
/// for `stone` when broken.
/// DETECTS: missing block-break crack replication or missing destroy particles LevelEvent.
#[tokio::test(start_paused = true)]
async fn player_breaking_block_broadcasts_level_event_2001_and_destruction_stage_to_watcher() {
    let server = Server::start(Spec::survival()).await;
    let watcher = server.join("Watcher").await;
    let breaker = server.join("Breaker").await;
    let spawn = breaker.position();
    let target = [spawn[0].floor() as i32 + 2, 64, spawn[2].floor() as i32];
    let stone = crate::vanilla_likeness::vanilla::default_state("stone");
    server.fixture_block(target, "stone", &[]).await;
    server
        .fixture_inventory(&breaker, &[(36, "iron_pickaxe", 1)])
        .await;

    let mark = watcher.mark();
    breaker.send(out::player_action(out::START_DESTROY_BLOCK, target, 1, 1));
    server.tick(4).await;
    let mid = watcher.events_since(mark);
    let stages: Vec<i8> = mid
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::BlockDestruction { id, pos, progress }
                if id == breaker.entity() && pos == target && (0..=9).contains(&progress) =>
            {
                Some(progress)
            }
            _ => None,
        })
        .collect();
    assert!(
        !stages.is_empty(),
        "expected BlockDestruction stage 0..=9 to watcher:\n{}",
        fmt_events(&mid)
    );

    server.tick(6).await;
    breaker.send(out::player_action(out::STOP_DESTROY_BLOCK, target, 1, 2));
    server.settle().await;
    server.tick(2).await;
    let finish = watcher.events_since(mark);
    assert!(
        finish.iter().any(|e| matches!(
            e.pkt,
            Cb::LevelEvent { kind: 2001, pos, data, .. } if pos == target && data == stone
        )),
        "expected LevelEvent 2001 for broken stone state {stone} at {target:?}:\n{}",
        fmt_events(&finish)
    );
    watcher.assert_healthy();
    breaker.assert_healthy();
}

/// VANILLA: `LivingEntity.collectEquipmentChanges` broadcasts
/// `ClientboundSetEquipmentPacket` to tracking observers when main-hand slot 0
/// changes.
/// EXPECT: when `Actor` selects a hotbar slot holding `diamond_sword`, `Watcher`
/// receives `Cb::Equipment` for `Actor`'s entity ID with `(0, diamond_sword)`.
/// DETECTS: silent held-slot switches or missing equipment broadcast.
#[tokio::test(start_paused = true)]
async fn player_equipment_change_broadcasts_set_equipment_to_observer() {
    let server = Server::start(Spec::survival()).await;
    let watcher = server.join("Watcher").await;
    let actor = server.join("Actor").await;
    let actor_id = actor.entity();
    server
        .until(&watcher, 10, "actor paired", |state| {
            state.entities.contains_key(&actor_id)
        })
        .await;
    server
        .fixture_inventory(&actor, &[(37, "diamond_sword", 1)])
        .await;

    let mark = watcher.mark();
    actor.send(out::set_carried_item(1));
    server.settle().await;
    server.tick(2).await;
    let events = watcher.events_since(mark);
    assert!(
        events.iter().any(|e| matches!(
            &e.pkt,
            Cb::Equipment { id, slots } if *id == actor_id && slots.iter().any(|(slot, st)| *slot == 0 && st.name() == "diamond_sword")
        )),
        "expected Equipment(slot 0 = diamond_sword) for #{actor_id}:\n{}",
        fmt_events(&events)
    );
    watcher.assert_healthy();
    actor.assert_healthy();
}

/// VANILLA: `EntityTypes.PLAYER` has `clientTrackingRange(32)`, bounded by
/// `ChunkMap.TrackedEntity.updatePlayer` to `min(effectiveRange, playerViewDistance * 16)`
/// plus `isChunkTracked`. Stepping beyond that distance sends `RemoveEntities`,
/// and returning sends `AddEntity`.
/// EXPECT: stepping `Mover` beyond `(view_distance + 2) * 16` blocks untracks
/// `Mover` for `Watcher`, and stepping back within range re-pairs `Mover`.
/// DETECTS: infinite entity tracking distance or failure to re-pair returning players.
#[tokio::test(start_paused = true)]
async fn player_leaving_entity_tracking_range_is_untracked_then_repaired_on_return() {
    let server = Server::start(Spec::survival()).await;
    let watcher = server.join("Watcher").await;
    let mover = server.join("Mover").await;
    let mover_id = mover.entity();
    server
        .until(&watcher, 10, "mover initially paired", |state| {
            state.entities.contains_key(&mover_id)
        })
        .await;
    // Stay inside generated flat chunks (-2..=1 -> x in -32..32): Watcher at
    // x=-26.0 and Mover stepping to x=+28.0 gives 54 blocks separation (> 2 chunks = 32 blocks).
    let start = mover.position();
    for x in (-26..=0).rev().step_by(2).map(|v| v as f64) {
        watcher.move_to([x.min(start[0]), start[1], start[2]], true);
        server.tick(1).await;
    }
    watcher.move_to([-26.0, start[1], start[2]], true);
    server.tick(2).await;

    let mut cur_x = start[0];
    while cur_x < 28.0 {
        cur_x = (cur_x + 2.0).min(28.0);
        mover.move_to([cur_x, start[1], start[2]], true);
        server.tick(1).await;
    }
    assert!(
        mover.position()[0] >= 26.0,
        "mover did not reach far X (28.0): {:?}",
        mover.position()
    );
    server
        .until(&watcher, 20, "mover untracked out of range", |state| {
            !state.entities.contains_key(&mover_id)
        })
        .await;

    while cur_x > -22.0 {
        cur_x = (cur_x - 2.0).max(-22.0);
        mover.move_to([cur_x, start[1], start[2]], true);
        server.tick(1).await;
    }
    server
        .until(&watcher, 20, "mover re-paired on return", |state| {
            state.entities.contains_key(&mover_id)
        })
        .await;
    watcher.assert_healthy();
    mover.assert_healthy();
}

/// VANILLA: `Player.attack` deals melee damage + horizontal `LivingEntity.knockback`,
/// and `Entity.lavaHurt` deals `4.0` damage plus fire damage when entering lava.
/// EXPECT: hitting `Victim` toward an adjacent lava pit applies melee damage and
/// knockback velocity (`SetEntityMotion`), and moving along that velocity into
/// lava deals additional `>= 4.0` lava damage.
/// DETECTS: missing knockback velocity or failed melee + lava damage stacking.
#[tokio::test(start_paused = true)]
async fn combat_knockback_into_lava_combines_attack_and_environmental_damage() {
    let server = Server::start(Spec::survival()).await;
    server.service.enable_control().expect("enable_control");
    let attacker = server.join("Attacker").await;
    let victim = server.join("Victim").await;
    let victim_id = victim.entity();

    let vpos = [0.5, 64.0, 0.5];
    victim.send(out::move_pos_rot(vpos, 180.0, 0.0, true));
    attacker.send(out::move_pos_rot([0.5, 64.0, -1.0], 0.0, 0.0, true));
    server
        .fixture_block([0, 63, 2], "lava", &[("level", "0")])
        .await;
    server
        .fixture_block([1, 63, 2], "lava", &[("level", "0")])
        .await;
    server.fixture_vitals(&victim, 20.0, 17, 0.0, 0.0).await;
    server
        .until(&attacker, 10, "victim paired", |state| {
            state.entities.contains_key(&victim_id)
        })
        .await;

    let mark = victim.mark();
    attacker.send(out::attack(victim_id));
    server.settle().await;
    server.tick(2).await;

    let hp_after_hit = victim.st().health.map(|h| h.0).unwrap_or(20.0);
    assert!(
        hp_after_hit < 20.0,
        "melee attack must deal damage; hp={hp_after_hit}"
    );
    let kb = victim
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::EntityMotion { id, vel } if id == victim_id => Some(vel),
            _ => None,
        })
        .expect("victim must receive SetEntityMotion knockback packet");
    assert!(
        kb[2] > 0.05,
        "expected +Z knockback toward lava, got {kb:?}"
    );

    // Client simulates knockback displacement in <= 0.5-block steps into [0.5, 63.1, 2.5].
    for z in [1.0, 1.5, 2.0, 2.5] {
        victim.move_to([0.5, 64.0, z], false);
        server.tick(1).await;
    }
    victim.move_to([0.5, 63.2, 2.5], false);
    server.tick(22).await;
    assert!(
        victim.position()[2] >= 2.0,
        "victim must enter lava pit at z=2.5: {:?}",
        victim.position()
    );
    let hp_after_lava = victim.st().health.map(|h| h.0).unwrap_or(20.0);
    assert!(
        hp_after_lava <= hp_after_hit - 4.0,
        "lavaHurt (4.0) must stack after melee hit: after_hit={hp_after_hit}, after_lava={hp_after_lava}"
    );
    attacker.assert_healthy();
    victim.assert_healthy();
}
