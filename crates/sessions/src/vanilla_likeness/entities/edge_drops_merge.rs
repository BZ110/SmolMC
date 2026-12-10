//! Item entity merging: search box boundaries on every axis, the exact
//! merge tick of resting items, the age and pickup-delay rules of the
//! survivor, and every `isMergable` / `tryToMerge` refusal reachable with
//! NBT (Awaiting validation).
//!
//! Already covered elsewhere and not repeated: merge of dropped stacks,
//! larger-survives, sum over max stack, different items, full stacks,
//! unstackable items (`items/entity.rs`, `items/entity_merge_matrix.rs`).
//!
//! VANILLA (`unz/net/minecraft/world/entity/item/ItemEntity.java`):
//! - `tick` 172-177: `moved` = the block position changed this tick;
//!   `rate = moved ? 2 : 40`; `tickCount % rate == 0 && isMergable()` →
//!   `mergeWithNeighbours`. `tickCount` is incremented in
//!   `Entity.commonTick` before `tick` (`ServerLevel.tickNonPassenger`), so
//!   a resting item first checks on its 40th tick.
//! - `mergeWithNeighbours` 218-237: candidates intersect
//!   `getBoundingBox().inflate(0.5, 0.0, 0.5)` (box 0.25 x 0.25 →
//!   horizontal reach |d| < 0.75 per axis, vertical |dy| < 0.25; strict
//!   `AABB.intersects`).
//! - `isMergable` 239-243: alive, `pickupDelay != 32767`, `age != -32768`,
//!   `age < 6000`, `count < maxStackSize`.
//! - `tryToMerge` 245-257: needs `Objects.equals(target, other.target)`
//!   (NBT `Owner`) and `areMergable` (sum fits,
//!   `ItemStack.isSameItemSameComponents`). The smaller stack moves into
//!   the larger; equal counts move `this` (the ticking entity) into `other`.
//! - `merge` 277-285: survivor `pickupDelay = max(both)`, `age = min(both)`;
//!   the emptied entity is discarded.
//! - Entities tick in `entityTickList` insertion order, so of two items
//!   summoned in the same inter-tick window the first summoned ticks first.
use super::edge_drops_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};

const OP: &str = "MergeOp";
/// Where the first item floats (NoGravity), far from the player's area.
const P: [f64; 3] = [6.37, 65.0, 0.37];

async fn rig(b: &Backend) -> Client {
    let a = op_player(b, OP, SPAWN).await;
    b.freeze().await;
    a
}

fn stone(count: i32, extra: &str) -> String {
    format!("{{Item:{{id:\"minecraft:stone\",count:{count}}},NoGravity:1b{extra}}}")
}

fn add(p: [f64; 3], d: [f64; 3]) -> [f64; 3] {
    [p[0] + d[0], p[1] + d[1], p[2] + d[2]]
}

/// Summons A (`a_nbt`) at `pa`, then B (`b_nbt`) at `pb`, in one
/// inter-tick window. Returns (A's pairing tick, A id, B id, mark).
async fn pair(
    b: &Backend,
    a: &Client,
    pa: [f64; 3],
    a_nbt: &str,
    pb: [f64; 3],
    b_nbt: &str,
) -> (u64, i32, i32, usize) {
    let m = a.mark();
    let (t0, ia, _, _) = summon(b, a, "item", pa, a_nbt).await;
    let (_, ib, _, _) = summon(b, a, "item", pb, b_nbt).await;
    (t0, ia, ib, m)
}

