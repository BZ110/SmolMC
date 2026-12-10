//! Item entities end to end: mob-loot spawn, summoned items, pickup delay
//! sentinels, pickup area boundaries, game-mode gates, partial pickup and
//! the Owner / Thrower tags (Awaiting validation).
//!
//! Already covered elsewhere and not repeated: Q / Ctrl+Q / container-throw
//! spawn position, velocity and 40-tick delay, block-drop position, velocity
//! and 10-tick delay, pickup slot routing, refused pickup with a full
//! inventory, below/beyond reach negatives (`items/entity.rs`,
//! `items/throw.rs`). `items/entity.rs`
//! `pickup_partial_reports_original_count_and_keeps_entity` expects a
//! TakeItemEntity for a partial fit; the `Inventory.add` trace below says
//! vanilla sends none (open question in `areas/entities-edge_drops.md`).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/Entity.java` `spawnAtLocation(level, stack, Vec3)`
//!   2430-2440: `new ItemEntity(level, x + 0, y + 0, z + 0, stack)` then
//!   `setDefaultPickUpDelay()` (10). `LivingEntity.dropFromLootTable`
//!   1695-1698 passes offset 0, and `die` drops loot at once.
//! - `world/entity/item/ItemEntity.java`: constructor 70-75 sets motion
//!   `(U[-0.1, 0.1), 0.2, U[-0.1, 0.1))`; the type constructor 61-68 (used by
//!   `/summon`) leaves motion zero. `tick` 124-126 decrements `pickupDelay`
//!   unless it is 32767 (`INFINITE_PICKUP_DELAY`). `playerTouch` 356-374:
//!   pickup needs `pickupDelay == 0` and `target == null ||
//!   target.equals(player.getUUID())` (NBT `Owner`, 346); `thrower` (NBT
//!   `Thrower`, 347) is never consulted. `take(this, orgCount)` then
//!   discards the entity only if the stack became empty.
//! - `world/entity/LivingEntity.java` `take` 3549-3554:
//!   `ClientboundTakeItemEntityPacket(item, collector, orgCount)` to every
//!   player tracking the item.
//! - `world/entity/player/Player.java` `aiStep` 459-484: only while
//!   `getHealth() > 0 && !isSpectator()`, area
//!   `getBoundingBox().inflate(1.0, 0.5, 1.0)`, entities whose box
//!   intersects it (`AABB.intersects`, strict `<`). Player box 0.6 x 1.8,
//!   item box 0.25 x 0.25 (`EntityTypes.PLAYER`, `EntityTypes.ITEM` 243).
//! - Server tick order: levels (item timers) before connections
//!   (`ServerPlayer.doTick` → pickup).
//! - `server/commands/KillCommand.java` → `Entity.kill` → `die`;
//!   `LivingEntity.dropExperience` 1663-1667 needs
//!   `lastHurtByPlayerMemoryTime > 0` for a non-always dropper (a cow).
use super::edge_drops_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP: &str = "DropOp";

async fn rig(b: &Backend) -> Client {
    let a = op_player(b, OP, SPAWN).await;
    b.freeze().await;
    a
}

fn stone(count: i32, extra: &str) -> String {
    format!("{{Item:{{id:\"minecraft:stone\",count:{count}}}{extra}}}")
}

// ---------------------------------------------------------------------------
// Mob loot
// ---------------------------------------------------------------------------

/// Cow at (0.5, 64, 1.5) in a 1 x 2 stone pen that also holds the player at
/// (0.5, 64, 0.5); walls two high at x = -1 and 1 (z 0, 1), z = -1 and 2.
/// Returns (operator, cow position as paired).
async fn cow_pen(b: &Backend) -> (Client, [f64; 3]) {
    let a = rig(b).await;
    for y in [64, 65] {
        for p in [
            [-1, y, 0],
            [-1, y, 1],
            [1, y, 0],
            [1, y, 1],
            [0, y, -1],
            [0, y, 2],
        ] {
            b.set_block(p, "stone", &[]).await;
        }
    }
    let cow = b.summon_mob(&a, "cow", [0.5, 64.0, 1.5]).await;
    b.quiet().await;
    let pos = view_pos(&a, cow).expect("cow paired");
    (a, pos)
}

