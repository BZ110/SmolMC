//! Entity tracking: ranges, pairing bundles, movement packet selection,
//! rotation quantisation, periodic resync, motion and data sync,
//! passengers and dimension changes (Awaiting validation).

use super::edge_chunks_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

async fn settle(b: &Backend, n: usize) {
    for _ in 0..n {
        pace(b).await;
    }
}

/// Joins A then W and waits until each tracks the other.
async fn pair(b: &Backend) -> (Client, Client) {
    let a = b.join("A").await;
    let w = b.join("W").await;
    wait_tracked(b, &w, a.entity()).await;
    wait_tracked(b, &a, w.entity()).await;
    settle_load(b, &w).await;
    // Both spawn on the same cell; overlapping players push each other
    // (`LivingEntity.pushEntities` → `Entity.push` → `needsSync`), which
    // would add SetEntityMotion and off-interval updates. Keep W 5 blocks away.
    send_move(&w, [-4.5, 64.0, 0.5], true);
    settle(b, 3).await;
    (a, w)
}

/// Movement packets about `id`: MoveEntity, EntityPositionSync, TeleportEntity.
fn movement(ev: &[Event], id: i32) -> Vec<Cb> {
    ev.iter()
        .filter(|e| match &e.pkt {
            Cb::MoveEntity { id: i, .. }
            | Cb::EntityPositionSync { id: i, .. }
            | Cb::TeleportEntity { id: i, .. } => *i == id,
            _ => false,
        })
        .map(|e| e.pkt.clone())
        .collect()
}

fn removed(ev: &[Event], id: i32) -> bool {
    ev.iter()
        .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)))
}

fn added(ev: &[Event], id: i32) -> bool {
    ev.iter()
        .any(|e| matches!(e.pkt, Cb::AddEntity { id: i, .. } if i == id))
}

/// `ChunkMap.TrackedEntity.updatePlayer` range for an entity type whose
/// `EntityType.clientTrackingRange` is `chunks`: `min(scaledRange(chunks * 16),
/// playerViewDistance * 16)`; `DedicatedServer.getScaledTrackingDistance` =
/// `entity-broadcast-range-percentage (100) * range / 100`.
fn visible_range(c: &Client, chunks: i32) -> f64 {
    let vd = player_view_distance(HARNESS_REQUESTED_VIEW, server_view_distance(c));
    f64::from((100 * chunks * 16 / 100).min(vd * 16))
}

/// VANILLA: `ChunkMap.TrackedEntity.updatePlayer`: visible when
///   `dx^2 + dz^2 <= range^2` (horizontal only, inclusive), the entity
///   broadcasts to the player and its chunk is tracked; `ChunkMap.move(player)`
///   re-evaluates every tracked entity for the mover and the mover's own
///   tracker for everyone. Player range: `EntityTypes.PLAYER`
///   `clientTrackingRange(32)` → 512, capped by the view distance.
/// EXPECT: at exactly `range` apart both players track each other; one
///   1/32-block step further each receives RemoveEntities for the other; one
///   step back both receive AddEntity again.
/// DETECTS: exclusive or Euclidean-3D boundaries, ranges not capped by view
///   distance, one-sided untracking.
async fn player_range_boundary(b: &Backend) {
    let (a, w) = pair(b).await;
    let r = visible_range(&a, 32);
    let (xa, xw) = (0.5 - r / 2.0, 0.5 + r / 2.0);
    walk(b, &a, [xa, 64.0, 0.5], 8.0).await;
    walk(b, &w, [xw, 64.0, 0.5], 8.0).await;
    settle(b, 3).await;
    assert!(
        w.st().entities.contains_key(&a.entity()),
        "tracked at exactly {r} blocks"
    );
    let (ma, mw) = (a.mark(), w.mark());
    send_move(&w, [xw + 1.0 / 32.0, 64.0, 0.5], true);
    settle(b, 3).await;
    assert!(
        removed(&w.events_since(mw), a.entity()),
        "W untracks A beyond {r}:\n{}",
        fmt_events(&w.events_since(mw))
    );
    assert!(
        removed(&a.events_since(ma), w.entity()),
        "A untracks W beyond {r}"
    );
    let (ma, mw) = (a.mark(), w.mark());
    send_move(&w, [xw, 64.0, 0.5], true);
    settle(b, 3).await;
    assert!(
        added(&w.events_since(mw), a.entity()),
        "W re-pairs A at {r}"
    );
    assert!(
        added(&a.events_since(ma), w.entity()),
        "A re-pairs W at {r}"
    );
    a.assert_healthy();
    w.assert_healthy();
}

