//! Item entities: spawn packets, metadata, pickup, merging, lifetime,
//! lava, movement sync cadence.
//!
//! VANILLA:
//! - `world/entity/item/ItemEntity.java`: gravity 0.04 (`getDefaultGravity`),
//!   `LIFETIME = 6000` (discard when `age >= 6000` after `++age`), merge check
//!   every 2 ticks if the block position changed else every 40
//!   (`tickCount % rate == 0`), merge box `inflate(0.5, 0, 0.5)`, merge only
//!   if `count < maxStackSize` for both and the sum fits
//!   (`areMergable`), the smaller stack is merged into the larger
//!   (`tryToMerge`), `playerTouch` → `Inventory.add` → `take(this, orgCount)`.
//! - `world/entity/LivingEntity.java` `createItemStackToDrop` (thrown from
//!   hand, not random): position `(x, eyeY - 0.3, z)`, pickup delay 40,
//!   velocity `(-sinY*cosX*0.3 + cos(a)*p, -sinX*0.3 + 0.1 + (r1 - r2)*0.1,
//!   cosY*cosX*0.3 + sin(a)*p)` with `a = nextFloat()*2π`,
//!   `p = 0.02*nextFloat()`, r1, r2 = nextFloat() (the decompiled source
//!   reuses the name `dir` for sinX and for `a`).
//!   `take` sends ClientboundTakeItemEntityPacket(item, collector, orgCount)
//!   to players tracking the item.
//! - `world/level/block/Block.java` `popResource(level, pos, stack)`:
//!   position `pos + 0.5 + U[-0.25, 0.25)` (y also `- 0.125`, half the 0.25
//!   item height), velocity from `ItemEntity(level, x, y, z, stack)`:
//!   `(U[-0.1, 0.1), 0.2, U[-0.1, 0.1))`, `setDefaultPickUpDelay()` = 10.
//! - `world/entity/player/Player.java` `aiStep`: pickup area =
//!   `getBoundingBox().inflate(1.0, 0.5, 1.0)`; player box 0.6 x 1.8,
//!   item box 0.25 x 0.25 (`EntityTypes.PLAYER`/`ITEM`).
//! - Tick order: `MinecraftServer.tickChildren` ticks levels (entities)
//!   before connections (`ServerPlayer.doTick` → pickup).
//! - `server/level/ServerEntity.java`: pairing = AddEntity (position base,
//!   last sent movement, data 0) then SetEntityData with non-default values
//!   (only DATA_ITEM); `EntityTypes.ITEM` `updateInterval(20)`; movement
//!   packets only when `needsSync`, `tickCount % 20 == 0` or dirty data;
//!   resting position resent with `tickCount % 60 == 0`.
//! - Pickup sound: no server-side `ITEM_PICKUP` sound exists outside
//!   `GiveCommand`/`AdvancementRewards` (grep of `SoundEvents.ITEM_PICKUP`),
//!   the client plays it from the TakeItemEntity packet.
//! FIXTURE NOTES: oak_sapling (`Blocks.OAK_SAPLING ... instabreak()`, loot
//! table `blocks/oak_sapling.json` drops itself) is used for block drops
//! because it breaks instantly on START_DESTROY_BLOCK. Stone fixtures
//! build walls that keep items inside a known cell.
use super::*;

/// LpVec3 quantisation error for |v| <= 1 (`LpVec3.write`: scale 1,
/// `round((v * 0.5 + 0.5) * 32766)` → max error 1/32766).
const LP: f64 = 1.0 / 32766.0;

fn in_range(v: f64, lo: f64, hi: f64) -> bool {
    v >= lo - LP && v <= hi + LP
}
async fn stone_at(s: &Server, cells: &[[i32; 3]]) {
    for c in cells {
        s.fixture_block(*c, "stone", &[]).await;
    }
    s.tick(1).await;
}
/// Walks Alice in 0.25-block steps (one per tick) to `to`.
async fn walk(s: &Server, a: &Client, to: [f64; 3]) {
    let from = a.position();
    let d = ((to[0] - from[0]).powi(2) + (to[2] - from[2]).powi(2)).sqrt();
    let n = (d / 0.25).ceil().max(1.0) as usize;
    for i in 1..=n {
        let t = i as f64 / n as f64;
        a.move_to(
            [
                from[0] + (to[0] - from[0]) * t,
                to[1],
                from[2] + (to[2] - from[2]) * t,
            ],
            true,
        );
        s.tick(1).await;
    }
}
fn take_items(ev: &[Event]) -> Vec<(u64, i32, i32, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::TakeItem {
                item,
                collector,
                amount,
            } => Some((e.tick, item, collector, amount)),
            _ => None,
        })
        .collect()
}
fn removed(ev: &[Event], id: i32) -> Option<u64> {
    ev.iter().find_map(|e| match &e.pkt {
        Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
        _ => None,
    })
}
fn data_item(ev: &[Event], id: i32) -> Option<(String, i32)> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(k, v)| match v {
            MetaValue::Stack(s) if *k == ITEM_DATA_INDEX => Some((s.name().to_string(), s.count)),
            _ => None,
        }),
        _ => None,
    })
}
/// Q-drop setup: Alice at (0.5, 64, 0.5) facing +Z (yaw 0, pitch 0) with a
/// two-high stone wall at z = 1 so the item stops in her cell.
async fn walled_drop_setup(slots: &[Slot3]) -> (Server, Client) {
    let (s, a) = setup(slots).await;
    a.send(out::move_pos_rot([0.5, 64.0, 0.5], 0.0, 0.0, true));
    s.tick(1).await;
    stone_at(&s, &[[0, 64, 1], [0, 65, 1]]).await;
    (s, a)
}
/// Breaks an oak sapling at `cell` (instabreak) and returns the spawn.
async fn break_sapling(
    s: &Server,
    a: &Client,
    cell: [i32; 3],
    seq: i32,
) -> (u64, i32, [f64; 3], [f64; 3], i32) {
    s.fixture_block(cell, "oak_sapling", &[]).await;
    s.tick(1).await;
    let m = a.mark();
    a.send(out::player_action(act::START_DESTROY_BLOCK, cell, 1, seq));
    await_item_spawn(s, a, m, 5, "oak_sapling block drop").await
}