/// VANILLA: module docs (merge box).
/// SETUP: A = 1 stone at P, B = 2 stone at P + `d`, both NoGravity.
/// EXPECT: `merges` → within 45 ticks A is removed and B's DATA_ITEM is
///   stone x3; otherwise nothing is removed and no DATA_ITEM changes within
///   85 ticks (two merge checks).
/// WHY: |dx| or |dz| = 0.74 < 0.75 and |dy| = 0.24 < 0.25 overlap; 0.76 and
///   0.26 do not. The diagonal (0.74, 0.74) is 1.05 apart: the search is a
///   box, not a radius.
/// DETECTS: radius-based or enlarged/shrunken merge ranges, vertical
///   inflation, a merge search that ignores one axis.
async fn merge_box(b: &Backend, d: [f64; 3], merges: bool) {
    let a = rig(b).await;
    let (_, ia, ib, m) = pair(b, &a, P, &stone(1, ""), add(P, d), &stone(2, "")).await;
    if merges {
        let ev = wait(b, &a, m, 45, "merge", |ev| removed_at(ev, ia).is_some()).await;
        step(b, 1).await;
        let ev2 = a.events_since(m);
        assert_eq!(
            item_data(&ev2, ib),
            Some(("stone".to_string(), 3)),
            "survivor B after merging A at offset {d:?}:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(removed_at(&ev2, ib), None, "the larger stack survives");
    } else {
        step(b, 85).await;
        let ev = a.events_since(m);
        assert!(
            removed_at(&ev, ia).is_none() && removed_at(&ev, ib).is_none(),
            "items at offset {d:?} are outside vanilla's merge box but merged:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(item_data(&ev, ib), Some(("stone".to_string(), 2)));
    }
    a.assert_healthy();
}

/// VANILLA: module docs (`rate = 40` for a resting item; first check on
///   `tickCount` 40).
/// EXPECT: two overlapping resting items (1 and 2 stone): A is removed
///   exactly 40 ticks after it was paired, not earlier.
/// DETECTS: per-tick merging, merges on a wall-clock timer, an off-by-one
///   tick count.
async fn merge_tick(b: &Backend) {
    let a = rig(b).await;
    let (t0, ia, _, m) = pair(b, &a, P, &stone(1, ""), P, &stone(2, "")).await;
    let ev = wait(b, &a, m, 45, "merge", |ev| removed_at(ev, ia).is_some()).await;
    assert_eq!(
        removed_at(&ev, ia).unwrap() - t0,
        40,
        "ticks from pairing to the merge removal:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `merge` 280: `toItem.age = Math.min(toItem.age, fromItem.age)`.
/// SETUP: A = 2 stone with Age 5950 (summoned first), B = 1 stone Age 0,
///   same spot.
/// EXPECT: B is removed 40 ticks after pairing (it moves into the larger
///   A); A survives through tick 70 although on its own it would reach age
///   6000 on tick 50; A's DATA_ITEM is stone x3.
/// WHY: at the merge A's age is 5989 and B's 39, so A continues from 39.
/// DETECTS: survivor keeping its own (older) age, max instead of min.
async fn merge_age(b: &Backend) {
    let a = rig(b).await;
    let (t0, ia, ib, m) = pair(
        b,
        &a,
        P,
        &stone(2, ",Age:5950s"),
        P,
        &stone(1, ",Age:0s"),
    )
    .await;
    let ev = wait(b, &a, m, 45, "merge", |ev| removed_at(ev, ib).is_some()).await;
    assert_eq!(removed_at(&ev, ib).unwrap() - t0, 40, "merge tick");
    step(b, 70 - 40).await;
    let ev = a.events_since(m);
    assert_eq!(
        removed_at(&ev, ia),
        None,
        "the survivor took the younger age and must not despawn on tick 50:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(item_data(&ev, ia), Some(("stone".to_string(), 3)));
    a.assert_healthy();
}

/// VANILLA: `merge` 279: `toItem.pickupDelay = max(toItem, fromItem)`;
///   `tick` decrements both delays once per tick, the survivor (first in
///   tick order) before the merge, the absorbed item 39 times by then.
/// SETUP: A = 2 stone PickupDelay 0 (summoned first) at (3.5, 64, 0.5),
///   B = 1 stone PickupDelay 200, same spot, NoGravity; the player walks
///   onto them 100 ticks after pairing.
/// EXPECT: TakeItemEntity (A, player, 3) exactly 201 ticks after pairing.
/// WHY: at the merge (tick 40) B's delay is 200 - 39 = 161, so A's delay
///   becomes 161 and reaches 0 on tick 201.
/// DETECTS: the survivor keeping its own (shorter) delay, min instead of max.
async fn merge_delay(b: &Backend) {
    let a = rig(b).await;
    let q = [3.5, 64.0, 0.5];
    let (t0, ia, ib, m) = pair(
        b,
        &a,
        q,
        &stone(2, ",PickupDelay:0s"),
        q,
        &stone(1, ",PickupDelay:200s"),
    )
    .await;
    let ev = wait(b, &a, m, 45, "merge", |ev| removed_at(ev, ib).is_some()).await;
    assert_eq!(removed_at(&ev, ib).unwrap() - t0, 40, "merge tick");
    step(b, 100 - 40 - 1).await;
    place(b, &a, OP, q).await;
    let ev = wait(b, &a, m, 150, "pickup of the merged stack", |ev| {
        !takes_of(ev, ia).is_empty()
    })
    .await;
    let me = a.st().entity;
    let t = takes_of(&ev, ia);
    assert_eq!(
        t.iter().map(|x| (x.0 - t0, x.2, x.3)).collect::<Vec<_>>(),
        vec![(201, me, 3)],
        "(ticks after pairing, collector, amount) of the merged stack's pickup"
    );
    a.assert_healthy();
}

/// VANILLA: module docs (`isMergable`, `tryToMerge` refusals).
/// SETUP: A = 1 stone with `a_extra` (Owner, Age -32768, PickupDelay 32767
///   or a custom name), B = 2 stone with `b_extra`, same spot.
/// EXPECT: `merges` → A removed within 45 ticks; otherwise neither is
///   removed within 85 ticks.
/// DETECTS: merging across owners, merging items with unlimited lifetime or
///   a never-pickup delay, merging stacks whose components differ.
async fn merge_rule(b: &Backend, a_extra: &str, b_extra: &str, merges: bool) {
    let a = rig(b).await;
    let me = a.st().uuid;
    let fill = |s: &str| s.replace("{ME}", &uuid_nbt(me));
    let a_nbt = if a_extra.starts_with("NAMED") {
        format!(
            "{{Item:{{id:\"minecraft:stone\",count:1,components:{{\"minecraft:custom_name\":\"x\"}}}},NoGravity:1b}}"
        )
    } else {
        stone(1, &fill(a_extra))
    };
    let (_, ia, ib, m) = pair(b, &a, P, &a_nbt, P, &stone(2, &fill(b_extra))).await;
    if merges {
        wait(b, &a, m, 45, "merge", |ev| removed_at(ev, ia).is_some()).await;
    } else {
        step(b, 85).await;
        let ev = a.events_since(m);
        assert!(
            removed_at(&ev, ia).is_none() && removed_at(&ev, ib).is_none(),
            "A ({a_extra}) and B ({b_extra}) must not merge:\n{}",
            fmt_events(&ev)
        );
    }
    a.assert_healthy();
}

dual! {
    merge_box_dx_0_74_merges / stock_merge_box_dx_0_74_merges => merge_box([0.74, 0.0, 0.0], true);
    merge_box_dx_0_76_does_not / stock_merge_box_dx_0_76_does_not => merge_box([0.76, 0.0, 0.0], false);
    merge_box_dz_0_74_merges / stock_merge_box_dz_0_74_merges => merge_box([0.0, 0.0, 0.74], true);
    merge_box_dz_0_76_does_not / stock_merge_box_dz_0_76_does_not => merge_box([0.0, 0.0, 0.76], false);
    merge_box_diagonal_corner_merges / stock_merge_box_diagonal_corner_merges => merge_box([0.74, 0.0, 0.74], true);
    merge_box_dy_0_24_merges / stock_merge_box_dy_0_24_merges => merge_box([0.0, 0.24, 0.0], true);
    merge_box_dy_0_26_does_not / stock_merge_box_dy_0_26_does_not => merge_box([0.0, 0.26, 0.0], false);
    resting_items_merge_on_tick_40 / stock_resting_items_merge_on_tick_40 => merge_tick();
    merge_survivor_takes_the_younger_age / stock_merge_survivor_takes_the_younger_age => merge_age();
    merge_survivor_takes_the_longer_pickup_delay / stock_merge_survivor_takes_the_longer_pickup_delay => merge_delay();
    owner_mismatch_prevents_merge / stock_owner_mismatch_prevents_merge => merge_rule(",Owner:{ME}", "", false);
    same_owner_items_merge / stock_same_owner_items_merge => merge_rule(",Owner:{ME}", ",Owner:{ME}", true);
    unlimited_lifetime_item_never_merges / stock_unlimited_lifetime_item_never_merges => merge_rule(",Age:-32768s", "", false);
    never_pickup_item_never_merges / stock_never_pickup_item_never_merges => merge_rule(",PickupDelay:32767s", "", false);
    custom_named_stack_does_not_merge_with_plain / stock_custom_named_stack_does_not_merge_with_plain => merge_rule("NAMED", "", false);
}
