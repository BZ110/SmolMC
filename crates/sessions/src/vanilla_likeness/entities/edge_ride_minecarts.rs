//! Minecarts: the 26.3 minecart-family pairing matrix, the furnace-cart fuel
//! boundary and fueled run, the TNT-cart activator-rail priming with the
//! exact 80-tick explosion, the activator-rail rider ejection with the
//! `VehicleEntity` hurt metadata, the flat-rail coast decay (0.96 unridden /
//! rider input push), the detector-rail press, the hopper-cart suck toggle
//! and the dismount-while-moving case. Status: AWAITING INDEPENDENT
//! VALIDATION.
//!
//! Stock-first slice — premise REFRESHED 2026-12-20 (OP-14B R4 residual):
//! the old "SmolMC cannot summon any minecart" claim is STALE. At base
//! e68d68d `replication/mobs.rs:216` maps `"minecart"` to `MobKind::Minecart`
//! and `/summon` dispatches through `from_name` (`commands/handlers.rs:1482`).
//! The other six cart types stay absent — `tnt_minecart` included (Ruling C:
//! genuinely absent, stays masked) — so the pairing-matrix, furnace, hopper,
//! TNT, spawner and command-block rows still fail at their summon
//! precondition as genuine defect reports (U2 ruling). The plain-`minecart`
//! rows EXECUTE (their remaining reds are genuine mechanic / setblock-bound
//! defect reports). The stock witnesses carry the contracts.
//!
//! All paths below are relative to `unz/net/minecraft/`.

use super::edge_ride_support::*;
use crate::vanilla_likeness::combat::formulas::lp_vec3_roundtrip;
use crate::vanilla_likeness::combat::sounds;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, out};

/// The seven 26.3 minecart registrations (`world/entity/EntityTypes.java`,
/// all `sized(0.98F, 0.7F).passengerAttachments(0.1875F).clientTrackingRange(8)`).
const MINECART_VARIANTS: [&str; 7] = [
    "minecart",
    "chest_minecart",
    "furnace_minecart",
    "hopper_minecart",
    "tnt_minecart",
    "spawner_minecart",
    "command_block_minecart",
];

/// VANILLA: `world/entity/EntityTypes.java` registers the seven minecart
///   types; `server/commands/SummonCommand.java` → `Entity.load` applies
///   `Rotation:[90,0]`; `ServerEntity.sendPairingData` →
///   `ClientboundAddEntityPacket(entity, serverEntity, 0)` — `data` is the
///   constant 0. Fresh carts carry only default synched data
///   (`VehicleEntity`: HURT 0 / HURTDIR 1 / DAMAGE 0.0; `AbstractMinecart`:
///   display block empty, display offset = `getDefaultDisplayOffset()` per
///   type — 6 default, 1 for the hopper; `MinecartFurnace`: FUEL false;
///   `MinecartCommandBlock`: command "" and empty last output), so pairing
///   sends no `SetEntityData`; container contents have no wire path until a
///   menu opens (`world/entity/vehicle/ContainerEntity.java`).
/// PATH: `/summon` × 7 on flat ground (the spawner cart 23.5 blocks away —
///   beyond `BaseSpawner.requiredPlayerRange` 16, so it stays inert).
/// EXPECT: every variant pairs with its registry type, exact spawn position,
///   zero velocity, `data` 0, packed rotation (64, 0, 0) and no metadata.
/// WHY: registry ids from `generated/ids.rs`; `packDegrees(90) = 64`;
///   positions are exact doubles. `head_yaw` is 0, not 64: the AddEntity
///   head-yaw is `Mth.packDegrees(entity.getYHeadRot())`
///   (`ClientboundAddEntityPacket.java:41,53`) and the base `Entity.getYHeadRot()`
///   returns the constant `0.0F` (`Entity.java:3269-3271`) — carts extend
///   `Entity`, not `LivingEntity`, so they never override it; `Rotation:[90,0]`
///   only reaches `setYRot`/`setXRot` (`Entity.java:493-496`).
///   The summon x/z are FRACTIONAL:
///   `Vec3Argument.vec3()` parses with `centerCorrect = true` and
///   `WorldCoordinates.parseDouble` adds 0.5 to an integral x/z (y never),
///   so integral coordinates would spawn the cart at x+0.5.
/// DETECTS: a missing or mis-numbered minecart registration, a wrong `data`
///   field, unsynched rotation, phantom pairing metadata (a container
///   inventory, a non-default display offset) and untracked carts.
/// LIMITS: ground carts (no rails); the spawner cart is only checked inert.
async fn minecart_type_pairing_matrix(b: &Backend) {
    let w = observer(b, "Trackmaster", [0.5, 64.0, 0.5]).await;
    let mut ids: Vec<(String, i32)> = Vec::new();
    for (i, kind) in MINECART_VARIANTS.iter().enumerate() {
        // The spawner cart goes last, far from the player (BaseSpawner
        // requiredPlayerRange 16 keeps it from ticking spawns); at 28.5 it is
        // also inside the observer's sent chunks.
        let x = if *kind == "spawner_minecart" {
            28.5 + 4.0 * (i as f64 - 6.0)
        } else {
            4.5 + 4.0 * i as f64
        };
        let id = summon(b, &w, kind, [x, 64.0, 0.5], "{Rotation:[90.0f,0.0f]}").await;
        ids.push((kind.to_string(), id));
    }
    b.tick(3).await;
    let ev = w.events_since(0);
    for (kind, id) in &ids {
        let idx = MINECART_VARIANTS.iter().position(|k| k == kind).unwrap();
        let want_pos = [
            if *kind == "spawner_minecart" {
                28.5 + 4.0 * (idx as f64 - 6.0)
            } else {
                4.5 + 4.0 * idx as f64
            },
            64.0,
            0.5,
        ];
        let adds = adds_of(&ev, kind);
        let add = adds
            .iter()
            .find(|(_, aid, _, _, _)| aid == id)
            .unwrap_or_else(|| panic!("no AddEntity for {kind} #{id}:\n{}", fmt_events(&ev)));
        assert_eq!(add.2, want_pos, "{kind} #{id} pairing position");
        assert_eq!(add.3, [0.0; 3], "{kind} #{id} pairing velocity");
        assert_eq!(add.4, 0, "{kind} #{id} AddEntity data must be 0");
        let raw = ev
            .iter()
            .find(|e| matches!(e.pkt, Cb::AddEntity { id: i, .. } if i == *id))
            .unwrap();
        let Cb::AddEntity {
            pitch,
            yaw,
            head_yaw,
            ..
        } = &raw.pkt
        else {
            unreachable!()
        };
        assert_eq!(
            (*yaw, *pitch, *head_yaw),
            (pack_degrees(90.0), pack_degrees(0.0), pack_degrees(0.0)),
            "{kind} #{id} packed rotation (yaw, pitch, head)"
        );
        let meta: Vec<_> = ev
            .iter()
            .filter(|e| matches!(e.pkt, Cb::EntityData { id: i, .. } if i == *id))
            .collect();
        assert!(
            meta.is_empty(),
            "{kind} #{id} must pair with no SetEntityData (all defaults):\n{}",
            fmt_refs(meta.as_slice())
        );
        assert!(
            w.st().entities.contains_key(id),
            "{kind} #{id} must stay tracked"
        );
    }
    w.assert_healthy();
}