/// VANILLA: `ChunkMap.TrackedEntity.updatePlayer` with `EntityTypes.COW`
///   `clientTrackingRange(10)` (160) and `EntityTypes.ITEM`
///   `clientTrackingRange(6)` (96), each capped by `playerViewDistance * 16`.
/// EXPECT: an entity spawned exactly `range` blocks away (x only) is added for
///   the observer; at `range + 1/32` it is not.
/// DETECTS: one global entity range, the view cap ignored, exclusive bounds.
/// LIMITS: items are summoned with `/summon` (operator); the cow uses
///   `fixture_mob` on SmolMC.
async fn entity_type_range(b: &Backend, kind: &str, chunks: i32, inside: bool) {
    let a = b.join("A").await;
    settle(b, 3).await;
    let r = visible_range(&a, chunks);
    let xa = 0.5 - r / 2.0;
    walk(b, &a, [xa, 64.0, 0.5], 8.0).await;
    settle(b, 2).await;
    let x = xa + r + if inside { 0.0 } else { 1.0 / 32.0 };
    let m = a.mark();
    match (kind, b) {
        ("cow", Backend::SmolMc(s)) => {
            s.fixture_mob("cow", [x, 64.0, 0.5]).await;
        }
        ("cow", Backend::Stock(s)) => {
            s.summon("minecraft:cow", [x, 64.0, 0.5], Some("{NoAI:1b}"))
                .await;
        }
        _ => {
            op_command(
                b,
                &a,
                &format!("summon minecraft:item {x} 64 0.5 {{Item:{{id:\"minecraft:stone\",count:1}},NoGravity:1b,PickupDelay:32767s}}"),
                "Summoned new ",
            )
            .await;
        }
    }
    settle(b, 4).await;
    let want = vanilla::entity_type(kind);
    let ev = a.events_since(m);
    let n = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == want))
        .count();
    assert_eq!(
        n,
        usize::from(inside),
        "{kind} at dx = {} (range {r}):\n{}",
        x - xa,
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `ServerEntity.addPairing` sends one `ClientboundBundlePacket`
///   built by `sendPairingData`: the add-entity packet, `SetEntityData` with
///   the non-default values, `UpdateAttributes` (living, syncable attributes),
///   `SetEquipment` only if some `EquipmentSlot.VALUES` slot is non-empty
///   (slot byte = ordinal: MAINHAND 0 … HEAD 5), then passengers.
/// EXPECT: the watcher's bundle for A is exactly [AddEntity, EntityData,
///   UpdateAttributes] plus `Equipment[(0, stone), (5, iron_helmet)]` when A
///   holds a stone and wears an iron helmet, and nothing after that.
/// DETECTS: equipment missing on track start, empty-equipment packets,
///   unbundled or reordered pairing data, wrong slot ids.
async fn pairing_bundle(b: &Backend, equipped: bool) {
    let a = b.join("A").await;
    if equipped {
        match b {
            Backend::SmolMc(s) => {
                s.fixture_inventory(&a, &[(36, "stone", 1), (5, "iron_helmet", 1)])
                    .await
            }
            Backend::Stock(s) => {
                s.run(
                    "item replace entity A hotbar.0 with minecraft:stone 1",
                    "Replaced ",
                )
                .await;
                s.run(
                    "item replace entity A armor.head with minecraft:iron_helmet 1",
                    "Replaced ",
                )
                .await;
            }
        }
    }
    settle(b, 3).await;
    let w = b.join("W").await;
    let id = a.entity();
    wait_tracked(b, &w, id).await;
    let ev = w.events_since(0);
    let add = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::AddEntity { id: i, .. } if i == id))
        .unwrap();
    assert!(
        add > 0 && ev[add - 1].id == vanilla::play_cb::BUNDLE_DELIMITER,
        "AddEntity(A) must open a bundle:\n{}",
        fmt_events(&ev[add.saturating_sub(3)..(add + 3).min(ev.len())])
    );
    let end = add
        + ev[add..]
            .iter()
            .position(|e| e.id == vanilla::play_cb::BUNDLE_DELIMITER)
            .expect("bundle closed");
    let got: Vec<String> = ev[add..end]
        .iter()
        .map(|e| match &e.pkt {
            Cb::AddEntity { id: i, .. } if *i == id => "AddEntity".into(),
            Cb::EntityData { id: i, .. } if *i == id => "EntityData".into(),
            Cb::UpdateAttributes { id: i, .. } if *i == id => "UpdateAttributes".into(),
            Cb::Equipment { id: i, slots } if *i == id => {
                format!(
                    "Equipment{:?}",
                    slots
                        .iter()
                        .map(|(s, st)| (*s, st.name()))
                        .collect::<Vec<_>>()
                )
            }
            other => format!("{other:?}"),
        })
        .collect();
    let mut want = vec![
        "AddEntity".to_string(),
        "EntityData".into(),
        "UpdateAttributes".into(),
    ];
    if equipped {
        want.push(format!(
            "Equipment{:?}",
            vec![(0u8, "stone"), (5u8, "iron_helmet")]
        ));
    }
    assert_eq!(got, want, "pairing bundle for A");
    a.assert_healthy();
    w.assert_healthy();
}

