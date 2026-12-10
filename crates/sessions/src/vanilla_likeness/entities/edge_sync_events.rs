//! Movement-packet selection for teleported mobs, RotateHead, EntityEvent
//! and DamageEvent on the triggering action, SetPassengers, SetEntityLink
//! (lead) (`edge_sync`).
//! Status: awaiting independent validation.
use super::edge_sync_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec};
use crate::vanilla_likeness::vanilla;

const PIG_SEL: &str = "@e[type=minecraft:pig,limit=1]";

/// Movement-family packets for `id` (MoveEntity, PositionSync, Teleport),
/// without the zero-delta position refresh `ServerEntity` sends every 60
/// tracker ticks (`tickCount % 60 == 0`), whose phase the stock tracker
/// (running in real time while frozen) does not let a scenario control.
fn moves(ev: &[Event], id: i32) -> Vec<Cb> {
    ev.iter()
        .filter(|e| {
            !matches!(
                e.pkt,
                Cb::MoveEntity {
                    delta: Some([0, 0, 0]),
                    rot: None,
                    ..
                }
            )
        })
        .filter(|e| {
            matches!(e.pkt,
                Cb::MoveEntity { id: i, .. } | Cb::EntityPositionSync { id: i, .. }
                | Cb::TeleportEntity { id: i, .. } if i == id)
        })
        .map(|e| e.pkt.clone())
        .collect()
}

/// Summons a NoAI pig at (3.5, 64, 0.5) and primes its tracker state.
/// TRAP: a NoAI mob never runs `travel` (`LivingEntity.aiStep`: only
/// `canSimulateMovement() && isEffectiveAi()`, and `Mob.isEffectiveAi` is
/// false with NoAI), so `onGround` stays at `Entity.load`'s `OnGround`
/// default `false`. The first `/tp` then calls `setOnGround(true)` and
/// `ServerEntity.createMovePacket` sees `wasOnGround != onGround`: a
/// `ClientboundEntityPositionSyncPacket` even for a zero-distance teleport.
/// Returns the pig id after asserting that first sync at the same position.
async fn primed_pig(bk: &Backend, op: &Client) -> i32 {
    let id = summon(bk, op, op, "pig", [3.5, 64.0, 0.5], "{NoAI:1b}").await;
    bk.tick(2).await;
    bk.quiet().await;
    let mark = op.mark();
    cmd(
        bk,
        op,
        &format!("tp {PIG_SEL} 3.5 64.0 0.5"),
        "commands.teleport.success.location.single",
    )
    .await;
    let ev = wait(
        bk,
        op,
        mark,
        10,
        "first movement packet after the priming tp",
        |ev| !moves(ev, id).is_empty(),
    )
    .await;
    match &moves(&ev, id)[0] {
        Cb::EntityPositionSync { pos, on_ground, .. } => assert_eq!(
            (*pos, *on_ground),
            ([3.5, 64.0, 0.5], true),
            "priming tp: ground-state change forces a position sync:\n{}",
            quiet(&ev)
        ),
        other => panic!(
            "priming tp of a never-moved NoAI mob: vanilla sends EntityPositionSync \
             (wasOnGround false -> true), got {other:?}:\n{}",
            quiet(&ev)
        ),
    }
    id
}

