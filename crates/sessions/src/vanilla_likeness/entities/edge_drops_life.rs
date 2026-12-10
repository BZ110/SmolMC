//! Item entity lifetime, destruction and physics: Age boundaries and the
//! unlimited-lifetime sentinel, fire, soul fire, cactus and explosions
//! (with fire-resistant netherite), gravity and drag, rising in water and
//! sliding on every ice (Awaiting validation).
//!
//! Already covered elsewhere and not repeated: despawn 6000 ticks after a
//! Q drop, lava destroying an item and sparing netherite, the lava burn
//! sound, resting on the ground, movement-sync cadence (`items/entity.rs`),
//! full-precision sync while sliding on blue ice
//! (`world/edge_waudit_res_item.rs`), flowing water pushing an item
//! (`blocks/fluids.rs`).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/item/ItemEntity.java` `tick` 119-197: `applyGravity`
//!   (0.04, `getDefaultGravity`) unless in water (`setUnderwaterMovement`:
//!   x, z * 0.99, y + 5.0E-4F while y < 0.06F) or lava; then `move`, then
//!   multiply by `(groundFriction, airDrag, groundFriction)` with
//!   `airDrag = 0.98F` (`Entity.getAirDrag`) and `groundFriction = airDrag
//!   * blockBelow.getFriction()` (float product) when on ground. A resting
//!   item with horizontal speed² <= 1e-5 only moves when
//!   `(tickCount + id) % 4 == 0`, which delays its moves; `Entity.move`
//!   803-805 stops it once its horizontal speed² is <= 1.0E-7. `age != -32768` → `++age`; `age >= 6000`
//!   → `discard` (same tick).
//! - `hurtServer` 303-321: `health -= damage` (int, health 5), destroyed at
//!   `health <= 0`; refused when `!getItem().canBeHurtBy(source)` (the
//!   `damage_resistant` component; netherite items: `#minecraft:is_fire`).
//!   `fireImmune` 288-290 also stops ignition.
//! - `world/level/block/BaseFireBlock.java` `entityInside` 127-133: every
//!   tick inside: FIRE_IGNITE (`fireIgnite`: `igniteForSeconds(8)`, 160
//!   ticks) then `hurt(inFire, fireDamage)` (fire 1, soul fire 2:
//!   `FireBlock` 56, `SoulFireBlock` 15). `Entity.baseTick` 582-592: with
//!   `remainingFireTicks % 20 == 0` → `hurt(onFire, 1)`; re-ignition keeps
//!   it at 160 every tick, so a burning item in fire takes onFire damage
//!   every tick from its second tick.
//! - `world/level/block/CactusBlock.java` `entityInside` 127-129:
//!   `hurt(cactus, 1)` every tick (not fire: netherite is not resistant).
//! - `world/level/ServerExplosion.java` `hurtEntities` 168-195,
//!   `world/level/ExplosionDamageCalculator.java` `getEntityDamageAmount`
//!   30-37: within `dist = |pos - center| / (2 * radius) <= 1`, damage
//!   `(float) ((p * p + p) / 2 * 7 * 2r + 1)` with `p = (1 - dist) *
//!   exposure`. `ItemEntity.ignoreExplosion` 324-326: items are hit when
//!   `shouldAffectBlocklikeEntities` (TNT with mob_griefing on).
//!   `world/entity/item/PrimedTnt.java` `tick` 102-119 / `explode` 130-138:
//!   `fuse - 1 <= 0` → explode at `(x, y + 0.0625 * 0.98, z)`, power 4.
use super::edge_drops_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};

const OP: &str = "LifeOp";

async fn rig(b: &Backend) -> Client {
    let a = op_player(b, OP, SPAWN).await;
    b.freeze().await;
    a
}

fn item(id: &str, extra: &str) -> String {
    format!("{{Item:{{id:\"minecraft:{id}\",count:1}}{extra}}}")
}

// ---------------------------------------------------------------------------
// Age
// ---------------------------------------------------------------------------