// ---- spawn packet ------------------------------------------------------------

/// VANILLA: dropped stacks are `EntityTypes.ITEM`; `ClientboundAddEntityPacket(entity,
/// serverEntity)` uses data 0.
/// EXPECT: AddEntity kind == item registry id, data == 0.
/// DETECTS: wrong entity type, non-zero data field.
#[tokio::test(start_paused = true)]
async fn drop_spawn_is_item_entity_with_data_zero() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    let (_, _, _, _, data) = await_item_spawn(&s, &a, m, 5, "Q drop spawns an item").await;
    assert_eq!(data, 0);
    a.assert_healthy();
}
/// VANILLA: Q drop position = (x, eyeY - 0.3, z) = feet + 1.62F - 0.3F.
/// EXPECT: AddEntity position (0.5, 64 + 1.32, 0.5).
/// WHY: tolerance 1e-6 covers the float constants widened to double.
/// DETECTS: drops spawned at the feet/eyes.
#[tokio::test(start_paused = true)]
async fn drop_spawn_position_is_eye_minus_0_3() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let p = a.position();
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    let (_, _, pos, _, _) = await_item_spawn(&s, &a, m, 5, "Q drop").await;
    let want = [p[0], p[1] + f64::from(1.62f32) - f64::from(0.3f32), p[2]];
    for i in 0..3 {
        assert!(
            (pos[i] - want[i]).abs() <= 1e-6,
            "spawn {pos:?}, vanilla {want:?}"
        );
    }
    a.assert_healthy();
}
/// VANILLA: pairing sends SetEntityData with `getNonDefaultValues()`: for a
/// fresh item only DATA_ITEM (index 8) differs from its default.
/// EXPECT: the first SetEntityData for the item is exactly [(8, 1 stone)],
/// and it follows the AddEntity.
/// DETECTS: wrong DATA_ITEM index, extra default values, missing metadata
/// (the vanilla client renders nothing without it).
#[tokio::test(start_paused = true)]
async fn drop_spawn_metadata_is_only_data_item_index_8() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    let (_, id, _, _, _) = await_item_spawn(&s, &a, m, 5, "Q drop").await;
    let ev = a.events_since(m);
    let add_seq = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::AddEntity { id: i, .. } if i == id))
        .unwrap();
    let first = ev
        .iter()
        .position(|e| matches!(&e.pkt, Cb::EntityData { id: i, .. } if *i == id));
    let Some(fi) = first else {
        panic!("no SetEntityData for item {id}:\n{}", brief(&ev))
    };
    assert!(fi > add_seq, "metadata must follow AddEntity");
    let Cb::EntityData { values, .. } = &ev[fi].pkt else {
        unreachable!()
    };
    let keys: Vec<u8> = values.iter().map(|v| v.0).collect();
    assert_eq!(keys, vec![ITEM_DATA_INDEX], "pairing metadata indices");
    assert_eq!(data_item(&ev[..=fi], id), Some(("stone".into(), 1)));
    a.assert_healthy();
}
/// VANILLA: `Mth.createInsecureUUID`: version nibble 4, IETF variant (top
/// bits 10); distinct entities get distinct UUIDs.
/// EXPECT: both dropped items have version-4/variant-2 UUIDs that differ.
/// DETECTS: zero or duplicated UUIDs (client entity map collisions).
#[tokio::test(start_paused = true)]
async fn drop_spawn_uuids_are_random_v4_and_distinct() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    s.tick(2).await;
    a.send(action(act::DROP_ITEM));
    s.tick(3).await;
    let ev = a.events_since(m);
    let kind = vanilla::entity_type("item");
    let uuids: Vec<[u8; 16]> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::AddEntity { uuid, kind: k, .. } if *k == kind => Some(*uuid),
            _ => None,
        })
        .collect();
    assert_eq!(uuids.len(), 2, "two drops expected:\n{}", brief(&ev));
    for u in &uuids {
        assert_eq!((u[6] >> 4, u[8] >> 6), (4, 2), "uuid {u:?}");
    }
    assert_ne!(uuids[0], uuids[1]);
    a.assert_healthy();
}

