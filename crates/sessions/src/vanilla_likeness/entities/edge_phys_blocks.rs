//! Falling-block entities and primed TNT, end to end (`edge_phys` slice).
//! Status: AWAITING INDEPENDENT VALIDATION.
//!
//! TICK MODEL: see `edge_phys_hazards`. A `/setblock` of a falling block
//! schedules its tick 2 game ticks ahead; the FallingBlockEntity is created
//! in that tick's block-tick phase and ticks for the first time later in the
//! same server tick (it joins the entity tick list immediately). Its k-th
//! tick is therefore k − 1 ticks after its AddEntity.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/level/block/FallingBlock.java` `onPlace` (`scheduleTick(pos, this,
//!   getDelayAfterPlace())` = 2), `tick` (`isFree(below)` →
//!   `FallingBlockEntity.fall`).
//! - `world/entity/item/FallingBlockEntity.java` `fall` (spawn at (x+0.5, y,
//!   z+0.5), motion zero, block replaced by its fluid state), `tick`
//!   (gravity 0.04, `move`, landing: `canBeReplaced` + `canSurvive` → place,
//!   BlockUpdate to trackers, `discard`; otherwise `discard` +
//!   `spawnAtLocation(block)`), `causeFallDamage` (`ceil(fallDistance − 1)`
//!   × per-distance damage, capped), `server/level/ServerEntity.java`
//!   `sendPairingData` / `ClientboundAddEntityPacket` (`data` =
//!   `Block.getId(blockState)` via `FallingBlockEntity.getAddEntityPacket`).
//! - `world/level/block/AnvilBlock.java` `falling` (`setHurtsEntities(2.0F,
//!   40)`), `getFallDamageSource` (`falling_anvil`).
//! - `world/entity/item/PrimedTnt.java` (fuse data default 80, `tick`:
//!   gravity 0.04, move, × 0.98F, ground × (0.7, −0.5, 0.7), `fuse − 1`,
//!   `fuse <= 0` → `discard` + `explode` at `getY(0.0625)`;
//!   `setRequiresPrecisePosition(collision)`; the igniting constructor sets
//!   motion (−sin r·0.02, 0.20000000298023224, −cos r·0.02)),
//!   `world/level/block/TntBlock.java` `useItemOn` / `prime`.
//! - `server/level/ServerLevel.java` `explode` (Explode packet to players
//!   within 64 blocks).
use super::edge_phys_support::*;
use crate::vanilla_likeness::combat::formulas::lp_vec3_roundtrip;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event};
use crate::vanilla_likeness::vanilla;

/// BlockUpdates at `pos`: (tick, state).
fn block_updates(ev: &[Event], pos: [i32; 3]) -> Vec<(u64, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::BlockUpdate { pos: p, state } if p == pos => Some((e.tick, state)),
            _ => None,
        })
        .collect()
}

// --------------------------------------------------------- falling blocks

