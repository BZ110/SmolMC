//! Non-player entity movement physics and tracker sync, end to end
//! (`edge_phys` slice). Status: AWAITING INDEPENDENT VALIDATION.
//!
//! Every scenario runs on SmolMC and, as an `#[ignore]`d witness, on stock
//! vanilla 26.3. Expectations come from `unz/net/minecraft/` only; the
//! physics ports in `edge_phys_support` transcribe the cited methods.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/LivingEntity.java` `aiStep`, `travel`, `travelInAir`,
//!   `getEffectiveGravity`, `checkFallDamage` (calls
//!   `updateFluidInteraction` first when not yet in water),
//!   `causeFallDamage`, `calculateFallDamage`, `knockback`,
//!   `dealDefaultKnockback`.
//! - `world/entity/Entity.java` `move`, `checkFallDamage`,
//!   `updateFluidInteraction` (water resets `fallDistance`), `teleport` /
//!   `teleportSameDimension` / `sendTeleportTransitionToPlayers`
//!   (`ClientboundTeleportEntityPacket` only for types without an update
//!   interval or with `MoveSimulationType.SERVER_AND_CLIENT`).
//! - `world/entity/item/{ItemEntity,PrimedTnt,FallingBlockEntity}.java`
//!   `tick`, `getMoveSimulationType` (SERVER_AND_CLIENT).
//! - `server/level/ServerEntity.java` `sendChanges` (gate: `needsSync ||
//!   updateInterval.test(tickCount) || entityData.isDirty()`; relative move
//!   unless the delta exceeds a short (`VecDeltaCodec.isDeltaTooBig`), the
//!   on-ground flag changed, `getRequiresPrecisePosition`, or 400 ticks
//!   passed), `server/level/ChunkMap.java` (`UpdateInterval.periodic(
//!   EntityType.updateInterval)`), `world/entity/EntityTypes.java`
//!   (cow default interval 3, item 20, falling_block 20, tnt 10).
//! - `server/commands/TeleportCommand.java` `performTeleport`
//!   (`setOnGround(true)`, y motion zeroed).
use super::edge_phys_support::*;
use crate::vanilla_likeness::combat::formulas::{DEFAULT_KNOCKBACK, knockback, lp_vec3_roundtrip};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};

/// NBT for a summoned mob that must not run AI (`Mob.isEffectiveAi` false:
/// no `travel`, no gravity, no goals), standing on the ground.
const STILL: &str = "{NoAI:1b,OnGround:1b,PersistenceRequired:1b}";
/// NBT for a summoned mob with AI (falls under gravity).
const ACTIVE: &str = "{PersistenceRequired:1b}";

// ------------------------------------------------------- living free fall

/// VANILLA: LivingEntity.aiStep / travelInAir (module docs): each tick the
///   mob first moves by its motion, then `y = (y - 0.08) * 0.98F`
///   (`Attributes.GRAVITY` 0.08, `computeModifiedFriction(0.98F, 1.0)`);
///   a motion with `|y| < 0.003` is zeroed first, so the first tick does not
///   move. A cow summoned at rest at y = 76 above the grass (top 64).
/// EXPECT: every relative move / position sync the observer receives while
///   the cow is airborne places it exactly on `living_fall(76, 64)` (within
///   the 1/8192 VecDeltaCodec rounding), in order; at least 3 such reports;
///   the last report rests at y = 64.0 with on_ground.
/// WHY: the cow's goals only steer horizontally while airborne; the ported
///   path is the server's own sequence of feet heights.
/// DETECTS: wrong living gravity (e.g. 0.04) or drag, gravity applied before
///   the move (item order), no `|y| < 0.003` zeroing, a floating mob.
async fn cow_fall_path(b: &Backend) {
    let w = watcher(b).await;
    let mark = w.mark();
    let id = summon(b, &w, "cow", [SITE_X, 76.0, SITE_Z], ACTIVE).await;
    b.tick_bulk(60).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let reports = track(&ev, id);
    let (path, _, _) = living_fall(76.0, GROUND, false);
    let matched = assert_on_path("cow free fall", &reports, &path, GROUND, &ev);
    assert!(
        matched.len() >= 3,
        "cow free fall: expected at least 3 airborne position reports, got {matched:?}:\n{}",
        quiet(&ev)
    );
    let last = reports.last().copied().expect("cow reports");
    assert!(
        (last.pos[1] - GROUND).abs() <= POS_TOL && last.on_ground,
        "cow must rest on the grass (y 64.0, on_ground): last report {last:?}"
    );
    w.assert_healthy();
}

