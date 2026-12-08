//! Melee-core edges of sweep attacks (Awaiting independent validation).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/player/Player.java` `isSweepAttack`: `fullStrengthAttack
//!   && !criticalAttack && !knockbackAttack && onGround()`, then
//!   `getKnownMovement().horizontalDistanceSqr() < Mth.square((double)
//!   getSpeed() * 2.5D)` with `getSpeed() = (float)
//!   getAttributeValue(MOVEMENT_SPEED)`, then main hand `is(ItemTags.SWORDS)`
//!   (`data/minecraft/tags/item/swords.json`: wooden, stone, copper, iron,
//!   golden, diamond, netherite sword).
//! - `doSweepAttack`: PLAYER_ATTACK_SWEEP; every LivingEntity in
//!   `target.getBoundingBox().inflate(1.0D, 0.25D, 1.0D)` (strict
//!   `AABB.intersects`) other than attacker and target, not allied, not a
//!   marker armor stand, with `distanceToSqr(attacker) < 9.0D` (feet to feet)
//!   takes `(1.0F + SWEEPING_DAMAGE_RATIO × base) × strength` = 1.0 here.
//! - Known movement: `ServerGamePacketListenerImpl.handlePlayerPositionChange`
//!   → `handlePlayerKnownMovement(clientDeltaMovement)` (the move's delta);
//!   `handleClientTickEnd` zeroes it when no move arrived since the previous
//!   ClientTickEnd (`receivedMovementThisTick`).
//! - MOVEMENT_SPEED: base `0.10000000149011612D` (`Player.createAttributes`);
//!   `MobEffects.SPEED` +0.2 and `SLOWNESS` −0.15 ADD_MULTIPLIED_TOTAL per
//!   level.
//! Each scenario: A (sword unless stated) at A_POS hits D at B_POS; bystander
//! C stands beside D. EXPECT is C's health (19 when swept, 20 otherwise) and
//! the attack sound (`sweep` replaces `strong`, `attackVisualEffects`).
use super::edge_melee_support::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Bystander beside D (inside D's inflated box, distance² 5 to A).
const NEAR: [f64; 3] = [2.5, 64.0, 1.5];

async fn trio(b: &Backend, a_items: &[(usize, &str, i32)], c_pos: [f64; 3]) -> Arena {
    arena(
        b,
        p(A_POS, YAW_POS_X, a_items),
        p(B_POS, YAW_NEG_X, &[]),
        Some(p(c_pos, YAW_NEG_X, &[])),
    )
    .await
}
fn expect_sweep(f: &Arena, ev: &[Event], swept: bool, d_damage: f32, what: &str) {
    assert_health(&f.d, 20.0 - d_damage, &format!("{what}: target"));
    assert_health(
        f.c(),
        if swept { 19.0 } else { 20.0 },
        &format!("{what}: bystander"),
    );
    let want = if swept {
        "entity.player.attack.sweep"
    } else {
        "entity.player.attack.strong"
    };
    assert_eq!(
        attack_sounds(ev),
        vec![want.to_string()],
        "{what}: attack sound"
    );
    f.a.assert_healthy();
}

/// VANILLA: one grounded move of `(dx, 0, dz)` followed by ClientTickEnd sets
///   the known movement; the attack one tick later compares its horizontal
///   length² with the speed limit (module doc). Optional Speed I / Slowness I
///   change the limit. The row's `swept` flag is checked against the ported
///   formula first.
/// EXPECT: C at 19 and sweep sound when `swept`, else C at 20 and strong.
/// WHY: limits: walk 0.2500000037252903² (a 0.25 move still sweeps), Speed I
///   `(float)(0.1F·1.2)·2.5` ≈ 0.3000000026 (0.30 sweeps, 0.31 does not),
///   Slowness I ≈ 0.2125 (0.21 sweeps, 0.22 does not; without it 0.22 sweeps).
/// DETECTS: `<=` instead of `<`, rounding the speed to 0.1, per-axis instead
///   of squared-length comparison, effects ignored.
async fn moved(b: &Backend, dx: f64, dz: f64, effect: Option<&str>, swept: bool) {
    let f = trio(b, &[(HOTBAR0, "diamond_sword", 1)], NEAR).await;
    let mult: Vec<f64> = match effect {
        Some("speed") => vec![SPEED_AMOUNT],
        Some("slowness") => vec![SLOWNESS_AMOUNT],
        _ => vec![],
    };
    let to = [A_POS[0] + dx, A_POS[1], A_POS[2] + dz];
    let (got, lim) = (known_sq(A_POS, to), sweep_limit_sq(&mult));
    assert_eq!(
        got < lim,
        swept,
        "ROW SELF-CHECK: movement² {got} vs limit {lim}"
    );
    if let Some(e) = effect {
        super::pvp_layers::effect(b, &f.a, NA, e, 0).await;
    }
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(&f.a, mv(&f.a, to, YAW_POS_X, true)),
            S::Ticks(1),
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(2),
        ],
    )
    .await;
    expect_sweep(
        &f,
        &f.a.events_since(m),
        swept,
        7.0,
        &format!("move ({dx}, {dz}) with {effect:?}"),
    );
}

