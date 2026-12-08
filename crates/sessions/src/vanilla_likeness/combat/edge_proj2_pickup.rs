//! Arrow pickup edges: the 7-tick shake boundary, skeleton arrows that
//! nobody may collect, and dispenser arrows that anyone may. Awaiting
//! independent validation.

use super::edge_mobs_support::{Diff, VICTIM, arena, raise_shield, set_mode, summon};
use super::edge_proj_support::{
    TARGET, draw_release, exact_off, exact_on, relocate, removed, reported_in_ground,
};
use super::edge_proj2_support::*;
use super::pvp_layers::prepare;
use super::pvp_support::{added, op_command};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Catch wall column for +x shots along z = 0.
const WALL_X: i32 = 8;
/// Beside the wall's arrow, off the arrow's line: its pickup area
/// (inflate 1, 0.5, 1) reaches z 0.2 and x 8.3.
const BESIDE: [f64; 3] = [7.0, 64.0, 1.5];

/// VANILLA: AbstractArrow.onHitBlock (`setInGround(true)`, `shakeTime =
///   7`, position backed off 0.05 from the face), `tick` (`if (shakeTime
///   > 0) --shakeTime` at the start of every arrow tick), `playerTouch`
///   (`(inGround || noPhysics) && shakeTime <= 0`, then `tryPickup`:
///   ALLOWED for a player-shot arrow via `setOwner`, `take(this, 1)`,
///   discard); Player.aiStep (touch in the player tick, after the level's
///   entity ticks of the same server tick); BowItem full draw (speed 3:
///   the arrow reaches the x 8 wall on its 3rd tick for every spread, see
///   edge_proj_lifecycle).
/// PATH: exact driver; full-draw arrow into the wall; the target stands
///   beside the landing spot (its pickup area covers the arrow, its body is
///   off the arrow's line).
/// EXPECT: the arrow is reported in ground before the pickup; the
///   bystanding target takes it (TakeItem arrow, target, 1) on server tick
///   10 after the release exactly (landing tick 3 + 7), not on tick 9; the
///   arrow is removed and the target holds one arrow.
/// DETECTS: no pickup delay, a delay counted in wall time, an off-by-one
///   in the shake countdown, the countdown starting at launch.
async fn shake(b: &Backend) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    relocate(b, &d, TARGET, BESIDE, YAW_POS_X).await;
    for y in [64, 65] {
        b.set_block([WALL_X, y, 0], "stone", &[]).await;
    }
    b.tick_bulk(2).await;
    assert_eq!(
        a.st().block([WALL_X, 65, 0]),
        Some(vanilla::default_state("stone")),
        "PRECONDITION catch wall"
    );
    let am = a.mark();
    exact_on(b).await;
    let flags = draw_release(b, &a, &d, 25, YAW_POS_X, 0.0).await;
    let ticks = per_tick(b, &d, 12).await;
    exact_off(b).await;
    assert_eq!(flags & 1, 1, "PRECONDITION bow in use before release");
    let ae = a.events_since(am);
    let shot = added(&ae, "arrow");
    assert_eq!(shot.len(), 1, "one arrow:\n{}", quiet(&ae));
    let arrow = shot[0].0;
    let lodged = ticks
        .iter()
        .position(|ev| reported_in_ground(ev, arrow))
        .map(|i| i + 1);
    let taken: Vec<(usize, (i32, i32))> = ticks
        .iter()
        .enumerate()
        .flat_map(|(i, ev)| takes(ev, arrow).into_iter().map(move |t| (i + 1, t)))
        .collect();
    assert!(
        lodged.is_some_and(|t| t <= 9),
        "PRECONDITION the arrow lodged in the wall before the pickup (reported on tick {lodged:?})"
    );
    assert_eq!(
        taken,
        vec![(10, (d.entity(), 1))],
        "picked up on tick 3 + 7 exactly"
    );
    assert!(removed(&ticks[9], arrow), "taken arrow removed on tick 10");
    b.refresh_inventory(&d).await;
    let count: i32 = d
        .st()
        .inventory
        .iter()
        .filter(|s| s.name() == "arrow")
        .map(|s| s.count)
        .sum();
    assert_eq!(count, 1, "the target now holds the arrow");
    a.assert_healthy();
    d.assert_healthy();
}

