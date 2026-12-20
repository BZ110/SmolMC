//! Boats: the 26.3 boat-family pairing matrix, the underwater-ejection
//! boundary, the `VehicleEntity` damage/destroy path with its item drop, the
//! IN_AIR fall path (boats take no fall damage and do not break on landing),
//! and the mount/dismount/remount `SetPassengers` sequence including the
//! player `boardingCooldown` reset. Status: AWAITING INDEPENDENT VALIDATION.
//!
//! Stock-first slice — premise REFRESHED 2026-12-20 (OP-14B R4 residual):
//! the old "SmolMC cannot spawn any boat" claim is STALE. At base e68d68d
//! `replication/mobs.rs:215` maps `"oak_boat"` to `MobKind::OakBoat` (`:216`
//! maps `"minecart"`), `/summon` dispatches through `from_name`
//! (`commands/handlers.rs:1482`), and `/ride` is registered
//! (`commands/mod.rs:419`). Only `oak_boat` of the 22 hulls is rostered —
//! the other 21 stay absent (Ruling C), so the pairing-matrix row still
//! fails at its second hull. The rows now EXECUTE on SmolMC: each remaining
//! red is a genuine defect report (U2 ruling — no mask, no weakened
//! assertion); the stock witnesses carry the contracts.
//!
//! All paths below are relative to `unz/net/minecraft/`.

use super::edge_ride_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};

/// The 26.3 boat family as registered in `world/entity/EntityTypes.java`:
/// eleven `boat`-tag hulls (`data/minecraft/tags/entity_type/boat.json`:
/// oak, spruce, birch, jungle, acacia, cherry, dark_oak, pale_oak, mangrove,
/// bamboo_raft, poplar) plus the eleven container hulls
/// (`AbstractChestBoat` subclasses: ten `*_chest_boat` and `bamboo_chest_raft`).
const BOAT_VARIANTS: [&str; 22] = [
    "oak_boat",
    "spruce_boat",
    "birch_boat",
    "jungle_boat",
    "acacia_boat",
    "cherry_boat",
    "dark_oak_boat",
    "pale_oak_boat",
    "mangrove_boat",
    "bamboo_raft",
    "poplar_boat",
    "oak_chest_boat",
    "spruce_chest_boat",
    "birch_chest_boat",
    "jungle_chest_boat",
    "acacia_chest_boat",
    "cherry_chest_boat",
    "dark_oak_chest_boat",
    "pale_oak_chest_boat",
    "mangrove_chest_boat",
    "poplar_chest_boat",
    "bamboo_chest_raft",
];