/// VANILLA: module docs. `/setblock 6 74 3 minecraft:<block>` in open air
///   above the grass (top 64).
///   `getDelayAfterPlace` is 2, except `DragonEggBlock` (5).
/// EXPECT: the AddEntity(falling_block) arrives exactly that delay after the
///   BlockUpdate placing the block, at exactly (6.5, 74.0, 3.5) with zero
///   motion and `data` = the block's state id, together with a BlockUpdate
///   to air at (6, 74, 3); RemoveEntities arrives exactly `n − 1` ticks after
///   the AddEntity, where `n` is the landing tick of `drag_fall(74, 64)`, in
///   the same tick as a BlockUpdate placing the same state at (6, 64, 3).
///   For sand, every airborne position report also lies on that path.
/// DETECTS: falling blocks that never fall, fall at once or on the wrong
///   delay, carry a wrong block state, fall with living physics, land late,
///   or leave the original block.
async fn falls(b: &Backend, block: &str, props: &[(&str, &str)], check_path: bool, delay: u64) {
    let w = watcher(b).await;
    let state = vanilla::state(block, props);
    let spec = if props.is_empty() {
        block.to_string()
    } else {
        let kv: Vec<String> = props.iter().map(|(k, v)| format!("{k}={v}")).collect();
        format!("{block}[{}]", kv.join(","))
    };
    let top = [SITE[0], 74, SITE[2]];
    let mark = w.mark();
    setblock(b, &w, top, &spec).await;
    b.tick(30).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let placed = block_updates(&ev, top)
        .into_iter()
        .find(|u| u.1 == state)
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: /setblock {spec} sent no BlockUpdate:\n{}",
                quiet(&ev)
            )
        });
    let add = adds_of(&ev, "falling_block");
    assert_eq!(
        add.len(),
        1,
        "{block}: one falling_block expected:\n{}",
        quiet(&ev)
    );
    let (t_add, id, pos, vel, data) = add[0];
    assert_eq!(
        (t_add - placed.0, pos, vel, data),
        (delay, [6.5, 74.0, 3.5], [0.0; 3], state),
        "{block}: falling_block AddEntity (delay after placement, pos, motion, data)"
    );
    assert!(
        block_updates(&ev, top)
            .iter()
            .any(|u| u.0 == t_add && u.1 == vanilla::state("air", &[])),
        "{block}: the source block becomes air when it starts falling:\n{}",
        quiet(&ev)
    );
    let (path, n, _) = drag_fall(74.0, GROUND);
    if check_path {
        let reports = track(&ev, id);
        let matched = assert_on_path("falling sand", &reports, &path, GROUND, &ev);
        assert!(
            !matched.is_empty(),
            "falling sand: expected at least one airborne report:\n{}",
            quiet(&ev)
        );
    }
    let t_rm = removed_at(&ev, id)
        .unwrap_or_else(|| panic!("{block}: falling_block never removed:\n{}", quiet(&ev)));
    assert_eq!(
        t_rm - t_add,
        n as u64 - 1,
        "{block}: lands on its {n}th tick (RemoveEntities − AddEntity):\n{}",
        quiet(&ev)
    );
    let landed = block_updates(&ev, [SITE[0], 64, SITE[2]]);
    // An anvil's own landing may chip it: FallingBlockEntity.causeFallDamage
    // with `damage > 0` rolls `nextFloat() < 0.05 + ceil(fd − 1) · 0.05`
    // (0.5 here) → `AnvilBlock.damage` (anvil → chipped_anvil, same facing).
    let allowed: Vec<i32> = if block == "anvil" {
        vec![state, vanilla::state("chipped_anvil", props)]
    } else {
        vec![state]
    };
    assert!(
        landed
            .first()
            .is_some_and(|u| u.0 == t_rm && allowed.contains(&u.1)),
        "{block}: BlockUpdate placing the landed block at (6, 64, 3) in the removal tick {t_rm} \
         (allowed states {allowed:?}): {landed:?}"
    );
    w.assert_healthy();
}
async fn sand_falls(b: &Backend) {
    falls(b, "sand", &[], true, 2).await;
}
async fn red_sand_falls(b: &Backend) {
    falls(b, "red_sand", &[], false, 2).await;
}
async fn gravel_falls(b: &Backend) {
    falls(b, "gravel", &[], false, 2).await;
}
async fn concrete_powder_falls(b: &Backend) {
    falls(b, "white_concrete_powder", &[], false, 2).await;
}
async fn anvil_falls(b: &Backend) {
    falls(b, "anvil", &[("facing", "north")], false, 2).await;
}
async fn dragon_egg_falls(b: &Backend) {
    falls(b, "dragon_egg", &[], false, 5).await;
}

/// VANILLA: FallingBlockEntity.tick landing branch: at the torch cell
///   `currentState.canBeReplaced(DirectionalPlaceContext(..., ItemStack.EMPTY,
///   ...))` is false for a torch (`Blocks.TORCH` is not `replaceable`), so the
///   entity is discarded and `spawnAtLocation(block)` drops one sand item.
///   Torch at (6, 64, 3), sand placed at (6, 70, 3).
/// EXPECT: in the tick the falling_block is removed, an `item` entity is
///   added whose stack (ItemEntity data 8) is 1 sand; no BlockUpdate at (6,
///   64, 3) other than the torch arrives.
/// DETECTS: sand replacing the torch, sand vanishing without a drop.
async fn sand_on_torch(b: &Backend) {
    let w = watcher(b).await;
    let low = [SITE[0], 64, SITE[2]];
    setblock(b, &w, low, "torch").await;
    b.tick_bulk(1).await;
    let mark = w.mark();
    setblock(b, &w, [SITE[0], 70, SITE[2]], "sand").await;
    b.tick(30).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let fb = adds_of(&ev, "falling_block");
    assert_eq!(fb.len(), 1, "PRECONDITION: the sand falls:\n{}", quiet(&ev));
    let t_rm = removed_at(&ev, fb[0].1)
        .unwrap_or_else(|| panic!("falling sand never removed:\n{}", quiet(&ev)));
    let items = adds_of(&ev, "item");
    assert_eq!(
        items.iter().map(|i| i.0).collect::<Vec<_>>(),
        vec![t_rm],
        "one sand item dropped in the landing tick:\n{}",
        quiet(&ev)
    );
    let stack = meta_values(&ev, items[0].1, 8)
        .into_iter()
        .find_map(|(_, v)| match v {
            MetaValue::Stack(s) => Some((s.name(), s.count)),
            _ => None,
        });
    assert_eq!(stack, Some(("sand", 1)), "dropped item stack");
    let torch = vanilla::state("torch", &[]);
    let low_updates = block_updates(&ev, low);
    assert!(
        low_updates.iter().all(|u| u.1 == torch),
        "the torch must stay: BlockUpdates at (6, 64, 3): {low_updates:?}"
    );
    w.assert_healthy();
}