async fn drop_with_rotation(yaw: f32, pitch: f32) -> [f64; 3] {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    a.send(out::move_pos_rot([0.5, 64.0, 0.5], yaw, pitch, true));
    s.tick(1).await;
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    let (_, _, _, vel, _) = await_item_spawn(&s, &a, m, 5, "Q drop").await;
    a.assert_healthy();
    vel
}
/// VANILLA: yaw 0, pitch 0: velocity x = cos(a)*p ∈ (-0.02, 0.02),
/// y = 0.1 + (r1 - r2)*0.1 ∈ (0, 0.2), z = 0.3 + sin(a)*p ∈ (0.28, 0.32).
/// EXPECT: AddEntity velocity within these bounds (± LpVec3 error).
/// DETECTS: wrong throw speed/direction, missing upward component.
#[tokio::test(start_paused = true)]
async fn drop_velocity_bounds_facing_south() {
    let v = drop_with_rotation(0.0, 0.0).await;
    assert!(
        in_range(v[0], -0.02, 0.02) && in_range(v[1], 0.0, 0.2) && in_range(v[2], 0.28, 0.32),
        "velocity {v:?}"
    );
}
/// VANILLA: yaw 90 (facing -X): -sin(90°)*0.3 = -0.3 on x, z ≈ 0 ± 0.02.
/// EXPECT: x ∈ [-0.32, -0.28], z ∈ [-0.02, 0.02].
/// DETECTS: yaw sign/axis errors.
#[tokio::test(start_paused = true)]
async fn drop_velocity_follows_yaw_90() {
    let v = drop_with_rotation(90.0, 0.0).await;
    assert!(
        in_range(v[0], -0.32, -0.28) && in_range(v[2], -0.02, 0.02) && in_range(v[1], 0.0, 0.2),
        "velocity {v:?}"
    );
}
/// VANILLA: pitch 90 (looking down): cosX = 0 → horizontal only the random
/// part (|.| < 0.02); y = -0.3 + 0.1 + (r1 - r2)*0.1 ∈ (-0.3, -0.1).
/// EXPECT: downward throw.
/// DETECTS: pitch ignored (items always thrown forward/up).
#[tokio::test(start_paused = true)]
async fn drop_velocity_follows_pitch_down() {
    let v = drop_with_rotation(0.0, 90.0).await;
    assert!(
        in_range(v[0], -0.02, 0.02) && in_range(v[2], -0.02, 0.02) && in_range(v[1], -0.3, -0.1),
        "velocity {v:?}"
    );
}
/// VANILLA: pitch -90 (looking up): y = 0.3 + 0.1 ± 0.1 ∈ (0.3, 0.5).
/// EXPECT: upward throw, horizontal |.| < 0.02.
/// DETECTS: pitch ignored.
#[tokio::test(start_paused = true)]
async fn drop_velocity_follows_pitch_up() {
    let v = drop_with_rotation(0.0, -90.0).await;
    assert!(
        in_range(v[0], -0.02, 0.02) && in_range(v[2], -0.02, 0.02) && in_range(v[1], 0.3, 0.5),
        "velocity {v:?}"
    );
}
/// VANILLA: three `random.nextFloat()` draws per drop perturb the velocity;
/// six drops with the same rotation cannot all have identical velocity
/// (probability 0 for vanilla's 24-bit floats beyond 2^-24 per draw).
/// EXPECT: at least two distinct spawn velocities among six drops.
/// DETECTS: deterministic, unrandomised throws.
#[tokio::test(start_paused = true)]
async fn drop_velocity_is_randomised() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let m = a.mark();
    for _ in 0..6 {
        a.send(action(act::DROP_ITEM));
        s.tick(1).await;
    }
    s.tick(2).await;
    let v: Vec<[f64; 3]> = item_spawns(&a.events_since(m))
        .iter()
        .map(|s| s.3)
        .collect();
    assert_eq!(v.len(), 6);
    assert!(
        v.iter().any(|x| x != &v[0]),
        "all six throws identical: {v:?}"
    );
    a.assert_healthy();
}
/// VANILLA: block drop position: x, z ∈ [b + 0.25, b + 0.75), y ∈
/// [b + 0.125, b + 0.625) (`popResource`, half item height 0.125).
/// EXPECT: AddEntity position inside these bounds for a sapling at (4,64,0).
/// DETECTS: drops at the block corner/centre-only, wrong height offset.
#[tokio::test(start_paused = true)]
async fn block_drop_spawn_position_bounds() {
    let (s, a) = setup(&[]).await;
    let (_, _, pos, _, _) = break_sapling(&s, &a, [4, 64, 0], 1).await;
    assert!(
        pos[0] >= 4.25
            && pos[0] < 4.75
            && pos[1] >= 64.125
            && pos[1] < 64.625
            && pos[2] >= 0.25
            && pos[2] < 0.75,
        "spawn {pos:?}"
    );
    a.assert_healthy();
}
/// VANILLA: block drop velocity `(nextDouble()*0.2 - 0.1, 0.2, nextDouble()*0.2 - 0.1)`.
/// EXPECT: y = 0.2 (± LpVec3), x, z ∈ [-0.1, 0.1].
/// DETECTS: missing pop-up, unbounded scatter.
#[tokio::test(start_paused = true)]
async fn block_drop_spawn_velocity() {
    let (s, a) = setup(&[]).await;
    let (_, _, _, vel, _) = break_sapling(&s, &a, [4, 64, 0], 1).await;
    assert!(
        in_range(vel[0], -0.1, 0.1) && (vel[1] - 0.2).abs() <= LP && in_range(vel[2], -0.1, 0.1),
        "velocity {vel:?}"
    );
    a.assert_healthy();
}
/// VANILLA: `blocks/oak_sapling.json` drops one oak_sapling.
/// EXPECT: DATA_ITEM = 1 oak_sapling.
/// DETECTS: wrong loot, wrong count.
#[tokio::test(start_paused = true)]
async fn block_drop_carries_one_sapling() {
    let (s, a) = setup(&[]).await;
    let m = a.mark();
    let (_, id, _, _, _) = break_sapling(&s, &a, [4, 64, 0], 1).await;
    s.tick(1).await;
    assert_eq!(
        data_item(&a.events_since(m), id),
        Some(("oak_sapling".into(), 1))
    );
    a.assert_healthy();
}

// ---- pickup ------------------------------------------------------------------

