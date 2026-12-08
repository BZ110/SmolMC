//! `ServerEntity.sendChanges` packet variants not covered by `edge_chunks_track`:
//! arrows (position + rotation every update), the default (old) minecart
//! behaviour, hurting projectiles (motion bundled with ProjectilePower) and
//! the passenger tracking-range extension — audit slice `edge_waudit`
//! (Awaiting validation).

use super::edge_chunks_support::{begin_exact, drive, dual, end_exact, fmt_ticks, settle_load};
use super::edge_cmds_support::idle;
use super::edge_waudit_trk_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Event, Spec};
use crate::vanilla_likeness::vanilla;

/// Movement packets (`MoveEntity` Pos/PosRot/Rot, `EntityPositionSync`) for
/// `id` in one tick's events.
fn moves(ev: &[Event], id: i32) -> Vec<Cb> {
    ev.iter()
        .filter(|e| match e.pkt {
            Cb::MoveEntity { id: i, .. } | Cb::EntityPositionSync { id: i, .. } => i == id,
            _ => false,
        })
        .map(|e| e.pkt.clone())
        .collect()
}

fn ticks_with(per_tick: &[Vec<Event>], f: impl Fn(&[Event]) -> bool) -> Vec<usize> {
    per_tick
        .iter()
        .enumerate()
        .filter(|(_, ev)| f(ev))
        .map(|(i, _)| i)
        .collect()
}

fn spacing(t: &[usize]) -> Vec<usize> {
    t.windows(2).map(|w| w[1] - w[0]).collect()
}