/// VANILLA: Entity.checkFallDamage accumulates `-(float) ya`;
///   LivingEntity.calculateFallDamage = `floor(fallDistance + 1.0E-6 - 3.0)`;
///   `fall_damage_immune` entity tag (iron_golem) → 0. Mob summoned at rest
///   `h` blocks above the grass, AI on (NoAI mobs never move).
/// EXPECT: cow: 3.9 blocks → no `fall` DamageEvent and no health change
///   within 60 ticks; 4.0 → exactly one `fall` DamageEvent and health 9.0;
///   12 → one `fall` DamageEvent and health 1.0 (10 − 9). Iron golem from
///   12 blocks: no `fall` DamageEvent, health stays 100.
/// WHY: the expected damage is `living_fall_damage` of the ported fall
///   distance (float sums of the per-tick moves).
/// DETECTS: mobs without fall damage, an off-by-one around the 3-block safe
///   distance (`>` vs `>=`, missing 1e-6), fall damage on immune types.
async fn fall_damage(b: &Backend, kind: &str, h: f64, max_health: f32) {
    let w = watcher(b).await;
    let mark = w.mark();
    let id = summon(b, &w, kind, [SITE_X, GROUND + h, SITE_Z], ACTIVE).await;
    b.tick_bulk(60).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let (_, _, fd) = living_fall(GROUND + h, GROUND, false);
    let dmg = if kind == "iron_golem" {
        0
    } else {
        living_fall_damage(fd)
    };
    let falls = hit_ticks(&w, &ev, id, "fall");
    let hs: Vec<f32> = healths(&ev, id).iter().map(|h| h.1).collect();
    if dmg > 0 {
        assert_eq!(
            falls.len(),
            1,
            "{kind} falling {h} blocks (fall distance {fd}): one `fall` DamageEvent expected:\n{}",
            quiet(&ev)
        );
        assert_eq!(
            hs.last().copied(),
            Some(max_health - dmg as f32),
            "{kind} falling {h} blocks: health after {dmg} fall damage (health values {hs:?})"
        );
    } else {
        assert!(
            falls.is_empty(),
            "{kind} falling {h} blocks (fall distance {fd}) must take no fall damage: {falls:?}:\n{}",
            quiet(&ev)
        );
        assert!(
            hs.iter().all(|v| *v == max_health),
            "{kind} falling {h} blocks: health must stay {max_health}, got {hs:?}"
        );
    }
    w.assert_healthy();
}
async fn cow_falls_3_9(b: &Backend) {
    fall_damage(b, "cow", 3.9, 10.0).await;
}
async fn cow_falls_4_0(b: &Backend) {
    fall_damage(b, "cow", 4.0, 10.0).await;
}
async fn cow_falls_12(b: &Backend) {
    fall_damage(b, "cow", 12.0, 10.0).await;
}
async fn golem_falls_12(b: &Backend) {
    fall_damage(b, "iron_golem", 12.0, 100.0).await;
}

/// VANILLA: LivingEntity.checkFallDamage runs `updateFluidInteraction`
///   before accumulating when not yet in water; Entity.updateFluidInteraction
///   resets `fallDistance` while in water, and `Entity.checkFallDamage` only
///   accumulates while `!isInWater()`. A one-deep water pit at (6, 63, 3);
///   a cow summoned at rest at y = 75 (12 blocks above the pit floor).
/// EXPECT: no `fall` DamageEvent and no health change within 80 ticks.
/// DETECTS: fall distance not reset by water, damage computed from the
///   drop height regardless of the landing medium.
async fn cow_falls_into_water(b: &Backend) {
    let w = watcher(b).await;
    setblock(b, &w, [SITE[0], 63, SITE[2]], "water").await;
    b.tick_bulk(1).await;
    let mark = w.mark();
    let id = summon(b, &w, "cow", [SITE_X, 75.0, SITE_Z], ACTIVE).await;
    b.tick_bulk(80).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let falls = hit_ticks(&w, &ev, id, "fall");
    assert!(
        falls.is_empty(),
        "a 12-block fall into water must not hurt: {falls:?}:\n{}",
        quiet(&ev)
    );
    let hs: Vec<f32> = healths(&ev, id).iter().map(|h| h.1).collect();
    assert!(
        hs.iter().all(|v| *v == 10.0),
        "cow health must stay 10 after landing in water: {hs:?}"
    );
    w.assert_healthy();
}