/// VANILLA: `world/entity/vehicle/minecart/MinecartFurnace.java` `interact` →
///   `addFuel`: an item in `data/minecraft/tags/item/furnace_minecart_fuel.json`
///   (coal, charcoal) adds 3600 fuel only while `fuel + 3600 <= 32000` and
///   consumes one item; `DATA_ID_FUEL` (index 13) is synced as true by the
///   cart's next `tick` (`setHasFuel(fuel > 0)`). `applyNaturalSlowdown`
///   re-adds `push = cartPos - interactPos` every tick while the move clamps
///   to `getMaxSpeed` = 0.5 × 0.4 = 0.2 on land.
/// PATH: nine coals in the hotbar, nine interact packets in one frozen tick
///   gap (eight accepted: 28800 fuel; the ninth would need 32400 > 32000),
///   then unfreeze and run 20 ticks.
/// EXPECT: exactly one FUEL=true report; the coal count drops 9 → 1 and the
///   ninth interact consumes nothing; the cart then runs east at exactly
///   0.2/tick on the ported path (first tick motionless, motion 0.96 then
///   `v_k = 0.96·(0.8·v_{k-1}+1)`), y pinned to the rail surface 64.0625.
/// WHY: 8 × 3600 = 28800 ≤ 32000, 9 × 3600 = 32400 > 32000 — the boundary
///   is exact integer arithmetic; 0.2 = 0.5 × `OldMinecartBehavior` maxSpeed;
///   wire position error ≤ 1/8192, motion ≤ scale/32766 (LpVec3). The
///   observer is in SURVIVAL: `Player.interactOn` restores the used stack for
///   a creative player (`hasInfiniteMaterials()` → `setCount(clone)`), which
///   would mask the consumption half of the boundary.
/// DETECTS: fuel above/below the 32000 cap being accepted, fuel without item
///   consumption, a missing FUEL metadata sync, a wrong run speed (0.4 plain
///   vs 0.2 furnace) and a cart that never accelerates.
/// LIMITS: coal only; the 3600-tick fuel life is far beyond the window.
async fn furnace_minecart_fuel_boundary_and_run(b: &Backend) {
    let w = survival_observer(b, "Engineer", [1.5, 64.0, 0.5]).await;
    for x in 2..=14 {
        setblock(b, &w, [x, 64, 0], "rail[shape=east_west]").await;
    }
    let cart = summon(b, &w, "furnace_minecart", [2.5, 64.0625, 0.5], "{}").await;
    b.set_hotbar_slots(&w, "Engineer", &[(0, "coal", 9)]).await;
    b.tick(1).await;
    // Nine interacts in one frozen gap: the cart cannot tick between them.
    for _ in 0..9 {
        w.send(out::interact(cart, 0, [0.0, 0.3, 0.0], false));
    }
    b.quiet().await;
    b.tick(1).await;
    let count = hotbar_count(b, &w, 0).await;
    assert_eq!(
        count, 1,
        "eight coals consumed (32000 cap rejected the ninth): count {count}"
    );
    // The first cart tick syncs FUEL=true (dirty) and starts the push.
    b.until(&w, 5, "FUEL metadata true", |st| {
        meta_bools(&st.events, cart, META_FUEL)
            .iter()
            .any(|(_, v)| *v)
    })
    .await;
    let mark = w.mark();
    b.tick(20).await;
    let ev = w.events_since(mark);
    let fuels = meta_bools(&ev, cart, META_FUEL);
    assert!(
        fuels.is_empty(),
        "FUEL stays true without a re-send (no further change): {fuels:?}"
    );
    let reports = track(&w.events_since(0), cart);
    let (xs, vs) = furnace_run(2.5, 1.0, 25);
    let matched = assert_axis_on_path("furnace run x", &reports, &xs, 0, &w.events_since(0));
    assert!(
        matched.len() >= 5,
        "at least five run reports expected, got {}: {:?}",
        matched.len(),
        reports
            .iter()
            .map(|r| (r.tick, r.pos[0]))
            .collect::<Vec<_>>()
    );
    for r in reports.iter().filter(|r| r.via != Via::Add) {
        assert!(
            (r.pos[1] - 64.0625).abs() <= POS_TOL,
            "the cart stays on the rail surface: {r:?}"
        );
    }
    // The motion vector saturates: the per-tick `min(2.0, |v|)` renormalisation
    // (OldMinecartBehavior:166-169) caps the horizontal motion at 2.0 before
    // `applyNaturalSlowdown` re-adds the push, so the equilibrium is
    // `0.96 × (0.8 × 2.0 + push) = 2.496` for push = 1.0 and the motion stays
    // there (MinecartFurnace:93 → AbstractMinecart:470 × 0.96). The observed
    // motions are matched, in order, against the PORTED velocity path
    // (`furnace_run`), so a wrong port (e.g. a missing renormalisation cap,
    // which would predict unbounded growth to 4.14 instead of the 2.496
    // equilibrium) fails this check. The match tolerance is the lp grid plus a
    // wall-clock band: `push = cartPos − playerPos` and the player advances in
    // REAL TIME under `tick freeze`, so the push carries sub-millimetre noise
    // (observed pre-cap motions sit ~0.0006 below the exact doubles, ~10× the
    // lp grid). The band is far tighter than the 0.2+ a cap removal would
    // introduce, so the mutation is still caught.
    let port_path: Vec<[f64; 3]> = vs.iter().map(|&v| [v, 0.0, 0.0]).collect();
    let obs: Vec<(u64, f64)> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityMotion { id, vel } if *id == cart => Some((e.tick, vel[0])),
            _ => None,
        })
        .collect();
    assert!(
        obs.len() >= 2,
        "at least two fueled motion reports expected, got {obs:?}"
    );
    // Each observed motion matches a ported velocity at a non-decreasing step,
    // within the lp grid plus a wall-clock band.
    let noise = lp_tol([2.5, 0.0, 0.0]) + 0.002;
    let mut k = 0usize;
    let mut matched = Vec::new();
    for &(t, v) in &obs {
        let found = (k..port_path.len()).find(|&j| {
            let want = lp_vec3_roundtrip(port_path[j])[0];
            (want - v).abs() <= noise
        });
        match found {
            Some(j) => {
                k = j + 1;
                matched.push((t, j, v));
            }
            None => panic!(
                "furnace run motion {v} (tick {t}) matches no ported velocity \
                 at or after step {k}; port path[{k}..]: {:?}\nobserved: {obs:?}",
                &port_path[k..port_path.len().min(k + 8)]
            ),
        }
    }
    // The motion saturates: the last observed motion equals the ported
    // equilibrium (2.496), proving the renormalisation cap is modelled.
    let eq = *vs.last().unwrap();
    let last = obs.last().unwrap().1;
    assert!(
        (last - eq).abs() <= noise,
        "the motion saturates at the ported equilibrium {eq} (last observed \
         {last}): {obs:?}"
    );
    assert!(
        matched.len() >= 2
            && matched
                .iter()
                .map(|&(_, _, v)| v)
                .collect::<Vec<_>>()
                .windows(2)
                .all(|w| w[1] >= w[0] - noise),
        "the observed motions are monotone non-decreasing toward the \
         equilibrium: {obs:?}"
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: `world/level/block/PoweredRailBlock.java` (the 26.3
///   `Blocks.ACTIVATOR_RAIL` implementation) powers from a neighbour signal;
///   `OldMinecartBehavior.tick` calls `activateMinecart(level, x, y, z,
///   POWERED)` while the cart sits on an `ACTIVATOR_RAIL`;
///   `MinecartTNT.activateMinecart` primes (`fuse < 0`): `primeFuse` sets
///   `fuse = 80`, broadcasts `EntityEvent` 70 (`EntityEvent.TNT_PRIME`) and
///   plays `entity.tnt.primed` (BLOCKS source, volume 1.0, pitch 1.0).
///   `MinecartTNT.tick` decrements once per tick and explodes on the tick
///   `fuse == 0` — exactly 80 ticks after priming — via
///   `level.explode(..., power = 4.0 + 1.0·rand·1.5·speed, ...)` with
///   `speed = min(√speedSqr, 5.0) = 0` for a stationary cart (power exactly
///   4.0), then `discard()`.
/// PATH: a powered activator rail (redstone block at z+1) with a stationary
///   TNT cart on it, observed for 85 ticks from the first stepped tick.
/// EXPECT: `EntityEvent(cart, 70)` and the primed sound on the first tick P;
///   no Explode/RemoveEntities before P+80; the Explode centred exactly at
///   the cart at P+80; the removal within [P+80, P+82].
/// WHY: fuse 80 counts down inside the same tick it was set (80→79 at P),
///   so `fuse == 0` is reached at P+80; the explosion centre is the cart's
///   exact position (y snapped to the rail surface 64.0625 on the first
///   tick); the RNG power term is multiplied by speed 0.
/// DETECTS: a missing priming event/sound, an early or late explosion, a
///   wrong explosion centre, and a cart that survives its own blast.
/// LIMITS: the blast's block destruction and damage falloff are not asserted
///   (the creative observer is 10 blocks away and only its health/decode
///   state matters).
async fn tnt_minecart_activator_primes_and_explodes_at_80(b: &Backend) {
    let w = observer(b, "Demolitionist", [16.5, 64.0, 0.5]).await;
    setblock(b, &w, [6, 64, 0], "activator_rail[shape=east_west]").await;
    setblock(b, &w, [6, 64, 1], "redstone_block").await;
    let cart = summon(b, &w, "tnt_minecart", [6.5, 64.0625, 0.5], "{}").await;
    // First stepped tick = the cart's first tick = the priming tick.
    b.tick(1).await;
    let ev0 = w.events_since(0);
    let p = ev0
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityEvent { id, event } if *id == cart && *event == 70 => Some(e.tick),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "no EntityEvent(70) on the first tick:\n{}",
                fmt_events(&ev0)
            )
        });
    let primed = sounds(&ev0)
        .into_iter()
        .filter(|s| s.name == "entity.tnt.primed")
        .map(|s| (s.tick, s.source, s.volume, s.pitch))
        .collect::<Vec<_>>();
    assert_eq!(
        primed,
        vec![(p, SRC_BLOCKS, 1.0f32, 1.0f32)],
        "one primed sound (SoundSource.BLOCKS = 4) on tick {p}:\n{}",
        fmt_events(&ev0)
    );
    // 78 more ticks (one at a time): still no explosion (fuse counts 79..2).
    b.tick(78).await;
    let ev1 = w.events_since(0);
    assert!(
        explosions(&ev1).is_empty(),
        "no explosion before P+80:\n{}",
        fmt_events(&ev1)
    );
    assert!(
        removed_at(&ev1, cart).is_none(),
        "the cart lives until its fuse ends"
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart is tracked up to the blast"
    );
    // Four more ticks cover P+79..P+82 (explosion at P+80, removal sync after).
    b.tick(4).await;
    let ev = w.events_since(0);
    let blasts = explosions(&ev);
    let (tick, centre) = blasts
        .first()
        .unwrap_or_else(|| panic!("no Explode packet at P+80:\n{}", fmt_events(&ev)));
    assert_eq!(
        *tick,
        p + 80,
        "the explosion fires exactly 80 ticks after priming"
    );
    assert_eq!(
        *centre,
        [6.5, 64.0625, 0.5],
        "the explosion is centred on the stationary cart"
    );
    assert_eq!(blasts.len(), 1, "one explosion:\n{blasts:?}");
    let removed = removed_at(&ev, cart);
    assert!(
        removed.is_some() && (p + 80..=p + 82).contains(&removed.unwrap()),
        "removal within [P+80, P+82], got {removed:?} (P = {p})"
    );
    w.assert_healthy();
}