/// VANILLA: FallingBlockEntity.causeFallDamage for an anvil (2.0 per block,
///   max 40): `damage = min(floor((float) ceil(fallDistance − 1) × 2.0F),
///   40)` dealt as `falling_anvil` to living entities in the anvil's box when
///   it lands. The mob stands (`NoAI`, OnGround) on a bottom smooth-stone
///   slab at (6, 64, 3) (feet 64.5); the anvil is placed with /setblock at
///   (6, top, 3), so its fall distance is `drag_fall(top, 64.5)`'s (≈ top −
///   64.5, never near an integer).
/// EXPECT: cow, top 69 (fall 4.5 → ceil 3.5 = 4 → 8): one `falling_anvil`
///   DamageEvent, health 2.0; cow, top 66 (1.5 → 1 → 2): health 8.0; iron
///   golem, top 100 (35.5 → 35 → 70 → cap 40): health 60.0.
/// DETECTS: anvils not hurting mobs, the ceil/−1 distance rule, a missing
///   40 cap, a wrong damage type.
async fn anvil_on(b: &Backend, kind: &str, top: i32, max_health: f32) {
    let w = watcher(b).await;
    setblock(b, &w, SITE, "smooth_stone_slab[type=bottom]").await;
    b.tick_bulk(1).await;
    let mark = w.mark();
    let id = summon(
        b,
        &w,
        kind,
        [SITE_X, 64.5, SITE_Z],
        "{NoAI:1b,OnGround:1b,PersistenceRequired:1b}",
    )
    .await;
    setblock(b, &w, [SITE[0], top, SITE[2]], "anvil").await;
    b.tick_bulk(80).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let (_, _, fd) = drag_fall(f64::from(top), 64.5);
    let blocks = (fd - 1.0).ceil() as i32;
    let dmg = ((blocks as f32 * 2.0_f32).floor() as i32).min(40);
    assert_eq!(
        hits(&w, &ev, id)
            .into_iter()
            .map(|h| h.1)
            .collect::<Vec<_>>(),
        vec!["falling_anvil".to_string()],
        "{kind} under an anvil from y {top} (fall {fd}):\n{}",
        quiet(&ev)
    );
    assert_eq!(
        healths(&ev, id).last().map(|h| h.1),
        Some(max_health - dmg as f32),
        "{kind} health after a {dmg}-damage anvil (fall distance {fd})"
    );
    w.assert_healthy();
}
async fn anvil_cow_4_5(b: &Backend) {
    anvil_on(b, "cow", 69, 10.0).await;
}
async fn anvil_cow_1_5(b: &Backend) {
    anvil_on(b, "cow", 66, 10.0).await;
}
async fn anvil_golem_cap(b: &Backend) {
    anvil_on(b, "iron_golem", 100, 100.0).await;
}

// -------------------------------------------------------------------- TNT

/// Fuse values (PrimedTnt data 8) sent for `id`, in order.
fn fuses(ev: &[Event], id: i32) -> Vec<i32> {
    meta_ints(ev, id, META_FUSE)
        .into_iter()
        .map(|f| f.1)
        .collect()
}