/// VANILLA: LivingEntity.getEffectiveGravity → `min(0.08, 0.01)` while
///   `deltaMovement.y <= 0` under SLOW_FALLING; LivingEntity.aiStep resets
///   `fallDistance` every tick under SLOW_FALLING. Cow summoned at y = 76
///   with `active_effects:[{id:"minecraft:slow_falling",duration:1200}]`
///   (`MobEffectInstance.CODEC`).
/// EXPECT: every airborne report lies on `living_fall(76, 64, slow)`; at
///   least 3 reports; no `fall` DamageEvent and health 10 throughout.
/// DETECTS: slow falling ignored for mobs, gravity 0.01 applied while
///   rising, fall damage despite slow falling.
async fn cow_slow_falling(b: &Backend) {
    let w = watcher(b).await;
    let mark = w.mark();
    let id = summon(
        b,
        &w,
        "cow",
        [SITE_X, 76.0, SITE_Z],
        "{PersistenceRequired:1b,active_effects:[{id:\"minecraft:slow_falling\",duration:1200}]}",
    )
    .await;
    b.tick_bulk(120).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let reports = track(&ev, id);
    let (path, land, _) = living_fall(76.0, GROUND, true);
    let matched = assert_on_path("slow-falling cow", &reports, &path, GROUND, &ev);
    assert!(
        matched.len() >= 3,
        "slow-falling cow (lands after {land} ticks): expected at least 3 airborne reports, got {matched:?}:\n{}",
        quiet(&ev)
    );
    assert!(
        hit_ticks(&w, &ev, id, "fall").is_empty(),
        "slow falling must prevent fall damage:\n{}",
        quiet(&ev)
    );
    w.assert_healthy();
}

// ------------------------------------------------------------ item entity

/// VANILLA: ItemEntity.tick: `applyGravity` (0.04) before `move`, then
///   `y × 0.98F` (`Entity.getAirDrag`). `/summon minecraft:item 6.5 150 3.5
///   {Item:{id:"minecraft:stone",count:1}}` (`ItemEntity.readAdditionalSaveData`
///   "Item"), motion zero.
/// EXPECT: every airborne report lies on `drag_fall(150, 64)`; at least 2;
///   the item comes to rest at y = 64.0 with on_ground.
/// DETECTS: items using living gravity (0.08) or the living order (move
///   before gravity), floating or non-dragged items.
async fn item_fall_path(b: &Backend) {
    let w = watcher(b).await;
    let mark = w.mark();
    let id = summon(
        b,
        &w,
        "item",
        [SITE_X, 150.0, SITE_Z],
        "{Item:{id:\"minecraft:stone\",count:1}}",
    )
    .await;
    b.tick_bulk(140).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let reports = track(&ev, id);
    let (path, land, _) = drag_fall(150.0, GROUND);
    let matched = assert_on_path("falling item", &reports, &path, GROUND, &ev);
    assert!(
        matched.len() >= 2,
        "falling item (lands after {land} ticks): expected at least 2 airborne reports, got {matched:?}:\n{}",
        quiet(&ev)
    );
    let last = reports.last().copied().expect("item reports");
    assert!(
        (last.pos[1] - GROUND).abs() <= POS_TOL && last.on_ground,
        "item must rest on the grass: last report {last:?}"
    );
    w.assert_healthy();
}