/// VANILLA: `server/level/ServerEntity.java` `sendChanges`: an update runs when
///   `updateInterval.test(tickCount)` (`UpdateInterval.periodic`: `tick % period
///   == 0`); for an `AbstractArrow` the move packet is built with
///   `createMovePacket(position, y, x, true, true)` (position AND rotation
///   always), for other entities position only if it changed by ≥ 7.63e-6 or
///   `tickCount % 60 == 0`, rotation only if a packed angle changed;
///   `EntityTypes`: ARROW `updateInterval(20)`, SNOWBALL `updateInterval(10)`;
///   with `NoGravity` and zero `Motion` neither moves or turns
///   (`AbstractArrow.tick`, `ThrowableProjectile.tick`: inertia of a zero
///   vector, no gravity), and `ChunkMap.tick` calls `sendChanges` every tick
///   for entity-ticking chunks.
/// PATH: summon both near the operator, then 61 exact ticks (stock: `tick
///   rate 4` console driver).
/// EXPECT: the arrow sends `MoveEntity` PosRot with delta (0, 0, 0) on ticks
///   exactly 20 apart (≥ 3 in 61 ticks), nothing else; the snowball sends only
///   `MoveEntity` Pos (no rotation) with delta (0, 0, 0), on ticks exactly 60
///   apart (≥ 1 in 61 ticks); neither gets SetEntityMotion.
/// DETECTS: arrows sent like other entities (nothing while still), missing
///   forced 60-tick position refresh, rotation sent without change, wrong
///   update intervals.
async fn arrow_always_sends_pos_rot(b: &Backend) {
    let a = op_player(b, "A").await;
    settle_load(b, &a).await;
    let arrow = summon(
        b,
        &a,
        "arrow",
        [3.5, 70.0, 0.5],
        "{NoGravity:1b,Motion:[0.0d,0.0d,0.0d]}",
    )
    .await;
    let snowball = summon(
        b,
        &a,
        "snowball",
        [-3.5, 70.0, 0.5],
        "{NoGravity:1b,Motion:[0.0d,0.0d,0.0d]}",
    )
    .await;
    idle(b, 3).await;
    begin_exact(b).await;
    let per = drive(b, &[&a], 61).await.remove(0);
    end_exact(b).await;
    let arrow_ticks = ticks_with(&per, |ev| !moves(ev, arrow).is_empty());
    for t in &arrow_ticks {
        let m = moves(&per[*t], arrow);
        assert!(
            m.len() == 1
                && matches!(
                    m[0],
                    Cb::MoveEntity {
                        delta: Some([0, 0, 0]),
                        rot: Some(_),
                        ..
                    }
                ),
            "arrow tick {t}: exactly one PosRot with zero delta, got {m:?}\n{}",
            fmt_ticks(&per)
        );
    }
    assert!(
        arrow_ticks.len() >= 3 && spacing(&arrow_ticks).iter().all(|d| *d == 20),
        "arrow update ticks {arrow_ticks:?}: every 20 ticks\n{}",
        fmt_ticks(&per)
    );
    let snow_ticks = ticks_with(&per, |ev| !moves(ev, snowball).is_empty());
    for t in &snow_ticks {
        assert_eq!(
            moves(&per[*t], snowball),
            vec![Cb::MoveEntity {
                id: snowball,
                delta: Some([0, 0, 0]),
                rot: None,
                on_ground: false
            }],
            "snowball tick {t}: one Pos with zero delta"
        );
    }
    assert!(
        !snow_ticks.is_empty() && spacing(&snow_ticks).iter().all(|d| *d == 60),
        "snowball update ticks {snow_ticks:?}: every 60 ticks\n{}",
        fmt_ticks(&per)
    );
    let motions: Vec<&Event> = per
        .iter()
        .flatten()
        .filter(|e| matches!(e.pkt, Cb::EntityMotion { id, .. } if id == arrow || id == snowball))
        .collect();
    assert!(
        motions.is_empty(),
        "no SetEntityMotion for still projectiles: {motions:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `AbstractMinecart` constructor: `NewMinecartBehavior` only when
///   `useExperimentalMovement(level)` (`FeatureFlags.MINECART_IMPROVEMENTS`,
///   not enabled in a default world), else `OldMinecartBehavior`;
///   `ServerEntity.sendChanges` → `handleMinecartPosRot`
///   (`ClientboundMoveMinecartPacket`) only for `NewMinecartBehavior`, else
///   the regular path; `EntityTypes.MINECART` keeps the builder defaults
///   `updateInterval(3)` and `trackDeltas` true, so a moving minecart sends
///   SetEntityMotion (`diff > 1.0E-7`) and a move packet on update ticks only.
/// PATH: a minecart summoned on an east-west rail line with Motion 0.4 east,
///   observed for 15 exact ticks.
/// EXPECT: no `MOVE_MINECART_ALONG_TRACK` packet; the minecart's move packets
///   and SetEntityMotion packets arrive only on ticks exactly 3 apart, with at
///   least 4 move ticks.
/// DETECTS: the experimental minecart packet in a default world, per-tick
///   minecart updates, untracked minecart velocity.
async fn default_minecart_uses_regular_deltas(b: &Backend) {
    let a = op_player(b, "A").await;
    settle_load(b, &a).await;
    match b {
        Backend::Stock(_) => {
            setup(
                b,
                "fill 2 64 5 30 64 5 minecraft:rail[shape=east_west]",
                "Successfully filled",
            )
            .await
        }
        Backend::SmolMc(_) => {
            for x in 2..=30 {
                b.set_block([x, 64, 5], "rail", &[("shape", "east_west")])
                    .await;
            }
        }
    }
    let cart = summon(
        b,
        &a,
        "minecart",
        [3.5, 64.0, 5.5],
        "{Motion:[0.4d,0.0d,0.0d]}",
    )
    .await;
    begin_exact(b).await;
    let per = drive(b, &[&a], 15).await.remove(0);
    end_exact(b).await;
    let along = per
        .iter()
        .flatten()
        .filter(|e| e.id == vanilla::play_cb::MOVE_MINECART_ALONG_TRACK)
        .count();
    assert_eq!(
        along, 0,
        "no ClientboundMoveMinecartPacket without minecart_improvements"
    );
    let move_ticks = ticks_with(&per, |ev| !moves(ev, cart).is_empty());
    let motion_ticks = ticks_with(&per, |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::EntityMotion { id, .. } if id == cart))
    });
    assert!(
        move_ticks.len() >= 4 && spacing(&move_ticks).iter().all(|d| *d == 3),
        "minecart move ticks {move_ticks:?}: every 3 ticks\n{}",
        fmt_ticks(&per)
    );
    assert!(
        !motion_ticks.is_empty() && motion_ticks.iter().all(|t| t % 3 == move_ticks[0] % 3),
        "minecart SetEntityMotion ticks {motion_ticks:?} on update ticks {move_ticks:?}"
    );
    a.assert_healthy();
}

/// `ClientboundProjectilePowerPacket`: VarInt id, double accelerationPower.
fn power(e: &Event) -> (i32, f64) {
    let mut r = Rd::new(&e.raw);
    let v = (r.varint().unwrap(), r.f64().unwrap());
    r.finish().unwrap();
    v
}