/// VANILLA: PrimedTnt (module docs). `/summon minecraft:tnt 12.5 64 3.5
///   {fuse:<f>s}` (`readAdditionalSaveData`: "fuse", default 80); the fuse
///   is decremented every tick, dirtying entity data; it explodes in the tick
///   the fuse reaches 0. The default fuse equals the data default, so it is
///   not part of the pairing data (`getNonDefaultValues`).
/// EXPECT: default: fuse values exactly 79, 78, …, 1; RemoveEntities and an
///   Explode centred at exactly (12.5, 64 + 0.98F·0.0625, 3.5) at +80, the
///   AddEntity motion zero. fuse 1: values [1, 1] (pairing, then the dirty
///   loaded value re-sent by the first `sendChanges`), removal and explosion
///   at +1. fuse 2: values [2, 2, 1], at +2.
/// DETECTS: a wrong default fuse, fuse not synced, explosion a tick early
///   or late, wrong explosion height, summon adding ignition motion.
async fn tnt_fuse(b: &Backend, nbt: &str, fuse: i32) {
    let w = watcher(b).await;
    let mark = w.mark();
    let id = summon(b, &w, "tnt", [12.5, GROUND, SITE_Z], nbt).await;
    let bulk = (fuse as u64).saturating_sub(5);
    if bulk > 0 {
        b.tick_bulk(bulk).await;
    }
    b.tick(fuse as u64 - bulk + 2).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let t0 = added_at(&ev, id).unwrap();
    let vel = adds_of(&ev, "tnt")[0].3;
    assert_eq!(vel, [0.0; 3], "a summoned TNT starts at rest");
    // A non-default fuse is in the pairing data and, being dirty since
    // `readAdditionalSaveData` → `setFuse`, is sent again by the first
    // `sendChanges` (before the first tick); the default 80 equals the data
    // default, so `set` does not dirty it and it is never sent.
    let want: Vec<i32> = if fuse == 80 {
        (1..80).rev().collect()
    } else {
        std::iter::once(fuse).chain((1..=fuse).rev()).collect()
    };
    assert_eq!(fuses(&ev, id), want, "fuse values for {nbt}");
    assert_eq!(
        removed_at(&ev, id).map(|t| t - t0),
        Some(fuse as u64),
        "TNT {nbt} removal tick:\n{}",
        quiet(&ev[ev.len().saturating_sub(30)..])
    );
    assert_eq!(
        explosions(&ev)
            .into_iter()
            .map(|(t, c)| (t - t0, c))
            .collect::<Vec<_>>(),
        vec![(
            fuse as u64,
            [12.5, 64.0 + f64::from(0.98_f32) * 0.0625, 3.5]
        )],
        "TNT {nbt} explosion (relative tick, centre)"
    );
    w.assert_healthy();
}
async fn tnt_default(b: &Backend) {
    tnt_fuse(b, "{}", 80).await;
}
async fn tnt_fuse_1(b: &Backend) {
    tnt_fuse(b, "{fuse:1s}", 1).await;
}
async fn tnt_fuse_2(b: &Backend) {
    tnt_fuse(b, "{fuse:2s}", 2).await;
}