/// Moves A to (0.5, 64, 0.5) facing (0, 0) and waits for the tracker to send it.
async fn home(b: &Backend, a: &Client) {
    send_move_rot(a, [0.5, 64.0, 0.5], 0.0, 0.0, true);
    settle(b, 4).await;
}

/// VANILLA: `ServerEntity.sendChanges` → `createMovePacket`:
///   `VecDeltaCodec.tryEncode` returns null when any axis delta
///   `round(x * 4096) - round(base * 4096)` leaves [-32768, 32767], and the
///   tracker then sends `ClientboundEntityPositionSyncPacket` instead of
///   `MoveEntityPacket.Pos`. A rotation-free change sends `Pos`, not `PosRot`.
/// EXPECT: A steps +32767/4096 blocks → the first movement packet is
///   MoveEntity(delta (32767, 0, 0), no rotation); A then steps +8 blocks →
///   EntityPositionSync at the exact new position.
/// DETECTS: wrong delta scaling, overflowing shorts, teleport threshold off by
///   one unit, `PosRot` for pure translation.
async fn delta_limit_switches_to_position_sync(b: &Backend) {
    let (a, w) = pair(b).await;
    home(b, &a).await;
    let id = a.entity();
    let x1 = 0.5 + 32767.0 / 4096.0;
    let m = w.mark();
    send_move(&a, [x1, 64.0, 0.5], true);
    settle(b, 3).await;
    let mv = movement(&w.events_since(m), id);
    assert!(
        matches!(
            mv.first(),
            Some(Cb::MoveEntity {
                delta: Some([32767, 0, 0]),
                rot: None,
                ..
            })
        ),
        "first packet after +32767/4096: {mv:?}"
    );
    let m = w.mark();
    send_move(&a, [x1 + 8.0, 64.0, 0.5], true);
    settle(b, 3).await;
    let mv = movement(&w.events_since(m), id);
    assert!(
        matches!(mv.first(), Some(Cb::EntityPositionSync { pos, .. }) if *pos == [x1 + 8.0, 64.0, 0.5]),
        "first packet after +8 blocks (delta 32768): {mv:?}"
    );
    a.assert_healthy();
    w.assert_healthy();
}

