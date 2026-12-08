//! Arrow lifecycle edges: despawn 1200 ticks after landing, stuck-arrow
//! decay, owner-less arrows, Infinity pickup rule, and the shooter's own
//! arrow. Awaiting independent validation.

use super::edge_proj_support::*;
use super::pvp_layers::{equip_enchantment, prepare};
use super::pvp_support::{added, op_command, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Off the +x shot line.
const ASIDE: [f64; 3] = [0.5, 64.0, 4.5];
/// Catch wall column for +x shots along z = 0.
const WALL_X: i32 = 8;

async fn catch_wall(b: &Backend, a: &Client) {
    for y in [64, 65] {
        b.set_block([WALL_X, y, 0], "stone", &[]).await;
    }
    b.tick_bulk(2).await;
    assert_eq!(
        a.st().block([WALL_X, 65, 0]),
        Some(vanilla::default_state("stone")),
        "PRECONDITION catch wall"
    );
}

/// Full draw (well over 20 ticks), release, arrow spawn stamp and id.
async fn full_shot(b: &Backend, a: &Client) -> (i32, u64, Vec<Event>) {
    let am = a.mark();
    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(30).await;
    a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    let ae = a.events_since(am);
    let spawn = ae
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("arrow") => {
                Some((id, e.tick))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("PRECONDITION full-draw arrow:\n{}", quiet(&ae)));
    (spawn.0, spawn.1, ae)
}

/// VANILLA: projectile/arrow/AbstractArrow.java `tick` (in ground:
///   `lastState != blockState && shouldFall()` else `tickDespawn`),
///   `tickDespawn` (`++life >= 1200` discards), `onHitBlock` (in ground,
///   position backed off 0.05 along the motion signs, so `shouldFall`'s
///   0.06 box still touches the wall), `shoot` (life = 0);
///   ServerLevel.addFreshEntity (AddEntity sent at spawn, between ticks).
/// PATH: full-draw arrow along +x from x 0.5 into a wall face at x 8 (no
///   target on the line), stepped tick by tick near the end.
/// EXPECT: the arrow enters the ground on its 3rd tick and is removed on
///   exactly its 1203rd tick: RemoveEntities stamped spawn + 1203, nothing
///   at spawn + 1202.
/// WHY: tick-k positions 0.5 + 3(1 +- 0.0172275) * sum(0.99^j): tick 2
///   ends at most x 6.58, tick 3 at least x 9.25, so the wall is hit on
///   tick 3 for every spread. `life` counts the in-ground ticks after that
///   (1200 of them).
/// DETECTS: despawn counted from launch, off-by-one, despawning on wall
///   time instead of entity ticks, arrows never despawning.
/// LIMITS: stock steps a frozen server, so only entity ticks are counted
///   (players tick in real time, irrelevant here).
async fn despawn(b: &Backend) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    relocate(b, &d, TARGET, ASIDE, YAW_NEG_X).await;
    catch_wall(b, &a).await;
    let (arrow, spawn, _) = full_shot(b, &a).await;
    let am = a.mark();
    for _ in 0..5 {
        b.tick(1).await;
    }
    assert!(
        reported_in_ground(&a.events_since(am), arrow),
        "PRECONDITION arrow lodged in the wall:\n{}",
        quiet(&a.events_since(am))
    );
    b.tick_bulk(1195).await;
    for _ in 0..6 {
        b.tick(1).await;
    }
    let ev = a.events_since(am);
    assert_eq!(
        removal_tick(&ev, arrow).map(|t| t - spawn),
        Some(1203),
        "arrow removed on its 1203rd tick (3 flying + 1200 in ground)"
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: LivingEntity.tick (arrowCount > 0: `removeArrowTime` set to
///   `20 * (30 - arrowCount)` when <= 0, decremented, count - 1 at 0);
///   AbstractArrow.onHitEntity (`setArrowCount(count + 1)` in the arrow's
///   tick); MinecraftServer.tickChildren (the arrow ticks before the
///   target's player tick in the same server tick, so that player tick
///   is the first decrement); ServerEntity.sendDirtyEntityData (both
///   changes reach the client with the same sync delay).
/// PATH: exact ticks with projectiles running; 19-tick point-blank hit,
///   then tick by tick until the count returns to 0 (bounded).
/// EXPECT: the target sees arrow count 1, then 0 exactly 579 ticks later.
/// WHY: the decrements happen in player ticks H .. H+579 where H is the
///   hit tick; count 1 is set in H before that player tick.
/// DETECTS: arrows never decaying, decay counted per arrow wrongly
///   (`20 * (30 - n)`), an off-by-one start.
/// LIMITS: one arrow; on stock the driver runs ~600 ticks at 4 TPS.
async fn decay(b: &Backend) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    exact_on(b).await;
    let flags = draw_release(b, &a, &d, 19, YAW_POS_X, 0.0).await;
    let mut lodged = None;
    let mut cleared = None;
    for t in 1..=620u64 {
        ticks_exact(b, 1).await;
        settle_exact(b).await;
        let count = own_arrow_count(&d);
        if lodged.is_none() && count == 1 {
            lodged = Some(t);
        }
        if lodged.is_some() && count == 0 {
            cleared = Some(t);
            break;
        }
    }
    exact_off(b).await;
    assert_eq!(flags & 1, 1, "PRECONDITION bow in use before release");
    assert_health(&d, 14.0, "PRECONDITION the 19-tick arrow hit");
    let lodged = lodged.expect("arrow count never reached 1");
    let cleared = cleared.unwrap_or_else(|| {
        panic!(
            "arrow count still {} 620 ticks after the hit",
            own_arrow_count(&d)
        )
    });
    assert_eq!(
        cleared - lodged,
        579,
        "stuck arrow decays 20 * (30 - 1) = 580 player ticks after the hit (hit tick included)"
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: AbstractArrow.onHitEntity (`damageSources().arrow(this, owner
///   != null ? owner : this)`, `ceil(clamp(|v| * 2.0))`, hit marker only
///   for a ServerPlayer owner); Projectile.canHitEntity (owner null);
///   ServerPlayer.hurtServer (arrow cause without owner: no PvP check);
///   DamageSource.scalesWithDifficulty (`when_caused_by_living_non_player`,
///   cause is the arrow: no scaling); SummonCommand with `Motion`;
///   AbstractArrow.tick (move with the stored motion first).
/// PATH: `/summon minecraft:arrow` with motion (m, 0, 0) at x0, y 65, z
///   0.5, so its first tick crosses the target's face at x 2.2 with speed
///   exactly m.
/// EXPECT: m = 1.0 deals ceil(2.0) = 2; m = 1.5 deals ceil(3.0) = 3 (an
///   exact integer is not rounded up). DamageEvent (arrow, arrow, arrow),
///   AddEntity owner data 0, no hit marker to anyone, arrow removed, one
///   lodged arrow.
/// DETECTS: owner-less arrows ignored or attributed to a player, rounding
///   an integral product up, difficulty scaling for arrow-caused damage.
/// WHY: coordinates carry a decimal point so Vec3Argument does not centre them.
/// LIMITS: needs `/summon` (operator).
async fn ownerless(b: &Backend, motion: f64, x0: f64, damage: i32) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    let am = a.mark();
    let dm = d.mark();
    op_command(
        b,
        &a,
        &format!("summon minecraft:arrow {x0:.2} 65.00 0.50 {{Motion:[{motion:.1}d,0.0d,0.0d]}}"),
        "Summoned new",
        "commands.summon.success",
    )
    .await;
    for _ in 0..4 {
        b.tick(1).await;
    }
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let spawned = added(&ae, "arrow");
    assert_eq!(spawned.len(), 1, "one summoned arrow:\n{}", quiet(&ae));
    let (arrow, owner, _) = spawned[0];
    assert_eq!(owner, 0, "no owner in AddEntity data");
    assert_health(
        &d,
        20.0 - damage as f32,
        &format!("speed {motion} arrow deals {damage}"),
    );
    let ty = damage_type(&d, "arrow");
    assert_eq!(
        damage_events(&de, d.entity()),
        vec![(ty, arrow, arrow, None)],
        "owner-less arrow is its own cause"
    );
    assert_eq!(
        (hit_markers(&ae), hit_markers(&de)),
        (0, 0),
        "no hit marker without a player owner"
    );
    assert!(removed(&ae, arrow), "arrow consumed");
    assert_eq!(own_arrow_count(&d), 1, "arrow lodged");
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: ProjectileWeaponItem.useAmmo (Infinity: `processAmmoUse` 0 ->
///   copy with INTANGIBLE_PROJECTILE); AbstractArrow constructor (removes
///   INTANGIBLE_PROJECTILE and sets `Pickup.CREATIVE_ONLY`; `setOwner` keeps
///   a non-DISALLOWED pickup); AbstractArrow.playerTouch/tryPickup
///   (CREATIVE_ONLY: `player.hasInfiniteMaterials()`; shakeTime 7);
///   Player.aiStep touch box `inflate(1, 0.5, 1)`;
///   data/minecraft/enchantment/infinity.json.
/// PATH: Infinity bow, plain arrow into the wall; a survival player stands
///   on the arrow for 20 ticks; then the same player switches to creative.
/// EXPECT: the shooter keeps its arrow; the survival player never takes the
///   lodged arrow (no TakeItem, arrow still present); once creative it
///   takes it (TakeItem for the arrow, arrow removed).
/// DETECTS: Infinity arrows being collectible (arrow duplication), or a
///   CREATIVE_ONLY arrow that nobody can collect.
/// LIMITS: needs `/enchant` (operator).
async fn infinity_pickup(b: &Backend) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    equip_enchantment(b, &a, "infinity", 1).await;
    relocate(b, &d, TARGET, ASIDE, YAW_NEG_X).await;
    catch_wall(b, &a).await;
    let (arrow, _, _) = full_shot(b, &a).await;
    b.tick_bulk(10).await;
    b.refresh_inventory(&a).await;
    let kept = {
        let st = a.st();
        (st.inventory[OFFHAND].name(), st.inventory[OFFHAND].count)
    };
    assert_eq!(kept, ("arrow", 1), "PRECONDITION Infinity keeps the arrow");
    assert!(
        a.st().entities.contains_key(&arrow),
        "PRECONDITION arrow lodged in the wall"
    );
    let dm = d.mark();
    relocate(b, &d, TARGET, [7.5, 64.0, 0.5], YAW_POS_X).await;
    b.tick_bulk(20).await;
    let de = d.events_since(dm);
    let took = |events: &[Event]| {
        events
            .iter()
            .any(|e| matches!(e.pkt, Cb::TakeItem { item, .. } if item == arrow))
    };
    assert!(
        !took(&de),
        "a survival player cannot take an Infinity arrow:\n{}",
        quiet(&de)
    );
    assert!(
        !removed(&de, arrow) && a.st().entities.contains_key(&arrow),
        "the Infinity arrow stays"
    );
    let cm = d.mark();
    match b {
        Backend::Stock(s) => {
            s.run(
                &format!("gamemode creative {TARGET}"),
                &format!("Set {TARGET}'s game mode to"),
            )
            .await;
        }
        Backend::SmolMc(s) => s.fixture_game_mode(&d, 1).await,
    }
    b.tick_bulk(5).await;
    let ce = d.events_since(cm);
    assert!(
        took(&ce),
        "a creative player takes the Infinity arrow:\n{}",
        quiet(&ce)
    );
    assert!(removed(&ce, arrow), "taken arrow removed");
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: Projectile.checkLeftOwner/isOutsideOwnerCollisionRange
///   (`leftOwner` only once the arrow's box, expanded by its motion and
///   inflated by 1, no longer touches the owner) and canHitEntity (owner
///   not hittable until then: `owner.isPassengerOfSameVehicle(owner)`);
///   AbstractArrow.tick (drag 0.99, gravity 0.05); BowItem 3-tick power
///   0.1075 (speed 0.3225).
/// PATH: exact 3-tick draw straight up (pitch -90); the arrow starts at
///   y 65.52, inside the shooter's box (top 65.8).
/// EXPECT: the arrow rises at most 1.195 blocks (peak y < 66.72, so its
///   inflated box always reaches below 65.8) and falls back through the
///   shooter onto the ground without hurting it: shooter health 20, no
///   DamageEvent, arrow reported in ground.
/// DETECTS: projectiles hitting their owner at spawn or on the way back
///   down before leaving it.
async fn upward(b: &Backend) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    relocate(b, &d, TARGET, ASIDE, YAW_NEG_X).await;
    let am = a.mark();
    exact_on(b).await;
    let flags = draw_release(b, &a, &d, 3, YAW_POS_X, -90.0).await;
    ticks_exact(b, 30).await;
    settle_exact(b).await;
    exact_off(b).await;
    assert_eq!(flags & 1, 1, "PRECONDITION bow in use before release");
    let ae = a.events_since(am);
    let shot = added(&ae, "arrow");
    assert_eq!(shot.len(), 1, "one arrow:\n{}", quiet(&ae));
    let (arrow, _, vel) = shot[0];
    assert!(
        vel[1] > 0.3 && vel[0].abs() < 0.01 && vel[2].abs() < 0.01,
        "PRECONDITION weak upward launch {vel:?}"
    );
    assert!(
        reported_in_ground(&ae, arrow),
        "the arrow came back down into the ground:\n{}",
        quiet(&ae)
    );
    assert_health(&a, 20.0, "own arrow never hits the shooter");
    assert!(
        damage_events(&ae, a.entity()).is_empty(),
        "no DamageEvent for the shooter"
    );
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $call:expr)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec::survival()).await;
            ($call)(&b).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            ($call)(&b).await;
        }
    )*};
}

cases! {
    (arrow_despawns_1200_ticks_after_landing, stock_arrow_despawns_1200_ticks_after_landing, despawn),
    (stuck_arrow_decays_after_580_player_ticks, stock_stuck_arrow_decays_after_580_player_ticks, decay),
    (ownerless_arrow_speed_one_deals_two, stock_ownerless_arrow_speed_one_deals_two, |b| ownerless(b, 1.0, 1.5, 2)),
    (ownerless_arrow_exact_integer_not_rounded_up, stock_ownerless_arrow_exact_integer_not_rounded_up, |b| ownerless(b, 1.5, 1.0, 3)),
    (infinity_arrow_is_creative_only_pickup, stock_infinity_arrow_is_creative_only_pickup, infinity_pickup),
    (weak_upward_shot_never_hits_shooter, stock_weak_upward_shot_never_hits_shooter, upward),
}