/// VANILLA: `Minecart.activateMinecart` on a powered activator rail (state
///   true): `ejectPassengers()` when ridden, and while `hurtTime == 0` a
///   hurt flash — `hurtDir = -hurtDir`, `hurtTime = 10`, `damage = 50.0`
///   (NOT a destroy: `VehicleEntity.hurtServer` is not involved) and
///   `markHurt()` → `syncVelocity` → one `ClientboundSetEntityMotionPacket`.
///   `AbstractMinecart.tick` decays `hurtTime` and `damage` by 1 per tick
///   before the behavior runs; `ServerEntity.sendChanges` re-sends every
///   dirty value each tick. `LivingEntity.stopRiding` →
///   `dismountVehicle` → `AbstractMinecart.getDismountLocationForPassenger`
///   snaps the rider to a side block at rail level (floor 64.0 on the flat
///   ground; rails are `noCollision`). Every player mount/eject produces
///   exactly TWO `SetPassengers` packets (the `ServerPlayer.startRiding` /
///   `removeVehicle` direct copy plus the vehicle `sendChanges` sync copy).
/// PATH: a minecart on an UNPOWERED activator rail; the operator mounts it
///   (no activation yet), then a redstone block powers the rail; the first
///   stepped tick after that is the activation.
/// EXPECT: the mount yields exactly two `SetPassengers(cart, [rider])`;
///   after powering, exactly two `SetPassengers(cart, [])` follow (the full
///   sequence is `[r], [r], [], []`); on the activation tick P: the first
///   metadata reports `HURT`(8) = 10, `HURT_DIR`(9) = -1, `DAMAGE`(10) = 50.0,
///   then a strict -1-per-tick decay; exactly one zero-motion packet on P;
///   the cart is NOT removed; a watcher sees the ejected rider at y = 64.0
///   beside the cart.
/// WHY: damage 50 is only destructive through `hurtServer` (> 40.0F), which
///   `activateMinecart` never calls — the cart survives its own "50 damage";
///   the HURT_DIR flip is observable because the defined default is 1; the
///   power-after-mount order makes the mount and eject land on separate
///   stepped ticks, so both packet pairs are deterministic.
/// DETECTS: a missing ejection, missing hurt metadata, a cart destroyed by
///   activator damage it should survive, a non-decaying hurt state, and a
///   rider left riding or dropped at the wrong height.
/// LIMITS: the exact dismount side is direction-dependent and not asserted;
///   the re-activation cadence after hurtTime expires is out of scope.
async fn activator_rail_ejects_rider_and_marks_cart_hurt(b: &Backend) {
    let w = observer(b, "Conductor", [4.5, 64.0, 0.5]).await;
    let watch = extra_watcher(b, "SectionHand", [10.5, 64.0, 0.5]).await;
    setblock(b, &w, [6, 64, 0], "activator_rail[shape=east_west]").await;
    let cart = summon(b, &w, "minecart", [6.5, 64.0625, 0.5], "{}").await;
    let rider = w.entity();
    // Mount while the rail is unpowered: `activateMinecart(state = false)`
    // is a no-op, so the mount and the later eject land on separate ticks.
    let mount_mark = w.mark();
    w.send(out::interact(cart, 0, [0.0, 0.3, 0.0], false));
    b.until(&w, 10, "mount SetPassengers", |st| {
        set_passengers_events(&st.events[mount_mark..])
            .iter()
            .any(|(_, v, ps)| *v == cart && *ps == vec![rider])
    })
    .await;
    let mounted = set_passengers_events(&w.events_since(mount_mark));
    assert_eq!(
        mounted
            .iter()
            .filter(|(_, v, ps)| *v == cart && *ps == vec![rider])
            .count(),
        2,
        "exactly two mount SetPassengers (player-direct + vehicle-sync):\n{}",
        fmt_events(&w.events_since(mount_mark))
    );
    // Power the rail: the queued block update runs on the next stepped tick,
    // and the cart's first powered tick ejects the rider and flashes.
    setblock(b, &w, [6, 64, 1], "redstone_block").await;
    b.until(&w, 10, "eject SetPassengers", |st| {
        set_passengers_events(&st.events[mount_mark..])
            .iter()
            .any(|(_, v, ps)| *v == cart && ps.is_empty())
    })
    .await;
    // Let the hurt decay sync for a few ticks, then analyse the whole run.
    b.tick(5).await;
    let ev = w.events_since(mount_mark);
    let seq: Vec<(u64, Vec<i32>)> = set_passengers_events(&ev)
        .into_iter()
        .filter(|(_, v, _)| *v == cart)
        .map(|(t, _, ps)| (t, ps))
        .collect();
    let payloads: Vec<Vec<i32>> = seq.iter().map(|(_, ps)| ps.clone()).collect();
    assert_eq!(
        payloads,
        vec![vec![rider], vec![rider], vec![], vec![]],
        "mount → eject, each exactly doubled (player-direct + vehicle-sync): {seq:?}\n{}",
        fmt_events(&ev)
    );
    let hurts = meta_ints(&ev, cart, META_HURT);
    let damages = meta_floats(&ev, cart, META_DAMAGE);
    let dirs = meta_ints(&ev, cart, META_HURT_DIR);
    assert!(
        hurts.len() >= 4,
        "at least four HURT reports expected: {hurts:?}"
    );
    // P = the activation tick = the first HURT report (value 10).
    let p = hurts[0].0;
    assert_eq!(hurts[0].1, 10, "HURT starts at 10 on P: {hurts:?}");
    assert_eq!(
        hurts.iter().take(4).map(|h| h.1).collect::<Vec<_>>(),
        vec![10, 9, 8, 7],
        "HURT decays by 1 per tick: {hurts:?}"
    );
    assert_eq!(
        hurts.iter().take(4).map(|h| h.0).collect::<Vec<_>>(),
        vec![p, p + 1, p + 2, p + 3],
        "the decay is one report per tick: {hurts:?}"
    );
    assert_eq!(
        damages.iter().take(4).map(|d| d.1).collect::<Vec<_>>(),
        vec![50.0, 49.0, 48.0, 47.0],
        "DAMAGE starts at 50.0 on P: {damages:?}"
    );
    assert_eq!(dirs.len(), 1, "HURT_DIR flips once: {dirs:?}");
    assert_eq!(dirs[0].1, -1, "the flipped hurt direction is -1");
    let motions: Vec<(u64, [f64; 3])> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityMotion { id, vel } if *id == cart => Some((e.tick, *vel)),
            _ => None,
        })
        .collect();
    assert_eq!(
        motions,
        vec![(p, [0.0; 3])],
        "markHurt sends exactly one zero-motion sync on P:\n{}",
        fmt_events(&ev)
    );
    assert!(
        removed_at(&ev, cart).is_none(),
        "damage 50 set without hurtServer must not destroy the cart"
    );
    // The ejected rider lands at ground level beside the cart (watcher view).
    let rider_reports = track(&watch.events_since(0), rider);
    let landed = rider_reports
        .iter()
        .filter(|r| r.via != Via::Add)
        .find(|r| (r.pos[1] - 64.0).abs() <= POS_TOL);
    assert!(
        landed.is_some(),
        "the watcher must see the ejected rider at y 64.0:\n{}",
        quiet(&watch.events_since(0))
    );
    let r = landed.unwrap();
    assert!(
        (r.pos[0] - 6.5).abs() <= 2.5 && (r.pos[2] - 0.5).abs() <= 2.5,
        "the rider is dismounted beside the cart: {r:?}"
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart stays tracked"
    );
    w.assert_healthy();
    watch.assert_healthy();
}