/// VANILLA: `ServerEntity.createMovePacket` returns
///   `ClientboundEntityPositionSyncPacket` whenever `wasOnGround !=
///   entity.onGround()` (and updates `wasOnGround`); otherwise a delta packet.
///   `handlePlayerPositionChange` takes `onGround` from the client
///   (`setOnGroundWithMovement`). Players use `MoveSimulationType
///   .AUTHORITATIVE_SIDE_AND_SERVER` (`Player.getMoveSimulationType`), so the
///   server also runs `travel` each player tick and `Entity.move` re-derives
///   `onGround` from collisions: a player claiming "not on ground" while
///   standing is grounded again by its own tick, but one hovering 2 blocks up
///   stays airborne.
/// PATH: exact ticks: rise to y = 66 (on_ground false), then hover there for
///   four more ticks (one packet per tick).
/// EXPECT: the first movement packet after take-off is
///   EntityPositionSync(on_ground false); every later airborne movement packet
///   is a MoveEntity with on_ground false (no further sync).
/// LIMITS: landing is not asserted: stock answered a y = 64 on_ground=true
///   packet with MoveEntity(dy -8192, on_ground false) (open question in the
///   area doc).
/// DETECTS: ground-state flips sent as deltas, or every airborne move sent as
///   a full sync.
/// LIMITS: airborne deltas depend on server gravity between packets and are
///   not asserted.
async fn ground_change_forces_position_sync(b: &Backend) {
    let (a, w) = pair(b).await;
    home(b, &a).await;
    let id = a.entity();
    let hover = |a: &Client, y: f64, ground: bool| {
        a.st().position = Some([0.5, y, 0.5]);
        vec![out::move_pos([0.5, y, 0.5], ground), out::client_tick_end()]
    };
    begin_exact(b).await;
    let mut air = Vec::new();
    for _ in 0..5 {
        send_exact(b, &a, hover(&a, 66.0, false)).await;
        air.extend(
            drive(b, &[&w], 1)
                .await
                .remove(0)
                .iter()
                .flat_map(|ev| movement(ev, id)),
        );
    }
    end_exact(b).await;
    assert!(
        matches!(
            air.first(),
            Some(Cb::EntityPositionSync {
                on_ground: false,
                ..
            })
        ),
        "take-off packet: {air:#?}"
    );
    assert!(
        air[1..].iter().all(|p| matches!(
            p,
            Cb::MoveEntity {
                on_ground: false,
                ..
            }
        )),
        "airborne packets after the first: {air:#?}"
    );
    a.assert_healthy();
    w.assert_healthy();
}