/// Kills the cow with `/kill` and returns (kill tick, loot item spawns).
async fn kill_cow(b: &Backend, a: &Client) -> (usize, Vec<(u64, i32, [f64; 3], [f64; 3])>) {
    let m = a.mark();
    cmd(
        b,
        a,
        "kill @e[type=minecraft:cow]",
        "commands.kill.success.single",
    )
    .await;
    let ev = a.events_since(m);
    let items = added(&ev, vanilla::entity_type("item"));
    assert!(
        !items.is_empty(),
        "PRECONDITION: a killed cow drops at least one beef (`loot_table/entities/cow.json`, \
         beef count uniform 1-3):\n{}",
        fmt_events(&ev)
    );
    (m, items)
}

/// VANILLA: module docs (`spawnAtLocation` offset 0, `ItemEntity` 5-arg
///   constructor motion).
/// EXPECT: every loot item is paired at the cow's exact position, with
///   velocity y = 0.2 and |x|, |z| <= 0.1, and carries beef or leather.
/// WHY: LpVec3 error 1/32766 on velocity; positions are exact doubles.
/// DETECTS: loot spawned at eye height or block centre, block-drop
///   (`popResource`) jitter applied to mob loot, zero or player-toss motion.
async fn mob_loot_spawn(b: &Backend) {
    let (a, cow) = cow_pen(b).await;
    let (m, items) = kill_cow(b, &a).await;
    step(b, 1).await;
    let ev = a.events_since(m);
    for (_, id, pos, vel) in &items {
        assert_eq!(
            *pos, cow,
            "loot item {id} position (vanilla: the cow's position)"
        );
        assert!(
            (vel[1] - 0.2).abs() <= LP && vel[0].abs() <= 0.1 + LP && vel[2].abs() <= 0.1 + LP,
            "loot item {id} velocity {vel:?}: vanilla (U[-0.1,0.1), 0.2, U[-0.1,0.1))"
        );
        let what = item_data(&ev, *id);
        assert!(
            matches!(
                what.as_ref().map(|w| w.0.as_str()),
                Some("beef" | "leather")
            ),
            "loot item {id} DATA_ITEM {what:?}: vanilla beef or leather"
        );
    }
    a.assert_healthy();
}

/// VANILLA: `spawnAtLocation` → `setDefaultPickUpDelay()` = 10; the pen
///   keeps every loot item inside the player's pickup area.
/// EXPECT: each loot item's TakeItemEntity (collector = player) arrives
///   exactly 10 ticks after it was paired, none earlier.
/// DETECTS: player-toss delay (40) or no delay on mob loot, wall-clock delays.
async fn mob_loot_delay(b: &Backend) {
    let (a, _) = cow_pen(b).await;
    let (m, items) = kill_cow(b, &a).await;
    let ids: Vec<i32> = items.iter().map(|i| i.1).collect();
    let ev = wait(b, &a, m, 20, "every loot item taken", |ev| {
        ids.iter().all(|id| !takes_of(ev, *id).is_empty())
    })
    .await;
    let me = a.st().entity;
    for (t0, id, _, _) in &items {
        let t = takes_of(&ev, *id);
        assert_eq!(
            t.iter().map(|x| (x.0 - t0, x.2)).collect::<Vec<_>>(),
            vec![(10, me)],
            "loot item {id}: (ticks after spawn, collector) of TakeItemEntity"
        );
    }
    a.assert_healthy();
}