/// VANILLA: `OldMinecartBehavior.moveAlongTrack` + `getSlowdownFactor`: an
///   unridden cart on a flat rail keeps its projected motion, moves
///   `clamp(v, ±0.4)` per tick and scales the motion by 0.96
///   (`AbstractMinecart.applyNaturalSlowdown`); `ServerEntity.sendChanges`
///   reports the position on `updateInterval` 3 ticks (delta ≥ 2⁻¹⁷) and the
///   motion whenever it changed by > 1.0E-7 — both from the same sync.
/// PATH: a minecart summoned with `Motion:[0.4d,0,0]` on a 29-block plain
///   east-west rail line, observed 30 ticks.
/// EXPECT: position reports on the exact path
///   `x_k = 2.5 + 10·(1 - 0.96^k)` (asymptote 12.5), y pinned to 64.0625,
///   motion reports equal to the LpVec3 round trip of `0.4·0.96^k`; the cart
///   stays tracked and on the rails. The report CADENCE is not part of this
///   contract (owned by `world::edge_waudit_trk_move` in exact-drive mode).
/// WHY: 0.96 is the unridden slowdown (`getSlowdownFactor`), the 0.4 clamp
///   never binds (v ≤ 0.4), the projection preserves a pure-x motion and the
///   per-tick `applyNaturalSlowdown` zeroes the gravity y term; wire error
///   ≤ 1/8192 (position) and scale/32766 (motion).
/// DETECTS: the ridden 0.997/0.75 factors on an empty cart, a living-style
///   0.98 drag, a missing motion sync and a cart that stops early (a
///   halt-track bug).
/// LIMITS: flat rail only; the yRot flip cycle keeps the packed yaw at 0 and
///   is not asserted.
async fn minecart_coasts_on_plain_rail_with_096_decay(b: &Backend) {
    let w = observer(b, "Coaster", [0.5, 64.0, 8.5]).await;
    for x in 2..=30 {
        setblock(b, &w, [x, 64, 0], "rail[shape=east_west]").await;
    }
    let cart = summon(
        b,
        &w,
        "minecart",
        [2.5, 64.0625, 0.5],
        "{Motion:[0.4d,0.0d,0.0d]}",
    )
    .await;
    b.tick(30).await;
    let ev = w.events_since(0);
    let reports = track(&ev, cart);
    let (xs, vs) = flat_coast(2.5, 0.4, 30);
    let matched = assert_axis_on_path("coast x", &reports, &xs, 0, &ev);
    assert!(
        matched.len() >= 8,
        "at least eight coast reports expected, got {}: {:?}",
        matched.len(),
        reports
            .iter()
            .map(|r| (r.tick, r.pos[0]))
            .collect::<Vec<_>>()
    );
    // The exact 3-tick report cadence is `world::edge_waudit_trk_move`'s
    // contract, measured in exact-drive (real-time) mode; under freeze +
    // `tick step` the sync phase differs (observed: near-per-tick reports
    // with occasional same-tick doubles), so no cadence claim is made here —
    // the path and motion contracts below are the slice's own.
    for r in reports.iter().filter(|r| r.via != Via::Add) {
        assert!(
            (r.pos[1] - 64.0625).abs() <= POS_TOL,
            "the cart stays on the rail surface: {r:?}"
        );
    }
    let motion_path: Vec<[f64; 3]> = vs.iter().map(|&v| [v, 0.0, 0.0]).collect();
    let motions = assert_motion_on_path("coast motion", &ev, cart, &motion_path);
    assert!(
        motions.len() >= 8,
        "motion reports on the 0.96 path: {motions:?}"
    );
    let last_x = reports.last().unwrap().pos[0];
    assert!(
        last_x < 12.5 && last_x < 30.0,
        "the cart coasts towards the 12.5 asymptote and stays on the rails: {last_x}"
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: `OldMinecartBehavior.moveAlongTrack` (lines 174-188): for a
///   `ServerPlayer` first passenger it reads `getLastClientMoveIntent()`
///   (`ServerPlayer.java:2409-2414`) = `getInputVector((0,0,1),1,yaw)`
///   (`Entity.java:1884-1894`) — for forward at yaw -90 the unit vector
///   (1,0,0) (east) — and, while the cart's horizontal speed² is < 0.01
///   (`ownDist < 0.01` gate ⇒ speed < 0.1), adds `moveIntent × 0.001` per
///   tick. The ridden slowdown factor is 0.997 (`getSlowdownFactor`,
///   `OldMinecartBehavior.java:448-450`), so the ungated equilibrium speed
///   would be 0.3323; the gate instead caps the speed near 0.1 (reached at
///   model tick ~119).
/// PATH: a cart on a plain rail, the operator facing east mounts it, idles 10
///   ticks (no input), then sends `PlayerInput(forward)` and runs 15 ticks.
/// EXPECT: phase 1 emits no motion packet for the cart and every position
///   report stays at the spawn point (zero-delta sync packets are legitimate
///   sync noise; positive evidence of the mount: the `SetPassengers` pair);
///   phase 2 gives the cart eastward motion where every motion value lies in
///   [0, 0.12] (the gate cap — an ungated push would climb toward 0.3323), the
///   maximum reaches ≥ 0.09 (the push drives the cart up to the gate), y stays
///   pinned to 64.0625 and the tracked x passes the spawn point.
/// WHY: the 0.001 push, the 0.01 speed² gate and the 0.997 ridden slowdown are
///   exact source values; the 0.12 cap is 0.1 + the 0.001 overshoot with
///   margin and far below the ungated 0.3323, so it detects a missing/wrong
///   gate; the ≥ 0.09 floor detects a push that never engages.
/// DETECTS: a cart that follows rider movement packets, a push without input,
///   a missing/wrong push gate (speed climbing toward 0.3323), the unridden
///   0.96 factor on a ridden cart and phantom motion while idle.
/// LIMITS: a ridden cart advances in REAL TIME under `tick freeze` (players are
///   never frozen — see the `join` docs in `harness/stock.rs`), so the exact
///   per-tick path is NOT asserted here; the ported `rider_push` path was
///   instead confirmed against the wire in diagnostics (motion values matched
///   `v_n = 0.3323·(1-0.997^n)` at the updateInterval-3 sync ticks
///   n = 2, 5, 8, 11). The rider sends no MOVE_VEHICLE packet (the correction
///   path is owned by `world::edge_move_vehicle`).
async fn rider_forward_input_pushes_stationary_cart(b: &Backend) {
    let w = observer(b, "Pusher", [1.5, 64.0, 0.5]).await;
    for x in 2..=40 {
        setblock(b, &w, [x, 64, 0], "rail[shape=east_west]").await;
    }
    let cart = summon(b, &w, "minecart", [2.5, 64.0625, 0.5], "{}").await;
    b.tick(1).await;
    let rider = w.entity();
    let mount_mark = w.mark();
    w.send(out::interact(cart, 0, [0.0, 0.3, 0.0], false));
    b.until(&w, 10, "mount SetPassengers", |st| {
        set_passengers_events(&st.events[mount_mark..])
            .iter()
            .any(|(_, v, ps)| *v == cart && *ps == vec![rider])
    })
    .await;
    // Phase 1: mounted but idle — the cart must not MOVE. Zero-delta sync
    // packets are legitimate sync noise (not motion), so the contract is
    // checked on decoded positions; a motion packet must not exist at all
    // (v stays 0 → no sync diff > 1e-7 can fire).
    let phase1 = w.mark();
    b.tick(10).await;
    let idle = w.events_since(phase1);
    let idle_motions: Vec<_> = idle
        .iter()
        .filter(|e| matches!(e.pkt, Cb::EntityMotion { id, .. } if id == cart))
        .collect();
    assert!(
        idle_motions.is_empty(),
        "an input-less rider must not put motion on the cart:\n{}",
        fmt_refs(idle_motions.as_slice())
    );
    let idle_reports: Vec<_> = track(&w.events_since(0), cart)
        .into_iter()
        .filter(|r| r.seq >= phase1 && r.via != Via::Add)
        .collect();
    for r in &idle_reports {
        assert!(
            (r.pos[0] - 2.5).abs() <= POS_TOL && (r.pos[2] - 0.5).abs() <= POS_TOL,
            "an input-less rider must not move the cart: {r:?}\n{}",
            fmt_events(&idle)
        );
    }
    // Phase 2: forward input. The rider's `lastClientInput` persists across
    // ticks, so `OldMinecartBehavior.moveAlongTrack` re-applies the push every
    // cart tick: for a `ServerPlayer` it reads `getLastClientMoveIntent()`
    // (`ServerPlayer.java:2409-2414`) — for forward at yaw -90 that is
    // `getInputVector((0,0,1),1,-90)` = the unit vector (1,0,0) east
    // (`Entity.java:1884-1894`) — and, gated on the cart's horizontal speed²
    // being < 0.01 (`ownDist < 0.01` ⇒ speed < 0.1), adds `moveIntent × 0.001`
    // = +0.001/tick east. The ridden slowdown is 0.997
    // (`OldMinecartBehavior.getSlowdownFactor:448-450`), so the ungated
    // equilibrium would be 0.3323; the gate caps the speed near 0.1.
    //
    // TIMING: a ridden cart advances in REAL TIME, not with the harness step
    // count — players keep ticking under `tick freeze` (see the `join` docs in
    // `harness/stock.rs`) — so exact per-tick position/motion alignment is not
    // reliable here. The ported `rider_push` path was confirmed against the
    // wire in diagnostics (motion values matched `v_n = 0.3323·(1-0.997^n)` at
    // the updateInterval-3 sync ticks n = 2, 5, 8, 11), so the contract is
    // asserted on the tick-independent invariants below.
    w.send_all(vec![out::player_input(0x01), out::client_tick_end()]);
    b.tick(20).await;
    let ev = w.events_since(phase1);
    let cart_motions: Vec<f64> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityMotion { id, vel } if *id == cart => Some(vel[0]),
            _ => None,
        })
        .collect();
    assert!(
        !cart_motions.is_empty(),
        "the rider's forward input must put motion on the cart:\n{}",
        fmt_events(&ev)
    );
    // Gate cap + direction: every motion value is eastward and capped near the
    // 0.1 gate. An ungated push would climb toward 0.3323 and blow past 0.12.
    for &v in &cart_motions {
        assert!(
            v >= 0.0 && v <= 0.12,
            "the push gate must keep the cart eastward and near the 0.1 speed \
             cap (got {v}; the ungated equilibrium is 0.3323):\n{}",
            fmt_events(&ev)
        );
    }
    // Positive trigger: the push actually accelerates the cart up to the gate.
    let max_v = cart_motions.iter().cloned().fold(f64::MIN, f64::max);
    assert!(
        max_v >= 0.09,
        "the rider input must accelerate the cart toward the 0.1 gate (max {max_v})"
    );
    // Full-session track (the window has no AddEntity anchor, and `track` needs
    // one to decode relative MoveEntity deltas): the cart moved east and stayed
    // on the rail surface.
    let reports: Vec<_> = track(&w.events_since(0), cart)
        .into_iter()
        .filter(|r| r.seq >= phase1 && r.via != Via::Add)
        .collect();
    assert!(
        !reports.is_empty(),
        "position reports expected after the push:\n{}",
        fmt_events(&ev)
    );
    for r in &reports {
        assert!(
            (r.pos[1] - 64.0625).abs() <= POS_TOL,
            "the cart stays on the rail surface: {r:?}"
        );
    }
    let last_x = reports.last().unwrap().pos[0];
    assert!(
        last_x > 2.5 + 0.5,
        "the cart actually moved east under rider input: {last_x}"
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: `world/level/block/DetectorRailBlock.java` `entityInside` →
///   `checkPressed`: the first tick a minecart's position is inside the
///   unpowered detector rail sets `POWERED = true` via
///   `setBlockAndUpdate` + `updatePowerToConnected` + `setBlocksDirty`, which
///   sends the block update to tracking players. The trigger geometry is the
///   cart's BOUNDING BOX against a deflated search box: `entityInside` →
///   `checkPressed` → `getInteractingMinecartOfType` →
///   `level.getEntitiesOfClass(AbstractMinecart, getSearchBB(pos))` with
///   `getSearchBB` = the block deflated by 0.2 per side
///   (`[x+0.2, x+0.8] × [y+0.2, y+0.8] × [z+0.2, z+0.8]`); `entityInside`
///   itself is invoked by `Entity.checkInsideBlocks` for every block the
///   movement sweep's target bbox intersects (`forEachBlockIntersectedBetween`,
///   bbox deflated by 1e-5), after the move.
/// PATH: an east-west line with a detector rail at x 6; a cart with
///   `Motion:[0.4d,0,0]` starts at x 2.5 on the 0.96 coast path.
/// EXPECT: the first `BlockUpdate` at [6,64,0] arrives at step 10 or 11 (the
///   press computes to cart tick 10; the packet may land one flush late);
///   the observed block state changes from the unpowered id; the position
///   reports prove the cart reached the block.
/// WHY: exact double arithmetic on the coast path against the search box:
///   the cart bbox front is `x + 0.49`; it first reaches the deflated box
///   (`x ≥ 6.2`) at tick 10 — `x_9 = 5.575` (front 6.065 < 6.2),
///   `x_10 = 5.852` (front 6.342 ≥ 6.2); at tick 9 `entityInside` is already
///   invoked (the sweep bbox touches block 6) but `checkPressed` finds no
///   cart inside the search box; the state ids come from the observer's own
///   chunk view (no hardcoded registry ids).
/// DETECTS: a detector rail that never presses, presses early (position-point
///   or full-block geometry) or late, presses without a cart, or presses
///   without syncing the state change.
/// LIMITS: the release when the cart leaves is driven by random block ticks
///   (RNG) and is not asserted; only the press edge is covered.
async fn detector_rail_powers_when_minecart_rolls_over(b: &Backend) {
    let w = observer(b, "Signaller", [0.5, 64.0, 8.5]).await;
    let before = {
        let st = w.st();
        st.block([6, 64, 0])
    };
    for x in 2..=12 {
        if x == 6 {
            setblock(b, &w, [x, 64, 0], "detector_rail[shape=east_west]").await;
        } else {
            setblock(b, &w, [x, 64, 0], "rail[shape=east_west]").await;
        }
    }
    // Block updates reach the observer on ChunkMap ticks: wait for the rail
    // to be visible before the negative window starts (a stale air read here
    // would mis-attribute the placement update to the press).
    b.until(&w, 8, "detector rail synced", |st| {
        st.block([6, 64, 0]) != before
    })
    .await;
    let initial = {
        let st = w.st();
        st.block([6, 64, 0])
    };
    assert!(
        initial.is_some() && initial != before,
        "PRECONDITION: the observer sees the detector rail block"
    );
    let cart = summon(
        b,
        &w,
        "minecart",
        [2.5, 64.0625, 0.5],
        "{Motion:[0.4d,0.0d,0.0d]}",
    )
    .await;
    // Step one tick at a time: the cart's first tick is step 1, so the ported
    // search-box contact (front x+0.49 reaches 6.2 at tick 10) presses the
    // detector during step 10 (the packet may land one flush late).
    let mark = w.mark();
    let mut press_step: Option<usize> = None;
    for step in 1..=13usize {
        b.tick(1).await;
        let pressed = {
            let st = w.st();
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::BlockUpdate { pos, .. } if pos == [6, 64, 0]))
        };
        if pressed {
            press_step = Some(step);
            break;
        }
    }
    let press_step = press_step.unwrap_or_else(|| {
        panic!(
            "the detector rail never pressed within 13 ticks:\n{}",
            quiet(&w.events_since(mark))
        )
    });
    assert!(
        (10..=11).contains(&press_step),
        "the press lands on the search-box contact tick 10 (packet at step 10 or 11), got step {press_step}"
    );
    let ev = w.events_since(mark);
    let updates: Vec<_> = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::BlockUpdate { pos, .. } if pos == [6, 64, 0]))
        .collect();
    assert!(
        !updates.is_empty(),
        "a BlockUpdate for the detector rail press is required:\n{}",
        fmt_events(&ev)
    );
    let after = {
        let st = w.st();
        st.block([6, 64, 0])
    };
    assert_ne!(
        after, initial,
        "the detector rail state must change to the powered state"
    );
    // Positive trigger: the cart's BOUNDING BOX reached the detector's deflated
    // search box. The search box is the block deflated 0.2/side → x [6.2, 6.8];
    // the cart bbox front is `pos + 0.49` (width 0.98), so contact begins at
    // `pos >= 6.2 - 0.49 = 5.71`. The cart center is still ~5.85 at the press
    // (tick 10), so asserting `pos >= 6.0` would be wrong — the press is a
    // bbox-contact event, not a center-crossing event. Full-session track (the
    // window has no AddEntity anchor for the relative deltas).
    let reports: Vec<_> = track(&w.events_since(0), cart)
        .into_iter()
        .filter(|r| r.seq >= mark)
        .collect();
    let crossed = reports.iter().any(|r| r.pos[0] >= 5.71);
    assert!(
        crossed,
        "the position reports must show the cart's bbox reaching the detector \
         search box (pos >= 5.71):\n{}",
        quiet(&ev)
    );
    w.assert_healthy();
}