/// VANILLA: `ServerEntity.sendChanges`: when the tracked delta changed by more
///   than 1.0E-7, an `AbstractHurtingProjectile` gets
///   `ClientboundBundlePacket(SetEntityMotion, ProjectilePower(id,
///   accelerationPower))`, any other entity a lone SetEntityMotion;
///   `AbstractHurtingProjectile.readAdditionalSaveData`: `acceleration_power`
///   (default 0.1); `applyInertia` changes the motion every tick
///   (`(m + normalize(m) * power) * inertia`). A bundle is framed on the wire by
///   two `BUNDLE_DELIMITER` packets.
/// PATH: a fireball rising with `acceleration_power` 0.25 and a thrown
///   snowball, both summoned next to the operator.
/// EXPECT: every SetEntityMotion for the fireball is preceded by a delimiter
///   and followed by ProjectilePower(fireball, 0.25) and a delimiter (≥ 2
///   observed); the snowball's motion updates come without ProjectilePower.
/// DETECTS: missing ProjectilePower, a default 0.1 power on the wire, unbundled
///   motion for hurting projectiles, ProjectilePower for ordinary projectiles.
async fn hurting_projectile_motion_bundles_power(b: &Backend) {
    let a = op_player(b, "A").await;
    settle_load(b, &a).await;
    let mark = a.mark();
    let fireball = summon(
        b,
        &a,
        "fireball",
        [0.5, 70.0, 6.5],
        "{Motion:[0.0d,0.1d,0.0d],acceleration_power:0.25d}",
    )
    .await;
    let snowball = summon(
        b,
        &a,
        "snowball",
        [0.5, 70.0, -6.5],
        "{Motion:[0.0d,0.6d,0.0d]}",
    )
    .await;
    let motion = |ev: &[Event], who: i32| {
        ev.iter()
            .filter(|e| matches!(e.pkt, Cb::EntityMotion { id, .. } if id == who))
            .count()
    };
    let ev = wait(
        b,
        &a,
        mark,
        40,
        "two fireball and one snowball motion updates",
        |ev| motion(ev, fireball) >= 2 && motion(ev, snowball) >= 1,
    )
    .await;
    let delim = vanilla::play_cb::BUNDLE_DELIMITER;
    for (i, e) in ev.iter().enumerate() {
        if matches!(e.pkt, Cb::EntityMotion { id, .. } if id == fireball) {
            let ctx = quiet(&ev[i.saturating_sub(1)..(i + 3).min(ev.len())]);
            assert!(
                i >= 1 && ev[i - 1].id == delim,
                "fireball motion opens a bundle:\n{ctx}"
            );
            assert!(
                ev.get(i + 1)
                    .is_some_and(|n| n.id == vanilla::play_cb::PROJECTILE_POWER
                        && power(n) == (fireball, 0.25)),
                "ProjectilePower(fireball, 0.25) follows:\n{ctx}"
            );
            assert!(
                ev.get(i + 2).is_some_and(|n| n.id == delim),
                "bundle closed:\n{ctx}"
            );
        }
    }
    let powers: Vec<(i32, f64)> = ev
        .iter()
        .filter(|e| e.id == vanilla::play_cb::PROJECTILE_POWER)
        .map(power)
        .collect();
    assert!(
        powers.iter().all(|(id, _)| *id == fireball),
        "ProjectilePower only for the fireball: {powers:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `ChunkMap.TrackedEntity.updatePlayer`: visible when the horizontal
///   distance² ≤ min(`getEffectiveRange()`, viewDistance × 16)²;
///   `getEffectiveRange` raises `range` to the largest
///   `passenger.getType().clientTrackingRange() * 16` over
///   `getIndirectPassengers()`; ARROW `clientTrackingRange(4)` (64 blocks), PIG
///   `clientTrackingRange(10)` (160); the watcher's view distance is 8 (harness
///   request; stock server 10) → cap 128; `ChunkMap.move` (any accepted move
///   packet) re-runs `updatePlayer` for every tracked entity.
/// PATH: watcher W at (80.5, 64, 8.5); an arrow with a pig passenger at
///   (0.5, 70, 0.5) and a lone arrow at (0.5, 70, 16.5), both 80.4 blocks away;
///   W sends a move packet.
/// EXPECT: W tracks the ridden arrow and its pig, never the lone arrow.
/// DETECTS: ignoring passengers in the range, using the passenger range for
///   unridden entities, a range not capped/compared horizontally.
async fn passenger_extends_tracking_range(b: &Backend) {
    let a = op_player(b, "A").await;
    let w = b.join("W").await;
    setup(b, "tp W 80.5 64.0 8.5", "Teleported W to ").await;
    settle_load(b, &w).await;
    settle_load(b, &a).await;
    let mark_a = a.mark();
    let mark = w.mark();
    let ridden = summon(
        b,
        &a,
        "arrow",
        [0.5, 70.0, 0.5],
        "{NoGravity:1b,Passengers:[{id:\"minecraft:pig\",NoAI:1b}]}",
    )
    .await;
    let pig = a
        .events_since(mark_a)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("pig") => Some(id),
            _ => None,
        })
        .expect("PRECONDITION: the operator tracks the pig passenger");
    let lone = summon(b, &a, "arrow", [0.5, 70.0, 16.5], "{NoGravity:1b}").await;
    nudge(&w);
    let ev = wait(
        b,
        &w,
        mark,
        20,
        "W tracks the ridden arrow and the pig",
        |ev| {
            [ridden, pig].iter().all(|t| {
                ev.iter()
                    .any(|e| matches!(e.pkt, Cb::AddEntity { id, .. } if id == *t))
            })
        },
    )
    .await;
    let _ = ev;
    nudge(&w);
    idle(b, 20).await;
    let st_has_lone = w
        .events_since(0)
        .iter()
        .any(|e| matches!(e.pkt, Cb::AddEntity { id, .. } if id == lone));
    assert!(
        !st_has_lone,
        "the lone arrow (range 64) is not tracked at 80.4 blocks"
    );
    a.assert_healthy();
    w.assert_healthy();
}