/// VANILLA: `horizontalDistanceSqr` ignores y. A rises 0.5 (not on ground),
///   then lands back on the ground in the same gap as the attack: known
///   movement (0, −y, 0), on-ground (fall distance reset, so no crit).
/// EXPECT: swept (C 19), sweep sound.
/// DETECTS: vertical movement counted against the sweep limit.
async fn vertical_only(b: &Backend) {
    let f = trio(b, &[(HOTBAR0, "diamond_sword", 1)], NEAR).await;
    let m = f.a.mark();
    let land = vec![
        out::move_pos_rot(A_POS, YAW_POS_X, 0.0, true),
        out::attack(f.d.entity()),
        out::client_tick_end(),
    ];
    exact(
        b,
        vec![
            S::Send(&f.a, mv(&f.a, [0.5, 64.5, 0.5], YAW_POS_X, false)),
            S::Ticks(1),
            S::Send(&f.a, land),
            S::Ticks(2),
        ],
    )
    .await;
    expect_sweep(&f, &f.a.events_since(m), true, 7.0, "landing straight down");
}

/// VANILLA: `handleClientTickEnd`: the first ClientTickEnd after a move keeps
///   the known movement; a later one with no move in between zeroes it.
/// EXPECT: move 0.3 (above the walk limit), one tick, then: `clear` → an
///   extra ClientTickEnd before the attack → swept; otherwise not swept.
/// DETECTS: known movement never cleared (no sweeps after stopping) or
///   cleared by the server tick instead of the client's tick end.
async fn tick_end_clears(b: &Backend, clear: bool) {
    let f = trio(b, &[(HOTBAR0, "diamond_sword", 1)], NEAR).await;
    let m = f.a.mark();
    let mut hit = vec![];
    if clear {
        hit.push(out::client_tick_end());
    }
    hit.push(out::attack(f.d.entity()));
    hit.push(out::client_tick_end());
    exact(
        b,
        vec![
            S::Send(&f.a, mv(&f.a, [0.8, 64.0, 0.5], YAW_POS_X, true)),
            S::Ticks(1),
            S::Send(&f.a, hit),
            S::Ticks(2),
        ],
    )
    .await;
    expect_sweep(
        &f,
        &f.a.events_since(m),
        clear,
        7.0,
        if clear {
            "movement cleared by a tick end"
        } else {
            "movement still known"
        },
    );
}