/// VANILLA: Q-dropped items have `setPickUpDelay(40)`; the item ticks
/// (decrementing the delay) before the player ticks in the same server tick,
/// so a player standing on it collects it on the 40th tick after the drop.
/// EXPECT: TakeItemEntity exactly 40 ticks after the DROP_ITEM is sent.
/// WHY: the packet is processed between ticks; ticks 1..40 decrement the
/// delay 40 → 0 and the tick-40 player touch succeeds.
/// DETECTS: wall-clock delays, 2 s rounding, instant re-pickup.
#[tokio::test(start_paused = true)]
async fn pickup_delay_of_q_drop_is_40_ticks() {
    let (s, a) = walled_drop_setup(&[(36, "stone", 10)]).await;
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    let t = s
        .until(&a, 80, "pickup of the Q-dropped item", |st| {
            st.events[m..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::TakeItem { .. }))
        })
        .await;
    assert_eq!(
        t,
        40,
        "ticks from DROP_ITEM to TakeItemEntity:\n{}",
        brief(&a.events_since(m))
    );
    a.assert_healthy();
}
/// VANILLA: block drops use `setDefaultPickUpDelay()` = 10 ticks.
/// EXPECT: a player standing in the broken block's cell receives the
/// TakeItemEntity exactly 10 ticks after the break.
/// DETECTS: player-drop delay applied to block drops, no delay.
#[tokio::test(start_paused = true)]
async fn pickup_delay_of_block_drop_is_10_ticks() {
    let (s, a) = setup(&[]).await;
    s.fixture_block([0, 64, 0], "oak_sapling", &[]).await;
    s.tick(1).await;
    let m = a.mark();
    a.send(out::player_action(
        act::START_DESTROY_BLOCK,
        [0, 64, 0],
        1,
        1,
    ));
    let t = s
        .until(&a, 60, "pickup of the block drop", |st| {
            st.events[m..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::TakeItem { .. }))
        })
        .await;
    assert_eq!(
        t,
        10,
        "ticks from break to TakeItemEntity:\n{}",
        brief(&a.events_since(m))
    );
    a.assert_healthy();
}
/// VANILLA: `take(item, orgCount)` → TakeItemEntity(item ID, collector =
/// player ID, amount = original count); full pickup discards the item →
/// RemoveEntities after the TakeItemEntity.
/// EXPECT: TakeItem (item, Alice, 1) then RemoveEntities [item].
/// DETECTS: wrong collector, wrong amount, missing removal, removal first.
#[tokio::test(start_paused = true)]
async fn pickup_sends_take_item_then_remove() {
    let (s, a) = setup(&[]).await;
    s.fixture_block([0, 64, 0], "oak_sapling", &[]).await;
    s.tick(1).await;
    let m = a.mark();
    a.send(out::player_action(
        act::START_DESTROY_BLOCK,
        [0, 64, 0],
        1,
        1,
    ));
    let (_, id, _, _, _) = await_item_spawn(&s, &a, m, 5, "block drop").await;
    s.until(&a, 60, "pickup", |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::TakeItem { .. }))
    })
    .await;
    s.tick(2).await;
    let ev = a.events_since(m);
    let takes = take_items(&ev);
    assert_eq!(
        takes.iter().map(|t| (t.1, t.2, t.3)).collect::<Vec<_>>(),
        vec![(id, a.entity(), 1)],
        "TakeItem packets"
    );
    let take_seq = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::TakeItem { .. }))
        .unwrap();
    let rem_seq = ev
        .iter()
        .position(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)));
    assert!(
        rem_seq.is_some_and(|r| r > take_seq),
        "RemoveEntities must follow TakeItem:\n{}",
        brief(&ev)
    );
    a.assert_healthy();
}
/// VANILLA: the server never sends `entity.item.pickup` for a pickup (the
/// vanilla client plays it on TakeItemEntity); a server sound would play twice.
/// EXPECT: no Sound/SoundEntity with entity.item.pickup around the pickup.
/// DETECTS: duplicated pickup sounds.
#[tokio::test(start_paused = true)]
async fn pickup_sends_no_pickup_sound() {
    let (s, a) = setup(&[]).await;
    s.fixture_block([0, 64, 0], "oak_sapling", &[]).await;
    s.tick(1).await;
    let m = a.mark();
    a.send(out::player_action(
        act::START_DESTROY_BLOCK,
        [0, 64, 0],
        1,
        1,
    ));
    s.until(&a, 60, "pickup", |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::TakeItem { .. }))
    })
    .await;
    s.tick(2).await;
    let snd = vanilla::sound("entity.item.pickup");
    let hits: Vec<_> = a.events_since(m).iter().filter(|e| matches!(e.pkt, Cb::Sound { sound, .. } | Cb::SoundEntity { sound, .. } if sound == snd)).map(|e| format!("{:?}", e.pkt)).collect();
    assert!(hits.is_empty(), "server-sent pickup sounds: {hits:?}");
    a.assert_healthy();
}

async fn pickup_target_case(init: &[Slot3], select: Option<i16>, expected: &[Slot3], ctx: &str) {
    let (s, a) = setup(init).await;
    if let Some(sel) = select {
        a.send(out::set_carried_item(sel));
        s.tick(1).await;
    }
    s.fixture_block([0, 64, 0], "oak_sapling", &[]).await;
    s.tick(1).await;
    let m = a.mark();
    a.send(out::player_action(
        act::START_DESTROY_BLOCK,
        [0, 64, 0],
        1,
        1,
    ));
    s.until(&a, 60, "pickup", |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::TakeItem { .. }))
    })
    .await;
    s.tick(2).await;
    click(&s, &a, -1, 0, PICKUP).await;
    assert_inv(&a, expected, None, ctx);
    a.assert_healthy();
}
/// VANILLA: `Inventory.add` with an empty inventory → `getFreeSlot()` = 0 →
/// menu slot 36.
/// EXPECT: 36 = 1 sapling.
/// DETECTS: pickups into main slots first.
#[tokio::test(start_paused = true)]
async fn pickup_into_empty_inventory_goes_to_slot_36() {
    pickup_target_case(
        &[],
        None,
        &[(36, "oak_sapling", 1)],
        "empty inventory pickup",
    )
    .await;
}
/// VANILLA: `getSlotWithRemainingSpace` checks the selected slot first.
/// EXPECT: selected 36 (5 saplings) → 6, slot 9 (5) unchanged.
/// DETECTS: lowest-index-first merging.
#[tokio::test(start_paused = true)]
async fn pickup_merges_into_selected_slot_first() {
    pickup_target_case(
        &[(9, "oak_sapling", 5), (36, "oak_sapling", 5)],
        None,
        &[(9, "oak_sapling", 5), (36, "oak_sapling", 6)],
        "selected first",
    )
    .await;
}
/// VANILLA: selected slot (38) empty → offhand checked next, then 0..35 in
/// order: Inventory 9 (menu 9) has the first partial stack (before any free
/// hotbar slot).
/// EXPECT: 9 = 6.
/// DETECTS: free-slot-before-merge ordering.
#[tokio::test(start_paused = true)]
async fn pickup_merges_into_partial_main_stack_before_free_hotbar() {
    pickup_target_case(
        &[(9, "oak_sapling", 5)],
        Some(2),
        &[(9, "oak_sapling", 6)],
        "merge into main",
    )
    .await;
}
/// VANILLA: offhand (Inventory 40) is checked right after the selected slot.
/// EXPECT: offhand 5 → 6; slot 9's 5 unchanged.
/// DETECTS: offhand ignored by pickups.
#[tokio::test(start_paused = true)]
async fn pickup_merges_into_offhand_before_main() {
    pickup_target_case(
        &[
            (36, "dirt", 1),
            (9, "oak_sapling", 5),
            (45, "oak_sapling", 5),
        ],
        None,
        &[
            (36, "dirt", 1),
            (9, "oak_sapling", 5),
            (45, "oak_sapling", 6),
        ],
        "offhand before main",
    )
    .await;
}
/// VANILLA: hotbar full (other items) → first free Inventory index is 9.
/// EXPECT: menu 9 = 1 sapling.
/// DETECTS: pickup refused when the hotbar is full.
#[tokio::test(start_paused = true)]
async fn pickup_with_full_hotbar_goes_to_slot_9() {
    let hot: Vec<Slot3> = (36..45).map(|i| (i, "dirt", 64)).collect();
    let mut want = hot.clone();
    want.push((9, "oak_sapling", 1));
    pickup_target_case(&hot, None, &want, "full hotbar").await;
}
/// VANILLA: `getFreeSlot` returns the lowest empty Inventory index: with
/// Inventory 0 (menu 36) occupied by dirt, the sapling goes to menu 37.
/// EXPECT: 37 = 1 sapling.
/// DETECTS: free-slot search order.
#[tokio::test(start_paused = true)]
async fn pickup_free_slot_order_after_selected() {
    pickup_target_case(
        &[(36, "dirt", 1)],
        None,
        &[(36, "dirt", 1), (37, "oak_sapling", 1)],
        "free slot order",
    )
    .await;
}