/// VANILLA: ItemEntity.tick: while in water with fluid height > 0.1,
///   `setUnderwaterMovement` replaces gravity (`y += 5.0E-4F` while
///   `y < 0.06F`), then `move`, then `× 0.98F`; `needsSync |=
///   updateFluidInteraction()` (true in any fluid), so ServerEntity.sendChanges
///   passes its gate every tick. A 3-deep water pit (6, 61..63, 3) over the
///   bedrock (top 61); an item summoned at rest at y = 61.
/// EXPECT: every report below y 63.5 lies on `item_rise(61, ...)`; within the
///   first contiguous 20-tick run the observer receives 19..=21
///   SetEntityMotion packets for the item: the gate passes every tick and
///   each tick's motion change (≥ 0.0005·0.98^20, squared > 1e-7) is sent.
///   Relative moves are fewer: a move is only sent once the position changed
///   by ≥ sqrt(7.62939453125E-6) (`TOLERANCE_LEVEL_POSITION`).
/// DETECTS: items sinking or ignoring buoyancy, wrong buoyancy constant,
///   items in water synced only on the 20-tick interval.
/// LIMITS: the item's x/z stay constant, so only y is compared.
async fn item_rises_in_water(b: &Backend) {
    let w = watcher(b).await;
    fill(
        b,
        &w,
        [SITE[0], 61, SITE[2]],
        [SITE[0], 63, SITE[2]],
        "water",
    )
    .await;
    b.tick_bulk(1).await;
    let mark = w.mark();
    let id = summon(
        b,
        &w,
        "item",
        [SITE_X, 61.0, SITE_Z],
        "{Item:{id:\"minecraft:stone\",count:1}}",
    )
    .await;
    b.tick_bulk(20).await;
    b.quiet().await;
    let ev20 = w.events_since(mark);
    let motions20 = ev20
        .iter()
        .filter(|e| matches!(e.pkt, Cb::EntityMotion { id: i, .. } if i == id))
        .count();
    b.tick_bulk(40).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let reports: Vec<Report> = track(&ev, id)
        .into_iter()
        .filter(|r| r.pos[1] < 63.5)
        .collect();
    let path = item_rise(61.0, 80);
    // Rising: the path is increasing, so `floor_y` below everything.
    let matched = assert_on_path("rising item", &reports, &path, 60.0, &ev);
    assert!(
        matched.len() >= 5,
        "rising item: expected at least 5 submerged reports, got {matched:?}:\n{}",
        quiet(&ev)
    );
    assert!(
        (19..=21).contains(&motions20),
        "an item in water syncs every tick: {motions20} SetEntityMotion in 20 ticks:\n{}",
        quiet(&ev20)
    );
    w.assert_healthy();
}

// ------------------------------------------------------- tracker intervals

