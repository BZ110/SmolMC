//! Projectile physics & lifecycle matrices (ENT-PROJ slice).
//!
//! Covers: embedded-arrow despawn lifetime and shake-time pickup lockout,
//! throwable flight recurrence (gravity/drag constants per class), arrow water
//! physics (water inertia vs air drag, fire extinguishing in water) and
//! projectile invulnerability to melee attacks. Every expected value is cited
//! from `unz/net/minecraft` (decompiled vanilla 26.3).
//!
//! Observation note: the implementation under test never broadcasts the
//! `IN_GROUND` synched-data flag (index 10), so embedding is observed through
//! its vanilla-guaranteed consequence instead — the arrow's motion stops dead
//! on a block hit (`AbstractArrow.onHitBlock` sets the delta movement to zero,
//! AbstractArrow.java:608) and its position freezes. The missing metadata is
//! already covered by `projectiles_deep::arrow_embeds_in_stone_and_is_picked_up_by_survival_player`.

use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Walk the client to `target` in <=4-block steps (same helper shape as
/// `projectiles_deep::walk_to`; duplicated because module helpers are private).
async fn walk_to(s: &Server, client: &Client, target: [f64; 3]) {
    let start = client.position();
    let dx = target[0] - start[0];
    let dy = target[1] - start[1];
    let dz = target[2] - start[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    let steps = (dist / 4.0).ceil().max(1.0) as usize;
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let p = [start[0] + dx * t, start[1] + dy * t, start[2] + dz * t];
        {
            client.st().position = Some(p);
        }
        client.send_all(vec![out::move_pos(p, true), out::client_tick_end()]);
        s.tick(1).await;
    }
}

/// Full-draw (or `draw_ticks`) bow shot along (yaw, pitch); returns the arrow's
/// entity id and every event since the shot was marked. Same shape as
/// `projectiles_deep::shoot_bow`.
async fn shoot_bow(
    s: &Server,
    client: &Client,
    yaw: f32,
    pitch: f32,
    draw_ticks: u64,
    seq_base: i32,
) -> (i32, Vec<Event>) {
    let pos = client.position();
    client.send_all(vec![
        out::move_pos_rot(pos, yaw, pitch, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    let mark = client.mark();
    client.send(out::use_item(0, seq_base, yaw, pitch));
    s.settle().await;
    s.tick(draw_ticks).await;
    client.send(out::player_action(
        out::RELEASE_USE_ITEM,
        [0; 3],
        0,
        seq_base + 1,
    ));
    s.settle().await;

    let arrow_kind = vanilla::entity_type("arrow");
    s.until(client, 5, "bow releases arrow", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow_kind))
    })
    .await;
    let ev = client.events_since(mark);
    let arrow_id = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == arrow_kind => Some(id),
            _ => None,
        })
        .unwrap();
    (arrow_id, ev)
}

/// Tick of the first `RemoveEntities` containing `id`, if any.
fn removed_tick(events: &[Event], id: i32) -> Option<u64> {
    events.iter().find_map(|e| match &e.pkt {
        Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
        _ => None,
    })
}

/// Wait until the arrow's tracked position freezes for two consecutive server
/// ticks and return the tick of the first frozen sample's predecessor — the
/// block-hit (embedding) tick. Vanilla guarantees the hit stops all motion
/// (`AbstractArrow.onHitBlock`, AbstractArrow.java:604-611: delta movement set
/// to zero, `IN_GROUND` set), so a frozen position is the observable proxy for
/// embedding; the implementation under test does not broadcast the `IN_GROUND`
/// metadata itself. Panics with the sample dump if the arrow never stops
/// within `max_ticks` (it missed the wall).
async fn wait_for_motion_stop(s: &Server, client: &Client, arrow_id: i32, max_ticks: u64) -> u64 {
    let mut last: Option<([f64; 3], u64)> = None;
    for _ in 0..max_ticks {
        s.tick(1).await;
        // Read into a local so no state guard is held across ticks.
        let cur = client
            .st()
            .entities
            .get(&arrow_id)
            .map(|e| (e.pos, s.now()));
        let Some(cur) = cur else {
            panic!(
                "arrow #{arrow_id} disappeared before embedding in the wall \
                 (vanilla: a block hit stops the arrow, AbstractArrow.java:604-611)"
            );
        };
        if let Some((last_pos, last_tick)) = last {
            if cur.0 == last_pos {
                return last_tick;
            }
        }
        last = Some(cur);
    }
    panic!(
        "arrow #{arrow_id} never stopped moving within {max_ticks} ticks — it missed the \
         stone wall (last position {:?})",
        last.map(|(p, _)| p)
    );
}