/// VANILLA: with a completely full inventory `Inventory.add` returns false →
/// no TakeItemEntity, the item stays.
/// EXPECT: no TakeItem within 40 ticks, item entity still present.
/// DETECTS: items deleted on touch, overfilled inventories.
#[tokio::test(start_paused = true)]
async fn pickup_refused_with_full_inventory() {
    let full: Vec<Slot3> = (9..45).map(|i| (i, "dirt", 64)).collect();
    let (s, a) = setup(&full).await;
    s.fixture_block([0, 64, 0], "oak_sapling", &[]).await;
    s.tick(1).await;
    let m = a.mark();
    a.send(out::player_action(
        act::START_DESTROY_BLOCK,
        [0, 64, 0],
        1,
        1,
    ));
    let (_, id, _, _, _) = await_item_spawn(&s, &a, m, 5, "block drop").await;
    s.tick(40).await;
    let ev = a.events_since(m);
    assert!(
        take_items(&ev).is_empty(),
        "unexpected TakeItem:\n{}",
        brief(&ev)
    );
    assert!(
        removed(&ev, id).is_none() && a.st().entities.contains_key(&id),
        "item must remain"
    );
    a.assert_healthy();
}
/// VANILLA: partial pickup: `Inventory.add` moves 4 of 10 into the only
/// stack with room (slot 9, 60 stone) and returns true; `take(this,
/// orgCount)` reports the ORIGINAL count (10); the entity keeps the rest and
/// is not removed.
/// EXPECT: TakeItem amount 10, no RemoveEntities, slot 9 = 64.
/// DETECTS: amount = picked count, entity deleted with the remainder lost,
/// pickup refused when only part fits.
#[tokio::test(start_paused = true)]
async fn pickup_partial_reports_original_count_and_keeps_entity() {
    let (s, a) = walled_drop_setup(&[(36, "stone", 10)]).await;
    let m = a.mark();
    a.send(action(act::DROP_ALL_ITEMS));
    let (_, id, _, _, _) = await_item_spawn(&s, &a, m, 5, "Ctrl+Q drop").await;
    let mut full: Vec<Slot3> = (10..45).map(|i| (i, "dirt", 64)).collect();
    full.push((9, "stone", 60));
    s.fixture_inventory(&a, &full).await;
    s.until(&a, 60, "partial pickup", |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::TakeItem { .. }))
    })
    .await;
    s.tick(3).await;
    let ev = a.events_since(m);
    assert_eq!(
        take_items(&ev)
            .iter()
            .map(|t| (t.1, t.3))
            .collect::<Vec<_>>(),
        vec![(id, 10)],
        "TakeItem (item, amount)"
    );
    assert!(
        removed(&ev, id).is_none(),
        "the remainder entity must stay:\n{}",
        brief(&ev)
    );
    click(&s, &a, -1, 0, PICKUP).await;
    let mut want = full.clone();
    want.retain(|e| e.0 != 9);
    want.push((9, "stone", 64));
    assert_inv(&a, &want, None, "after partial pickup");
    a.assert_healthy();
}
/// VANILLA: pickup area is the player box inflated by 0.5 vertically. An
/// item resting two blocks down in a 1x1 shaft next to the player
/// (item top <= 63.25 < feet - 0.5 = 63.5) is never collected.
/// EXPECT: no TakeItem within 40 ticks.
/// DETECTS: spherical/over-large pickup ranges.
#[tokio::test(start_paused = true)]
async fn pickup_range_excludes_item_below_vertical_reach() {
    let (s, a) = setup(&[]).await;
    a.move_to([1.5, 64.0, 0.5], true);
    s.tick(1).await;
    s.fixture_block([2, 63, 0], "air", &[]).await;
    s.fixture_block([2, 62, 0], "air", &[]).await;
    s.fixture_block([2, 62, 0], "oak_sapling", &[]).await;
    s.tick(1).await;
    let m = a.mark();
    a.send(out::player_action(
        act::START_DESTROY_BLOCK,
        [2, 62, 0],
        1,
        1,
    ));
    await_item_spawn(&s, &a, m, 5, "block drop in shaft").await;
    s.tick(40).await;
    assert!(
        take_items(&a.events_since(m)).is_empty(),
        "item below reach collected:\n{}",
        brief(&a.events_since(m))
    );
    a.assert_healthy();
}
/// VANILLA: horizontal pickup reach = player half width 0.3 + 1.0. Player at
/// x = 2.69 (box max 2.99, inflated 3.99); the item is walled inside cell
/// x ∈ [4, 5] so its box min x >= 4.0 → never intersects.
/// EXPECT: no TakeItem within 40 ticks.
/// DETECTS: pickup range > 1 block beyond the player box.
#[tokio::test(start_paused = true)]
async fn pickup_range_excludes_item_beyond_horizontal_reach() {
    let (s, a) = setup(&[]).await;
    stone_at(&s, &[[3, 64, 0], [5, 64, 0], [4, 64, -1], [4, 64, 1]]).await;
    walk(&s, &a, [2.69, 64.0, 0.5]).await;
    let m = a.mark();
    break_sapling(&s, &a, [4, 64, 0], 1).await;
    s.tick(40).await;
    assert!(
        take_items(&a.events_since(m)).is_empty(),
        "item beyond reach collected:\n{}",
        brief(&a.events_since(m))
    );
    a.assert_healthy();
}