/// VANILLA: `ServerEntity.sendChanges`: rotation is sent when
///   `|packDegrees(yRot) - lastSentYRot| >= 1` or likewise for xRot, with
///   `Mth.packDegrees(a) = (byte) floor(a * 256 / 360)`; a rotation-only change
///   sends `ClientboundMoveEntityPacket.Rot`. `RotateHead` follows when the
///   packed `yHeadRot` changes; for players `Player.aiStep` sets
///   `yHeadRot = yRot` during the player tick, after the tracker ran.
/// EXPECT (rotation-carrying MoveEntity packets only; the periodic zero-delta
///   `Pos` resync may interleave): yaw 1.40° (packs to 0) → nothing; yaw 1.40625° (packs to 1) →
///   MoveEntity(rot (1, 0), no positional change) and then RotateHead(1);
///   pitch 45° alone → MoveEntity(rot (1, 32)) and no RotateHead.
/// WHY: "no positional change" admits `Rot` or a zero-delta `PosRot`: when the
///   update tick also has `tickCount % 60 == 0`, `shouldSendPosition` is forced
///   and the rotation rides on `PosRot` with a zero delta (seen on stock). The
///   phase is fixed at pairing and not controlled here.
/// DETECTS: unquantised rotation spam, rounding instead of flooring, head
///   rotation missing or sent for pitch changes.
async fn rotation_quantisation(b: &Backend) {
    let (a, w) = pair(b).await;
    home(b, &a).await;
    let id = a.entity();
    let rot_only =
        |yaw: f32, pitch: f32| vec![out::move_rot(yaw, pitch, true), out::client_tick_end()];
    let heads = |ev: &[Event]| -> Vec<(usize, i8)> {
        ev.iter()
            .enumerate()
            .filter_map(|(i, e)| match e.pkt {
                Cb::RotateHead { id: h, yaw } if h == id => Some((i, yaw)),
                _ => None,
            })
            .collect()
    };
    let rots = |ev: &[Event]| -> Vec<(usize, Cb)> {
        ev.iter()
            .enumerate()
            .filter(|(_, e)| matches!(e.pkt, Cb::MoveEntity { id: i, rot: Some(_), .. } if i == id))
            .map(|(i, e)| (i, e.pkt.clone()))
            .collect()
    };
    let m = w.mark();
    a.send_all(rot_only(1.40, 0.0));
    settle(b, 4).await;
    let ev = w.events_since(m);
    assert!(
        rots(&ev).is_empty() && heads(&ev).is_empty(),
        "yaw 1.40 packs to 0:\n{}",
        fmt_events(&ev)
    );
    let m = w.mark();
    a.send_all(rot_only(1.40625, 0.0));
    settle(b, 4).await;
    let ev = w.events_since(m);
    let r = rots(&ev);
    let h = heads(&ev);
    assert!(
        matches!(
            r.as_slice(),
            [(
                _,
                Cb::MoveEntity {
                    delta: None | Some([0, 0, 0]),
                    rot: Some((1, 0)),
                    ..
                }
            )]
        ),
        "yaw 1.40625: rotation packets {r:?}"
    );
    assert_eq!(
        h.iter().map(|(_, y)| *y).collect::<Vec<_>>(),
        vec![1],
        "yaw 1.40625: RotateHead"
    );
    assert!(
        r[0].0 < h[0].0,
        "Rot before RotateHead:\n{}",
        fmt_events(&ev)
    );
    let m = w.mark();
    a.send_all(rot_only(1.40625, 45.0));
    settle(b, 4).await;
    let ev = w.events_since(m);
    let r = rots(&ev);
    assert!(
        matches!(
            r.as_slice(),
            [(
                _,
                Cb::MoveEntity {
                    delta: None | Some([0, 0, 0]),
                    rot: Some((1, 32)),
                    ..
                }
            )]
        ),
        "pitch 45: rotation packets {r:?}"
    );
    assert!(
        heads(&ev).is_empty(),
        "pitch-only change sends no RotateHead:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
    w.assert_healthy();
}

/// VANILLA: `ServerEntity.sendChanges` with `UpdateInterval.periodic(2)`
///   (`EntityTypes.PLAYER.updateInterval(2)`): on update ticks
///   `shouldSendPosition = positionChanged || tickCount % 60 == 0`, so an idle
///   tracked player yields `MoveEntityPacket.Pos` with a zero delta every 60
///   ticks (`FORCED_POS_UPDATE_PERIOD`), and nothing else.
/// EXPECT: over 130 driven ticks the watcher receives only zero-delta
///   MoveEntity(no rotation) packets for idle A, at least two, exactly 60
///   ticks apart.
/// DETECTS: no keep-alive resync, a different period, packets every interval.
/// LIMITS: the phase (tickCount at pairing) is not asserted.
async fn idle_resync_every_sixty_ticks(b: &Backend) {
    let (a, w) = pair(b).await;
    home(b, &a).await;
    let id = a.entity();
    begin_exact(b).await;
    let ticks = drive(b, &[&w], 130).await.remove(0);
    end_exact(b).await;
    let mut at = Vec::new();
    for (i, ev) in ticks.iter().enumerate() {
        for p in movement(ev, id) {
            assert!(
                matches!(
                    p,
                    Cb::MoveEntity {
                        delta: Some([0, 0, 0]),
                        rot: None,
                        ..
                    }
                ),
                "driven tick {}: unexpected movement packet {p:?}",
                i + 1
            );
            at.push(i);
        }
    }
    let gaps: Vec<usize> = at.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(
        at.len() >= 2 && gaps.iter().all(|g| *g == 60),
        "zero-delta resync ticks {at:?}"
    );
    a.assert_healthy();
    w.assert_healthy();
}

fn motions(ev: &[Event], id: i32) -> Vec<[f64; 3]> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityMotion { id: i, vel } if i == id => Some(vel),
            _ => None,
        })
        .collect()
}