/// VANILLA: `world/entity/EntityTypes.java` registers all 22 boat-family
///   types (`boatFactory`/`chestBoatFactory`/`raftFactory`/`chestRaftFactory`,
///   `sized(1.375F, 0.5625F).clientTrackingRange(10)`, builder-default
///   `updateInterval` 3); `server/commands/SummonCommand.java` →
///   `EntityType.create` → `Entity.load` applies `Rotation:[90,0]`
///   (`setYRot(90)`, `setXRot(0)`, `setYHeadRot(getYRot())`);
///   `server/level/ServerEntity.java` `sendPairingData` →
///   `Entity.getAddEntityPacket` → `ClientboundAddEntityPacket(entity,
///   serverEntity, 0)`: the `data` field is the constant 0 for boats, and the
///   position is `ServerEntity.getPositionBase()` (the spawn position).
///   `util/Mth.java` `packDegrees` = `(byte) floor(angle * 256.0F / 360.0F)`.
///   Fresh hulls carry only default synched data
///   (`VehicleEntity.defineSynchedData`: HURT 0, HURTDIR 1, DAMAGE 0.0;
///   `AbstractBoat.defineSynchedData`: paddles false, bubble 0), so pairing
///   sends no `SetEntityData` at all; container contents are not synched
///   (`world/entity/vehicle/ContainerEntity.java` has no wire path — the
///   inventory only travels when the menu opens).
/// PATH: `/summon` × 22 → AddEntity per hull.
/// EXPECT: every variant pairs with its registry type, exact spawn position,
///   zero velocity, `data` 0, packed rotation (64, 0, 0) and no metadata;
///   the id stays tracked.
/// WHY: registry ids come from `generated/ids.rs` (datagen of `EntityTypes`);
///   `packDegrees(90) = floor(64.0) = 64`, `packDegrees(0) = 0`; positions
///   are exact doubles on the wire. `head_yaw` is 0, not 64: the AddEntity
///   head-yaw field is `Mth.packDegrees(entity.getYHeadRot())`
///   (`network/protocol/game/ClientboundAddEntityPacket.java:41,53`), and the
///   base `Entity.getYHeadRot()` returns the constant `0.0F`
///   (`world/entity/Entity.java:3269-3271`) — boats/minecarts extend `Entity`,
///   not `LivingEntity`, so they never override it; the `Rotation:[90,0]` NBT
///   only reaches `setRot`→`setYRot`/`setXRot` (`Entity.java:493-496`), never
///   `yHeadRot`. The summon x/z are FRACTIONAL:
///   `commands/arguments/coordinates/Vec3Argument.vec3()` parses with
///   `centerCorrect = true`, and `WorldCoordinates.parseDouble` adds 0.5 to
///   an integral x/z (y is parsed with `false`), so an integral x would make
///   the server spawn at x+0.5 while the command echo suggests x.
/// DETECTS: a missing or mis-numbered boat registration, a wrong `data`
///   field, unsynched rotation, phantom pairing metadata (e.g. a container
///   inventory or a non-default HURTDIR paired), and untracked hulls.
/// LIMITS: flat-ground ON_LAND hulls; physics is out of scope here.
async fn boat_variant_pairing_matrix(b: &Backend) {
    let w = observer(b, "Dockhand", [0.5, 64.0, 0.5]).await;
    let mut ids: Vec<(String, i32)> = Vec::new();
    for (i, kind) in BOAT_VARIANTS.iter().enumerate() {
        let pos = [4.5 + 2.0 * i as f64, 64.0, 0.5];
        let id = summon(b, &w, kind, pos, "{Rotation:[90.0f,0.0f]}").await;
        ids.push((kind.to_string(), id));
    }
    b.tick(3).await;
    let ev = w.events_since(0);
    for (kind, id) in &ids {
        let idx = BOAT_VARIANTS.iter().position(|k| k == kind).unwrap();
        let want_pos = [4.5 + 2.0 * idx as f64, 64.0, 0.5];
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

/// VANILLA: `world/entity/vehicle/boat/AbstractBoat.java` `tick`: the status
///   UNDER_WATER/UNDER_FLOWING_WATER increments `outOfControlTicks` once per
///   tick (any other status resets it to 0), and
///   `!isClientSide && outOfControlTicks >= 60.0F` calls `ejectPassengers()`
///   → `Entity.stopRiding` → `LivingEntity.stopRiding` → `dismountVehicle`.
///   `server/level/ServerEntity.java` `sendChanges` sends
///   `ClientboundSetPassengersPacket` on the first sync after the passenger
///   list changes, and `server/level/ServerPlayer.java` `removeVehicle` sends
///   the SAME packet directly to the ejected player — so every eject produces
///   TWO empty `SetPassengers` packets (player-direct + vehicle-sync). The
///   `dismounts_underwater` tag check (`LivingEntity:452`) does NOT contain
///   boats, so the drowning path never auto-ejects a boat rider — only the
///   60-tick counter does. `server/commands/TeleportCommand.java` moves the
///   hull; the rider is carried by `positionRider`.
/// PATH: float a boat on a 2-deep pool and mount it (surface, status IN_WATER,
///   counter resets); observe 20 steps (negative control); then `/tp` it to
///   y 62.5 (fully submerged: the `isUnderwater` top-band scan hits the water)
///   and step until the eject.
/// EXPECT: the mount pairs TWO `SetPassengers(boat, [rider])` packets; the
///   surface hull never ejects its rider in 20 steps; the submerged hull ejects
///   (an empty `SetPassengers` pair) within 100 steps; the hull stays tracked.
/// WHY: `outOfControlTicks` counts 1..=60 over the submerged ticks and ejects
///   at 60. The EXACT harness step is NOT asserted: a ridden hull advances in
///   REAL TIME under `tick freeze` (players are never frozen — see the `join`
///   docs in `harness/stock.rs`), so the 60 submerged ticks land at a
///   wall-clock-dependent step (observed 9 in one run, 11 in another), and the
///   counter itself is not wire-observable. The surface-vs-submerged contrast
///   is the wire-observable contract: IN_WATER resets the counter (no eject),
///   UNDER_WATER counts it (eject at 60).
/// DETECTS: no underwater ejection, a surface hull that ejects (the counter not
///   resetting), a missing empty passenger pair, and a hull that loses tracking.
/// LIMITS: the rider keeps its eyes above water (no drowning inside the window);
///   the post-eject swim and the exact 60-tick step are not asserted.
async fn boat_underwater_ejection_when_submerged(b: &Backend) {
    let w = observer(b, "Diver", [0.5, 64.0, 0.5]).await;
    // Two-deep pool: water at y 62 and 63, x 3..7, z -1..1 (surface y 64).
    fill(b, &w, [3, 62, -1], [7, 63, 1], "water[level=0]").await;
    let boat = summon(b, &w, "oak_boat", [4.5, 63.5, 0.5], "{}").await;
    b.tick(2).await;
    let rider = w.entity();
    // Mount on the surface.
    let mount_mark = w.mark();
    w.send(out::interact(boat, 0, [0.0, 0.2, 0.0], false));
    b.until(&w, 10, "SetPassengers mounts the rider", |st| {
        set_passengers_events(&st.events[mount_mark..])
            .iter()
            .any(|(_, v, ps)| *v == boat && *ps == vec![rider])
    })
    .await;
    let mounts = set_passengers_events(&w.events_since(mount_mark));
    // Two packets per player mount: `ServerPlayer.startRiding` sends the
    // direct copy; the vehicle's `ServerEntity.sendChanges` sends the sync
    // copy (passenger list != lastPassengers).
    assert_eq!(
        mounts
            .iter()
            .filter(|(_, v, ps)| *v == boat && *ps == vec![rider])
            .count(),
        2,
        "exactly two mount SetPassengers (player-direct + vehicle-sync):\n{}",
        fmt_events(&w.events_since(mount_mark))
    );
    // Phase A (negative control): the hull floats on the surface (status
    //   IN_WATER), so `outOfControlTicks` resets every tick and the rider is
    //   never ejected. Observe longer than the submerged eject takes (~10
    //   steps) so the contrast is meaningful.
    let phase_a = w.mark();
    b.tick(20).await;
    let surf_eject = set_passengers_events(&w.events_since(phase_a))
        .iter()
        .any(|(_, v, p)| *v == boat && p.is_empty());
    assert!(
        !surf_eject,
        "a SURFACE boat (IN_WATER) must not eject its rider — the counter \
         resets while the hull is not submerged:\n{}",
        fmt_events(&w.events_since(phase_a))
    );
    // Phase B (positive): submerge the hull at y 62.5 (box 62.5..63.0625 in
    //   water). `outOfControlTicks` now counts UNDER_WATER ticks and
    //   `ejectPassengers` fires at 60. The exact step is NOT asserted (a ridden
    //   hull advances in real time under tick freeze); the eject must occur
    //   within the bound and be the doubled empty pair.
    tp_entity(
        b,
        &w,
        "@e[type=minecraft:oak_boat,limit=1]",
        [4.5, 62.5, 0.5],
    )
    .await;
    let phase_b = w.mark();
    let mut eject: Option<(u64, usize)> = None;
    for step in 1..=100usize {
        b.tick(1).await;
        if let Some((tick, _, _ps)) = set_passengers_events(&w.events_since(phase_b))
            .into_iter()
            .find(|(_, v, p)| *v == boat && p.is_empty())
        {
            eject = Some((tick, step));
            break;
        }
    }
    let (tick, step) = eject.unwrap_or_else(|| {
        panic!(
            "a SUBMERGED boat never ejected its rider within 100 steps:\n{}",
            quiet(&w.st().events)
        )
    });
    // The eject is the doubled empty pair (player-direct + vehicle-sync).
    let empties = set_passengers_events(&w.events_since(phase_b))
        .iter()
        .filter(|(_, v, p)| *v == boat && p.is_empty())
        .count();
    assert!(
        empties >= 2,
        "the eject must send the empty SetPassengers pair (got {empties} at \
         step {step}, tick {tick}):\n{}",
        quiet(&w.st().events)
    );
    assert!(
        w.st().entities.contains_key(&boat),
        "the hull stays tracked after ejecting its rider"
    );
    w.assert_healthy();
}

/// VANILLA: `world/entity/vehicle/VehicleEntity.java` `hurtServer`: every hit
///   sets `hurtDir = -hurtDir`, `hurtTime = 10`, `markHurt()` (→
///   `syncVelocity`, one `ClientboundSetEntityMotionPacket` of the current
///   motion) and `damage += damage * 10.0F`; the hull is destroyed only when
///   `getDamage() > 40.0F` (and the attacker is not a creative-mode player),
///   otherwise it survives. `AbstractBoat.tick`/`AbstractMinecart.tick`
///   decay `hurtTime` and `damage` by 1 per tick while positive, and
///   `ServerEntity.sendChanges` re-sends every dirty value each tick.
/// PATH: `/damage @e[type=minecraft:oak_boat,limit=1] 4.0` (exactly
///   `damageSources().generic()`, `server/commands/DamageCommand.java`).
/// EXPECT: one `SetEntityMotion(boat, [0,0,0])`; metadata `HURT`(8) = 10,
///   `HURT_DIR`(9) = -1 (its defined default is 1, so the flip is a change)
///   and `DAMAGE`(10) = 40.0, then a strict -1-per-tick decay of HURT and
///   DAMAGE; the boat survives (no RemoveEntities) and stays tracked.
/// WHY: 4.0 * 10.0F = 40.0 exactly and the gate is `> 40.0F`, so 4.0 damage
///   is the exact survival boundary; the first report is 40.0 or 39.0
///   depending on whether a tick decayed it before the sync.
/// DETECTS: a boat that breaks at 40, no hurt metadata, a wrong HURT_DIR
///   default, missing motion sync from `markHurt`, and a damaged hull that
///   never decays.
/// LIMITS: generic damage source; the decay window is 6 ticks.
async fn boat_damage_of_four_survives_and_decays(b: &Backend) {
    let w = observer(b, "Carpenter", [0.5, 64.0, 0.5]).await;
    let boat = summon(b, &w, "oak_boat", [4.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;
    let mark = w.mark();
    damage(b, &w, "@e[type=minecraft:oak_boat,limit=1]", 4.0).await;
    b.tick(6).await;
    let ev = w.events_since(mark);
    let hurts = meta_ints(&ev, boat, META_HURT);
    let dirs = meta_ints(&ev, boat, META_HURT_DIR);
    let damages = meta_floats(&ev, boat, META_DAMAGE);
    let motions: Vec<[f64; 3]> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityMotion { id, vel } if *id == boat => Some(*vel),
            _ => None,
        })
        .collect();
    assert_eq!(
        motions,
        vec![[0.0; 3]],
        "markHurt sends exactly one zero-motion sync:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        dirs.len(),
        1,
        "HURT_DIR (defined default 1) flips to -1 exactly once: {dirs:?}"
    );
    assert_eq!(dirs[0].1, -1, "the flipped hurt direction is -1");
    assert!(
        !hurts.is_empty() && (hurts[0].1 == 10 || hurts[0].1 == 9),
        "first HURT report is 10 or 9, got {hurts:?}"
    );
    assert!(
        hurts.windows(2).all(|w| w[0].1 - w[1].1 == 1),
        "HURT decays by 1: {hurts:?}"
    );
    assert!(
        !damages.is_empty() && (damages[0].1 == 40.0 || damages[0].1 == 39.0),
        "first DAMAGE report is 40.0 or 39.0, got {damages:?}"
    );
    assert!(
        damages
            .windows(2)
            .all(|w| (w[0].1 - w[1].1 - 1.0).abs() < 1e-6),
        "DAMAGE decays by 1.0: {damages:?}"
    );
    assert!(
        hurts.len() >= 4 && damages.len() >= 4,
        "decay reports:\n{hurts:?}\n{damages:?}"
    );
    assert!(
        removed_at(&ev, boat).is_none(),
        "4.0 generic damage (accumulated 40.0) must not destroy the boat"
    );
    assert!(
        w.st().entities.contains_key(&boat),
        "the boat stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: `VehicleEntity.hurtServer` destroys the hull when the accumulated
///   `damage > 40.0F`: `destroy(level, source)` → `kill` + (with the
///   `entity_drops` game rule true, the default) `spawnAtLocation(level,
///   itemStack)` of `getDropItem()` — for an `oak_boat` hull the
///   `boatFactory`-supplied `Items.OAK_BOAT` — at offset (0,0,0)
///   (`Entity.spawnAtLocation`), so the item entity pairs exactly at the
///   hull's position with `ItemEntity.DATA_ITEM` (index 8) as a non-default
///   value. With `entity_drops` false the hull is killed but nothing drops.
/// PATH: `/damage … 4.0` then `/damage … 0.5` in the same tick gap
///   (40.0 + 5.0 = 45.0 > 40.0), and a second run with
///   `/gamerule entity_drops false`.
/// EXPECT: with drops on: `RemoveEntities(boat)` and an `AddEntity(item)` at
///   the exact boat position whose DATA_ITEM is one `oak_boat`; with drops
///   off: the removal but no item AddEntity within 5 ticks.
/// WHY: 0.5 * 10.0F = 5.0 exactly; the item position is exact because the
///   drop offset is zero; the item's 40-tick pickup delay keeps the watcher
///   from collecting it inside the window.
/// DETECTS: a hull that survives 45 accumulated damage, a missing item drop,
///   a wrong drop item, a dropped stack with the wrong count, and a drop
///   that ignores the `entity_drops` rule.
/// LIMITS: generic damage source; survival difficulty is irrelevant here.
async fn boat_damage_above_four_destroys_and_drops(b: &Backend, drops: bool) {
    let w = observer(b, "Salvager", [0.5, 64.0, 0.5]).await;
    if !drops {
        cmd(
            b,
            &w,
            "gamerule entity_drops false",
            "is now set to false",
            "commands.gamerule.set[entity_drops,false]",
        )
        .await;
    }
    let pos = [4.5, 64.0, 0.5];
    let boat = summon(b, &w, "oak_boat", pos, "{}").await;
    b.tick(2).await;
    let mark = w.mark();
    damage(b, &w, "@e[type=minecraft:oak_boat,limit=1]", 4.0).await;
    damage(b, &w, "@e[type=minecraft:oak_boat,limit=1]", 0.5).await;
    b.until(&w, 5, "RemoveEntities for the broken boat", |st| {
        removed_at(&st.events[mark..], boat).is_some()
    })
    .await;
    let ev = w.events_since(mark);
    let items = adds_of(&ev, "item");
    if drops {
        let item = items
            .first()
            .unwrap_or_else(|| panic!("no item AddEntity after the break:\n{}", fmt_events(&ev)));
        assert_eq!(item.2, pos, "the drop pairs exactly at the hull position");
        let id = item.1;
        b.tick(1).await;
        let stacks = meta_values(&w.events_since(mark), id, META_ITEM);
        let (tick, value) = stacks.first().unwrap_or_else(|| {
            panic!("the dropped item must sync DATA_ITEM:\n{}", fmt_events(&ev))
        });
        let MetaValue::Stack(stack) = value else {
            panic!("DATA_ITEM must be a stack, got {value:?} at tick {tick}");
        };
        assert_eq!(stack.name(), "oak_boat", "the drop is the oak_boat item");
        assert_eq!(stack.count, 1, "one boat item drops");
    } else {
        b.tick(5).await;
        let ev2 = w.events_since(mark);
        assert!(
            adds_of(&ev2, "item").is_empty(),
            "entity_drops false must suppress the drop:\n{}",
            fmt_events(&ev2)
        );
    }
    assert!(
        !w.st().entities.contains_key(&boat),
        "the broken boat is untracked"
    );
    w.assert_healthy();
}

/// VANILLA: `AbstractBoat.floatBoat` IN_AIR branch: `x/z × 0.9`, `y +=
///   -getDefaultGravity()` = -0.04 per tick before `move`
///   (`AbstractBoat.getDefaultGravity` 0.04, `getAirDrag` 1.0); a landing
///   `move` clips y to the ground and zeroes the vertical motion; the
///   `checkFallDamage` override only records `lastYd`/resets the distance —
///   boats are not `LivingEntity`s, take no fall damage and never break on
///   landing (`VehicleEntity` has no fall path).
/// PATH: `/summon minecraft:oak_boat 8.5 70.0 0.5` (a 6-block drop onto the
///   flat ground), observed for 30 ticks.
/// EXPECT: the hull's y follows `y_k = 70 - 0.02·k·(k+1)` clipped at 64.0,
///   landing on tick 17 (`0.02·17·18 = 6.12 ≥ 6`), motion follows
///   `(0, -0.04·k, 0)` until the landing tick and then stops; the hull
///   survives with no metadata change and stays tracked.
/// WHY: the fall is pure double arithmetic (0.9/0.04 have exact float
///   representations for the zero x/z case); wire position error ≤ 1/8192
///   (VecDeltaCodec), motion error ≤ scale/32766 (LpVec3).
/// DETECTS: living-style 0.08 gravity or 0.98 drag on boats, fall damage or
///   breakage on landing (vanilla has neither), a hull that keeps falling,
///   and x/z drift.
/// LIMITS: no water in the drop column; the post-landing ON_LAND rest is
///   asserted only by the constant y.
async fn boat_falls_unharmed_and_lands_at_ground(b: &Backend) {
    let w = observer(b, "Stevedore", [0.5, 64.0, 0.5]).await;
    let boat = summon(b, &w, "oak_boat", [8.5, 70.0, 0.5], "{}").await;
    b.tick(30).await;
    let ev = w.events_since(0);
    let reports = track(&ev, boat);
    let (ys, landed) = boat_air_fall(70.0, 64.0, 30);
    assert_eq!(landed, Some(17), "test design: the ported landing tick");
    let matched = assert_axis_on_path("boat fall y", &reports, &ys, 1, &ev);
    assert!(
        matched.len() >= 4,
        "at least four fall reports expected, got {}: {:?}",
        matched.len(),
        reports
            .iter()
            .map(|r| (r.tick, r.pos[1]))
            .collect::<Vec<_>>()
    );
    // Motion: (0, -0.04k, 0) until the landing tick, then it stops being sent.
    let mut motion_path: Vec<[f64; 3]> = Vec::new();
    for k in 0..=30usize {
        motion_path.push(if k < 17 {
            [0.0, -0.04 * k as f64, 0.0]
        } else {
            [0.0, 0.0, 0.0]
        });
    }
    let motions = assert_motion_on_path("boat fall motion", &ev, boat, &motion_path);
    assert!(motions.len() >= 4, "motion reports: {motions:?}");
    // Survival: no removal, no metadata change, still tracked.
    assert_eq!(removed_at(&ev, boat), None, "boats do not break on landing");
    let meta: Vec<_> = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::EntityData { id, .. } if id == boat))
        .collect();
    assert!(
        meta.is_empty(),
        "a landing boat takes no damage metadata:\n{}",
        fmt_refs(meta.as_slice())
    );
    assert!(
        w.st().entities.contains_key(&boat),
        "the hull stays tracked"
    );
    assert!(
        (w.st().entities[&boat].pos[1] - 64.0).abs() <= POS_TOL,
        "rests at ground"
    );
    w.assert_healthy();
}

/// VANILLA: `AbstractBoat.interact` mounts a non-sneaking player
///   (`player.startRiding`); `server/network/ServerGamePacketListenerImpl.java`
///   `handlePlayerInput` stores the shift flag and `Player.rideTick`
///   (`wantsToStopRiding` = shift) calls `stopRiding` on the next player tick;
///   `Entity.removePassenger` sets `boardingCooldown = 60`, but
///   `Player.removeVehicle` resets it to 0, so a player may re-mount at once
///   (`Entity.canRide`: `!isShiftKeyDown && boardingCooldown <= 0`);
///   `AbstractBoat.interact` refuses while `isSecondaryUseActive`.
///   `ServerEntity.sendChanges` sends one `SetPassengers` per passenger-list
///   change, and `ServerPlayer.startRiding`/`removeVehicle` send the SAME
///   packet directly to the player — every change therefore appears exactly
///   twice (player-direct + vehicle-sync); an empty boat never sends one
///   before the first mount (its `lastPassengers` starts empty).
/// PATH: interact → shift PlayerInput → unshift PlayerInput + interact.
/// EXPECT: exactly six `SetPassengers(boat, …)` events in the whole run, in
///   the order `[rider]`, `[rider]`, `[]`, `[]`, `[rider]`, `[rider]` (each
///   state change doubled), each within 10 ticks of its trigger.
/// WHY: the immediate third mount is only legal because the player cooldown
///   reset zeroes the 60-tick `boardingCooldown`; a mob rider would still be
///   in cooldown.
/// DETECTS: a missing mount/dismount packet, a duplicate resend storm, a
///   re-mount blocked by an unreset player cooldown, and mounting while
///   sneaking.
/// LIMITS: the boat sits stationary ON_LAND; the dismount teleport target is
///   not asserted (side-dependent).
async fn boat_mount_shift_dismount_and_immediate_remount(b: &Backend) {
    let w = observer(b, "Boatman", [1.5, 64.0, 0.5]).await;
    let boat = summon(b, &w, "oak_boat", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;
    let rider = w.entity();
    // No SetPassengers before the first mount (the empty boat never pairs one).
    assert!(
        set_passengers_events(&w.st().events)
            .iter()
            .all(|(_, v, _)| *v != boat),
        "an empty boat must not emit SetPassengers before mounting"
    );
    w.send(out::interact(boat, 0, [0.0, 0.2, 0.0], false));
    b.until(&w, 10, "mount SetPassengers", |st| {
        set_passengers_events(&st.events)
            .iter()
            .any(|(_, v, ps)| *v == boat && *ps == vec![rider])
    })
    .await;
    w.send_all(vec![out::player_input(0x20), out::client_tick_end()]);
    b.until(&w, 10, "dismount SetPassengers", |st| {
        set_passengers_events(&st.events)
            .iter()
            .any(|(_, v, ps)| *v == boat && ps.is_empty())
    })
    .await;
    w.send_all(vec![
        out::player_input(0),
        out::interact(boat, 0, [0.0, 0.2, 0.0], false),
        out::client_tick_end(),
    ]);
    b.until(&w, 10, "remount SetPassengers", |st| {
        set_passengers_events(&st.events)
            .iter()
            .rev()
            .any(|(_, v, ps)| *v == boat && *ps == vec![rider])
    })
    .await;
    b.tick(2).await;
    let all = set_passengers_events(&w.events_since(0));
    let boat_events: Vec<(u64, Vec<i32>)> = all
        .into_iter()
        .filter(|(_, v, _)| *v == boat)
        .map(|(t, _, ps)| (t, ps))
        .collect();
    assert_eq!(
        boat_events
            .iter()
            .map(|(_, ps)| ps.clone())
            .collect::<Vec<_>>(),
        vec![
            vec![rider],
            vec![rider],
            vec![],
            vec![],
            vec![rider],
            vec![rider],
        ],
        "exactly mount → dismount → remount, each doubled (player-direct + \
         vehicle-sync):\n{boat_events:?}"
    );
    w.assert_healthy();
}

/// VANILLA: `server/commands/RideCommand.java` `mount`: `/ride <target>
///   mount <vehicle>` → `target.startRiding(vehicle, true, true)` (forced, so
///   the 60-tick `boardingCooldown` and the shift gate do not apply), success
///   feedback `commands.ride.mount.success` = "%s started riding %s"; the
///   `SetPassengers` follows from `ServerEntity.sendChanges`.
/// PATH: `/ride <observer> mount @e[type=minecraft:oak_boat,limit=1]` from
///   the console (stock) / as the operator (SmolMC).
/// EXPECT: one `SetPassengers(boat, [observer])` within 10 ticks; the mount
///   happened without any interact packet.
/// WHY: `startRiding(force = true)` bypasses `canRide`/`canAddPassenger`
///   checks other than the loop/capacity gates, which a fresh empty boat
///   passes.
/// DETECTS: a missing `/ride` handler (registered at `commands/mod.rs:419`), a mount that never
///   reaches the wire, and a forced mount that is silently refused.
/// LIMITS: one boat, one rider; error paths (`already_riding`, players as
///   vehicles) are owned by the `/ride` coverage in `entities/edge_sync`.
async fn ride_command_mounts_player_into_boat(b: &Backend) {
    let w = observer(b, "Rider", [1.5, 64.0, 0.5]).await;
    let boat = summon(b, &w, "oak_boat", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;
    let rider = w.entity();
    let mark = w.mark();
    let command = "ride Rider mount @e[type=minecraft:oak_boat,limit=1]";
    match b {
        Backend::Stock(s) => {
            s.run(command, "started riding").await;
            s.quiet().await;
        }
        Backend::SmolMc(s) => {
            s.command_feedback(&w, command, "commands.ride.mount.success", 10)
                .await;
        }
    }
    b.until(&w, 10, "SetPassengers from /ride mount", |st| {
        set_passengers_events(&st.events[mark..])
            .iter()
            .any(|(_, v, ps)| *v == boat && *ps == vec![rider])
    })
    .await;
    assert!(
        w.st().entities.contains_key(&boat),
        "the boat stays tracked while ridden"
    );
    w.assert_healthy();
}

dual! {
    boat_variant_pairing_matrix_covers_all_22_registered_hulls / stock_boat_variant_pairing_matrix_covers_all_22_registered_hulls => boat_variant_pairing_matrix();
    boat_underwater_rider_is_ejected_when_submerged / stock_boat_underwater_rider_is_ejected_when_submerged => boat_underwater_ejection_when_submerged();
    boat_damage_of_four_accumulates_40_and_survives_with_decay / stock_boat_damage_of_four_accumulates_40_and_survives_with_decay => boat_damage_of_four_survives_and_decays();
    boat_damage_above_four_destroys_and_drops_the_hull_item / stock_boat_damage_above_four_destroys_and_drops_the_hull_item => boat_damage_above_four_destroys_and_drops(true);
    boat_broken_with_entity_drops_off_drops_nothing / stock_boat_broken_with_entity_drops_off_drops_nothing => boat_damage_above_four_destroys_and_drops(false);
    boat_falls_unharmed_on_the_0_04_air_path_and_lands_at_64 / stock_boat_falls_unharmed_on_the_0_04_air_path_and_lands_at_64 => boat_falls_unharmed_and_lands_at_ground();
    boat_mount_shift_dismount_and_immediate_player_remount / stock_boat_mount_shift_dismount_and_immediate_player_remount => boat_mount_shift_dismount_and_immediate_remount();
    ride_command_force_mounts_a_player_into_a_boat / stock_ride_command_force_mounts_a_player_into_a_boat => ride_command_mounts_player_into_boat();
}