/// VANILLA: TntBlock.useItemOn (flint and steel) → `prime` → `new
///   PrimedTnt(level, x + 0.5, y, z + 0.5, player)`: motion (−sin r · 0.02,
///   0.20000000298023224, −cos r · 0.02) for a random angle r, fuse 80
///   (equal to the data default, so not paired). TNT block at (4, 64, 0); the
///   creative observer uses flint and steel on its top face.
/// EXPECT: AddEntity(tnt) at exactly (4.5, 64.0, 0.5); its motion's y is
///   the LpVec3 round trip of 0.20000000298023224 and its horizontal length
///   is 0.02 within 2/32766 (LpVec3 quantisation, scale 1); fuse values 79 …
///   1; RemoveEntities at +80.
/// DETECTS: no ignition motion, wrong pop-up speed, an ignited TNT not
///   centred on its block, a non-default fuse.
async fn tnt_ignite(b: &Backend) {
    let w = watcher(b).await;
    b.set_hotbar0(&w, WATCHER, Some(("flint_and_steel", 1)))
        .await;
    setblock(b, &w, [4, 64, 0], "tnt").await;
    b.tick_bulk(1).await;
    let mark = w.mark();
    w.send_all(vec![
        out::use_item_on(0, [4, 64, 0], 1, [0.5, 1.0, 0.5], false, 1),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(75).await;
    b.tick(7).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let add = adds_of(&ev, "tnt");
    assert_eq!(add.len(), 1, "one primed TNT:\n{}", quiet(&ev));
    let (t0, id, pos, vel, _) = add[0];
    assert_eq!(pos, [4.5, 64.0, 0.5], "ignited TNT position");
    let vy = lp_vec3_roundtrip([0.0, 0.20000000298023224, 0.0])[1];
    let h = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
    assert!(
        vel[1] == vy && (h - 0.02).abs() <= 2.0 / 32766.0,
        "ignition motion {vel:?}: y must be {vy}, horizontal length 0.02 (got {h})"
    );
    assert_eq!(
        fuses(&ev, id),
        (1..80).rev().collect::<Vec<_>>(),
        "fuse values"
    );
    assert_eq!(
        removed_at(&ev, id).map(|t| t - t0),
        Some(80),
        "ignited TNT explodes after 80 ticks"
    );
    w.assert_healthy();
}

/// VANILLA: PrimedTnt.tick (gravity first, 0.98F drag) and
///   `setRequiresPrecisePosition(verticalCollision)`, which makes
///   ServerEntity.createMovePacket send ClientboundEntityPositionSyncPacket
///   (the on-ground change does too). TNT summoned at rest at y 100,
///   `fuse:200s`.
/// EXPECT: every airborne report lies on `drag_fall(100, 64)` (at least 5,
///   TNT data is dirty every tick); the first report at the ground is an
///   EntityPositionSync with on_ground and exactly (12.5, 64.0, 3.5).
/// DETECTS: TNT with living physics, a landed TNT position sent as a lossy
///   relative move.
async fn tnt_path(b: &Backend) {
    let w = watcher(b).await;
    let mark = w.mark();
    let id = summon(b, &w, "tnt", [12.5, 100.0, SITE_Z], "{fuse:200s}").await;
    b.tick_bulk(60).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let reports = track(&ev, id);
    let (path, _, _) = drag_fall(100.0, GROUND);
    let matched = assert_on_path("falling TNT", &reports, &path, GROUND, &ev);
    assert!(
        matched.len() >= 5,
        "falling TNT: expected at least 5 airborne reports, got {matched:?}"
    );
    let landed = reports
        .iter()
        .find(|r| r.via != Via::Add && r.pos[1] <= GROUND + POS_TOL)
        .copied();
    assert!(
        landed.is_some_and(|r| r.via == Via::Sync && r.on_ground && r.pos == [12.5, 64.0, 3.5]),
        "landed TNT must be synced exactly: {landed:?}"
    );
    w.assert_healthy();
}

/// Silences the unused-import lint when a backend-specific path is compiled out.
#[allow(dead_code)]
fn _uses(_: &Client) {}

dual! {
    sand_set_in_air_falls_after_2_ticks_and_lands_on_path / stock_sand_set_in_air_falls_after_2_ticks_and_lands_on_path => sand_falls();
    red_sand_set_in_air_falls_and_lands / stock_red_sand_set_in_air_falls_and_lands => red_sand_falls();
    gravel_set_in_air_falls_and_lands / stock_gravel_set_in_air_falls_and_lands => gravel_falls();
    concrete_powder_set_in_air_falls_and_lands / stock_concrete_powder_set_in_air_falls_and_lands => concrete_powder_falls();
    anvil_set_in_air_falls_and_lands / stock_anvil_set_in_air_falls_and_lands => anvil_falls();
    dragon_egg_set_in_air_falls_after_5_ticks_and_lands / stock_dragon_egg_set_in_air_falls_after_5_ticks_and_lands => dragon_egg_falls();
    sand_landing_on_torch_breaks_into_item / stock_sand_landing_on_torch_breaks_into_item => sand_on_torch();
    anvil_falling_4_5_on_cow_deals_8 / stock_anvil_falling_4_5_on_cow_deals_8 => anvil_cow_4_5();
    anvil_falling_1_5_on_cow_deals_2 / stock_anvil_falling_1_5_on_cow_deals_2 => anvil_cow_1_5();
    anvil_falling_35_5_on_iron_golem_capped_at_40 / stock_anvil_falling_35_5_on_iron_golem_capped_at_40 => anvil_golem_cap();
    summoned_tnt_default_fuse_counts_down_and_explodes_at_80 / stock_summoned_tnt_default_fuse_counts_down_and_explodes_at_80 => tnt_default();
    summoned_tnt_fuse_1_explodes_on_first_tick / stock_summoned_tnt_fuse_1_explodes_on_first_tick => tnt_fuse_1();
    summoned_tnt_fuse_2_explodes_on_second_tick / stock_summoned_tnt_fuse_2_explodes_on_second_tick => tnt_fuse_2();
    ignited_tnt_pops_up_with_vanilla_motion_and_80_fuse / stock_ignited_tnt_pops_up_with_vanilla_motion_and_80_fuse => tnt_ignite();
    falling_tnt_follows_path_and_lands_with_position_sync / stock_falling_tnt_follows_path_and_lands_with_position_sync => tnt_path();
}