const SKELETON_POS: [f64; 3] = [6.5, 64.0, 0.5];
const BOW_SKELETON: &str =
    "{PersistenceRequired:1b,equipment:{mainhand:{id:\"minecraft:bow\",count:1}}}";

/// VANILLA: AbstractSkeleton.performRangedAttack → getArrow →
///   ProjectileUtil.getMobArrow → ArrowItem.createArrow (`new Arrow(level,
///   mob, ...)`: AbstractArrow mob constructor → `setOwner(mob)`; the
///   constructor default `Pickup.DISALLOWED` is only turned into ALLOWED for
///   a Player owner); AbstractArrow.onHitEntity (a shield-blocked arrow is
///   reversed and kept, `setOwner` keeps the skeleton); `tryPickup`
///   (DISALLOWED: false for every player, creative included).
/// PATH: the victim raises a shield towards a bow skeleton 6 blocks away;
///   once one skeleton arrow lies in the ground, the victim stands on it for
///   20 ticks in survival, then 10 ticks in creative.
/// EXPECT: no TakeItem for that arrow and it is not removed in either mode.
/// DETECTS: skeleton arrows collectible (arrow farming from mobs), treating
///   DISALLOWED as CREATIVE_ONLY.
/// LIMITS: the arrow's landing point depends on the skeleton's spread; it
///   is read from the tracked position, so only the pickup rule is asserted.
async fn skeleton_arrow(b: &Backend) {
    let v = arena(b, Diff::Normal, &[(OFFHAND, "shield", 1)]).await;
    raise_shield(b, &v).await;
    let m = v.mark();
    let skeleton = summon(b, &v, "skeleton", SKELETON_POS, BOW_SKELETON).await;
    let arrow_kind = vanilla::entity_type("arrow");
    b.until(&v, 200, "a skeleton arrow lies in the ground", |st| {
        st.events[m..].iter().any(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == arrow_kind => {
                reported_in_ground(&st.events[m..], id)
            }
            _ => false,
        })
    })
    .await;
    let ev = v.events_since(m);
    let (arrow, owner) = added(&ev, "arrow")
        .into_iter()
        .map(|(id, owner, _)| (id, owner))
        .find(|(id, _)| reported_in_ground(&ev, *id))
        .expect("lodged arrow");
    assert_eq!(
        owner, skeleton,
        "PRECONDITION the lodged arrow was shot by the skeleton"
    );
    let spot = v
        .st()
        .entities
        .get(&arrow)
        .expect("PRECONDITION lodged arrow tracked")
        .pos;
    let pm = v.mark();
    b.move_player(&v, VICTIM, [spot[0], 64.0, spot[2]], Some((YAW_POS_X, 0.0)))
        .await;
    v.send_all(vec![
        out::move_pos_rot([spot[0], 64.0, spot[2]], YAW_POS_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(20).await;
    let survival = v.events_since(pm);
    assert!(
        takes(&survival, arrow).is_empty(),
        "a survival player cannot take a skeleton's arrow:\n{}",
        quiet(&survival)
    );
    assert!(!removed(&survival, arrow), "the skeleton's arrow stays");
    let cm = v.mark();
    set_mode(b, &v, "creative", 1).await;
    b.tick_bulk(10).await;
    let creative = v.events_since(cm);
    assert!(
        takes(&creative, arrow).is_empty(),
        "a creative player cannot take a DISALLOWED arrow either:\n{}",
        quiet(&creative)
    );
    assert!(
        !removed(&creative, arrow),
        "the skeleton's arrow still stays"
    );
    v.assert_healthy();
}

/// VANILLA: ArrowItem.asProjectile (`new Arrow(level, x, y, z, stack,
///   null)` then `arrow.pickup = Pickup.ALLOWED`); ProjectileDispenseBehavior
///   (power 1.1, uncertainty 6); DispenserBlock.neighborChanged (signal ->
///   scheduled tick 4) and dispenseFrom; AbstractArrow.playerTouch/
///   tryPickup (ALLOWED: inventory add, `take(this, 1)`).
/// PATH: `/setblock` an east-facing dispenser holding one arrow at (0, 64,
///   4), power it with a redstone block behind it; once the arrow lies in
///   the ground and its shake time has passed, a survival player steps onto
///   it.
/// EXPECT: an owner-less arrow (AddEntity data 0) is dispensed; the player
///   takes it (TakeItem arrow, player, 1), it is removed, and the player
///   holds one arrow.
/// DETECTS: dispensed arrows treated as DISALLOWED (the vanilla rule is
///   ALLOWED, unlike skeleton arrows), or never collectible.
/// LIMITS: the landing point depends on the spread (uncertainty 6); it is
///   read from the tracked position.
async fn dispenser_arrow(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    op_command(b, &a, "setblock 0 64 4 minecraft:dispenser[facing=east]{Items:[{Slot:0b,id:\"minecraft:arrow\",count:1}]}", "Changed the block", "commands.setblock.success").await;
    let m = a.mark();
    op_command(
        b,
        &a,
        "setblock -1 64 4 minecraft:redstone_block",
        "Changed the block",
        "commands.setblock.success",
    )
    .await;
    let arrow_kind = vanilla::entity_type("arrow");
    b.until(&a, 40, "the dispensed arrow lies in the ground", |st| {
        st.events[m..].iter().any(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == arrow_kind => {
                reported_in_ground(&st.events[m..], id)
            }
            _ => false,
        })
    })
    .await;
    let ev = a.events_since(m);
    let shot = added(&ev, "arrow");
    assert_eq!(shot.len(), 1, "one dispensed arrow:\n{}", quiet(&ev));
    let (arrow, owner, _) = shot[0];
    assert_eq!(owner, 0, "a dispensed arrow has no owner");
    b.tick_bulk(10).await;
    let spot = a
        .st()
        .entities
        .get(&arrow)
        .expect("PRECONDITION lodged arrow tracked")
        .pos;
    let dm = d.mark();
    b.move_player(&d, TARGET, [spot[0], 64.0, spot[2]], Some((YAW_POS_X, 0.0)))
        .await;
    d.send_all(vec![
        out::move_pos_rot([spot[0], 64.0, spot[2]], YAW_POS_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.until(&d, 10, "TakeItem for the dispensed arrow", |st| {
        st.events[dm..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::TakeItem { item, .. } if item == arrow))
    })
    .await;
    let de = d.events_since(dm);
    assert_eq!(
        takes(&de, arrow),
        vec![(d.entity(), 1)],
        "the survival player takes the dispensed arrow"
    );
    assert!(removed(&de, arrow), "taken arrow removed");
    b.refresh_inventory(&d).await;
    let count: i32 = d
        .st()
        .inventory
        .iter()
        .filter(|s| s.name() == "arrow")
        .map(|s| s.count)
        .sum();
    assert_eq!(count, 1, "the player now holds the arrow");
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
    (arrow_pickup_waits_exactly_seven_shake_ticks, stock_arrow_pickup_waits_exactly_seven_shake_ticks, shake),
    (skeleton_arrow_cannot_be_picked_up, stock_skeleton_arrow_cannot_be_picked_up, skeleton_arrow),
    (dispensed_arrow_can_be_picked_up, stock_dispensed_arrow_can_be_picked_up, dispenser_arrow),
}