/// VANILLA: ServerEntity.sendChanges (module docs): position packets only
///   when `updateInterval.test(tickCount)` (or `needsSync` / dirty entity
///   data) and the position changed by ≥ 7.6e-6. EntityTypes: cow interval 3,
///   item 20, falling_block 20, tnt 10; PrimedTnt.tick sets the fuse every
///   tick, so its entity data is dirty each tick and the gate passes every
///   tick. Each entity falls from high above the ground for the whole window
///   of `n` contiguous ticks (one `tick step n` on stock, so no frozen tick
///   interleaves).
/// EXPECT: position-changing reports during the window: cow 9..=11 (n 30,
///   moving calls 28, interval 3); item 1..=3 (n 40, moving calls 39,
///   interval 20); falling block 1..=3 (n 40 from the /setblock; created 2
///   ticks in, moving calls 37); tnt 29..=30 (n 30, moving calls 29, every
///   tick).
/// WHY: the window holds `c` sendChanges calls after the first move; the
///   interval test passes `floor(c/I)` or `ceil(c/I)` times (its phase is
///   unknown), plus at most one trailing report after the window.
/// DETECTS: every-tick position spam for interval types, a wrong interval,
///   TNT synced only every 10 ticks despite its dirty fuse.
async fn interval(b: &Backend, kind: &str, n: u64, calls: u64, every: u64) {
    let w = watcher(b).await;
    let mark = w.mark();
    let id = match kind {
        "falling_block" => {
            setblock(b, &w, [SITE[0], 300, SITE[2]], "sand").await;
            0
        }
        "item" => {
            summon(
                b,
                &w,
                "item",
                [SITE_X, 300.0, SITE_Z],
                "{Item:{id:\"minecraft:stone\",count:1}}",
            )
            .await
        }
        "tnt" => summon(b, &w, "tnt", [SITE_X, 300.0, SITE_Z], "{fuse:200s}").await,
        _ => summon(b, &w, kind, [SITE_X, 300.0, SITE_Z], ACTIVE).await,
    };
    b.tick_bulk(n).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let id = if kind == "falling_block" {
        adds_of(&ev, "falling_block")
            .first()
            .map(|a| a.1)
            .unwrap_or_else(|| panic!("PRECONDITION: no falling_block AddEntity:\n{}", quiet(&ev)))
    } else {
        id
    };
    let reports = track(&ev, id);
    assert!(
        reports.iter().all(|r| r.pos[1] > 100.0),
        "PRECONDITION: {kind} still airborne for the whole window: {reports:?}"
    );
    let moved = reports
        .iter()
        .filter(|r| r.via != Via::Add && r.moved)
        .count() as u64;
    let lo = calls / every;
    let hi = calls.div_ceil(every) + 1;
    assert!(
        (lo..=hi).contains(&moved),
        "{kind}: {moved} position reports in {n} contiguous ticks; vanilla sends {lo}..={hi} \
         (interval {every}, {calls} moving sendChanges calls):\n{}",
        quiet(&ev)
    );
    w.assert_healthy();
}
async fn interval_cow(b: &Backend) {
    interval(b, "cow", 30, 28, 3).await;
}
async fn interval_item(b: &Backend) {
    interval(b, "item", 40, 39, 20).await;
}
async fn interval_falling_block(b: &Backend) {
    interval(b, "falling_block", 40, 37, 20).await;
}
async fn interval_tnt(b: &Backend) {
    interval(b, "tnt", 30, 29, 1).await;
}

// -------------------------------------------------- knockback resistance

/// VANILLA: LivingEntity.dealDefaultKnockback → `knockback(0.4000000059604645,
///   attacker.x - x, attacker.z - z)`; `knockback`: power × (1 −
///   KNOCKBACK_RESISTANCE); power ≤ 0 → nothing (no `needsSync`); otherwise
///   motion = (old/2 − dir·power, onGround ? min(0.4, old.y/2 + power) :
///   old.y, ...) and `needsSync`, so the next ServerEntity.sendChanges sends
///   SetEntityMotion. Native resistances (`createAttributes`): cow 0,
///   hoglin 0.6000000238418579, ravager 0.75, iron_golem 1.0. The mob stands
///   still (`NoAI`, `OnGround:1b`, motion 0) at (2.5, 64, 0.5); the creative
///   observer at (0.5, 64, 0.5) punches it once.
/// EXPECT: the first SetEntityMotion for the mob equals the LpVec3 round trip
///   of `knockback((0,0,0), 0.4000000059604645, -2, 0, resistance, true)`;
///   for the iron golem that is (0, 0, 0): knockback adds nothing, but
///   `LivingEntity.hurtServer` → `markHurt` (`syncVelocity`) still makes
///   `sendChanges` send the unchanged motion.
/// DETECTS: knockback resistance ignored for mobs, resistance applied to the
///   vertical part wrongly, motion sent for a fully resistant mob.
async fn kb_resist(b: &Backend, kind: &str, resistance: f64) {
    let w = watcher(b).await;
    let id = summon(b, &w, kind, [2.5, 64.0, 0.5], STILL).await;
    b.tick_bulk(2).await;
    let mark = w.mark();
    w.send_all(vec![out::attack(id), out::client_tick_end()]);
    b.quiet().await;
    b.tick_bulk(5).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    assert!(
        !hits(&w, &ev, id).is_empty(),
        "PRECONDITION: the punch on the {kind} lands (DamageEvent):\n{}",
        quiet(&ev)
    );
    let motions: Vec<[f64; 3]> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityMotion { id: i, vel } if i == id => Some(vel),
            _ => None,
        })
        .collect();
    // `knockback` returns the unchanged (zero) motion at full resistance; the
    // hurt still calls `markHurt` (`syncVelocity`), so a SetEntityMotion with
    // that motion is sent anyway.
    let want = lp_vec3_roundtrip(knockback(
        [0.0; 3],
        DEFAULT_KNOCKBACK,
        0.5 - 2.5,
        0.0,
        resistance,
        true,
    ));
    assert_eq!(
        motions.first().copied(),
        Some(want),
        "{kind} (knockback resistance {resistance}) motion after a punch:\n{}",
        quiet(&ev)
    );
    w.assert_healthy();
}
async fn kb_cow(b: &Backend) {
    kb_resist(b, "cow", 0.0).await;
}
async fn kb_hoglin(b: &Backend) {
    kb_resist(b, "hoglin", 0.6000000238418579).await;
}
async fn kb_ravager(b: &Backend) {
    kb_resist(b, "ravager", 0.75).await;
}
async fn kb_iron_golem(b: &Backend) {
    kb_resist(b, "iron_golem", 1.0).await;
}