/// Build the proven stone-wall setup: a 3-wide, 4-tall stone wall at z=4 and
/// the shooter standing at [0.5, 64.0, 0.5] facing south (+Z).
async fn stone_wall_setup(s: &Server, client: &Client) {
    s.fixture_inventory(client, &[(36, "bow", 1), (9, "arrow", 1)])
        .await;
    for y in 64..=67 {
        for x in -1..=1 {
            s.fixture_block([x, y, 4], "stone", &[]).await;
        }
    }
    client.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;
}

/// VANILLA: `world/entity/projectile/arrow/AbstractArrow.java` `tickDespawn`
///   (395-401): an embedded arrow increments its private `life` once per server
///   tick and is discarded when `life >= 1200`. The despawn branch runs only
///   while `isInGround() && physicsEnabled` and the block state under the arrow
///   is unchanged (`tick`, 208-217: `lastState != blockState && shouldFall()`
///   diverts to `startFalling`, otherwise `tickDespawn`).
/// EXPECT: an arrow embedded in a stone wall, with the shooter standing well
///   outside pickup range, is removed by `RemoveEntities` within
///   [embed+1199, embed+1202] ticks of the observed embedding.
/// WHY: `life` starts at 0 (constructor line 88) and increments only inside the
///   embedded branch; the first `tickDespawn` runs on the first server tick
///   after the hit set `IN_GROUND` (line 611), so vanilla discards during tick
///   T+1200 (T = hit tick) and the removal packet can only be stamped with that
///   tick or the next. Embedding is observed via the motion stop (see module
///   note), which lands on T exactly when the final position sync arrives with
///   the hit tick; the +1199 lower bound absorbs a one-tick-late observation,
///   the +1202 upper bound the broadcast ordering. The window still catches any
///   wrong lifetime constant (600/3000/6000 ticks) or wall-clock-only despawn
///   by orders of magnitude.
/// DETECTS: early despawn, never despawning, or removal driven by something
///   other than the embedded-arrow lifetime.
/// LIMITS: assumes the arrow stays embedded (no block change beneath it) and no
///   player enters pickup range; the shooter stays at z=0.5 while the arrow
///   embeds near z≈4.2 (SmolMC's pickup radius is 1.2 blocks, well inside).
#[tokio::test(start_paused = true)]
async fn embedded_arrow_despawns_1200_ticks_after_embedding() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Deserter").await;
    stone_wall_setup(&s, &a).await;

    let mark = a.mark();
    let (arrow_id, _) = shoot_bow(&s, &a, 0.0, 0.0, 20, 1).await;
    let embed_tick = wait_for_motion_stop(&s, &a, arrow_id, 25).await;

    // One bounded wait: vanilla removes the arrow at life >= 1200, i.e. right
    // after the embed boundary; anything earlier (wrong lifetime constant) or
    // later fails the window assertion below with full diagnostics.
    s.until(&a, 1210, "embedded arrow despawns at life >= 1200", |st| {
        removed_tick(&st.events[mark..], arrow_id).is_some()
    })
    .await;
    let ev = a.events_since(mark);
    let removed = removed_tick(&ev, arrow_id).expect("until just observed the removal");
    assert!(
        ((embed_tick + 1199)..=(embed_tick + 1202)).contains(&removed),
        "vanilla removes an embedded arrow at life >= 1200 (AbstractArrow.java:395-401): \
         expected removal in [embed+1199, embed+1202] = [{}..={}], observed tick {removed} \
         (embed at {embed_tick}, i.e. {} ticks after embedding):\n{}",
        embed_tick + 1199,
        embed_tick + 1202,
        removed as i64 - embed_tick as i64,
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/arrow/AbstractArrow.java` `onHitBlock`
///   (591-616): hitting a block sets `shakeTime = 7` (line 611); `tick`
///   (200-202) decrements it once per server tick; `playerTouch` (744-753)
///   picks the arrow up only while `(isInGround() || isNoPhysics()) &&
///   shakeTime <= 0`. `Player.aiStep` (Player.java:459-484) touches every
///   entity within a 1.0/0.5/1.0-inflated bounding box each tick, so pickup
///   happens automatically once the lockout expires while the player stands on
///   the arrow — no further movement required. `Player.take` broadcasts
///   `ClientboundTakeItemEntityPacket` (LivingEntity.java:3551).
/// EXPECT: a survival player who walks onto an embedded arrow immediately after
///   it stops moving gets NO `TakeItem` and NO `RemoveEntities` at any tick up
///   to embed+5, and the pickup (removal + `TakeItem`) arrives by embed+9.
/// WHY: `shakeTime = 7` is set on the server's hit tick T; decrements run on
///   each subsequent arrow tick, so the gate opens at T+7 at the latest T+8
///   (player-tick vs entity-tick ordering inside one server tick is not fixed
///   by the source). The motion-stop observation lands on T exactly when the
///   final position sync arrives with the hit tick; embed+5/+9 bounds keep a
///   one-tick observation lag from producing false failures while still
///   catching an instant-pickup bug (<= embed+5) and any lockout longer than
///   vanilla's 7 ticks (pickup after embed+9).
/// DETECTS: a missing shake-time lockout (instant pickup on first touch) or a
///   lockout that outlasts vanilla's seven decrements.
#[tokio::test(start_paused = true)]
async fn embedded_arrow_pickup_waits_out_seven_tick_shake_time() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Shaker").await;
    stone_wall_setup(&s, &a).await;

    let mark = a.mark();
    let (arrow_id, _) = shoot_bow(&s, &a, 0.0, 0.0, 20, 1).await;
    let embed_tick = wait_for_motion_stop(&s, &a, arrow_id, 25).await;

    // Walk onto the arrow immediately (one <=4-block step => ~1 tick of travel).
    walk_to(&s, &a, [0.5, 64.0, 3.5]).await;

    // Phase 1: let the full lockout window elapse, then verify nothing was
    // picked up or removed before it could expire (vanilla earliest: T+7).
    while s.now() < embed_tick + 7 {
        s.tick(1).await;
    }
    let ev = a.events_since(mark);
    if let Some(t) = removed_tick(&ev, arrow_id).filter(|t| *t <= embed_tick + 5) {
        panic!(
            "arrow #{arrow_id} was picked up/removed at tick {t}, only {} ticks after \
             embedding — vanilla holds pickup until shakeTime <= 0 (7 server ticks after \
             the hit set it: AbstractArrow.java:611, 200-202, 745):\n{}",
            t as i64 - embed_tick as i64,
            fmt_events(&ev)
        );
    }
    if let Some(e) = ev
        .iter()
        .find(|e| matches!(&e.pkt, Cb::TakeItem { item, .. } if *item == arrow_id && e.tick <= embed_tick + 5))
    {
        panic!(
            "TakeItem for arrow #{arrow_id} at tick {} — only {} ticks after embedding; \
             vanilla requires shakeTime <= 0 (AbstractArrow.java:745):\n{}",
            e.tick,
            e.tick as i64 - embed_tick as i64,
            fmt_events(&ev)
        );
    }

    // Phase 2: the lockout expires and the standing player picks the arrow up.
    s.until(
        &a,
        6,
        "shake-time lockout expires; standing player picks up embedded arrow",
        |st| removed_tick(&st.events[mark..], arrow_id).is_some(),
    )
    .await;
    let ev = a.events_since(mark);
    let removed = removed_tick(&ev, arrow_id).expect("until just observed the removal");
    assert!(
        removed <= embed_tick + 9,
        "pickup must follow vanilla's seven-tick shake lockout (AbstractArrow.java:59, \
         200-202, 611: gate opens at hit+7..hit+8): expected removal by embed+9 = {}, \
         observed tick {removed} ({} ticks after embedding at {embed_tick})",
        embed_tick + 9,
        removed as i64 - embed_tick as i64
    );
    assert!(
        ev.iter().any(|e| matches!(
            &e.pkt,
            Cb::TakeItem { item, collector, amount: 1 } if *item == arrow_id && *collector == a.entity()
        )),
        "survival pickup must emit TakeItem for the embedded arrow (LivingEntity.java:3551):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// Throw `item` straight south from hotbar slot 0 and sample the projectile's
/// tracked position once per server tick until it disappears (max 16 ticks).
/// Returns the entity id and `(pos, tick)` samples taken purely from the
/// client's entity view, so every interval spans exactly one server tick.
async fn sample_flight(s: &Server, client: &Client, item: &str) -> (i32, Vec<([f64; 3], u64)>) {
    let kind = vanilla::entity_type(item);
    let mark = client.mark();
    client.send(out::use_item(0, 1, 0.0, 0.0));
    s.settle().await;
    s.until(client, 5, &format!("{item} spawns after use"), |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == kind))
    })
    .await;
    let id = client
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == kind => Some(id),
            _ => None,
        })
        .unwrap();
    let mut samples: Vec<([f64; 3], u64)> = Vec::new();
    for _ in 0..16 {
        s.tick(1).await;
        // Read into a local so no state guard is held across ticks.
        let pos = client.st().entities.get(&id).map(|e| e.pos);
        match pos {
            Some(p) => samples.push((p, s.now())),
            None => break,
        }
    }
    (id, samples)
}