/// VANILLA: `ServerEntity.sendChanges`: while `entity.isPassenger()` only a
///   `MoveEntity.Rot` is sent when a packed angle changed (never a position;
///   no 60-tick forced position), `positionCodec.setBase(current)` and
///   `wasRiding = true`; the first update after dismounting goes through
///   `createMovePacket`, whose `!this.wasRiding` guard fails, so it is a
///   `ClientboundEntityPositionSyncPacket` (and resets `teleportDelay`);
///   a still, unridden entity gets `MoveEntity.Pos` (0, 0, 0) every 60 ticks.
///   `RideCommand.dismount` → `commands.ride.dismount.success`.
/// PATH: `/summon pig 8.5 64 8.5 {NoAI:1b,Passengers:[{id:cow,NoAI:1b}]}`,
///   about 120 ticks observed, then `/ride @e[type=cow,limit=1] dismount`.
/// EXPECT: while riding, the cow gets no MoveEntity with a position and no
///   EntityPositionSync, while the still pig gets at least one zero-delta
///   Pos; after the dismount the cow's first movement packet is an
///   EntityPositionSync.
/// DETECTS: passengers tracked like free entities (deltas/forced positions),
///   a delta-encoded first move after dismount.
async fn passenger_has_no_position_updates_and_dismount_syncs(b: &Backend) {
    let a = op_player(b, "A").await;
    settle_load(b, &a).await;
    let mark = a.mark();
    let pig = summon(
        b,
        &a,
        "pig",
        [8.5, 64.0, 8.5],
        "{NoAI:1b,Passengers:[{id:\"minecraft:cow\",NoAI:1b}]}",
    )
    .await;
    let cow = wait(b, &a, mark, 20, "cow passenger added", |ev| {
        ev.iter().any(
            |e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == vanilla::entity_type("cow")),
        )
    })
    .await
    .iter()
    .find_map(|e| match e.pkt {
        Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("cow") => Some(id),
        _ => None,
    })
    .unwrap();
    let mark = a.mark();
    idle(b, 120).await;
    let ev = a.events_since(mark);
    let positioned = |who: i32| {
        moves(&ev, who)
            .into_iter()
            .filter(|m| {
                matches!(
                    m,
                    Cb::MoveEntity { delta: Some(_), .. } | Cb::EntityPositionSync { .. }
                )
            })
            .collect::<Vec<_>>()
    };
    assert!(
        positioned(cow).is_empty(),
        "riding cow: no position packets, got {:?}",
        positioned(cow)
    );
    assert!(
        positioned(pig).iter().any(|m| matches!(
            m,
            Cb::MoveEntity {
                delta: Some([0, 0, 0]),
                ..
            }
        )),
        "PRECONDITION/control: the still pig gets its 60-tick zero-delta position:\n{}",
        quiet(&ev)
    );
    let mark = a.mark();
    super::edge_cmds_support::expect_key(
        b,
        &a,
        "ride @e[type=minecraft:cow,limit=1] dismount",
        "commands.ride.dismount.success",
    )
    .await;
    let ev = wait(b, &a, mark, 40, "cow movement after dismount", |ev| {
        !moves(ev, cow).is_empty()
    })
    .await;
    let first = moves(&ev, cow).remove(0);
    assert!(
        matches!(first, Cb::EntityPositionSync { .. }),
        "first move after dismount is EntityPositionSync, got {first:?}"
    );
    a.assert_healthy();
}

dual! {
    arrow_sends_pos_rot_every_20_ticks_still_snowball_pos_every_60: arrow_always_sends_pos_rot();
    default_minecart_sends_regular_deltas_every_3_ticks_never_move_minecart: default_minecart_uses_regular_deltas();
    hurting_projectile_motion_is_bundled_with_projectile_power: hurting_projectile_motion_bundles_power();
    passenger_range_extends_vehicle_tracking_range: passenger_extends_tracking_range();
    riding_passenger_sends_no_positions_and_dismount_forces_position_sync: passenger_has_no_position_updates_and_dismount_syncs();
}