// ------------------------------------------------------- teleport syncing

/// VANILLA: TeleportCommand.performTeleport → Entity.teleportSameDimension:
///   `sendTeleportTransitionToPlayers` sends ClientboundTeleportEntityPacket
///   only when `!type.hasUpdateInterval() || getMoveSimulationType() ==
///   SERVER_AND_CLIENT` (PrimedTnt yes, a cow no). A cow is then synced by
///   ServerEntity.sendChanges: a relative move while every delta component
///   `encode(new) − encode(base)` fits a short (≤ 32767), otherwise
///   (`isDeltaTooBig`) a ClientboundEntityPositionSyncPacket. The NoAI cow
///   stands at x 6.5 (encode 26624) with OnGround (so the on-ground flag does
///   not change and force a full sync); `/tp @e[type=minecraft:cow,limit=1]`
///   to x 14.499755859375 (delta 32767) or 14.5 (delta 32768).
/// EXPECT: 32767: the cow's next position report is a relative move to
///   exactly x 14.499755859375, and no sync or teleport packet; 32768: an
///   EntityPositionSync to exactly (14.5, 64, 3.5) and no relative move or
///   teleport. TNT (fuse 400, at rest on the grass) teleported to x 8.5: the
///   first packet carrying its new position is a TeleportEntity with exact
///   coordinates.
/// DETECTS: teleports always sent as TeleportEntity, oversized deltas
///   wrapped into a relative move, a full sync below the short limit.
async fn tp_cow(b: &Backend, x: f64, want: Via) {
    let w = watcher(b).await;
    let id = summon(b, &w, "cow", [SITE_X, GROUND, SITE_Z], STILL).await;
    b.tick_bulk(3).await;
    b.quiet().await;
    let mark = w.mark();
    cmd(
        b,
        &w,
        &format!("tp @e[type=minecraft:cow,limit=1] {x} 64 3.5"),
        "Teleported ",
        "commands.teleport.success.location.single[",
    )
    .await;
    b.tick_bulk(4).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let all = w.st().events.clone();
    let reports: Vec<Report> = track(&all, id)
        .into_iter()
        .filter(|r| r.seq >= mark && r.moved && r.via != Via::Add)
        .collect();
    let first = reports
        .first()
        .copied()
        .unwrap_or_else(|| panic!("no position report for the teleported cow:\n{}", quiet(&ev)));
    assert_eq!(
        (first.via, first.pos),
        (want, [x, 64.0, 3.5]),
        "cow teleported from x 6.5 to {x}: expected a {want:?} to exactly ({x}, 64, 3.5):\n{}",
        quiet(&ev)
    );
    assert!(
        reports.iter().all(|r| r.via == want),
        "cow teleported to {x}: only {want:?} packets expected: {reports:?}"
    );
    w.assert_healthy();
}
async fn tp_cow_short(b: &Backend) {
    tp_cow(b, 14.499755859375, Via::Move).await;
}
async fn tp_cow_long(b: &Backend) {
    tp_cow(b, 14.5, Via::Sync).await;
}
async fn tp_tnt(b: &Backend) {
    let w = watcher(b).await;
    let id = summon(b, &w, "tnt", [SITE_X, GROUND, SITE_Z], "{fuse:400s}").await;
    b.tick_bulk(3).await;
    b.quiet().await;
    let mark = w.mark();
    cmd(
        b,
        &w,
        "tp @e[type=minecraft:tnt,limit=1] 8.5 64 3.5",
        "Teleported ",
        "commands.teleport.success.location.single[",
    )
    .await;
    b.tick_bulk(2).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let first = ev.iter().find_map(|e| match &e.pkt {
        Cb::TeleportEntity { id: i, pos, .. } if *i == id => Some(("teleport", *pos)),
        Cb::EntityPositionSync { id: i, pos, .. } if *i == id => Some(("sync", *pos)),
        Cb::MoveEntity {
            id: i,
            delta: Some(d),
            ..
        } if *i == id && d[0] != 0 => Some(("move", [0.0; 3])),
        _ => None,
    });
    assert_eq!(
        first,
        Some(("teleport", [8.5, 64.0, 3.5])),
        "a teleported PrimedTnt (SERVER_AND_CLIENT) gets an immediate TeleportEntity:\n{}",
        quiet(&ev)
    );
    w.assert_healthy();
}