/// VANILLA: `EntityTypes.PLAYER` is built with `dontTrackDeltas()`, so
///   `ServerEntity.sendChanges` sends `SetEntityMotion` for a player only when
///   `entity.needsSync` (or fall flying). Walking sets no `needsSync`.
/// EXPECT: A walking three 0.25-block steps produces no SetEntityMotion for A
///   at the watcher.
/// DETECTS: velocity broadcast for every player move.
async fn walking_sends_no_motion(b: &Backend) {
    let (a, w) = pair(b).await;
    home(b, &a).await;
    let m = w.mark();
    for x in [0.75, 1.0, 1.25] {
        send_move(&a, [x, 64.0, 0.5], true);
        pace(b).await;
    }
    settle(b, 3).await;
    assert!(
        motions(&w.events_since(m), a.entity()).is_empty(),
        "SetEntityMotion while walking"
    );
    a.assert_healthy();
    w.assert_healthy();
}

/// VANILLA: `handlePlayerPositionChange`: on ground, client not on ground and
///   moving up → `LivingEntity.jumpFromGround` sets `deltaMovement.y =
///   max(getJumpPower() = 0.42F, y)` and `needsSync = true`; the next
///   `ServerEntity.sendChanges` therefore sends `SetEntityMotion` to trackers.
/// EXPECT: one SetEntityMotion for A of (0, 0.42F, 0) after a jump from rest.
/// WHY: 0.42F as double is 0.41999998688697815; `LpVec3` quantises to
///   1/32766 of the largest component, so allow 1e-4. x/z are 0 for a player
///   that has not moved since joining.
/// DETECTS: jumps not synced to other players, wrong jump velocity.
async fn jump_sends_motion(b: &Backend) {
    let (a, w) = pair(b).await;
    let start = a.position();
    send_move(&a, start, true);
    settle(b, 3).await;
    let m = w.mark();
    send_move(
        &a,
        [start[0], start[1] + 0.41999998688697815, start[2]],
        false,
    );
    settle(b, 3).await;
    let got = motions(&w.events_since(m), a.entity());
    assert_eq!(got.len(), 1, "SetEntityMotion count after a jump: {got:?}");
    let v = got[0];
    assert!(
        v[0].abs() < 1e-4 && (v[1] - 0.41999998688697815).abs() < 1e-4 && v[2].abs() < 1e-4,
        "jump motion {v:?}"
    );
    a.assert_healthy();
    w.assert_healthy();
}

fn data_for(ev: &[Event], id: i32) -> Vec<Vec<(u8, MetaValue)>> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => Some(values.clone()),
            _ => None,
        })
        .collect()
}

/// VANILLA: `handlePlayerInput` → `setShiftKeyDown(true)` marks shared flag
///   bit 1 dirty immediately; `ServerEntity.sendChanges` runs its body when
///   `entityData.isDirty()` regardless of the update interval and
///   `sendDirtyEntityData` uses `sendToTrackingPlayersAndSelf`. The CROUCHING
///   pose is set later in `Player.tick` → `updatePlayerPose`, which runs after
///   `ChunkMap.tick` in the same server tick.
/// EXPECT: for both A (self) and the watcher: driven tick 1 carries
///   EntityData(A) with flags 0x02 and no pose; driven tick 2 carries
///   EntityData(A) with pose CROUCHING (5).
/// DETECTS: data withheld from the player itself, flag and pose merged into a
///   later packet, data delayed to the update interval.
async fn crouch_data_timing(b: &Backend) {
    let (a, w) = pair(b).await;
    let id = a.entity();
    begin_exact(b).await;
    send_exact(b, &a, vec![out::player_input(1 << 5)]).await;
    let per = drive(b, &[&a, &w], 3).await;
    end_exact(b).await;
    for (who, ticks) in ["A (self)", "W"].iter().zip(&per) {
        let t1 = data_for(&ticks[0], id);
        let t2 = data_for(&ticks[1], id);
        let flag1 = t1
            .iter()
            .flatten()
            .any(|(k, v)| *k == 0 && *v == MetaValue::Byte(2));
        let pose1 = t1.iter().flatten().any(|(k, _)| *k == 6);
        let pose2 = t2
            .iter()
            .flatten()
            .any(|(k, v)| *k == 6 && *v == MetaValue::Pose(5));
        assert!(
            flag1 && !pose1 && pose2,
            "{who}: tick1 {t1:?}, tick2 {t2:?}\n{}",
            fmt_ticks(ticks)
        );
    }
    a.assert_healthy();
    w.assert_healthy();
}

