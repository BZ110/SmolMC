//! `edge_tax_projl` LAW rows — TRIDENT family (T1 stock-only, T2 true dual).
//! Every index/constant below is PROBE-GATED (Q1): the confirming witnesses
//! live in `edge_tax_projl_probe.rs` (P1 ground chain, P2 loyalty/foil) with
//! logs in `.agent-state/agent/runs/projl-gates/witnesses/`. Status:
//! AWAITING VALIDATION.
//!
//! T1 folds the memo's T6 tail (zero ItemEntity/orb ever — the summoned
//! trident's pickup is DISALLOWED from the ctor, so neither touch nor
//! despawn can drop an item).

use super::edge_breed_support::await_event;
use super::edge_phys_support::GROUND;
use super::edge_tax_equine_support::*;
use super::edge_tax_projl_support::{
    ARROW_IN_GROUND, added_of_kind, meta_rows, projl_dual, removed_at, stock_witness, takes,
};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{MetaValue, out};
use crate::vanilla_likeness::vanilla;

/// T1 — the summoned-trident pickup/despawn surface (stock-only; SmolMC has
/// no trident surface at all — support module doc): a summoned trident that
/// grounds in a wall (a) pairs IN_GROUND as `Bool(true)` at index 10,
/// (b) is NOT takeable by an adjacent player even after the shake expires
/// (no TakeItem, no removal), and (c) despawns exactly 1200 in-ground ticks
/// after grounding, dropping no item and no orb the whole time (T6 fold).
///
/// VANILLA: `AbstractArrow.java:69/:146` IN_GROUND BOOLEAN index 10 (P1
///   probe-confirmed); ctor `:86` pickup DISALLOWED; `playerTouch`
///   (:744-752) requires `shakeTime <= 0` (the block-hit shake, `:606`) then
///   `tryPickup` (:754-766) — ordinal 0 (DISALLOWED) returns false, so no
///   `player.take` and no discard; `tickDespawn` (:395-399) `++life; if
///   (life >= 1200) discard()` — life counts only while inGround (:212
///   calls tickDespawn from the inGround branch), so removal rides
///   embed+1200 (window ±1 for the tick boundary, projectile_matrix:185
///   precedent).
/// EXPECT: idx-10 == [(E, Bool(true))]; after an 8-tick shake wait and a
///   teleport onto the lodged trident: zero TakeItem, zero removal;
///   RemoveEntities exactly within [E+1199, E+1202]; zero AddEntity of
///   `item`/`experience_orb` for the whole scene.
/// DETECTS: a takeable summoned trident, an early/late despawn, an item or
///   orb drop from a DISALLOWED-pickup trident.
/// LIMITS: flat ground, stone wall face at x=12, observer player teleported
///   onto the trident for the touch test (position proof = the teleport
///   target inside the trident's bb).
async fn sc_trident_summon_pickup_despawn(b: &Backend) {
    let c = rig(b, "ProjlT1", [20.5, GROUND, 20.5]).await;
    b.set_block([12, 64, 10], "stone", &[]).await;
    b.set_block([12, 65, 10], "stone", &[]).await;
    steps(b, 2).await;
    let m = c.mark();
    let (_, id, _, _) = summon_wait_trim(
        b,
        &c,
        "trident",
        [9.5, GROUND + 0.8, 10.5],
        "{Motion:[1.0d,0.0d,0.0d]}",
    )
    .await;
    let ev = await_event(
        b,
        &c,
        m,
        10,
        "the summoned trident grounds in the wall",
        |ev| {
            meta_rows(ev, id, ARROW_IN_GROUND)
                .iter()
                .any(|(_, v)| matches!(v, MetaValue::Bool(true)))
        },
    )
    .await;
    let r10 = meta_rows(&ev, id, ARROW_IN_GROUND);
    assert_eq!(
        r10.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Bool(true)],
        "T1: the grounding must pair IN_GROUND Bool(true) at index 10 \
         (AbstractArrow.java:69/:610), got {r10:?}:\n{}",
        fmt_events(&ev)
    );
    let e = r10[0].0;
    steps(b, 8).await; // shake expiry: playerTouch needs shakeTime <= 0 (:745)
    // Position proof: teleport onto the lodged trident (wall face x=12, the
    // trident lodged just before it at z=10.5, y within the flight band).
    b.move_player(&c, "ProjlT1", [11.6, GROUND, 10.5], None)
        .await;
    steps(b, 3).await;
    let ev = c.events_since(m);
    let take = takes(&ev);
    assert!(
        !take.iter().any(|(_, item, _, _)| *item == id),
        "T1: a DISALLOWED-pickup summoned trident must NEVER be takeable \
         by touch (AbstractArrow.java:86/:744-766), got TakeItem {take:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        removed_at(&ev, id),
        None,
        "T1: the touch must not remove the trident (tryPickup false — no \
         discard), yet it was removed:\n{}",
        fmt_events(&ev)
    );
    let item_kind = vanilla::entity_type("item");
    let orb_kind = vanilla::entity_type("experience_orb");
    let drops = added_of_kind(&ev, item_kind);
    let orbs = added_of_kind(&ev, orb_kind);
    assert!(
        drops.is_empty(),
        "T1/T6: a DISALLOWED trident drops no ItemEntity, got {drops:?}:\n{}",
        fmt_events(&ev)
    );
    assert!(
        orbs.is_empty(),
        "T1/T6: a trident spawns no ExperienceOrb, got {orbs:?}:\n{}",
        fmt_events(&ev)
    );
    // The 1200-tick in-ground despawn: bulk to just before the window, then
    // per-tick so the removal packet is stamped with its TRUE server tick —
    // `tick step N` stamps every packet with the bulk-END fixed_tick
    // (harness pump: `fixed_tick.load` at receive; `step_bulk` stores the
    // target before the command runs), which would smear the window.
    b.tick_bulk(1180).await;
    let mut r = None;
    for _ in 0..40 {
        b.tick(1).await;
        let ev = c.events_since(m);
        if let Some(t) = removed_at(&ev, id) {
            r = Some(t);
            break;
        }
    }
    let ev = c.events_since(m);
    assert!(
        r.is_some_and(|t| (e + 1199..=e + 1202).contains(&t)),
        "T1: the in-ground despawn must ride embed+1200 (life >= 1200 — \
         AbstractArrow.java:395-399/:212), embed={e}, got {r:?}:\n{}",
        fmt_events(&ev)
    );
    let drops = added_of_kind(&ev, item_kind);
    let orbs = added_of_kind(&ev, orb_kind);
    assert!(
        drops.is_empty() && orbs.is_empty(),
        "T1/T6: no ItemEntity/orb ever for a DISALLOWED trident (despawn \
         included), got drops {drops:?} orbs {orbs:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// T2 — the thrown-trident despawn disjunction (TRUE dual, item-reachable;
/// combat lane owns the trident combat laws — this row is ONLY the
/// pickup-ALLOWED despawn disjunction, cited from `combat/edge_proj_trident.rs`
/// which asserts none of it): a player-thrown NON-loyalty trident that
/// grounds despawns at in-ground life 1200 even though its pickup was
/// promoted to ALLOWED by the player owner.
///
/// VANILLA: `TridentItem.releaseUsing` throws at >= 10 use ticks (power
///   2.5); `AbstractArrow` ctor `:86` starts DISALLOWED; `setOwner(Player)`
///   (:722-731) promotes DISALLOWED -> ALLOWED; `tickDespawn` (:395-399)
///   discards at `life >= 1200` regardless of pickup — the ALLOWED pickup
///   only matters for touch (`tryPickup` case 1) and the deflect drop path
///   (:548), neither of which fires here.
/// EXPECT: one thrown trident; idx-10 Bool(true) at embed E; RemoveEntities
///   within [E+1199, E+1202]. SmolMC red is a defect report (no mask —
///   binding ruling 2).
/// DETECTS: a loyalty trident never thrown here (plain item), an early
///   despawn, a missing in-ground pairing, a throw that never spawns.
/// LIMITS: flat open ground, survival, no enchantments on the trident.
async fn sc_trident_thrown_despawn_1200(b: &Backend) {
    let c = rig(b, "ProjlT2", [20.5, GROUND, 20.5]).await;
    b.set_hotbar0(&c, "ProjlT2", Some(("trident", 1))).await;
    steps(b, 2).await;
    let m = c.mark();
    c.send_all(vec![out::use_item(0, 1, 90.0, 0.0), out::client_tick_end()]);
    b.quiet().await;
    b.tick_bulk(15).await;
    c.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(1).await;
    let trident_kind = vanilla::entity_type("trident");
    let ev = c.events_since(m);
    let adds = added_of_kind(&ev, trident_kind);
    assert_eq!(
        adds.len(),
        1,
        "T2: the release must spawn exactly one thrown trident \
         (TridentItem.releaseUsing), got {adds:?}:\n{}",
        fmt_events(&ev)
    );
    let id = adds[0].id;
    let ev = await_event(b, &c, m, 60, "the thrown trident grounds", |ev| {
        meta_rows(ev, id, ARROW_IN_GROUND)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Bool(true)))
    })
    .await;
    let r10 = meta_rows(&ev, id, ARROW_IN_GROUND);
    assert_eq!(
        r10.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Bool(true)],
        "T2: the grounding pairs IN_GROUND Bool(true) at index 10, got \
         {r10:?}:\n{}",
        fmt_events(&ev)
    );
    let e = r10[0].0;
    // Bulk to just before the window, then per-tick (see T1's stamp note —
    // `tick step N` smears every packet with the bulk-end fixed_tick).
    b.tick_bulk(1180).await;
    let mut r = None;
    for _ in 0..40 {
        b.tick(1).await;
        let ev = c.events_since(m);
        if let Some(t) = removed_at(&ev, id) {
            r = Some(t);
            break;
        }
    }
    let ev = c.events_since(m);
    let r = removed_at(&ev, id);
    assert!(
        r.is_some_and(|t| (e + 1199..=e + 1202).contains(&t)),
        "T2: a NON-loyalty thrown trident despawns at in-ground life 1200 \
         (AbstractArrow.java:395-399/:212) even with pickup ALLOWED \
         (:722-731), embed={e}, got {r:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

stock_witness! {
    edge_tax_projl_trident_summon_pickup_despawn => sc_trident_summon_pickup_despawn();
}

projl_dual! {
    edge_tax_projl_trident_thrown_despawn_1200 / stock_edge_tax_projl_trident_thrown_despawn_1200 => sc_trident_thrown_despawn_1200();
}