/// VANILLA: `server/commands/TeleportCommand.java` `performTeleport` →
///   `Entity.teleport` → `teleportSameDimension` → `teleportSetPosition`
///   (no packet to bystanders: `sendTeleportTransitionToPlayers` only writes
///   `ClientboundTeleportEntityPacket` to player passengers), then
///   `setOnGround(true)`. `ServerEntity.sendChanges` → `createMovePacket`:
///   a delta `VecDeltaCodec.tryEncode` can hold (|d| <= 32767/4096) with an
///   unchanged rotation is `MoveEntity.Pos`; a larger one is
///   `ClientboundEntityPositionSyncPacket`.
/// EXPECT: primed pig (see `primed_pig`: its first, zero-distance `/tp` is
///   an EntityPositionSync); `/tp` +1 block x → the first movement packet is
///   MoveEntity Pos delta (4096, 0, 0) without rotation, on ground; `/tp` +9
///   blocks → EntityPositionSync at (13.5, 64, 0.5) on ground; never a
///   TeleportEntity.
/// DETECTS: TeleportEntity for bystanders, full sync for short hops, deltas
///   overflowing instead of switching to a position sync.
async fn teleport_move_selection(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let id = primed_pig(bk, &op).await;
    let tp = "commands.teleport.success.location.single";
    let mark = op.mark();
    cmd(bk, &op, &format!("tp {PIG_SEL} 4.5 64.0 0.5"), tp).await;
    let ev = wait(bk, &op, mark, 10, "pig movement after +1 tp", |ev| {
        !moves(ev, id).is_empty()
    })
    .await;
    match &moves(&ev, id)[0] {
        Cb::MoveEntity {
            delta,
            rot,
            on_ground,
            ..
        } => assert_eq!(
            (*delta, *rot, *on_ground),
            (Some([4096, 0, 0]), None, true),
            "Pos delta for a 1-block teleport:\n{}",
            quiet(&ev)
        ),
        other => panic!("expected MoveEntity Pos, got {other:?}:\n{}", quiet(&ev)),
    }
    let mark = op.mark();
    cmd(bk, &op, &format!("tp {PIG_SEL} 13.5 64.0 0.5"), tp).await;
    let ev = wait(bk, &op, mark, 10, "pig movement after +9 tp", |ev| {
        !moves(ev, id).is_empty()
    })
    .await;
    match &moves(&ev, id)[0] {
        Cb::EntityPositionSync { pos, on_ground, .. } => assert_eq!(
            (*pos, *on_ground),
            ([13.5, 64.0, 0.5], true),
            "position sync beyond the short delta range:\n{}",
            quiet(&ev)
        ),
        other => panic!(
            "expected EntityPositionSync, got {other:?}:\n{}",
            quiet(&ev)
        ),
    }
    let all = op.events_since(0);
    assert!(
        !all.iter()
            .any(|e| matches!(e.pkt, Cb::TeleportEntity { id: i, .. } if i == id)),
        "a bystander never receives TeleportEntity for a teleported mob"
    );
    op.assert_healthy();
}