/// Check the vanilla throwable recurrence on consecutive per-tick position
/// deltas: `v_{k+1} = (v_k + (0, -gravity, 0)) * 0.99` (ThrowableProjectile).
/// Only single-server-tick sample intervals form a delta; leading pre-motion
/// samples are skipped and the flight phase ends at the first stalled delta or
/// tick gap (ground contact / missing sync), whose aftermath is out of scope.
fn assert_flight_recurrence(item: &str, gravity: f64, samples: &[([f64; 3], u64)]) {
    // Single-tick movement deltas with the end-sample tick.
    let mut delta_ticks: Vec<u64> = Vec::new();
    let mut delta_vals: Vec<[f64; 3]> = Vec::new();
    for i in 1..samples.len() {
        if samples[i].1 - samples[i - 1].1 == 1 {
            delta_ticks.push(samples[i].1);
            delta_vals.push([
                samples[i].0[0] - samples[i - 1].0[0],
                samples[i].0[1] - samples[i - 1].0[1],
                samples[i].0[2] - samples[i - 1].0[2],
            ]);
        }
    }
    let horizontal = |d: &[f64; 3]| (d[0] * d[0] + d[2] * d[2]).sqrt();
    let start = delta_vals
        .iter()
        .position(|d| horizontal(d) > 0.5)
        .unwrap_or_else(|| {
            panic!(
                "{item}: no horizontal motion observed in flight samples {samples:?}; \
                 vanilla throws at power 1.5 southward (ThrowableItemProjectile use)"
            )
        });
    let mut moving: Vec<[f64; 3]> = vec![delta_vals[start]];
    for k in start + 1..delta_vals.len() {
        if delta_ticks[k] - delta_ticks[k - 1] != 1 || horizontal(&delta_vals[k]) <= 0.5 {
            break;
        }
        moving.push(delta_vals[k]);
    }
    assert!(
        moving.len() >= 4,
        "{item}: only {} consecutive single-tick moving deltas before the flight ended \
         (samples {samples:?}); vanilla keeps a power-1.5 throwable airborne ~8-10 ticks \
         with gravity {gravity} and drag 0.99 (ThrowableProjectile.java:46-67, 91, 107)",
        moving.len()
    );
    // TOL: MoveEntity deltas are rounded to multiples of 1/4096
    // (VecDeltaCodec.encode), so each observed delta carries <= 0.5/4096 error;
    // the one-step relation then errs by at most 0.5/4096 + 0.99*0.5/4096 <
    // 1.5/4096 per axis. 2/4096 covers that with margin (AUTHORING §3).
    const TOL: f64 = 2.0 / 4096.0;
    for k in 0..moving.len() - 1 {
        let (a, b) = (&moving[k], &moving[k + 1]);
        for axis in [0usize, 2] {
            let expected = a[axis] * 0.99;
            assert!(
                (b[axis] - expected).abs() <= TOL,
                "{item}: horizontal axis {axis} delta recurrence broken at step {k}: \
                 observed {} expected {}*0.99 = {} (tol {TOL}; vanilla air drag 0.99F, \
                 ThrowableProjectile.java:91; tolerance = MoveEntity 1/4096 quantisation)",
                b[axis],
                a[axis],
                expected
            );
        }
        let expected_y = (a[1] - gravity) * 0.99;
        assert!(
            (b[1] - expected_y).abs() <= TOL,
            "{item}: vertical delta recurrence broken at step {k}: observed {} expected \
             ({})-{})*0.99 = {} (tol {TOL}; vanilla applies gravity BEFORE inertia, \
             ThrowableProjectile.java:48-49; gravity {gravity}, drag 0.99F)",
            b[1],
            a[1],
            gravity,
            expected_y
        );
    }
}