/// VANILLA: `MinecartHopper.tick` → `tryConsumeItems` → `suckInItems`: while
///   `enabled` (default true), item entities within the cart box inflated by
///   0.25 (x/z) are added to the 5-slot inventory and discarded
///   (`HopperBlockEntity.addItem` → `entity.discard()` — no TakeItemEntity);
///   `activateMinecart` on a powered activator rail sets
///   `enabled = !state`, disabling the suck. The inventory itself has no
///   unsolicited wire path (`ContainerEntity`).
/// PATH: a hopper cart on a plain rail with a dirt item entity dropped 0.6
///   blocks east of it (enabled row), and the same with the cart parked on a
///   powered activator rail (disabled row).
/// EXPECT: enabled: `RemoveEntities(item)` on the cart's first stepped tick,
///   no container/window packet after the scenario starts (the join-time
///   player-inventory sync is excluded). disabled: the item survives 6 ticks
///   (still tracked) — the rail's powered state is proven by the observer's
///   block view flipping at setup.
/// WHY: the suck is checked on the cart's first tick after the item exists;
///   the item box [4.975, 5.225]×[64.3, 64.55] intersects the inflated cart
///   box immediately, so the timing is exact; the powered-state evidence is
///   the block update the redstone block itself causes.
/// DETECTS: a hopper cart that never sucks, sucks when disabled, and a
///   disabled-cart setup that is not actually powered.
/// LIMITS: the sucked item's inventory placement is not wire-observable
///   until the menu opens (documented `ContainerEntity` gap).
async fn hopper_minecart_item_suck(b: &Backend, powered: bool) {
    let w = observer(b, "Collector", [0.5, 64.0, 8.5]).await;
    // The join-time player-inventory `ContainerContent` (window 0, all-empty
    // slots) is pre-scenario noise: window the analysis from here on.
    let start = w.mark();
    if powered {
        setblock(b, &w, [4, 64, 0], "activator_rail[shape=east_west]").await;
        b.tick(1).await;
        let before = {
            let st = w.st();
            st.block([4, 64, 0])
        };
        assert!(
            before.is_some(),
            "PRECONDITION: the observer sees the unpowered activator rail"
        );
        setblock(b, &w, [4, 64, 1], "redstone_block").await;
        b.tick(1).await;
        let after = {
            let st = w.st();
            st.block([4, 64, 0])
        };
        assert_ne!(
            after, before,
            "PRECONDITION: the redstone block must power the activator rail"
        );
    } else {
        for x in 2..=12 {
            setblock(b, &w, [x, 64, 0], "rail[shape=east_west]").await;
        }
    }
    let cart = summon(b, &w, "hopper_minecart", [4.5, 64.0625, 0.5], "{}").await;
    let item = summon(
        b,
        &w,
        "item",
        [5.1, 64.3, 0.5],
        "{Item:{id:\"minecraft:dirt\",count:1}}",
    )
    .await;
    // Pairing is immediate (frozen: no entity has ticked yet), so the item is
    // verifiably present before the first stepped tick can suck it.
    b.quiet().await;
    assert!(
        w.st().entities.contains_key(&item),
        "PRECONDITION: the item pairs and is tracked"
    );
    b.tick(1).await;
    let ev = w.events_since(start);
    if powered {
        b.tick(6).await;
        let ev = w.events_since(start);
        assert!(
            removed_at(&ev, item).is_none(),
            "a disabled hopper cart must not suck the item:\n{}",
            fmt_events(&ev)
        );
        assert!(
            w.st().entities.contains_key(&item),
            "the item stays tracked when the hopper is disabled"
        );
    } else {
        let removed = removed_at(&ev, item);
        assert!(
            removed.is_some(),
            "the enabled hopper cart must suck the item on its first tick:\n{}",
            fmt_events(&ev)
        );
        let windows: Vec<_> = ev
            .iter()
            .filter(|e| {
                matches!(e.pkt, Cb::OpenScreen { .. })
                    || matches!(e.pkt, Cb::ContainerContent { .. })
            })
            .collect();
        assert!(
            windows.is_empty(),
            "the sucked item must not open or sync a container:\n{}",
            fmt_refs(windows.as_slice())
        );
        assert!(
            w.st().entities.contains_key(&cart),
            "the hopper cart itself stays tracked"
        );
    }
    w.assert_healthy();
}