/// VANILLA: `/tp <pig> x y z 90 0` → `teleportSetPosition` sets yRot and
///   `setYHeadRot(yRot)`; `ServerEntity.sendChanges`: rotation byte change →
///   a rotation-carrying move packet (Rot, or PosRot with a ZERO delta when
///   the update falls on `tickCount % 60 == 0`, which the scenario cannot
///   phase on the stock tracker), then `ClientboundRotateHeadPacket` with
///   `packDegrees(yHeadRot)`.
/// EXPECT: the first rotation-carrying move packet for the pig has (yaw,
///   pitch) = (64, 0) and no non-zero delta; a RotateHead(pig, 64) follows it.
/// DETECTS: missing RotateHead for mobs, head yaw not updated by teleports,
///   rotation sent as a position sync.
async fn teleport_rotation_head(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let id = primed_pig(bk, &op).await;
    let mark = op.mark();
    cmd(
        bk,
        &op,
        &format!("tp {PIG_SEL} 3.5 64.0 0.5 90 0"),
        "commands.teleport.success.location.single",
    )
    .await;
    let ev = wait(bk, &op, mark, 10, "RotateHead for the pig", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::RotateHead { id: i, .. } if i == id))
    })
    .await;
    let rot = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::MoveEntity { id: i, rot: Some(_), .. } if i == id));
    let head = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::RotateHead { id: i, .. } if i == id))
        .unwrap();
    let Some(r) = rot else {
        panic!(
            "no rotation-carrying MoveEntity for the pig:\n{}",
            quiet(&ev)
        );
    };
    match ev[r].pkt {
        Cb::MoveEntity { delta, rot, .. } => {
            assert_eq!(rot, Some((64, 0)), "rotation bytes:\n{}", quiet(&ev));
            assert!(
                delta.is_none() || delta == Some([0, 0, 0]),
                "rotation-only teleport carries no movement: {delta:?}"
            );
        }
        _ => unreachable!(),
    }
    assert!(
        r < head,
        "RotateHead follows the move packet:\n{}",
        quiet(&ev)
    );
    assert!(
        matches!(ev[head].pkt, Cb::RotateHead { yaw: 64, .. }),
        "RotateHead yaw packDegrees(90) = 64:\n{}",
        quiet(&ev)
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/KillCommand` → `LivingEntity.kill` →
///   `hurtServer(genericKill, Float.MAX_VALUE)`: `actuallyHurt` → health 0,
///   `level.broadcastDamageEvent` (`ClientboundDamageEventPacket`: type
///   `generic_kill`, no cause/direct entity, no position), then `die` →
///   `broadcastEntityEvent(3)` and `setPose(Pose.DYING)` (id 7).
///   `ServerEntity.sendDirtyEntityData` then carries health and pose
///   together. A non-living entity's `Entity.kill` → `remove(KILLED)` →
///   `ChunkMap.removeEntity` → `RemoveEntities` with no damage or death event.
/// EXPECT: pig: DamageEvent(pig, generic_kill, -1, -1, None) before
///   EntityEvent(pig, 3); the first SetEntityData for the pig afterwards
///   contains (6, Pose 7) and (9, 0.0). tnt: RemoveEntities [tnt] and no
///   EntityEvent / DamageEvent for it.
/// DETECTS: death without DamageEvent, wrong damage type, missing DYING pose
///   or health 0 metadata, death events for non-living entities.
async fn kill_events(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let pig = summon(bk, &op, &op, "pig", [3.5, 64.0, 0.5], "{NoAI:1b}").await;
    let tnt = summon(bk, &op, &op, "tnt", [3.5, 64.0, 4.5], "{fuse:400s}").await;
    let kill_type = op
        .st()
        .registry_index("minecraft:damage_type", "minecraft:generic_kill")
        .expect("generic_kill damage type");
    let mark = op.mark();
    cmd(
        bk,
        &op,
        "kill @e[type=minecraft:pig]",
        "commands.kill.success.single",
    )
    .await;
    let ev = wait(bk, &op, mark, 10, "pig death data", |ev| {
        data_packets(ev, pig).iter().flatten().any(|(k, _)| *k == 6)
    })
    .await;
    let dmg = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == pig));
    let death = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 3 } if id == pig));
    let (Some(d), Some(x)) = (dmg, death) else {
        panic!("DamageEvent and EntityEvent 3 for the pig:\n{}", quiet(&ev));
    };
    assert!(
        d < x,
        "DamageEvent precedes the death event:\n{}",
        quiet(&ev)
    );
    assert!(
        matches!(ev[d].pkt, Cb::DamageEvent { source_type, cause: -1, direct: -1, pos: None, .. } if source_type == kill_type),
        "generic_kill DamageEvent without source entities: {:?}",
        ev[d].pkt
    );
    let first = data_packets(&ev[x..], pig);
    let first = first.first().cloned().unwrap_or_default();
    assert!(
        first.contains(&(6, MetaValue::Pose(7))) && first.contains(&(9, MetaValue::Float(0.0))),
        "first data after death carries DYING pose and health 0: {first:?}"
    );
    let mark = op.mark();
    cmd(
        bk,
        &op,
        "kill @e[type=minecraft:tnt]",
        "commands.kill.success.single",
    )
    .await;
    let ev = wait(bk, &op, mark, 10, "tnt removal", |ev| {
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&tnt)))
    })
    .await;
    assert!(
        entity_events(&ev, tnt).is_empty()
            && !ev
                .iter()
                .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == tnt)),
        "killing a non-living entity sends no death or damage event:\n{}",
        quiet(&ev)
    );
    op.assert_healthy();
}

/// VANILLA: `world/entity/animal/wolf/Wolf.java` `mobInteract`: an untamed,
///   non-angry wolf given a bone consumes one (`itemStack.consume(1, player)`)
///   and `tryToTame`: `random.nextInt(3) == 0` → `tame` and
///   `broadcastEntityEvent(7)` (hearts), else `broadcastEntityEvent(6)`
///   (smoke). A tamed wolf takes the `isTame()` branch: no 6/7.
/// EXPECT: interacting with a bone until hearts appear (at most 40 bones,
///   failure probability (2/3)^40 < 1e-7) yields exactly one event per bone:
///   k smoke (6) events then one heart (7); one more bone interaction after
///   taming sends neither 6 nor 7.
/// DETECTS: missing smoke, both events per attempt, events without consuming
///   a bone, taming events for an already tamed wolf.
async fn taming_events(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let wolf = summon(bk, &op, &op, "wolf", [2.5, 64.0, 0.5], "{NoAI:1b}").await;
    cmd(
        bk,
        &op,
        "item replace entity @s weapon.mainhand with minecraft:bone 64",
        "commands.item.entity.replace.success.single.known_item",
    )
    .await;
    let mut seen = Vec::new();
    for _ in 0..40 {
        let mark = op.mark();
        op.send(out::interact(wolf, 0, [0.0, 0.5, 0.0], false));
        let ev = wait(bk, &op, mark, 5, "EntityEvent 6/7 for the wolf", |ev| {
            entity_events(ev, wolf).iter().any(|e| *e == 6 || *e == 7)
        })
        .await;
        bk.quiet().await;
        let got: Vec<i8> = entity_events(&op.events_since(mark), wolf)
            .into_iter()
            .filter(|e| *e == 6 || *e == 7)
            .collect();
        assert_eq!(
            got.len(),
            1,
            "exactly one taming event per bone: {got:?}\n{}",
            quiet(&ev)
        );
        seen.push(got[0]);
        if got[0] == 7 {
            break;
        }
    }
    assert_eq!(seen.last(), Some(&7), "hearts within 40 bones: {seen:?}");
    assert!(
        seen[..seen.len() - 1].iter().all(|e| *e == 6),
        "smoke before hearts: {seen:?}"
    );
    let mark = op.mark();
    op.send(out::interact(wolf, 0, [0.0, 0.5, 0.0], false));
    bk.quiet().await;
    bk.tick(2).await;
    bk.quiet().await;
    let after: Vec<i8> = entity_events(&op.events_since(mark), wolf)
        .into_iter()
        .filter(|e| *e == 6 || *e == 7)
        .collect();
    assert!(after.is_empty(), "tamed wolf: no taming events: {after:?}");
    op.assert_healthy();
}

/// VANILLA: `SummonCommand` → `tryAddFreshEntityWithPassengers` adds the
///   vehicle (already carrying its loaded `Passengers`) first:
///   `ServerEntity.sendPairingData` puts `SetPassengers(vehicle)` in the
///   vehicle's pairing (passengers non-empty) and again in each passenger's
///   pairing (`isPassenger`). `/ride ... mount` / `dismount` change the
///   passenger list; `sendChanges` sends `SetPassengers` once per change
///   (`!passengers.equals(lastPassengers)`). TRAP: `lastPassengers` starts
///   as `Collections.emptyList()` and `sendPairingData` does not update it,
///   so the vehicle's first `sendChanges` sends the list a third time.
/// EXPECT: pig with a chicken passenger, through one tick:
///   SetPassengers(pig, [chicken]) three times, the first before the
///   chicken's AddEntity; `/ride <chicken> dismount` →
///   exactly one SetPassengers(pig, []); `/ride <chicken> mount <pig>` →
///   exactly one SetPassengers(pig, [chicken]).
/// DETECTS: passengers missing from pairing, duplicated or missing updates,
///   dismount not synced.
async fn passengers_sync(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let mark = op.mark();
    let pig = summon(
        bk,
        &op,
        &op,
        "pig",
        [3.5, 64.0, 0.5],
        "{NoAI:1b,Passengers:[{id:\"minecraft:chicken\",NoAI:1b}]}",
    )
    .await;
    wait(bk, &op, mark, 10, "chicken AddEntity", |ev| {
        ev.iter().any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == vanilla::entity_type("chicken")))
    })
    .await;
    bk.tick(1).await;
    bk.quiet().await;
    let ev = op.events_since(mark);
    let (chick_at, chicken) = ev
        .iter()
        .enumerate()
        .find_map(|(i, e)| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("chicken") => {
                Some((i, id))
            }
            _ => None,
        })
        .unwrap();
    let sets: Vec<(usize, (i32, Vec<i32>))> = ev
        .iter()
        .enumerate()
        .filter_map(|(i, e)| passengers_of(e).map(|p| (i, p)))
        .collect();
    assert_eq!(
        sets.iter().map(|(_, p)| p.clone()).collect::<Vec<_>>(),
        vec![
            (pig, vec![chicken]),
            (pig, vec![chicken]),
            (pig, vec![chicken])
        ],
        "SetPassengers: vehicle pairing, passenger pairing, first sendChanges:\n{}",
        quiet(&ev)
    );
    assert!(
        sets[0].0 < chick_at,
        "the vehicle's pairing names the passenger first"
    );
    let chick_sel = "@e[type=minecraft:chicken,limit=1]";
    let mark = op.mark();
    cmd(
        bk,
        &op,
        &format!("ride {chick_sel} dismount"),
        "commands.ride.dismount.success",
    )
    .await;
    bk.tick(1).await;
    bk.quiet().await;
    assert_eq!(
        passengers(&op.events_since(mark)),
        vec![(pig, vec![])],
        "dismount"
    );
    let mark = op.mark();
    cmd(
        bk,
        &op,
        &format!("ride {chick_sel} mount {PIG_SEL}"),
        "commands.ride.mount.success",
    )
    .await;
    bk.tick(1).await;
    bk.quiet().await;
    assert_eq!(
        passengers(&op.events_since(mark)),
        vec![(pig, vec![chicken])],
        "mount"
    );
    op.assert_healthy();
}

/// VANILLA: `Entity.interact` with a lead (`Items.LEAD`, holder not a player)
///   → `Leashable.setLeashedTo(player, true)` → `sendToTrackingPlayers(
///   ClientboundSetEntityLinkPacket(pig, player))` and `shrink(1)`;
///   interacting again (holder == player, survival) → `dropLeash` →
///   `SetEntityLink(pig, 0)` and a dropped lead item.
/// EXPECT: the watcher (a tracking player other than the holder) receives
///   SetEntityLink(pig, operator id) after the first interaction and
///   SetEntityLink(pig, 0) after the second, plus an item AddEntity.
/// DETECTS: missing link packets, link to the wrong id, unlink not sent.
async fn lead_links(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let w = watcher(bk, "SyncWatch").await;
    let pig = summon(bk, &op, &w, "pig", [2.5, 64.0, 0.5], "{NoAI:1b}").await;
    cmd(
        bk,
        &op,
        "item replace entity @s weapon.mainhand with minecraft:lead",
        "commands.item.entity.replace.success.single.known_item",
    )
    .await;
    let me = op.entity();
    let mark = w.mark();
    op.send(out::interact(pig, 0, [0.0, 0.5, 0.0], false));
    let ev = wait(bk, &w, mark, 10, "SetEntityLink(pig, operator)", |ev| {
        !links(ev).is_empty()
    })
    .await;
    assert_eq!(links(&ev), vec![(pig, me)], "leash link:\n{}", quiet(&ev));
    let mark = w.mark();
    op.send(out::interact(pig, 0, [0.0, 0.5, 0.0], false));
    let ev = wait(bk, &w, mark, 10, "SetEntityLink(pig, 0)", |ev| {
        !links(ev).is_empty()
    })
    .await;
    bk.quiet().await;
    let ev2 = w.events_since(mark);
    assert_eq!(links(&ev2), vec![(pig, 0)], "unleash:\n{}", quiet(&ev));
    assert!(
        ev2.iter().any(
            |e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == vanilla::entity_type("item"))
        ),
        "dropLeash drops the lead item:\n{}",
        quiet(&ev2)
    );
    op.assert_healthy();
    w.assert_healthy();
}

sync_cases! {
    teleported_mob_uses_pos_delta_or_position_sync_never_teleport_packet: teleport_move_selection();
    teleport_rotation_sends_rotation_then_rotate_head: teleport_rotation_head();
    kill_sends_damage_event_death_event_and_dying_metadata: kill_events();
    taming_sends_one_smoke_or_heart_event_per_bone: taming_events();
    summon_passengers_and_ride_command_sync_set_passengers: passengers_sync();
    lead_attach_and_release_send_entity_link: lead_links();
}