/// Shared body of the three throwable recurrence rows: one server, one throw,
/// full airborne-phase recurrence check at gravity 0.03. `name` must be a
/// vanilla-legal username ([A-Za-z0-9_], <= 16 chars): the implementation's
/// login path drops connections with other names (observed as an EOF while
/// waiting for Login Compression).
async fn assert_recurrence_row(item: &str, name: &str) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join(name).await;
    s.fixture_inventory(&a, &[(36, item, 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let (_id, samples) = sample_flight(&s, &a, item).await;
    assert_flight_recurrence(item, 0.03, &samples);
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/ThrowableProjectile.java` `tick` (46-67)
///   applies gravity FIRST (`applyGravity`, line 48; `Entity.applyGravity`
///   Entity.java:1642-1648 adds `(0, -getDefaultGravity(), 0)`), THEN inertia
///   (`applyInertia`, line 49): in air the velocity is scaled by
///   `getAirDrag() = 0.99F` (ThrowableProjectile.java:88-92);
///   `getDefaultGravity() = 0.03D` (lines 106-108). `Snowball`, `ThrownEgg` and
///   `ThrownEnderpearl` all extend `ThrowableItemProjectile` →
///   `ThrowableProjectile` without overriding either constant.
/// EXPECT: a snowball thrown horizontally at power 1.5 has consecutive per-tick
///   position deltas satisfying `d_{k+1} = (d_k + (0, -0.03, 0)) * 0.99` within
///   wire quantisation for the whole airborne phase (>= 4 moving samples).
/// WHY: MoveEntity deltas are rounded to multiples of 1/4096, so each observed
///   delta carries <= 0.5/4096 error and the one-step relation errs by < 1.5/4096
///   per axis; TOL = 2/4096 (see `assert_flight_recurrence`). Sampling is once
///   per server tick from EntityView positions, so absolute-position syncs and
///   delta packets are treated identically.
/// DETECTS: wrong gravity/drag constants, drag-before-gravity ordering, missing
///   per-tick simulation of throwables, or a class-specific override leaking in.
/// LIMITS: the flight phase ends at ground contact; post-impact behaviour is out
///   of scope here.
#[tokio::test(start_paused = true)]
async fn throwable_flight_recurrence_snowball() {
    assert_recurrence_row("snowball", "SnowThrower").await;
}

/// VANILLA: same recurrence claim as `throwable_flight_recurrence_snowball` —
///   `ThrownEgg extends ThrowableItemProjectile` (no gravity/drag override), so
///   an egg obeys `d_{k+1} = (d_k + (0, -0.03, 0)) * 0.99` in air
///   (ThrowableProjectile.java:46-67, 91, 107). The 1/8 chicken hatch on impact
///   is irrelevant mid-flight and covered by `projectiles_deep`.
/// EXPECT: an egg thrown horizontally at power 1.5 satisfies the same
///   recurrence within wire quantisation for its whole airborne phase.
/// WHY: identical 1/4096 MoveEntity quantisation argument; TOL = 2/4096.
/// DETECTS: per-class physics divergence between throwables, wrong constants,
///   or missing simulation.
#[tokio::test(start_paused = true)]
async fn throwable_flight_recurrence_egg() {
    assert_recurrence_row("egg", "EggThrower").await;
}

/// VANILLA: same recurrence claim as `throwable_flight_recurrence_snowball` —
///   `ThrownEnderpearl extends ThrowableItemProjectile` (no gravity/drag
///   override), so a pearl obeys `d_{k+1} = (d_k + (0, -0.03, 0)) * 0.99` in air
///   (ThrowableProjectile.java:46-67, 91, 107). Its impact teleport/damage are
///   covered by `projectiles::ender_pearl_impact_teleports_thrower_and_deals_five_ender_pearl_damage`.
/// EXPECT: a pearl thrown horizontally at power 1.5 satisfies the same
///   recurrence within wire quantisation up to ground contact.
/// WHY: identical 1/4096 MoveEntity quantisation argument; TOL = 2/4096.
/// DETECTS: per-class physics divergence between throwables, wrong constants,
///   or missing simulation.
#[tokio::test(start_paused = true)]
async fn throwable_flight_recurrence_ender_pearl() {
    assert_recurrence_row("ender_pearl", "PearlThrower").await;
}

/// VANILLA: `world/entity/projectile/throwableitemprojectile/ThrownExperienceBottle.java`
///   (36-38) overrides `getDefaultGravity()` to `0.07D`; the air drag stays
///   ThrowableProjectile's `0.99F` (ThrowableProjectile.java:91) and inertia is
///   applied after gravity exactly as for other throwables (lines 46-49).
/// EXPECT: a thrown experience bottle spawns an entity whose per-tick deltas
///   satisfy `d_{k+1} = (d_k + (0, -0.07, 0)) * 0.99` — strictly stronger fall
///   than the 0.03 throwables — within wire quantisation.
/// WHY: same 1/4096 MoveEntity quantisation argument as
///   `throwable_flight_recurrence_snowball_egg_pearl`; TOL = 2/4096.
/// DETECTS: the bottle using the base 0.03 gravity (no per-class override), or
///   the item not spawning a projectile entity at all (MISSING).
#[tokio::test(start_paused = true)]
async fn experience_bottle_flight_overrides_gravity_to_007() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Bottler").await;
    s.fixture_inventory(&a, &[(36, "experience_bottle", 1)])
        .await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let (_id, samples) = sample_flight(&s, &a, "experience_bottle").await;
    assert_flight_recurrence("experience_bottle", 0.07, &samples);
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/arrow/AbstractArrow.java` `tick`: an arrow
///   whose position is in water applies `applyInertia(getWaterInertia())` with
///   `getWaterInertia() = 0.6F` (lines 230-233, 840-842) INSTEAD of the air drag
///   `getAirDrag() = 0.99F` (lines 263-265, 276-278); gravity still applies in
///   water (`applyGravity` at lines 267-269 runs regardless of fluid;
///   `getDefaultGravity() = 0.05D`, lines 357-359). Only the horizontal (z)
///   component is asserted: gravity never touches it, so the per-tick z-delta
///   ratio isolates the drag factor exactly.
/// EXPECT: a full-draw arrow (velocity ~3.0 south) crossing a 7-cell water
///   column at z=10..16 shows at least one consecutive per-tick z-delta ratio in
///   [0.59, 0.61] while its start position is inside the column, and at least
///   one air ratio in [0.985, 0.995] outside it (before or after).
/// WHY: wire quantisation of MoveEntity deltas (1/4096) at |d| ≈ 2-3 blocks
///   gives a relative error <= ~1e-4 per delta, i.e. <= ~2e-4 on a ratio — far
///   inside the bands, which are tight enough to distinguish 0.6 from 0.99/1.0
///   in both directions (no water drag => 1.0 fails; air drag in water => 0.99
///   fails). The column starts at z=10 so the arrow has >= 2 airborne ticks
///   (spawn z≈0.5, ~3 blocks/tick) producing an air ratio pair first. The water
///   cells are unsupported level-0 sources (fixture-placed; source blocks do not
///   decay), and sampling stops after 6 ticks so the arrow neither reaches the
///   ground nor gets truncated by any block hit — a truncated final delta would
///   otherwise contaminate one ratio with the sub-step snap of the collision.
/// DETECTS: arrows ignoring water entirely (air drag everywhere), wrong water
///   inertia constant, or water treated as a collider.
#[tokio::test(start_paused = true)]
async fn arrow_water_column_applies_vanilla_water_inertia() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("HydroArchery").await;
    s.fixture_inventory(&a, &[(36, "bow", 1), (9, "arrow", 1)])
        .await;
    // Unsupported water sources at y=65, z=10..16 — no platform underneath:
    // the arrow descends ~0.2 blocks/tick and would otherwise clip the floor
    // mid-column, truncating a delta with the collision sub-step snap.
    for z in 10..=16 {
        s.fixture_block([0, 65, z], "water", &[("level", "0")])
            .await;
    }
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    let (arrow_id, _) = shoot_bow(&s, &a, 0.0, 0.0, 20, 1).await;
    // Sample per-tick positions from the entity view; stop well before the
    // arrow reaches the ground so no block-hit truncation enters a ratio.
    let mut samples: Vec<([f64; 3], u64)> = Vec::new();
    for _ in 0..6 {
        s.tick(1).await;
        let pos = a.st().entities.get(&arrow_id).map(|e| e.pos);
        match pos {
            Some(p) => samples.push((p, s.now())),
            None => break,
        }
    }
    assert!(
        samples.len() >= 4,
        "arrow #{arrow_id} produced only {} position samples; vanilla flies it ~3 blocks \
         per tick through open air before the water column at z=10..16:\n{}",
        samples.len(),
        fmt_events(&a.events_since(mark))
    );

    // deltas indexed by end-sample: delta_j = samples[j] - samples[j-1], kept
    // only when that interval spans exactly one server tick. The pair
    // (delta_{j-1}, delta_j) is classified by the position at their shared
    // boundary samples[j-1].0 — the start of the tick that produced delta_j.
    let mut d_tick: Vec<u64> = Vec::new();
    let mut d_val: Vec<[f64; 3]> = Vec::new();
    for j in 1..samples.len() {
        if samples[j].1 - samples[j - 1].1 == 1 {
            d_tick.push(samples[j].1);
            d_val.push([
                samples[j].0[0] - samples[j - 1].0[0],
                samples[j].0[1] - samples[j - 1].0[1],
                samples[j].0[2] - samples[j - 1].0[2],
            ]);
        }
    }
    let in_column = |p: [f64; 3]| p[2] >= 10.0 && p[2] < 17.0 && p[1] >= 65.0 && p[1] < 66.0;
    let mut water_ratios: Vec<(u64, f64)> = Vec::new();
    let mut air_ratios: Vec<(u64, f64)> = Vec::new();
    for k in 1..d_val.len() {
        if d_tick[k] - d_tick[k - 1] != 1 || d_val[k - 1][2].abs() < 0.5 || d_val[k][2].abs() < 0.5
        {
            continue;
        }
        // Boundary sample between the two deltas: samples index of d_tick[k]-1.
        let boundary = samples
            .iter()
            .find(|(_, t)| *t == d_tick[k] - 1)
            .map(|(p, _)| *p)
            .expect("boundary sample exists by construction");
        let ratio = d_val[k][2] / d_val[k - 1][2];
        if in_column(boundary) {
            water_ratios.push((d_tick[k], ratio));
        } else {
            air_ratios.push((d_tick[k], ratio));
        }
    }
    let fmt = |v: &[(u64, f64)]| {
        v.iter()
            .map(|(t, r)| format!("tick {t}: ratio {r:.4}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    assert!(
        !water_ratios.is_empty(),
        "no per-tick delta pair started inside the water column (z=10..16, y=65..66); \
         samples: {samples:?}; air ratios: [{}]",
        fmt(&air_ratios)
    );
    assert!(
        !air_ratios.is_empty(),
        "no airborne delta pair outside the water column; samples: {samples:?}"
    );
    let bad_water: Vec<(u64, f64)> = water_ratios
        .iter()
        .copied()
        .filter(|(_, r)| !(0.59..=0.61).contains(r))
        .collect();
    assert!(
        bad_water.is_empty(),
        "arrow inside water must decelerate horizontally by getWaterInertia() = 0.6 per \
         tick (AbstractArrow.java:230-233, 840-842): out-of-band ratios [{}]; all water \
         ratios: [{}]",
        fmt(&bad_water),
        fmt(&water_ratios)
    );
    let bad_air: Vec<(u64, f64)> = air_ratios
        .iter()
        .copied()
        .filter(|(_, r)| !(0.985..=0.995).contains(r))
        .collect();
    assert!(
        bad_air.is_empty(),
        "arrow in air must decelerate horizontally by getAirDrag() = 0.99 per tick \
         (AbstractArrow.java:263-265, 276-278): out-of-band ratios [{}]; all air ratios: \
         [{}]",
        fmt(&bad_air),
        fmt(&air_ratios)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/arrow/AbstractArrow.java` `tick` (204-206):
///   `if (this.isInWaterOrRain()) this.clearFire();`. `Entity.clearFire`
///   (Entity.java:705-707) zeroes the remaining fire ticks and `Entity.baseTick`
///   (called via `super.tick()` at AbstractArrow.java:271; Entity.java:603) then
///   runs `setSharedFlagOnFire(remainingFireTicks > 0)`, clearing bit 0x01 of the
///   shared-flags byte (synched entity data index 0, Entity.java:257) in the same
///   server tick, broadcast by ServerEntity. Ignition itself is the proven lava
///   path (`world/level/material/LavaFluid.java` `entityInside` 119-123 applies
///   `LAVA_IGNITE`; `Entity.igniteForSeconds` Entity.java:685-691).
/// EXPECT: an arrow that gains FLAG_ONFIRE (index 0, bit 0x01) crossing lava at
///   z=3 then passes water cells at z=5..7 and loses the on-fire bit within 8
///   ticks of gaining it.
/// WHY: at the proven draw-14/pitch-(-3) velocity (~1.9 blocks/tick) the arrow
///   covers the two-block gap from the lava cell to the first water cell in ~1
///   tick; clearFire and the flag update happen inside the same arrow tick, so
///   extinguishing should be observed almost immediately. The +8-tick window
///   absorbs EntityData broadcast granularity and player/entity tick ordering.
/// DETECTS: fire never extinguished in water (missing isInWaterOrRain/clearFire),
///   or a burning arrow that cannot ignite in the first place.
#[tokio::test(start_paused = true)]
async fn burning_arrow_entering_water_loses_on_fire_flag() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("SteamArcher").await;
    s.fixture_inventory(&a, &[(36, "bow", 1), (9, "arrow", 1)])
        .await;
    // Proven lava setup from projectiles_deep (raised source at [0,65,3] with
    // glass sides and stone beneath), then a water column beyond it.
    s.fixture_block([0, 64, 3], "stone", &[]).await;
    s.fixture_block([-1, 65, 3], "glass", &[]).await;
    s.fixture_block([1, 65, 3], "glass", &[]).await;
    s.fixture_block([0, 64, 4], "stone", &[]).await;
    s.fixture_block([0, 65, 3], "lava", &[("level", "0")]).await;
    for z in 5..=7 {
        s.fixture_block([0, 64, z], "stone", &[]).await;
        s.fixture_block([0, 65, z], "water", &[("level", "0")])
            .await;
    }
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    let (arrow_id, _) = shoot_bow(&s, &a, 0.0, -3.0, 14, 1).await;
    // Wait for ignition (proven lava path), then for extinguishing in water.
    s.until(
        &a,
        15,
        "arrow gains FLAG_ONFIRE (index 0 bit 0x01) crossing the lava",
        |st| {
            st.events[mark..].iter().any(|e| {
                matches!(&e.pkt, Cb::EntityData { id, values } if *id == arrow_id && values.iter().any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 0x01 != 0)))
            })
        },
    )
    .await;
    let lit_tick = a
        .events_since(mark)
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id, values }
                if *id == arrow_id
                    && values.iter().any(|(k, v)| {
                        *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 0x01 != 0)
                    }) =>
            {
                Some(e.tick)
            }
            _ => None,
        })
        .expect("until just observed FLAG_ONFIRE");

    s.until(
        &a,
        8,
        "burning arrow entering water loses the on-fire bit (clearFire)",
        |st| {
            st.events[mark..].iter().any(|e| {
                matches!(&e.pkt, Cb::EntityData { id, values } if *id == arrow_id && values.iter().any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 0x01 == 0)))
            })
        },
    )
    .await;
    let cleared = a
        .events_since(mark)
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id, values }
                if *id == arrow_id
                    && values.iter().any(|(k, v)| {
                        *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 0x01 == 0)
                    }) =>
            {
                Some(e.tick)
            }
            _ => None,
        })
        .expect("until just observed the cleared flag");
    assert!(
        cleared > lit_tick && cleared <= lit_tick + 8,
        "vanilla clears fire in water within the same tick chain (AbstractArrow.java:204-206 \
         -> Entity.java:705-707, 603): expected the on-fire bit cleared in ({lit_tick}, \
         {}], observed {cleared}",
        lit_tick + 8
    );
    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleAttack` (2085-2119): with
///   the target within attack range (3.0 buffer, `:2091`), not an
///   ItemEntity/ExperienceOrb/self (`:2093`), and the target an
///   `AbstractArrow` with `!isAttackable()` (`:2096-2101`), control
///   `break label49`s out of the attack block and falls through to
///   `this.disconnect(Component.translatable(
///   "multiplayer.disconnect.invalid_entity_attacked"))` (`:2117`) — the
///   player is disconnected; `player.attack` never runs.
///   `AbstractArrow.isAttackable()` is `is(EntityTypeTags.REDIRECTABLE_PROJECTILE)`
///   (`AbstractArrow.java:793-796`), and that tag
///   (`unz/data/minecraft/tags/entity_type/redirectable_projectile.json`)
///   lists only `fireball`, `wind_charge` and `breeze_wind_charge` — a
///   plain `minecraft:arrow` is not attackable. The established
///   dual-backend contract `combat/edge_melee_validation.rs::arrow_target`
///   asserts the same disconnect key (DETECTS: "arrows treated as
///   attackable or silently ignored"); this test is the entities-side
///   counterpart for an arrow embedded in a wall.
/// PATH: ServerboundAttackPacket -> handleAttack -> range check ->
///   non-attackable arrow -> break -> disconnect.
/// EXPECT: a player who attacks an embedded plain arrow within range is
///   disconnected with exactly
///   `multiplayer.disconnect.invalid_entity_attacked` on the first attack
///   packet.
/// WHY: the vanilla contract IS the disconnect; "the arrow survives" is a
///   consequence (the attack never executes), but the wire-observable
///   contract is the disconnect key. CORRECTION 2026-12-10: independent
///   validation finding F-2 (`scratchpad/entities/VALIDATION_ENT_BATCH.md`)
///   showed the original test asserted the attack was silently ignored with
///   the client staying healthy — it misread `break label49` as skipping
///   the disconnect, and passed on SmolMC only because SmolMC silently
///   ignores attacks on arrows (documented DISCREPANCY CMB-27 /
///   CMB-edge_melee-11), fossilizing that bug as expected behavior. The
///   corrected test is a defect report on current SmolMC until production
///   disconnects like vanilla.
/// DETECTS: an implementation that silently ignores attacks on
///   non-attackable arrows (SmolMC currently does — this test reports it),
///   that treats a plain arrow as attackable, or that disconnects with a
///   different key.
/// LIMITS: the player stands at z=2.0 — inside the 3.0-block attack range
///   check but outside both the vanilla touch pickup area (Player.java:465)
///   and SmolMC's observed 1.2-block arrow pickup radius (an implementation
///   value, not a vanilla one), so no confounding pickup can occur;
///   single-backend observation (the combat shard's dual-backend
///   `arrow_target` carries the stock-side evidence for this contract).
#[tokio::test(start_paused = true)]
async fn melee_attack_on_embedded_arrow_disconnects_with_invalid_entity_attacked() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("ArrowSlayer").await;
    stone_wall_setup(&s, &a).await;

    let (arrow_id, _) = shoot_bow(&s, &a, 0.0, 0.0, 20, 1).await;
    let _embed_tick = wait_for_motion_stop(&s, &a, arrow_id, 25).await;

    // Stand within attack range but outside every pickup radius.
    walk_to(&s, &a, [0.5, 64.0, 2.0]).await;

    let mark = a.mark();
    a.send(out::attack(arrow_id));
    s.tick(3).await;
    let ev = a.events_since(mark);
    let dc = ev.iter().find_map(|e| match &e.pkt {
        Cb::Disconnect { reason } => Some(reason.plain()),
        _ => None,
    });
    let disconnected_with_key = dc
        .as_ref()
        .map(|r| r.contains("multiplayer.disconnect.invalid_entity_attacked"))
        .unwrap_or(false);
    assert!(
        disconnected_with_key,
        "attacking a non-redirectable embedded arrow must disconnect with \
         multiplayer.disconnect.invalid_entity_attacked \
         (ServerGamePacketListenerImpl.java:2096-2117); got {} \
         (no or a different disconnect means the attack was silently \
         ignored — CMB-27/CMB-edge_melee-11 DISCREPANCY):\n{}",
        match &dc {
            Some(r) => format!("disconnect {r:?}"),
            None => "no Disconnect event".to_string(),
        },
        fmt_events(&ev)
    );
    // Intentional disconnect: a healthy connected client is NOT required
    // here (AUTHORING: assert the exact expected disconnect).
}