// ---- merging -----------------------------------------------------------------

/// Two Q drops against the wall, then Alice walks out of pickup range.
async fn drop_twice_and_leave(
    slots: &[Slot3],
    first: i32,
    second: i32,
    reselect: Option<i16>,
) -> (Server, Client, usize, Vec<i32>) {
    let (s, a) = walled_drop_setup(slots).await;
    let m = a.mark();
    a.send(action(first));
    s.tick(1).await;
    if let Some(sel) = reselect {
        a.send(out::set_carried_item(sel));
        s.tick(1).await;
    }
    a.send(action(second));
    s.tick(1).await;
    walk(&s, &a, [0.5, 64.0, -3.0]).await;
    let ids: Vec<i32> = item_spawns(&a.events_since(m))
        .iter()
        .map(|x| x.1)
        .collect();
    (s, a, m, ids)
}
/// VANILLA: two single stones resting together merge (`mergeWithNeighbours`
/// at the latest on the older item's 40th tick): one entity of 2 remains.
/// EXPECT: within 60 ticks one item removed and the other's DATA_ITEM = 2.
/// DETECTS: missing item merging (entity count growth).
#[tokio::test(start_paused = true)]
async fn merge_two_single_items_into_one() {
    let (s, a, m, ids) =
        drop_twice_and_leave(&[(36, "stone", 10)], act::DROP_ITEM, act::DROP_ITEM, None).await;
    assert_eq!(ids.len(), 2);
    s.tick(60).await;
    let ev = a.events_since(m);
    let gone: Vec<i32> = ids
        .iter()
        .copied()
        .filter(|i| removed(&ev, *i).is_some())
        .collect();
    assert_eq!(gone.len(), 1, "exactly one item absorbed:\n{}", brief(&ev));
    let survivor = ids.iter().copied().find(|i| !gone.contains(i)).unwrap();
    assert_eq!(
        data_item(&ev, survivor),
        Some(("stone".into(), 2)),
        "survivor DATA_ITEM"
    );
    assert!(take_items(&ev).is_empty(), "nobody should pick up");
    a.assert_healthy();
}
/// VANILLA: `tryToMerge` merges the smaller stack into the larger, whichever
/// entity runs the check: 1 stone + 5 stone → the 5-stack entity survives
/// with 6, the single is discarded.
/// EXPECT: first (count 1) entity removed; second has DATA_ITEM 6.
/// DETECTS: newer/older-wins rules instead of larger-wins.
#[tokio::test(start_paused = true)]
async fn merge_smaller_stack_into_larger() {
    let (s, a, m, ids) = drop_twice_and_leave(
        &[(36, "stone", 6)],
        act::DROP_ITEM,
        act::DROP_ALL_ITEMS,
        None,
    )
    .await;
    assert_eq!(ids.len(), 2);
    s.tick(60).await;
    let ev = a.events_since(m);
    assert!(
        removed(&ev, ids[0]).is_some() && removed(&ev, ids[1]).is_none(),
        "the single must be absorbed:\n{}",
        brief(&ev)
    );
    assert_eq!(data_item(&ev, ids[1]), Some(("stone".into(), 6)));
    a.assert_healthy();
}
/// VANILLA: `areMergable` refuses when the sum exceeds the max stack
/// (40 + 30 > 64): both entities remain.
/// EXPECT: no RemoveEntities for either within 60 ticks; counts unchanged.
/// DETECTS: oversized merged stacks, partial transfers between entities.
#[tokio::test(start_paused = true)]
async fn merge_refused_when_sum_exceeds_max_stack() {
    let (s, a, m, ids) = drop_twice_and_leave(
        &[(36, "stone", 40), (37, "stone", 30)],
        act::DROP_ALL_ITEMS,
        act::DROP_ALL_ITEMS,
        Some(1),
    )
    .await;
    assert_eq!(ids.len(), 2);
    s.tick(60).await;
    let ev = a.events_since(m);
    assert!(
        ids.iter().all(|i| removed(&ev, *i).is_none()),
        "no merge expected:\n{}",
        brief(&ev)
    );
    assert_eq!(
        (data_item(&ev, ids[0]), data_item(&ev, ids[1])),
        (Some(("stone".into(), 40)), Some(("stone".into(), 30)))
    );
    a.assert_healthy();
}
/// VANILLA: different items never merge (`isSameItemSameComponents`).
/// EXPECT: stone and dirt entities both remain.
/// DETECTS: merging by count only.
#[tokio::test(start_paused = true)]
async fn merge_refused_for_different_items() {
    let (s, a, m, ids) = drop_twice_and_leave(
        &[(36, "stone", 1), (37, "dirt", 1)],
        act::DROP_ITEM,
        act::DROP_ITEM,
        Some(1),
    )
    .await;
    assert_eq!(ids.len(), 2);
    s.tick(60).await;
    let ev = a.events_since(m);
    assert!(
        ids.iter().all(|i| removed(&ev, *i).is_none()),
        "no merge expected:\n{}",
        brief(&ev)
    );
    a.assert_healthy();
}
/// VANILLA: an item at max stack is not mergable (`count < maxStackSize`):
/// a full 64 and a single both remain.
/// EXPECT: both remain after 60 ticks.
/// DETECTS: merging into full stacks.
#[tokio::test(start_paused = true)]
async fn merge_refused_for_full_stack() {
    let (s, a, m, ids) = drop_twice_and_leave(
        &[(36, "stone", 64), (37, "stone", 1)],
        act::DROP_ALL_ITEMS,
        act::DROP_ITEM,
        Some(1),
    )
    .await;
    assert_eq!(ids.len(), 2);
    s.tick(60).await;
    let ev = a.events_since(m);
    assert!(
        ids.iter().all(|i| removed(&ev, *i).is_none()),
        "no merge expected:\n{}",
        brief(&ev)
    );
    a.assert_healthy();
}