/// VANILLA: module docs (`dropExperience` needs a recent player hurt; a cow
///   is not an always-dropper).
/// EXPECT: after `/kill` of a cow: loot items, but no experience_orb within
///   5 ticks.
/// DETECTS: XP for command kills, XP awarded regardless of killer.
async fn command_kill_no_orb(b: &Backend) {
    let (a, _) = cow_pen(b).await;
    let (m, _) = kill_cow(b, &a).await;
    step(b, 5).await;
    let ev = a.events_since(m);
    assert!(
        added(&ev, vanilla::entity_type("experience_orb")).is_empty(),
        "`/kill` of a cow spawned an experience orb:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// Summoned items
// ---------------------------------------------------------------------------

/// VANILLA: `/summon` creates the entity with the type constructor
///   (`ItemEntity(EntityType, Level)` 61-68) and loads NBT; without
///   `Motion` the motion stays `Vec3.ZERO`; AddEntity data is 0.
/// EXPECT: AddEntity velocity (0, 0, 0) and the requested position.
/// DETECTS: the 5-argument constructor's random toss applied to summons.
async fn summon_zero_motion(b: &Backend) {
    let a = rig(b).await;
    let (_, _, pos, vel) = summon(b, &a, "item", [3.5, 64.0, 0.5], &stone(1, "")).await;
    assert_eq!(pos, [3.5, 64.0, 0.5], "summoned item position");
    assert!(
        vel.iter().all(|v| v.abs() <= LP),
        "summoned item velocity {vel:?}: vanilla zero"
    );
    a.assert_healthy();
}

/// VANILLA: `tick` decrements `pickupDelay` once per item tick before the
///   player's touch in the same server tick.
/// EXPECT: an item summoned on the player with PickupDelay 5 is taken
///   exactly 5 ticks after it was paired, never earlier.
/// DETECTS: off-by-one delays, delays counted by the player, wall clock.
async fn pickup_delay_five(b: &Backend) {
    let a = rig(b).await;
    let m = a.mark();
    let (t0, id, _, _) = summon(b, &a, "item", SPAWN, &stone(1, ",PickupDelay:5s")).await;
    let ev = wait(b, &a, m, 10, "pickup", |ev| !takes_of(ev, id).is_empty()).await;
    let t = takes_of(&ev, id);
    assert_eq!(
        t[0].0 - t0,
        5,
        "ticks from pairing to TakeItemEntity: {t:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `tick` 124: `pickupDelay > 0 && pickupDelay != 32767` →
///   decrement; `addAdditionalSaveData` writes it as a short.
/// EXPECT: after 100 item ticks `/data get ... PickupDelay` prints
///   `want` (32767 stays 32767s; 32766 becomes 32666s).
/// DETECTS: the never-pick-up sentinel counting down, or every large delay
///   treated as infinite.
async fn pickup_delay_sentinel(b: &Backend, start: i32, want: &str) {
    let a = rig(b).await;
    let u = fixed_uuid(0x0ed9, 1, 2, start);
    summon(
        b,
        &a,
        "item",
        [5.5, 64.0, 0.5],
        &stone(1, &format!(",PickupDelay:{start}s,UUID:{}", uuid_nbt(u))),
    )
    .await;
    step(b, 100).await;
    let got = data_get(b, &a, u, "PickupDelay").await;
    assert_eq!(got, want, "PickupDelay after 100 ticks (start {start})");
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// Pickup area
// ---------------------------------------------------------------------------

/// VANILLA: module docs (`aiStep` area: player box (0.2..0.8, 64..65.8,
///   0.2..0.8) inflated by (1, 0.5, 1) → x, z in (-0.8, 1.8), y in
///   (63.5, 66.3); item box half width 0.125, height 0.25; strict overlap).
/// SETUP: a NoGravity stone item (pickup delay 0) at `pos`, player at
///   (0.5, 64, 0.5).
/// EXPECT: `inside` → TakeItemEntity (collector = player) within 3 ticks;
///   otherwise none within 20 ticks.
/// WHY: x = 1.915 → item min x 1.79 < 1.8; x = 1.935 → 1.81. y = 66.29 <
///   66.3; y = 66.31. The corner case (1.915, 1.915) is 1.98 blocks away
///   diagonally: the area is a box, not a radius.
/// DETECTS: spherical or enlarged pickup ranges, a missing 0.5 vertical
///   inflation, off-by-one box edges.
async fn pickup_area(b: &Backend, pos: [f64; 3], inside: bool) {
    let a = rig(b).await;
    let m = a.mark();
    let (_, id, _, _) = summon(b, &a, "item", pos, &stone(1, ",NoGravity:1b")).await;
    let me = a.st().entity;
    if inside {
        let ev = wait(b, &a, m, 3, "pickup inside the area", |ev| {
            !takes_of(ev, id).is_empty()
        })
        .await;
        assert_eq!(
            takes_of(&ev, id)
                .iter()
                .map(|t| (t.2, t.3))
                .collect::<Vec<_>>(),
            vec![(me, 1)],
            "TakeItemEntity (collector, amount) for item at {pos:?}"
        );
    } else {
        step(b, 20).await;
        let ev = a.events_since(m);
        assert!(
            takes_of(&ev, id).is_empty(),
            "item at {pos:?} is outside vanilla's pickup area but was taken:\n{}",
            fmt_events(&ev)
        );
    }
    a.assert_healthy();
}

/// VANILLA: `aiStep` touches entities only while `!isSpectator()`; creative
///   players pick items up (no game-mode check besides spectator).
/// EXPECT: after `/gamemode <mode>`, an item on the player: creative →
///   TakeItemEntity within 3 ticks; spectator → none within 20 ticks.
/// DETECTS: spectators collecting items, creative players ignoring them.
async fn pickup_game_mode(b: &Backend, mode: &str, picks: bool) {
    let a = rig(b).await;
    cmd(
        b,
        &a,
        &format!("gamemode {mode}"),
        "commands.gamemode.success.self",
    )
    .await;
    place(b, &a, OP, SPAWN).await;
    let m = a.mark();
    let (_, id, _, _) = summon(b, &a, "item", SPAWN, &stone(1, "")).await;
    if picks {
        wait(b, &a, m, 3, "creative pickup", |ev| {
            !takes_of(ev, id).is_empty()
        })
        .await;
    } else {
        step(b, 20).await;
        let ev = a.events_since(m);
        assert!(
            takes_of(&ev, id).is_empty(),
            "a {mode} player picked up an item:\n{}",
            fmt_events(&ev)
        );
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// Partial pickup
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/player/Inventory.java` `add(int, ItemStack)`
///   247-283 loops `addResource` while the count shrinks and returns
///   `itemStack.getCount() < lastSize`, where `lastSize` is the count before
///   the LAST pass. A stack that only partly fits shrinks in the first pass
///   and not in the second, so `add` returns false: `playerTouch` 362 then
///   skips `take` (no TakeItemEntity) although the entity's own stack object
///   was shrunk in place, and nothing calls `setItem`, so `DATA_ITEM` is not
///   re-sent. A stack that fits completely ends empty: `add` returns true,
///   `take(this, orgCount)` and `discard`.
/// SETUP: inventory full of 64 dirt except main slot 9 = 62 stone (room
///   for 2 stone); a stone item of `count` on the player.
/// EXPECT: count 2 → TakeItemEntity (player, 2) and RemoveEntities.
///   count 5 → within 3 ticks no TakeItemEntity, no RemoveEntities, no new
///   DATA_ITEM, slot 9 = 64; after `/clear` the player takes the remainder
///   with TakeItemEntity amount 3 (the shrunk server stack) and the entity
///   is removed.
/// DETECTS: a partial pickup reported as a take, the remainder lost or not
///   shrunk, an exactly fitting item left behind.
async fn partial_pickup(b: &Backend, count: i32) {
    let a = rig(b).await;
    let mut slots: Vec<(usize, &str, i32)> = (0..36)
        .filter(|i| *i != 9)
        .map(|i| (i, "dirt", 64))
        .collect();
    slots.push((9, "stone", 62));
    inventory(b, &a, OP, &slots).await;
    let me = a.st().entity;
    let m = a.mark();
    let (_, id, _, _) = summon(b, &a, "item", SPAWN, &stone(count, "")).await;
    if count == 2 {
        let ev = wait(b, &a, m, 3, "pickup", |ev| !takes_of(ev, id).is_empty()).await;
        step(b, 1).await;
        let ev2 = a.events_since(m);
        assert_eq!(
            takes_of(&ev2, id)
                .iter()
                .map(|t| (t.2, t.3))
                .collect::<Vec<_>>(),
            vec![(me, 2)],
            "TakeItemEntity (collector, amount) for an exactly fitting item:\n{}",
            fmt_events(&ev)
        );
        assert!(
            removed_at(&ev2, id).is_some(),
            "an exactly fitting item is removed"
        );
    } else {
        step(b, 3).await;
        let ev = a.events_since(m);
        assert!(
            takes_of(&ev, id).is_empty() && removed_at(&ev, id).is_none(),
            "partial pickup: vanilla sends no TakeItemEntity and keeps the entity:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            item_data(&ev, id),
            Some(("stone".to_string(), count)),
            "partial pickup: vanilla does not re-send DATA_ITEM (only the pairing value)"
        );
        b.refresh_inventory(&a).await;
        let s9 = slot(&a, 9);
        assert_eq!(
            (s9.name(), s9.count),
            ("stone", 64),
            "main slot 9 after the partial pickup"
        );
        let m2 = a.mark();
        cmd(
            b,
            &a,
            &format!("clear {OP}"),
            "commands.clear.success.single",
        )
        .await;
        let ev = wait(b, &a, m2, 3, "remainder pickup", |ev| {
            !takes_of(ev, id).is_empty()
        })
        .await;
        step(b, 1).await;
        let ev2 = a.events_since(m2);
        assert_eq!(
            takes_of(&ev2, id)
                .iter()
                .map(|t| (t.2, t.3))
                .collect::<Vec<_>>(),
            vec![(me, count - 2)],
            "TakeItemEntity for the remainder after making room:\n{}",
            fmt_events(&ev)
        );
        assert!(
            removed_at(&ev2, id).is_some(),
            "the remainder entity is removed"
        );
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// Owner and Thrower
// ---------------------------------------------------------------------------

/// VANILLA: module docs (`Owner` = `target` gates pickup; `Thrower` does
///   not; TakeItemEntity goes to every tracking player).
/// SETUP: operator A at (0.5, 64, 0.5); B at (0.5, 64, 1.5) when `b_near`,
///   else (5.5, 64, 0.5); an item at (0.5, 64, 1.0) (inside both areas when
///   B is near) with tag `tag` = Owner or Thrower naming `who` (A or B).
/// EXPECT: the collector is `want` ("A" or "B"), and A observes the
///   TakeItemEntity naming that collector.
/// DETECTS: Owner ignored, Thrower treated as Owner, TakeItemEntity sent
///   only to the collector.
async fn owner_thrower(b: &Backend, tag: &str, who: &str, b_near: bool, want: &str) {
    let a = rig(b).await;
    let bb = b.join("DropOther").await;
    b.quiet().await;
    let bpos = if b_near {
        [0.5, 64.0, 1.5]
    } else {
        [5.5, 64.0, 0.5]
    };
    place(b, &bb, "DropOther", bpos).await;
    let (a_id, a_uuid) = {
        let st = a.st();
        (st.entity, st.uuid)
    };
    let (b_id, b_uuid) = {
        let st = bb.st();
        (st.entity, st.uuid)
    };
    let u = if who == "A" { a_uuid } else { b_uuid };
    let m = a.mark();
    let (_, id, _, _) = summon(
        b,
        &a,
        "item",
        [0.5, 64.0, 1.0],
        &stone(1, &format!(",{tag}:{}", uuid_nbt(u))),
    )
    .await;
    let ev = wait(b, &a, m, 10, "pickup", |ev| !takes_of(ev, id).is_empty()).await;
    let want_id = if want == "A" { a_id } else { b_id };
    assert_eq!(
        takes_of(&ev, id).iter().map(|t| t.2).collect::<Vec<_>>(),
        vec![want_id],
        "collector of an item with {tag} = {who} (A = {a_id}, B = {b_id})"
    );
    a.assert_healthy();
    bb.assert_healthy();
}

dual! {
    mob_loot_item_spawns_at_mob_position_with_vanilla_motion / stock_mob_loot_item_spawns_at_mob_position_with_vanilla_motion => mob_loot_spawn();
    mob_loot_item_pickup_delay_is_10_ticks / stock_mob_loot_item_pickup_delay_is_10_ticks => mob_loot_delay();
    command_killed_cow_drops_no_experience_orb / stock_command_killed_cow_drops_no_experience_orb => command_kill_no_orb();
    summoned_item_without_motion_has_zero_velocity / stock_summoned_item_without_motion_has_zero_velocity => summon_zero_motion();
    summoned_item_pickup_delay_5_taken_on_tick_5 / stock_summoned_item_pickup_delay_5_taken_on_tick_5 => pickup_delay_five();
    pickup_delay_32767_never_counts_down / stock_pickup_delay_32767_never_counts_down => pickup_delay_sentinel(32767, "32767s");
    pickup_delay_32766_counts_down / stock_pickup_delay_32766_counts_down => pickup_delay_sentinel(32766, "32666s");
    pickup_area_x_just_inside / stock_pickup_area_x_just_inside => pickup_area([1.915, 64.5, 0.5], true);
    pickup_area_x_just_outside / stock_pickup_area_x_just_outside => pickup_area([1.935, 64.5, 0.5], false);
    pickup_area_negative_x_just_inside / stock_pickup_area_negative_x_just_inside => pickup_area([-0.915, 64.5, 0.5], true);
    pickup_area_negative_x_just_outside / stock_pickup_area_negative_x_just_outside => pickup_area([-0.935, 64.5, 0.5], false);
    pickup_area_z_just_inside / stock_pickup_area_z_just_inside => pickup_area([0.5, 64.5, 1.915], true);
    pickup_area_z_just_outside / stock_pickup_area_z_just_outside => pickup_area([0.5, 64.5, 1.935], false);
    pickup_area_above_just_inside / stock_pickup_area_above_just_inside => pickup_area([0.5, 66.29, 0.5], true);
    pickup_area_above_just_outside / stock_pickup_area_above_just_outside => pickup_area([0.5, 66.31, 0.5], false);
    pickup_area_is_a_box_corner_inside / stock_pickup_area_is_a_box_corner_inside => pickup_area([1.915, 64.5, 1.915], true);
    creative_player_picks_up_items / stock_creative_player_picks_up_items => pickup_game_mode("creative", true);
    spectator_never_picks_up_items / stock_spectator_never_picks_up_items => pickup_game_mode("spectator", false);
    partial_fit_is_silent_and_shrinks_entity_stack / stock_partial_fit_is_silent_and_shrinks_entity_stack => partial_pickup(5);
    exactly_fitting_pickup_removes_item / stock_exactly_fitting_pickup_removes_item => partial_pickup(2);
    owner_tag_gives_item_only_to_owner / stock_owner_tag_gives_item_only_to_owner => owner_thrower("Owner", "B", true, "B");
    owner_tag_of_first_player_lets_first_take / stock_owner_tag_of_first_player_lets_first_take => owner_thrower("Owner", "A", true, "A");
    owner_tag_of_absent_player_blocks_pickup_by_other / stock_owner_tag_of_absent_player_blocks_pickup_by_other => owner_absent();
    thrower_tag_does_not_restrict_pickup / stock_thrower_tag_does_not_restrict_pickup => owner_thrower("Thrower", "B", false, "A");
}

/// VANILLA: `playerTouch` refuses every player whose UUID differs from
///   `target`, even when the owner is far away.
/// EXPECT: an item with Owner = B lying on A (B 5 blocks away) is never
///   taken within 20 ticks.
/// DETECTS: Owner only giving priority instead of exclusivity.
async fn owner_absent(b: &Backend) {
    let a = rig(b).await;
    let bb = b.join("DropOther").await;
    b.quiet().await;
    place(b, &bb, "DropOther", [5.5, 64.0, 0.5]).await;
    let b_uuid = bb.st().uuid;
    let m = a.mark();
    let (_, id, _, _) = summon(
        b,
        &a,
        "item",
        SPAWN,
        &stone(1, &format!(",Owner:{}", uuid_nbt(b_uuid))),
    )
    .await;
    step(b, 20).await;
    let ev = a.events_since(m);
    assert!(
        takes_of(&ev, id).is_empty(),
        "an item owned by another player was taken:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
    bb.assert_healthy();
}