/// VANILLA: `Player.rideTick` (`wantsToStopRiding` = shift) →
///   `LivingEntity.stopRiding` → `dismountVehicle` → the rider is snapped to
///   `AbstractMinecart.getDismountLocationForPassenger` (a side block at rail
///   level, floor 64.0 — rails are `noCollision`); the vehicle is untouched:
///   once the rider is gone the cart is no longer a vehicle, so `xx` becomes
///   1.0 and the slowdown factor drops to 0.96 (`getSlowdownFactor`), and its
///   east momentum carries it along the plain rail. `ServerEntity.sendChanges`
///   emits the empty `SetPassengers`.
/// PATH: a plain minecart with `Motion:[0.3d,0,0]` on a long PLAIN-rail line
///   (x 2..60); the operator mounts while frozen, the cart coasts east for 10
///   ticks, then the rider shift-dismounts while a watcher observes.
/// EXPECT: the dismount yields the empty `SetPassengers(cart)` signal
///   (player-direct + vehicle-sync); the cart's position reports keep strictly
///   increasing for 12 more ticks; the watcher sees the rider at y = 64.0
///   beside the track, near the cart's dismount position.
/// WHY: the dismount is the rider's own tick (player ticks are never frozen);
///   the cart's continued motion is its momentum surviving the rider (a cart
///   that stops or follows the rider fails the increasing check); the rider's
///   floor is the exact ground height 64.0. PLAIN rails are used (not powered)
///   so no `haltTrack` section can stop the cart: an UNPOWERED `powered_rail`
///   sets `haltTrack = !powerTrack` (`OldMinecartBehavior:120-123`) and halves or
///   zeroes the velocity, which would mask the dismount contract. The 60-block
///   line absorbs the cart's real-time travel while ridden (players keep
///   ticking under `tick freeze`).
/// DETECTS: a dismount that teleports the vehicle, a cart that stops without
///   a rider, a rider dropped mid-air or into the track at the wrong height,
///   and a missing empty passenger sync.
/// LIMITS: the exact dismount side is direction-dependent; the cart's ridden
///   travel is real-time dependent, so the assertions are the monotonic
///   continuation after the dismount and the rider landing near the cart's
///   dismount position — not an exact per-tick path.
async fn dismount_while_moving_minecart_keeps_moving(b: &Backend) {
    let w = observer(b, "Driver", [1.5, 64.0, 0.5]).await;
    let watch = extra_watcher(b, "Lookout", [0.5, 64.0, 8.5]).await;
    // Plain rails over a long line: the cart coasts on its initial momentum.
    // Plain (not powered) rails avoid the `haltTrack` stop an unpowered
    // `powered_rail` would impose (`OldMinecartBehavior:120-123`), and 60 blocks
    // absorb the cart's real-time travel while ridden.
    for x in 2..=60 {
        setblock(b, &w, [x, 64, 0], "rail[shape=east_west]").await;
    }
    let cart = summon(
        b,
        &w,
        "minecart",
        [2.5, 64.0625, 0.5],
        "{Motion:[0.3d,0.0d,0.0d]}",
    )
    .await;
    b.tick(1).await;
    let rider = w.entity();
    let mount_mark = w.mark();
    w.send(out::interact(cart, 0, [0.0, 0.3, 0.0], false));
    b.until(&w, 10, "mount SetPassengers", |st| {
        set_passengers_events(&st.events[mount_mark..])
            .iter()
            .any(|(_, v, ps)| *v == cart && *ps == vec![rider])
    })
    .await;
    // Ten ridden ticks: the cart coasts east on its initial momentum.
    b.tick(10).await;
    let moving_x = {
        let st = w.st();
        st.entities.get(&cart).map(|e| e.pos[0])
    };
    assert!(
        moving_x.is_some_and(|x| x > 3.5),
        "PRECONDITION: the cart must be moving east before the dismount (x = {moving_x:?})"
    );
    // The rider dismounts while the cart moves.
    w.send_all(vec![out::player_input(0x20), out::client_tick_end()]);
    b.until(&w, 10, "dismount SetPassengers", |st| {
        set_passengers_events(&st.events)
            .iter()
            .any(|(_, v, ps)| *v == cart && ps.is_empty())
    })
    .await;
    // The cart's x at the dismount instant — the rider is snapped beside it.
    let dismount_x = {
        let st = w.st();
        st.entities.get(&cart).map(|e| e.pos[0])
    };
    let dismount_mark = w.mark();
    let mut samples: Vec<(usize, Option<f64>)> = Vec::new();
    for i in 1..=12usize {
        b.tick(1).await;
        let x = {
            let st = w.st();
            st.entities.get(&cart).map(|e| e.pos[0])
        };
        samples.push((i, x));
    }
    let ev = w.events_since(dismount_mark);
    // Full-session track: the window has no AddEntity anchor, and `track`
    // needs one to decode relative MoveEntity deltas.
    let reports: Vec<_> = track(&w.events_since(0), cart)
        .into_iter()
        .filter(|r| r.seq >= dismount_mark)
        .collect();
    let xs: Vec<f64> = reports
        .iter()
        .filter(|r| r.via != Via::Add)
        .map(|r| r.pos[0])
        .collect();
    // Zero-delta sync MoveEntity packets are legitimate noise (the cart did not
    // move during that redundant sync), so consecutive equal x values are
    // dropped before the monotonic check. A genuine stop collapses the list
    // below the length floor and still fails; a non-monotonic (east/west) path
    // still fails the strictly-increasing check.
    let xs_move: Vec<f64> = xs.iter().copied().fold(Vec::new(), |mut acc, x| {
        if acc.last().map_or(true, |&last| (x - last).abs() > 1e-9) {
            acc.push(x);
        }
        acc
    });
    assert!(
        xs_move.len() >= 3 && xs_move.windows(2).all(|w| w[1] > w[0]),
        "the cart keeps moving east after the dismount: {xs_move:?} (raw {xs:?}) \
         tracked-x samples {samples:?}\n{}",
        fmt_events(&ev)
    );
    // The watcher sees the rider land at ground level beside the track, near
    // the cart's dismount position. The rider STARTS at y 64.0 (x 1.5) and is
    // carried east while mounted, so the landing is the report near the
    // dismount x — not the initial one. `getDismountLocationForPassenger`
    // snaps the rider to a side block at rail level (floor 64.0) beside the
    // cart, so the landing x is within a few blocks of the cart's dismount x.
    let mx = dismount_x.unwrap_or(moving_x.unwrap());
    let rider_reports = track(&watch.events_since(0), rider);
    let landed = rider_reports
        .iter()
        .filter(|r| r.via != Via::Add)
        .filter(|r| (r.pos[1] - 64.0).abs() <= POS_TOL)
        .min_by(|a, b| {
            (a.pos[0] - mx)
                .abs()
                .partial_cmp(&(b.pos[0] - mx).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    assert!(
        landed.is_some(),
        "the watcher must see the dismounted rider at y 64.0:\n{}",
        quiet(&watch.events_since(0))
    );
    let r = landed.unwrap();
    assert!(
        (r.pos[0] - mx).abs() <= 5.0 && (r.pos[2] - 0.5).abs() <= 2.5,
        "the rider lands beside the track near the cart's dismount position \
         (cart x {mx}): {r:?}"
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart stays tracked"
    );
    w.assert_healthy();
    watch.assert_healthy();
}

dual! {
    minecart_type_pairing_matrix_covers_all_7_registered_carts / stock_minecart_type_pairing_matrix_covers_all_7_registered_carts => minecart_type_pairing_matrix();
    furnace_minecart_fuel_cap_accepts_eight_coals_rejects_the_ninth_and_runs_at_0_2 / stock_furnace_minecart_fuel_cap_accepts_eight_coals_rejects_the_ninth_and_runs_at_0_2 => furnace_minecart_fuel_boundary_and_run();
    tnt_minecart_primes_on_a_powered_activator_rail_and_explodes_exactly_80_ticks_later / stock_tnt_minecart_primes_on_a_powered_activator_rail_and_explodes_exactly_80_ticks_later => tnt_minecart_activator_primes_and_explodes_at_80();
    powered_activator_rail_ejects_the_rider_and_flashes_50_damage_without_destroying / stock_powered_activator_rail_ejects_the_rider_and_flashes_50_damage_without_destroying => activator_rail_ejects_rider_and_marks_cart_hurt();
    empty_minecart_coasts_on_a_plain_rail_with_the_0_96_decay / stock_empty_minecart_coasts_on_a_plain_rail_with_the_0_96_decay => minecart_coasts_on_plain_rail_with_096_decay();
    rider_forward_input_pushes_a_stationary_cart_at_0_001_per_tick / stock_rider_forward_input_pushes_a_stationary_cart_at_0_001_per_tick => rider_forward_input_pushes_stationary_cart();
    detector_rail_presses_once_when_a_minecart_rolls_over / stock_detector_rail_presses_once_when_a_minecart_rolls_over => detector_rail_powers_when_minecart_rolls_over();
    hopper_minecart_sucks_a_nearby_item_entity / stock_hopper_minecart_sucks_a_nearby_item_entity => hopper_minecart_item_suck(false);
    hopper_minecart_stays_disabled_on_a_powered_activator_rail / stock_hopper_minecart_stays_disabled_on_a_powered_activator_rail => hopper_minecart_item_suck(true);
    dismounting_a_moving_minecart_keeps_moving / stock_dismounting_a_moving_minecart_keeps_moving => dismount_while_moving_minecart_keeps_moving();
}