/// VANILLA: inflate(1.0, **0.25**, 1.0): D's box y [64, 65.8] grows to
///   [63.75, 66.05]. C on a stone block at (1,65,1) stands at y 66.0 (box
///   from 66.0 < 66.05: intersects); on a bottom slab above it, at y 66.5
///   (box from 66.5: no). Both are within distance² 9 of A (6.0 and 8.25).
/// EXPECT: 66.0 → swept (C 19); 66.5 → not (C 20). Sweep sound in both (the
///   sweep happens regardless of bystanders).
/// DETECTS: vertical inflation other than 0.25, cylinder/sphere sweep areas.
async fn vertical_box(b: &Backend, slab: bool) {
    let f = trio(b, &[(HOTBAR0, "diamond_sword", 1)], [3.5, 64.0, 2.5]).await;
    b.set_block([1, 65, 1], "stone", &[]).await;
    let y = if slab {
        b.set_block(
            [1, 66, 1],
            "stone_slab",
            &[("type", "bottom"), ("waterlogged", "false")],
        )
        .await;
        66.5
    } else {
        66.0
    };
    let to = [1.5, y, 1.5];
    let c = f.c();
    match b {
        Backend::Stock(_) => b.move_player(c, NC, to, Some((YAW_NEG_X, 0.0))).await,
        Backend::SmolMc(_) => {
            // Rise beside the block, then step over onto it (never through it).
            c.send_all(mv(c, [3.5, y + 1.0, 2.5], YAW_NEG_X, false));
            b.tick_bulk(1).await;
        }
    }
    c.send_all(mv(c, to, YAW_NEG_X, true));
    b.quiet().await;
    b.tick_bulk(2).await;
    let seen = f.a.st().entities.get(&c.entity()).map(|e| e.pos);
    assert!(
        seen.is_some_and(|q| (q[0] - to[0]).abs() < 0.01
            && (q[1] - to[1]).abs() < 0.01
            && (q[2] - to[2]).abs() < 0.01),
        "PRECONDITION: C on the block at {to:?}, seen {seen:?}"
    );
    assert_health(c, 20.0, "PRECONDITION: C unhurt");
    let m = f.a.mark();
    f.a.send_all(atk(f.d.entity()));
    b.quiet().await;
    b.tick_bulk(2).await;
    let ev = f.a.events_since(m);
    assert_health(&f.d, 13.0, "target");
    assert_health(
        c,
        if slab { 20.0 } else { 19.0 },
        &format!("bystander at y {y}"),
    );
    assert_eq!(
        attack_sounds(&ev),
        vec!["entity.player.attack.sweep".to_string()]
    );
    f.a.assert_healthy();
}

/// VANILLA: `distanceToSqr(nearby) < 9.0D` is strict and uses feet
///   positions. D at (3.0, 64, −0.5); C at (3.5, 64, 0.5) is inside D's
///   inflated box (x [1.7, 4.3], z [−1.8, 0.8]) with distance² exactly 9.0 to
///   A → not swept; C at (3.4, 64, 0.5): 8.41 → swept.
/// EXPECT: C 20 at 3.5, C 19 at 3.4; sweep sound both times.
/// DETECTS: `<=` at the 3-block limit, distance measured to the target
///   instead of the attacker, the limit missing entirely.
async fn sweep_distance(b: &Backend, cx: f64) {
    let d_pos = [3.0, 64.0, -0.5];
    let c_pos = [cx, 64.0, 0.5];
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(d_pos, YAW_NEG_X, &[]),
        Some(p(c_pos, YAW_NEG_X, &[])),
    )
    .await;
    let d2 = (cx - A_POS[0]).powi(2);
    let m = f.a.mark();
    f.a.send_all(atk(f.d.entity()));
    b.quiet().await;
    b.tick_bulk(2).await;
    assert_health(&f.d, 13.0, "target");
    assert_health(
        f.c(),
        if d2 < 9.0 { 19.0 } else { 20.0 },
        &format!("bystander at distance² {d2}"),
    );
    assert_eq!(
        attack_sounds(&f.a.events_since(m)),
        vec!["entity.player.attack.sweep".to_string()]
    );
    f.a.assert_healthy();
}