/// VANILLA: module docs (`++age`, discard at `age >= 6000` in the same
///   tick).
/// EXPECT: a NoGravity stone item with Age `age` is removed exactly
///   `6000 - age` ticks after it was paired (5999 → 1, 5990 → 10).
/// DETECTS: despawn one tick late (check before increment), wall-clock
///   lifetimes, Age NBT ignored.
async fn age_despawn(b: &Backend, age: i32) {
    let a = rig(b).await;
    let m = a.mark();
    let (t0, id, _, _) = summon(
        b,
        &a,
        "item",
        [6.5, 65.0, 0.5],
        &item("stone", &format!(",NoGravity:1b,Age:{age}s")),
    )
    .await;
    let want = (6000 - age) as u64;
    let ev = wait(b, &a, m, want + 5, "despawn", |ev| {
        removed_at(ev, id).is_some()
    })
    .await;
    assert_eq!(
        removed_at(&ev, id).unwrap() - t0,
        want,
        "ticks from pairing to the despawn of an item with Age {age}"
    );
    a.assert_healthy();
}

/// VANILLA: `tick` 179-181: `age != -32768` → `++age`
///   (`INFINITE_LIFETIME`); `addAdditionalSaveData` writes Age as a short.
/// EXPECT: after 100 item ticks `/data get ... Age` prints `want`
///   (-32768 stays -32768s; -32767 becomes -32667s).
/// DETECTS: the unlimited-lifetime sentinel ageing (and eventually
///   despawning), or every negative age frozen.
async fn age_sentinel(b: &Backend, start: i32, want: &str) {
    let a = rig(b).await;
    let u = fixed_uuid(0x0ed9, 3, 4, start);
    summon(
        b,
        &a,
        "item",
        [6.5, 65.0, 0.5],
        &item(
            "stone",
            &format!(",NoGravity:1b,Age:{start}s,UUID:{}", uuid_nbt(u)),
        ),
    )
    .await;
    step(b, 100).await;
    assert_eq!(
        data_get(b, &a, u, "Age").await,
        want,
        "Age after 100 ticks (start {start})"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// Fire, cactus, explosions
// ---------------------------------------------------------------------------

/// VANILLA: module docs (fire `entityInside`, `baseTick` onFire damage,
///   `damage_resistant`).
/// SETUP: `base` at (x, 63, 0), `block` at (x, 64, 0); an `id` item
///   summoned at (x + 0.5, 64, 0.5), resting inside the block's cell.
/// EXPECT: `gone_after = Some(n)` → RemoveEntities exactly n ticks after
///   pairing; `None` → not removed within 40 ticks.
/// WHY: fire: tick 1 inFire 1 (health 4); tick 2 onFire 1 + inFire 1 (2);
///   tick 3 → 0. Soul fire: tick 1 inFire 2 (3); tick 2 onFire 1 + inFire
///   2 → 0. Cactus: 1 per tick → tick 5 (the item falls into the cell in
///   its first tick). Netherite resists fire but not cactus.
/// DETECTS: items immune to fire/cactus, missing onFire damage, fire
///   damage to fire-resistant items, cactus sparing netherite.
async fn hazard(b: &Backend, base: &str, block: &str, id: &str, gone_after: Option<u64>) {
    let a = rig(b).await;
    let x = 8;
    b.set_block([x, 63, 0], base, &[]).await;
    b.set_block([x, 64, 0], block, &[]).await;
    let y = if block == "cactus" { 65.0 } else { 64.0 };
    let m = a.mark();
    let (t0, iid, _, _) = summon(b, &a, "item", [x as f64 + 0.5, y, 0.5], &item(id, "")).await;
    match gone_after {
        Some(n) => {
            let ev = wait(b, &a, m, n + 5, "item destroyed", |ev| {
                removed_at(ev, iid).is_some()
            })
            .await;
            assert_eq!(
                removed_at(&ev, iid).unwrap() - t0,
                n,
                "ticks until a {id} item in {block} is destroyed:\n{}",
                fmt_events(&ev)
            );
        }
        None => {
            step(b, 40).await;
            let ev = a.events_since(m);
            assert_eq!(
                removed_at(&ev, iid),
                None,
                "a {id} item must survive {block}:\n{}",
                fmt_events(&ev)
            );
        }
    }
    a.assert_healthy();
}

/// VANILLA: module docs (explosion damage, items are block-like entities
///   hit by TNT).
/// SETUP: a NoGravity `id` item at (0.5 + dx, 70, 10.5), then TNT
///   {fuse:1, NoGravity} at (0.5, 70, 10.5); centre y = 70.06125.
/// EXPECT: `destroyed` → the item is removed in the explosion tick (the
///   TNT's removal tick); otherwise it is still present 10 ticks later.
/// WHY: dx 7.2 → dist 0.9000, p 0.0999, damage 4.08 → health (int) 0.92 =
///   0; dx 7.25 → damage 3.87 → health 1. dx 1 → lethal for netherite too
///   (explosion is not fire).
/// DETECTS: a wrong explosion damage falloff or radius for items, items
///   ignoring explosions, netherite treated as explosion-proof.
async fn explosion(b: &Backend, id: &str, dx: f64, destroyed: bool) {
    let a = rig(b).await;
    let m = a.mark();
    let (_, iid, _, _) = summon(
        b,
        &a,
        "item",
        [0.5 + dx, 70.0, 10.5],
        &item(id, ",NoGravity:1b"),
    )
    .await;
    let (_, tnt, _, _) = summon(b, &a, "tnt", [0.5, 70.0, 10.5], "{fuse:1s,NoGravity:1b}").await;
    let ev = wait(b, &a, m, 5, "explosion", |ev| removed_at(ev, tnt).is_some()).await;
    let boom = removed_at(&ev, tnt).unwrap();
    step(b, if destroyed { 1 } else { 10 }).await;
    let ev = a.events_since(m);
    if destroyed {
        assert_eq!(
            removed_at(&ev, iid),
            Some(boom),
            "a {id} item {dx} blocks from TNT is destroyed in the explosion tick:\n{}",
            fmt_events(&ev)
        );
    } else {
        assert_eq!(
            removed_at(&ev, iid),
            None,
            "a {id} item {dx} blocks from TNT takes < 4 damage and survives:\n{}",
            fmt_events(&ev)
        );
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// Physics
// ---------------------------------------------------------------------------

/// Index `k` of the trajectory point within `tol` of `y`, if any.
fn on_path(path: &[f64], y: f64, tol: f64) -> Option<usize> {
    path.iter().position(|p| (p - y).abs() <= tol)
}

/// VANILLA: module docs (`applyGravity` then `move` then `* 0.98F`).
/// SETUP: a stone item summoned at rest at (14.5, 100, 0.5).
/// EXPECT: every position the client receives while the item is above
///   y 64.5 lies on the vanilla trajectory y_k (k ticks: v -= 0.04, y += v,
///   v *= (double) 0.98F) within 1/4096, x and z unchanged; at least two
///   distinct in-flight points (k >= 1) are observed.
/// WHY: the observation tick is not asserted (stock keeps sending
///   updates while frozen); every update must still be a trajectory point.
/// DETECTS: wrong gravity (0.08 living), drag applied before the move,
///   double drag, terminal-speed clamps.
async fn gravity(b: &Backend) {
    let a = rig(b).await;
    let start = [14.5, 100.0, 0.5];
    let m = a.mark();
    let (_, id, pos, _) = summon(b, &a, "item", start, &item("stone", "")).await;
    let mut path = vec![start[1]];
    let (mut y, mut v) = (start[1], 0.0f64);
    for _ in 0..80 {
        v -= 0.04;
        y += v;
        v *= AIR_DRAG;
        path.push(y);
    }
    step(b, 60).await;
    let ev = a.events_since(m);
    let seen: Vec<(u64, [f64; 3])> = track(&ev, id, pos)
        .into_iter()
        .filter(|(_, p)| p[1] > 64.5)
        .collect();
    let mut ks = Vec::new();
    for (t, p) in &seen {
        assert!(
            (p[0] - start[0]).abs() <= DELTA && (p[2] - start[2]).abs() <= DELTA,
            "falling item drifted horizontally at tick {t}: {p:?}"
        );
        let k = on_path(&path, p[1], DELTA + 1e-9).unwrap_or_else(|| {
            panic!(
                "in-flight y {} at tick {t} is not on the vanilla trajectory {:?}",
                p[1],
                &path[..40]
            )
        });
        ks.push(k);
    }
    ks.sort_unstable();
    ks.dedup();
    assert!(
        ks.iter().filter(|k| **k > 0).count() >= 2,
        "fewer than two in-flight trajectory points observed ({ks:?}):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: module docs (`setUnderwaterMovement`, no gravity in water).
/// SETUP: a 5 x 5 x 3 still water pool (x 4..8, y 61..63, z -2..2, on
///   bedrock at y 60); a stone item summoned at rest at (6.5, 61, 0.5).
/// EXPECT: every position received while the item is below y 63 lies on
///   y_k (u = v + 5.0E-4F while v < 0.06F; y += u; v = u * 0.98F) within
///   1/4096, and at least two distinct points with k >= 1 are observed.
/// DETECTS: items sinking or resting at the bottom of water, gravity
///   applied in water, a wrong buoyancy constant.
async fn water(b: &Backend) {
    let a = rig(b).await;
    cmd(
        b,
        &a,
        "fill 4 61 -2 8 63 2 minecraft:water",
        "commands.fill.success",
    )
    .await;
    let start = [6.5, 61.0, 0.5];
    let m = a.mark();
    let (_, id, pos, _) = summon(b, &a, "item", start, &item("stone", "")).await;
    let lift = 5.0e-4f32 as f64;
    let cap = 0.06f32 as f64;
    let mut path = vec![start[1]];
    let (mut y, mut v) = (start[1], 0.0f64);
    for _ in 0..120 {
        let u = v + if v < cap { lift } else { 0.0 };
        y += u;
        v = u * AIR_DRAG;
        path.push(y);
    }
    step(b, 80).await;
    let ev = a.events_since(m);
    let mut ks = Vec::new();
    for (t, p) in track(&ev, id, pos).into_iter().filter(|(_, p)| p[1] < 63.0) {
        let k = on_path(&path, p[1], DELTA + 1e-9).unwrap_or_else(|| {
            panic!(
                "submerged y {} at tick {t} is not on the vanilla rise {:?}",
                p[1],
                &path[..40]
            )
        });
        ks.push(k);
    }
    ks.sort_unstable();
    ks.dedup();
    assert!(
        ks.iter().filter(|k| **k > 0).count() >= 2,
        "fewer than two rising points observed ({ks:?}):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: module docs (ground friction `0.98F * friction`, float
///   product; `world/level/block/Blocks.java` friction: ice 0.98F,
///   packed_ice 0.98F, blue_ice 0.989F, default 0.6F) and
///   `world/entity/Entity.java` `move` 803-805: the position is only set
///   when `movement.lengthSqr() > 1.0E-7` or the collision removed less
///   than 1.0E-7 of the requested movement. A resting item's requested
///   movement always carries the tick's gravity (-0.04 or more, cancelled by
///   the floor), so once its horizontal speed v has v² <= 1.0E-7 the item
///   stops for good, while friction keeps shrinking v.
/// SETUP: rows of stone, ice, packed_ice, blue_ice at y 63 (x 0..14, z 3,
///   5, 7, 9); a stone item on each at (0.5, 64, z + 0.5) with Motion
///   (0.3, 0, 0).
/// EXPECT: after 800 ticks each item rests at x = 0.5 + the sum of the
///   speeds v_k = 0.3 * f^k (k = 0, 1, ...) with v_k² > 1.0E-7, where
///   f = (double) (0.98F * friction), within 1/4096 (stone 1.22742, ice
///   and packed ice 8.06789, blue ice 10.23656).
/// WHY: on ground from the first tick; the `(tickCount + id) % 4` skip
///   only delays moves; 800 ticks is far past the stop (blue ice ~ 450).
/// DETECTS: wrong block friction, friction applied in air or without the
///   0.98 factor, items sliding on forever (no minimum movement).
async fn slide(b: &Backend) {
    let a = rig(b).await;
    let rows = [
        ("stone", 3, 0.6f32),
        ("ice", 5, 0.98),
        ("packed_ice", 7, 0.98),
        ("blue_ice", 9, 0.989),
    ];
    let mut ids = Vec::new();
    for (block, z, fr) in rows {
        cmd(
            b,
            &a,
            &format!("fill 0 63 {z} 14 63 {z} minecraft:{block}"),
            "commands.fill.success",
        )
        .await;
        let (_, id, _, _) = summon(
            b,
            &a,
            "item",
            [0.5, 64.0, z as f64 + 0.5],
            &item("stone", ",Motion:[0.3d,0.0d,0.0d]"),
        )
        .await;
        let f = (0.98f32 * fr) as f64;
        let (mut x, mut v) = (0.5f64, 0.3f64);
        while v * v > 1.0e-7 {
            x += v;
            v *= f;
        }
        ids.push((block, id, x));
    }
    b.tick_bulk(800).await;
    b.quiet().await;
    let mut bad = Vec::new();
    for (block, id, want) in &ids {
        let got = view_pos(&a, *id).map(|p| p[0]);
        if got.is_none_or(|x| (x - want).abs() > DELTA) {
            bad.push(format!("{block}: x {got:?}, vanilla {want:.6}"));
        }
    }
    assert!(bad.is_empty(), "resting positions after sliding: {bad:?}");
    a.assert_healthy();
}

dual! {
    item_with_age_5999_despawns_on_next_tick / stock_item_with_age_5999_despawns_on_next_tick => age_despawn(5999);
    item_with_age_5990_despawns_after_10_ticks / stock_item_with_age_5990_despawns_after_10_ticks => age_despawn(5990);
    unlimited_lifetime_age_never_increments / stock_unlimited_lifetime_age_never_increments => age_sentinel(-32768, "-32768s");
    age_minus_32767_still_increments / stock_age_minus_32767_still_increments => age_sentinel(-32767, "-32667s");
    fire_destroys_item_on_tick_3 / stock_fire_destroys_item_on_tick_3 => hazard("netherrack", "fire", "stone", Some(3));
    soul_fire_destroys_item_on_tick_2 / stock_soul_fire_destroys_item_on_tick_2 => hazard("soul_soil", "soul_fire", "stone", Some(2));
    netherite_ingot_survives_fire / stock_netherite_ingot_survives_fire => hazard("netherrack", "fire", "netherite_ingot", None);
    netherite_scrap_survives_soul_fire / stock_netherite_scrap_survives_soul_fire => hazard("soul_soil", "soul_fire", "netherite_scrap", None);
    netherite_sword_survives_fire / stock_netherite_sword_survives_fire => hazard("netherrack", "fire", "netherite_sword", None);
    cactus_destroys_item_on_tick_5 / stock_cactus_destroys_item_on_tick_5 => hazard("sand", "cactus", "stone", Some(5));
    cactus_destroys_netherite_ingot / stock_cactus_destroys_netherite_ingot => hazard("sand", "cactus", "netherite_ingot", Some(5));
    tnt_destroys_item_7_2_blocks_away / stock_tnt_destroys_item_7_2_blocks_away => explosion("stone", 7.2, true);
    tnt_spares_item_7_25_blocks_away / stock_tnt_spares_item_7_25_blocks_away => explosion("stone", 7.25, false);
    tnt_destroys_netherite_item / stock_tnt_destroys_netherite_item => explosion("netherite_ingot", 1.0, true);
    falling_item_follows_vanilla_gravity_and_drag / stock_falling_item_follows_vanilla_gravity_and_drag => gravity();
    submerged_item_rises_with_vanilla_buoyancy / stock_submerged_item_rises_with_vanilla_buoyancy => water();
    items_slide_by_block_friction / stock_items_slide_by_block_friction => slide();
}

#[test]
fn edge_drops_life_self_check() {
    // ExplosionDamageCalculator.getEntityDamageAmount, power 4, exposure 1.
    let dmg = |dx: f64| {
        let dist = (dx * dx + 0.06125f64.powi(2)).sqrt() / 8.0;
        let p = 1.0 - dist;
        ((p * p + p) / 2.0 * 7.0 * 8.0 + 1.0) as f32
    };
    assert_eq!((5.0f32 - dmg(7.2)) as i32, 0);
    assert_eq!((5.0f32 - dmg(7.25)) as i32, 1);
}