// ---- lifetime ------------------------------------------------------------------

/// VANILLA: `++age` each tick and `age >= 6000` → discard: an untouched item
/// is removed on its 6000th tick.
/// EXPECT: RemoveEntities exactly 6000 ticks after the AddEntity tick.
/// WHY: the drop packet is handled between ticks, so the item's first tick
/// is the tick after the AddEntity arrived.
/// DETECTS: wrong lifetime (e.g. 5 min wall clock vs ticks), off-by-one,
/// items never despawning.
#[tokio::test(start_paused = true)]
async fn despawn_after_exactly_6000_ticks() {
    let (s, a) = walled_drop_setup(&[(36, "stone", 1)]).await;
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    let (spawn_tick, id, _, _, _) = await_item_spawn(&s, &a, m, 5, "Q drop").await;
    walk(&s, &a, [0.5, 64.0, -3.0]).await;
    s.until(&a, 6100, "item despawn", |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)))
    })
    .await;
    let gone = removed(&a.events_since(m), id).unwrap();
    assert_eq!(gone - spawn_tick, 6000, "lifetime in ticks");
    a.assert_healthy();
}

// ---- lava ------------------------------------------------------------------------

async fn lava_setup(item: &'static str) -> (Server, Client, usize, i32) {
    let (s, a) = setup(&[(36, item, 1)]).await;
    a.send(out::move_pos_rot([0.5, 64.0, 0.5], 0.0, 0.0, true));
    s.tick(1).await;
    for z in 1..=6 {
        s.fixture_block([0, 63, z], "lava", &[]).await;
    }
    s.tick(1).await;
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    let (_, id, _, _, _) = await_item_spawn(&s, &a, m, 5, "Q drop over lava").await;
    (s, a, m, id)
}
/// VANILLA: `Entity.lavaHurt` deals 4 per tick to a non-fire-immune item
/// (health 5, `ItemEntity.hurtServer` discards at <= 0): an item that lands
/// in lava is destroyed within two ticks of entering it.
/// EXPECT: RemoveEntities within 30 ticks of the throw (flight ≤ 14 ticks),
/// no TakeItem.
/// DETECTS: items surviving lava.
#[tokio::test(start_paused = true)]
async fn lava_destroys_ordinary_item() {
    let (s, a, m, id) = lava_setup("stone").await;
    s.tick(30).await;
    let ev = a.events_since(m);
    assert!(
        removed(&ev, id).is_some() && take_items(&ev).is_empty(),
        "stone in lava must burn:\n{}",
        brief(&ev)
    );
    a.assert_healthy();
}
/// VANILLA: netherite armour is `fireResistant()` (DAMAGE_RESISTANT
/// is_fire, which lists minecraft:lava), so `fireImmune()` → no lava damage.
/// EXPECT: the netherite helmet entity is still present 30 ticks later.
/// DETECTS: fire-resistant items burning.
#[tokio::test(start_paused = true)]
async fn lava_spares_netherite_item() {
    let (s, a, m, id) = lava_setup("netherite_helmet").await;
    s.tick(30).await;
    let ev = a.events_since(m);
    assert!(
        removed(&ev, id).is_none(),
        "netherite must survive lava:\n{}",
        brief(&ev)
    );
    a.assert_healthy();
}
/// VANILLA: the destroying lava hit plays `entity.generic.burn`
/// (`shouldPlayLavaHurtSound` true when health <= 0) from the item, source
/// AMBIENT (`ItemEntity.getSoundSource`, ordinal 8), volume 0.4, pitch
/// `2.0 + nextFloat()*0.4` ∈ [2.0, 2.4).
/// EXPECT: at least one such Sound around the item's removal.
/// DETECTS: silent burning, wrong source/volume/pitch.
#[tokio::test(start_paused = true)]
async fn lava_burn_plays_generic_burn_sound() {
    let (s, a, m, _id) = lava_setup("stone").await;
    s.tick(30).await;
    let snd = vanilla::sound("entity.generic.burn");
    let hits: Vec<(i32, f32, f32)> = a
        .events_since(m)
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::Sound {
                sound,
                source,
                volume,
                pitch,
                ..
            } if sound == snd => Some((source, volume, pitch)),
            _ => None,
        })
        .collect();
    assert!(
        hits.iter()
            .any(|&(src, v, p)| src == 8 && v == 0.4 && (2.0..2.4).contains(&p)),
        "generic.burn sounds (source, volume, pitch): {hits:?}"
    );
    a.assert_healthy();
}

// ---- motion and sync cadence -----------------------------------------------------