/// `ClientboundSetPassengersPacket`: VarInt vehicle, VarInt[] passengers.
fn passengers(ev: &[Event]) -> Vec<(usize, i32, Vec<i32>)> {
    ev.iter()
        .enumerate()
        .filter(|(_, e)| e.id == vanilla::play_cb::SET_PASSENGERS)
        .map(|(i, e)| {
            let mut r = Rd::new(&e.raw);
            let v = r.varint().unwrap();
            let n = r.varint().unwrap();
            (i, v, (0..n).map(|_| r.varint().unwrap()).collect())
        })
        .collect()
}

/// The [start, end) event range of the pairing bundle whose AddEntity has `id`.
fn bundle_of(ev: &[Event], id: i32) -> (usize, usize) {
    let add = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::AddEntity { id: i, .. } if i == id))
        .expect("AddEntity");
    let end = add
        + ev[add..]
            .iter()
            .position(|e| e.id == vanilla::play_cb::BUNDLE_DELIMITER)
            .expect("bundle end");
    (add, end)
}

/// VANILLA: `ServerEntity.sendPairingData` appends
///   `ClientboundSetPassengersPacket(entity)` when the entity has passengers
///   and `ClientboundSetPassengersPacket(entity.getVehicle())` when it is a
///   passenger, inside the pairing bundle.
/// EXPECT: after A rides a pig, a late watcher's pig bundle contains
///   SetPassengers(pig, [A]) and A's bundle contains SetPassengers(pig, [A]).
/// DETECTS: riders shown standing for late joiners, passengers sent outside
///   the bundle.
async fn passengers_in_pairing(b: &Backend) {
    let a = b.join("A").await;
    settle(b, 2).await;
    match b {
        Backend::SmolMc(s) => {
            s.fixture_mob("pig", [3.5, 64.0, 0.5]).await;
        }
        Backend::Stock(s) => {
            s.summon("minecraft:pig", [3.5, 64.0, 0.5], Some("{NoAI:1b}"))
                .await
        }
    }
    op_command(
        b,
        &a,
        "ride A mount @e[type=minecraft:pig,limit=1]",
        "started riding",
    )
    .await;
    settle(b, 3).await;
    let w = b.join("W").await;
    wait_tracked(b, &w, a.entity()).await;
    settle(b, 2).await;
    let ev = w.events_since(0);
    let pig_kind = vanilla::entity_type("pig");
    let pig = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == pig_kind => Some(id),
            _ => None,
        })
        .expect("pig paired");
    let sets = passengers(&ev);
    for (who, id) in [("pig", pig), ("A", a.entity())] {
        let (s, e) = bundle_of(&ev, id);
        assert!(
            sets.iter()
                .any(|(i, v, p)| *i > s && *i < e && *v == pig && *p == vec![a.entity()]),
            "{who} bundle lacks SetPassengers(pig, [A]): {sets:?}"
        );
    }
    a.assert_healthy();
    w.assert_healthy();
}