dual! {
    cow_free_fall_follows_living_gravity_and_drag / stock_cow_free_fall_follows_living_gravity_and_drag => cow_fall_path();
    cow_falling_3_9_blocks_takes_no_fall_damage / stock_cow_falling_3_9_blocks_takes_no_fall_damage => cow_falls_3_9();
    cow_falling_4_blocks_takes_one_fall_damage / stock_cow_falling_4_blocks_takes_one_fall_damage => cow_falls_4_0();
    cow_falling_12_blocks_takes_nine_fall_damage / stock_cow_falling_12_blocks_takes_nine_fall_damage => cow_falls_12();
    iron_golem_falling_12_blocks_is_fall_immune / stock_iron_golem_falling_12_blocks_is_fall_immune => golem_falls_12();
    cow_falling_into_water_takes_no_fall_damage / stock_cow_falling_into_water_takes_no_fall_damage => cow_falls_into_water();
    slow_falling_cow_falls_at_0_01_gravity_without_damage / stock_slow_falling_cow_falls_at_0_01_gravity_without_damage => cow_slow_falling();
    item_entity_falls_with_gravity_first_order / stock_item_entity_falls_with_gravity_first_order => item_fall_path();
    item_entity_rises_in_water_and_syncs_every_tick / stock_item_entity_rises_in_water_and_syncs_every_tick => item_rises_in_water();
    falling_cow_position_updates_every_3_ticks / stock_falling_cow_position_updates_every_3_ticks => interval_cow();
    falling_item_position_updates_every_20_ticks / stock_falling_item_position_updates_every_20_ticks => interval_item();
    falling_block_position_updates_every_20_ticks / stock_falling_block_position_updates_every_20_ticks => interval_falling_block();
    falling_tnt_position_updates_every_tick_with_dirty_fuse / stock_falling_tnt_position_updates_every_tick_with_dirty_fuse => interval_tnt();
    punched_cow_gets_full_knockback / stock_punched_cow_gets_full_knockback => kb_cow();
    punched_hoglin_knockback_scaled_by_0_6_resistance / stock_punched_hoglin_knockback_scaled_by_0_6_resistance => kb_hoglin();
    punched_ravager_knockback_scaled_by_0_75_resistance / stock_punched_ravager_knockback_scaled_by_0_75_resistance => kb_ravager();
    punched_iron_golem_gets_zero_knockback_motion / stock_punched_iron_golem_gets_zero_knockback_motion => kb_iron_golem();
    teleported_cow_32767_delta_is_relative_move / stock_teleported_cow_32767_delta_is_relative_move => tp_cow_short();
    teleported_cow_32768_delta_is_position_sync / stock_teleported_cow_32768_delta_is_position_sync => tp_cow_long();
    teleported_tnt_gets_immediate_teleport_packet / stock_teleported_tnt_gets_immediate_teleport_packet => tp_tnt();
}