/// VANILLA: an item on grass (top at y = 64) comes to rest at exactly y = 64.
/// EXPECT: client-tracked y = 64.0 after 40 ticks.
/// WHY: ≤ 4 delta packets each within 2^-13 of the true value, so 1e-3.
/// DETECTS: items sinking into or hovering over blocks.
#[tokio::test(start_paused = true)]
async fn item_rests_on_top_of_ground() {
    let (s, a) = walled_drop_setup(&[(36, "stone", 1)]).await;
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    let (_, id, _, _, _) = await_item_spawn(&s, &a, m, 5, "Q drop").await;
    walk(&s, &a, [0.5, 64.0, -3.0]).await;
    s.tick(30).await;
    let y = a.st().entities.get(&id).map(|e| e.pos[1]);
    assert!(
        y.is_some_and(|y| (y - 64.0).abs() <= 1e-3),
        "resting y {y:?}"
    );
    a.assert_healthy();
}
/// VANILLA: during free flight the velocity change per tick is far below
/// the `needsSync` threshold (Δv² > 0.01), the item's ServerEntity sends at
/// its first tracking tick and then only every 20 ticks
/// (`updateInterval(20)`). A Q-dropped item (pitch 0) lands no earlier than
/// its 8th tick (vy0 > 0 from y + 1.32), so ticks 2..7 after the drop carry
/// no movement packets for it.
/// EXPECT: no MoveEntity/EntityPositionSync/SetEntityMotion for the item in
/// harness ticks 2..=7 after the drop.
/// DETECTS: per-tick position/velocity spam for item entities.
#[tokio::test(start_paused = true)]
async fn item_flight_sends_no_per_tick_movement() {
    let (s, a) = setup(&[(36, "stone", 1)]).await;
    a.send(out::move_pos_rot([0.5, 64.0, 0.5], 0.0, 0.0, true));
    s.tick(1).await;
    let t0 = s.now();
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    let (_, id, _, _, _) = await_item_spawn(&s, &a, m, 5, "Q drop").await;
    s.tick(8).await;
    let bad: Vec<String> = a
        .events_since(m)
        .iter()
        .filter(|e| e.tick >= t0 + 2 && e.tick <= t0 + 7)
        .filter(|e| match &e.pkt {
            Cb::MoveEntity { id: i, .. }
            | Cb::EntityPositionSync { id: i, .. }
            | Cb::EntityMotion { id: i, .. }
            | Cb::TeleportEntity { id: i, .. } => *i == id,
            _ => false,
        })
        .map(|e| format!("t{} {:?}", e.tick - t0, e.pkt))
        .collect();
    assert!(
        bad.is_empty(),
        "movement packets while airborne (vanilla: none in ticks 2..7):\n{}",
        bad.join("\n")
    );
    a.assert_healthy();
}
/// VANILLA: at rest, `sendChanges` runs its update block every 20 ticks;
/// the position is unchanged so a (zero-delta) MoveEntity.Pos is sent only
/// when `tickCount % 60 == 0`; velocity stays ~0 so no SetEntityMotion.
/// EXPECT: over 120 ticks of rest exactly 2 movement packets for the item,
/// both MoveEntity with zero delta; no EntityPositionSync or motion.
/// DETECTS: periodic full syncs/teleports for idle items, idle spam.
#[tokio::test(start_paused = true)]
async fn item_at_rest_resyncs_every_60_ticks() {
    let (s, a) = walled_drop_setup(&[(36, "stone", 1)]).await;
    let m0 = a.mark();
    a.send(action(act::DROP_ITEM));
    let (_, id, _, _, _) = await_item_spawn(&s, &a, m0, 5, "Q drop").await;
    walk(&s, &a, [0.5, 64.0, -3.0]).await;
    s.tick(60).await;
    let m = a.mark();
    s.tick(120).await;
    let pk: Vec<String> = a
        .events_since(m)
        .iter()
        .filter(|e| match &e.pkt {
            Cb::MoveEntity { id: i, .. }
            | Cb::EntityPositionSync { id: i, .. }
            | Cb::EntityMotion { id: i, .. }
            | Cb::TeleportEntity { id: i, .. } => *i == id,
            _ => false,
        })
        .map(|e| format!("{:?}", e.pkt))
        .collect();
    let zero = format!(
        "{:?}",
        Cb::MoveEntity {
            id,
            delta: Some([0, 0, 0]),
            rot: None,
            on_ground: true
        }
    );
    assert!(
        pk.len() == 2 && pk.iter().all(|p| *p == zero),
        "movement packets for a resting item over 120 ticks: {pk:?}"
    );
    a.assert_healthy();
}
/// VANILLA: a player that starts tracking an existing item gets the pairing
/// AddEntity (current position, data 0) and SetEntityData with DATA_ITEM.
/// EXPECT: Bob, joining after the drop, sees AddEntity + DATA_ITEM 3 stone.
/// DETECTS: late joiners not seeing items, metadata missing on pairing.
#[tokio::test(start_paused = true)]
async fn item_paired_to_late_joiner_with_metadata() {
    let (s, a) = walled_drop_setup(&[(36, "stone", 3)]).await;
    let m = a.mark();
    a.send(action(act::DROP_ALL_ITEMS));
    let (_, id, _, _, _) = await_item_spawn(&s, &a, m, 5, "Ctrl+Q drop").await;
    walk(&s, &a, [0.5, 64.0, -3.0]).await;
    let b = s.join("Bob").await;
    let p = b.position();
    b.move_to(p, true);
    s.tick(5).await;
    let ev = b.st().events.clone();
    let kind = vanilla::entity_type("item");
    let adds: Vec<i32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity {
                id: i,
                kind: k,
                data: 0,
                ..
            } if k == kind => Some(i),
            _ => None,
        })
        .collect();
    assert!(
        adds.contains(&id),
        "Bob's item AddEntity IDs {adds:?}, want {id}"
    );
    assert_eq!(data_item(&ev, id), Some(("stone".into(), 3)));
    b.assert_healthy();
}