/// VANILLA: every item in `#minecraft:swords` sweeps; the bystander takes
///   1.0 whatever the sword (SWEEPING_DAMAGE_RATIO 0 without Sweeping Edge),
///   the target the sword's full damage (`ToolMaterial` bonus + 3 + 1).
/// EXPECT: D at 20 − attr, C at 19, sweep sound.
/// DETECTS: sweep missing for some materials, sweep damage scaling with the
///   sword's damage.
async fn sword_sweeps(b: &Backend, item: &str, attr: f32) {
    let f = trio(b, &[(HOTBAR0, item, 1)], NEAR).await;
    let m = f.a.mark();
    f.a.send_all(atk(f.d.entity()));
    b.quiet().await;
    b.tick_bulk(2).await;
    expect_sweep(&f, &f.a.events_since(m), true, attr, item);
}

/// VANILLA: items outside `#minecraft:swords` never sweep, including the
///   empty hand, non-weapons, tools, trident and mace (axes are covered by
///   `sweep::no_sweep_with_axe`).
/// EXPECT: D at 20 − attr, C at 20, strong sound.
/// DETECTS: sweeping decided by attack speed or weapon class instead of the
///   item tag.
async fn no_sweep(b: &Backend, item: Option<&str>, attr: f32) {
    let w: Vec<(usize, &str, i32)> = item.map(|i| vec![(HOTBAR0, i, 1)]).unwrap_or_default();
    let f = trio(b, &w, NEAR).await;
    let m = f.a.mark();
    f.a.send_all(atk(f.d.entity()));
    b.quiet().await;
    b.tick_bulk(2).await;
    expect_sweep(&f, &f.a.events_since(m), false, attr, &format!("{item:?}"));
}

dual_cases! {
    move_exactly_quarter_block_sweeps: moved(0.25, 0.0, None, true);
    move_just_over_quarter_block_no_sweep: moved(0.2500001, 0.0, None, false);
    diagonal_move_0_17_sweeps: moved(0.17, 0.17, None, true);
    diagonal_move_0_18_no_sweep: moved(0.18, 0.18, None, false);
    speed_i_move_0_30_sweeps: moved(0.30, 0.0, Some("speed"), true);
    speed_i_move_0_31_no_sweep: moved(0.31, 0.0, Some("speed"), false);
    slowness_i_move_0_21_sweeps: moved(0.21, 0.0, Some("slowness"), true);
    slowness_i_move_0_22_no_sweep: moved(0.22, 0.0, Some("slowness"), false);
    no_effect_move_0_22_sweeps: moved(0.22, 0.0, None, true);
    vertical_only_movement_sweeps: vertical_only();
    extra_tick_end_clears_movement_sweeps: tick_end_clears(true);
    known_movement_kept_no_sweep: tick_end_clears(false);
    bystander_at_box_top_swept: vertical_box(false);
    bystander_above_box_top_not_swept: vertical_box(true);
    bystander_distance_sq_exactly_9_not_swept: sweep_distance(3.5);
    bystander_distance_sq_8_41_swept: sweep_distance(3.4);
    wooden_sword_sweeps: sword_sweeps("wooden_sword", 4.0);
    stone_sword_sweeps: sword_sweeps("stone_sword", 5.0);
    copper_sword_sweeps: sword_sweeps("copper_sword", 5.0);
    iron_sword_sweeps: sword_sweeps("iron_sword", 6.0);
    golden_sword_sweeps: sword_sweeps("golden_sword", 4.0);
    netherite_sword_sweeps: sword_sweeps("netherite_sword", 8.0);
    fist_no_sweep: no_sweep(None, 1.0);
    stick_no_sweep: no_sweep(Some("stick"), 1.0);
    wooden_pickaxe_no_sweep: no_sweep(Some("wooden_pickaxe"), 2.0);
    iron_shovel_no_sweep: no_sweep(Some("iron_shovel"), 4.5);
    diamond_hoe_no_sweep: no_sweep(Some("diamond_hoe"), 1.0);
    trident_no_sweep: no_sweep(Some("trident"), 9.0);
    mace_no_sweep: no_sweep(Some("mace"), 6.0);
}