/// VANILLA: `ServerPlayer.teleport(TeleportTransition)` to another level
///   sends `ClientboundRespawnPacket`, then `oldLevel.removePlayerImmediately`
///   → `Entity.setRemoved` (removal reason set first) → `ChunkMap.removeEntity`:
///   `applyChunkTrackingView(EMPTY)` drops chunks through
///   `PlayerChunkSender.dropChunk`, which sends Forget only `if
///   player.isAlive()` (false once removed), then every tracker
///   `removePlayer(player)` sends RemoveEntities to the leaver, and the
///   leaver's own tracker `broadcastRemoved` sends RemoveEntities to others.
///   In the new level the view starts from EMPTY, so a center is sent.
/// EXPECT: A (to the Nether): Respawn(minecraft:the_nether) before
///   RemoveEntities(W); no ForgetLevelChunk at all; a SetChunkCacheCenter after
///   the Respawn. W: RemoveEntities(A). Back in the overworld both re-pair.
/// DETECTS: stale cross-dimension entities, Forget floods after Respawn,
///   players never re-paired after returning.
async fn dimension_change_untracks_both_ways(b: &Backend) {
    let (a, w) = pair(b).await;
    let (ma, mw) = (a.mark(), w.mark());
    op_command(
        b,
        &a,
        "execute in minecraft:the_nether run tp A 0.5 128 0.5",
        "Teleported A to ",
    )
    .await;
    wait_for(b, &a, 40, "Respawn into the Nether", |st| {
        st.events[ma..].iter().any(|e| matches!(&e.pkt, Cb::Respawn { dimension, .. } if dimension == "minecraft:the_nether"))
    })
    .await;
    settle(b, 4).await;
    let ev = a.events_since(ma);
    let r = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::Respawn { .. }))
        .unwrap();
    let rm = ev
        .iter()
        .position(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&w.entity())));
    assert!(
        rm.is_some_and(|i| i > r),
        "A: RemoveEntities(W) after Respawn:\n{}",
        fmt_events(&ev[..ev.len().min(r + 12)])
    );
    assert_eq!(
        forgets(&ev).len(),
        0,
        "A: ForgetLevelChunk after leaving the level"
    );
    assert!(
        ev[r..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::ChunkCacheCenter { x: 0, z: 0 })),
        "A: center (0, 0) in the Nether"
    );
    assert!(
        removed(&w.events_since(mw), a.entity()),
        "W: RemoveEntities(A)"
    );
    let (ma, mw) = (a.mark(), w.mark());
    op_command(
        b,
        &a,
        "execute in minecraft:overworld run tp A 0.5 64 0.5",
        "Teleported A to ",
    )
    .await;
    wait_for(b, &w, 40, "W re-pairs A", |st| {
        st.entities.contains_key(&a.entity())
    })
    .await;
    wait_for(b, &a, 40, "A re-pairs W", |st| {
        st.entities.contains_key(&w.entity())
    })
    .await;
    assert!(added(&w.events_since(mw), a.entity()) && added(&a.events_since(ma), w.entity()));
    a.assert_healthy();
    w.assert_healthy();
}

dual! {
    players_track_each_other_at_exact_range_and_untrack_one_step_beyond: player_range_boundary();
    cow_at_exact_tracking_range_is_added: entity_type_range("cow", 10, true);
    cow_just_beyond_tracking_range_is_not_added: entity_type_range("cow", 10, false);
    item_at_exact_96_block_range_is_added: entity_type_range("item", 6, true);
    item_just_beyond_96_block_range_is_not_added: entity_type_range("item", 6, false);
    pairing_bundle_has_add_data_attributes_and_equipment: pairing_bundle(true);
    pairing_bundle_omits_equipment_when_nothing_is_worn: pairing_bundle(false);
    move_delta_32767_is_relative_and_32768_is_position_sync: delta_limit_switches_to_position_sync();
    leaving_ground_forces_one_position_sync_then_airborne_deltas: ground_change_forces_position_sync();
    rotation_is_quantised_to_256_steps_and_head_follows_yaw_only: rotation_quantisation();
    idle_player_gets_zero_delta_resync_every_60_ticks: idle_resync_every_sixty_ticks();
    walking_player_sends_no_entity_motion: walking_sends_no_motion();
    jump_sends_entity_motion_to_trackers: jump_sends_motion();
    crouch_flag_then_pose_reach_self_and_tracker_on_consecutive_ticks: crouch_data_timing();
    late_watcher_receives_passengers_in_pairing_bundles: passengers_in_pairing();
    dimension_change_untracks_both_ways_without_chunk_forgets: dimension_change_untracks_both_ways();
}
