//! Server-side elytra travel: `fly_into_wall` and the Lunge
//! `is_fall_flying` requirement. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - Server players simulate their own travel physics and are then snapped
//!   back: `server/network/ServerGamePacketListenerImpl.java` `tickPlayer`
//!   runs `player.doTick()` and then `absSnapTo(firstGood...)`
//!   (`resetPosition` set firstGood to the position at the start of the
//!   tick). `world/entity/player/Player.java` `getMoveSimulationType` is
//!   `AUTHORITATIVE_SIDE_AND_SERVER` and `isEffectiveAi` is true on the
//!   server, so `LivingEntity.aiStep` calls `travel`. The motion persists
//!   from tick to tick while the position does not change unless the
//!   client moves.
//! - `world/entity/LivingEntity.java` `travel` → `travelFallFlying` when
//!   `isFallFlying()`: `lastSpeed` = horizontal motion,
//!   `updateFallFlyingMovement`, `move(SELF, motion)`, then on the server
//!   `handleFallFlyingCollisions(lastSpeed, newSpeed)`: on
//!   `horizontalCollision`, `dmg = (float) ((lastSpeed - newSpeed) * 10 -
//!   3)`; when `dmg > 0`: `playSound(getFallDamageSound((int) dmg))` (big
//!   when `(int) dmg > 4`, `Player.getFallSounds`: `entity.player.small_fall`
//!   / `entity.player.big_fall`) and `hurt(flyIntoWall(), dmg)`.
//! - `world/entity/Entity.java` `move`: `horizontalCollision` from
//!   `Mth.equal` (1.0E-5) per axis; `restituteMovementAfterCollisions`
//!   with bounciness 0 zeroes the colliding axis, so `newSpeed` is 0 for a
//!   pure +z glide into a z wall.
//! - Starting the glide: `ServerGamePacketListenerImpl.handlePlayerCommand`
//!   `START_FALL_FLYING` → `Player.tryToStartFallFlying` (not on ground,
//!   not in liquid, `canGlide`: elytra in the chest slot). The step-off
//!   move packet is handled first (`handlePlayerPositionChange` →
//!   `setOnGroundWithMovement(false)`; it never touches the motion), so the
//!   first glide tick starts from the resting motion (0, -0.08·0.98F, 0)
//!   that every tick on the pillar re-establishes.
//! - `data/damage_type/fly_into_wall.json`: no entity, scaling
//!   `when_caused_by_living_non_player` (never scaled here), tags
//!   `bypasses_armor`, `no_knockback`. Unarmoured player: health
//!   `20.0F - dmg`.
//! - `Player.playSound` excludes the player itself
//!   (`level.playSound(this, ...)`), so a second player hears the fall
//!   sound and the glider does not.
//!
//! GEOMETRY: the glider stands on a stone pillar block (0, 80, 0) at
//! (0.5, 81, 0.5) facing +z (yaw 0, pitch 0). A stone wall fills x -2..-1,
//! y 76..84 at z = 3. In one exact player tick the client steps off the
//! pillar to (-0.5, 81, z0) (on_ground false) and sends START_FALL_FLYING;
//! z0 puts the box face `wall_gap(n)` in front of the wall so that the
//! port (`edge_residual_support::glide_*`) makes tick `n` the first
//! colliding tick with a margin above 1e-3 on both sides. The ground is
//! 17 blocks below and the glide sinks at most 0.15 per tick, so no other
//! collision happens. A watcher stands on (2, 80, 0).
use super::edge_death_common::{ATTACKER, DEFENDER, duelists};
use super::edge_mobs_support::{Diff, dual};
use super::edge_residual_support::*;
use super::pvp_layers::hit;
use super::pvp_support::{begin_exact, end_exact, equip, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const GLIDER: &str = "Glider";
const WATCHER: &str = "Watcher";
const STAND: [f64; 3] = [0.5, 81.0, 0.5];
const WATCH: [f64; 3] = [2.5, 81.0, 0.5];
const WALL_Z: i32 = 3;

fn start_pos(n: usize) -> [f64; 3] {
    [-0.5, 81.0, WALL_Z as f64 - HALF_WIDTH - wall_gap(n)]
}
fn fall_sounds(ev: &[Event]) -> Vec<(String, i32, f32, f32)> {
    sounds(ev)
        .into_iter()
        .filter(|s| s.name.ends_with("_fall"))
        .map(|s| (s.name, s.source, s.volume, s.pitch))
        .collect()
}
fn own_fall_flying(c: &Client) -> bool {
    own_flags(c).is_some_and(|f| (f as u8) & FLAG_FALL_FLYING != 0)
}

async fn glide_setup(b: &Backend) -> (Client, Client) {
    // Join on the ground: a player hovering with no block around is kicked
    // after 80 ticks (`tickPlayer` `clientIsFloating`).
    let mut cs = crowd(
        b,
        Diff::Easy,
        &[(GLIDER, A_POS, YAW_POS_Z), (WATCHER, B_POS, YAW_NEG_X)],
    )
    .await
    .into_iter();
    let (g, w) = (cs.next().unwrap(), cs.next().unwrap());
    // Blocks after the join (a stock console `fill` before any join gets no
    // reply), then the players are moved onto their pillars.
    fill(b, [0, 80, 0], [0, 80, 0], "stone").await;
    fill(b, [2, 80, 0], [2, 80, 0], "stone").await;
    fill(b, [-2, 76, WALL_Z], [-1, 84, WALL_Z], "stone").await;
    for (c, name, pos, yaw) in [
        (&g, GLIDER, STAND, YAW_POS_Z),
        (&w, WATCHER, WATCH, YAW_NEG_X),
    ] {
        b.move_player(c, name, pos, Some((yaw, 0.0))).await;
    }
    // One on-ground packet once the server has collided with the pillar
    // (`verticalCollisionBelow`), as a resting client sends.
    b.tick_bulk(2).await;
    for (c, pos, yaw) in [(&g, STAND, YAW_POS_Z), (&w, WATCH, YAW_NEG_X)] {
        c.send_all(vec![
            out::move_pos_rot(pos, yaw, 0.0, true),
            out::client_tick_end(),
        ]);
    }
    b.quiet().await;
    equip(b, &g, GLIDER, &[(CHEST, "elytra", 1)]).await;
    // Several ticks on the pillar: the resting motion is re-established.
    b.tick_bulk(5).await;
    assert!(
        !own_fall_flying(&g),
        "PRECONDITION: not gliding on the pillar"
    );
    (g, w)
}

/// Steps off the pillar and starts gliding, handled before the next player
/// tick (inside exact mode).
async fn launch(b: &Backend, g: &Client, n: usize) {
    let start = start_pos(n);
    g.st().position = Some(start);
    send_exact(
        b,
        g,
        vec![
            out::move_pos_rot(start, YAW_POS_Z, 0.0, false),
            out::player_command(g.entity(), START_FALL_FLYING, 0),
            out::client_tick_end(),
        ],
    )
    .await;
}

/// VANILLA: module docs. EXPECT: no DamageEvent during glide ticks
///   1..n-1; on tick n (the first collision): `wall_damage(n) <= 0` →
///   still no DamageEvent and no fall sound; `> 0` → exactly one
///   DamageEvent `fly_into_wall` (no cause, no direct entity), SetHealth
///   `20.0F - dmg`, and the watcher hears `entity.player.small_fall`
///   (PLAYERS, volume 1, pitch 1) because `(int) dmg = 0`.
/// WHY: n = 26 gives lastSpeed 0.29245 (dmg -0.0755), n = 27 gives 0.30435
///   (dmg 0.0435154): the 0.3 threshold of `dmg > 0`. Exact driver: the
///   step-off and START_FALL_FLYING are handled before glide tick 1 and
///   every boundary completes exactly one player tick (`pvp_support`).
/// DETECTS: no server elytra travel, a wrong glide port (wrong tick), the
///   threshold applied to the new or the post-update speed, damage below
///   0.3 blocks/tick, scaling or armour applied to `fly_into_wall`.
async fn into_wall_exact(b: &Backend, n: usize) {
    let (g, w) = glide_setup(b).await;
    begin_exact(b).await;
    let gm = g.mark();
    let wm = w.mark();
    launch(b, &g, n).await;
    ticks_exact(b, n as u64 - 1).await;
    settle_exact(b).await;
    let before = g.events_since(gm);
    let gliding = own_fall_flying(&g);
    ticks_exact(b, 1).await;
    settle_exact(b).await;
    let gev = g.events_since(gm);
    let wev = w.events_since(wm);
    end_exact(b).await;
    assert!(
        gliding,
        "PRECONDITION: the glider's own shared flags show FALL_FLYING after START_FALL_FLYING:\n{}",
        quiet(&before)
    );
    assert_eq!(
        typed(&g, &before, g.entity()),
        vec![],
        "no collision before glide tick {n}:\n{}",
        quiet(&before)
    );
    let dmg = wall_damage(n);
    if dmg > 0.0 {
        assert_eq!(
            typed(&g, &gev, g.entity()),
            vec![("minecraft:fly_into_wall".to_string(), -1, -1)],
            "tick {n} collision (dmg {dmg}):\n{}",
            quiet(&gev)
        );
        assert_eq!(
            health_after_first_hit(&gev, g.entity()),
            Some(20.0f32 - dmg),
            "health after fly_into_wall {dmg}"
        );
        assert_eq!(
            fall_sounds(&wev),
            vec![(
                "entity.player.small_fall".to_string(),
                SRC_PLAYERS,
                1.0,
                1.0
            )],
            "watcher hears (int) {dmg} = 0 → small fall"
        );
        assert_eq!(
            fall_sounds(&gev),
            vec![],
            "the glider never hears its own fall sound"
        );
    } else {
        assert_eq!(
            typed(&g, &gev, g.entity()),
            vec![],
            "tick {n} collision below 0.3 (dmg {dmg}) hurts nobody:\n{}",
            quiet(&gev)
        );
        assert_eq!(
            fall_sounds(&wev),
            vec![],
            "no fall sound below the threshold"
        );
    }
    g.assert_healthy();
    w.assert_healthy();
}
async fn below_threshold(b: &Backend) {
    into_wall_exact(b, 26).await;
}
async fn above_threshold(b: &Backend) {
    into_wall_exact(b, 27).await;
}

/// VANILLA: module docs. Only glide tick 1 is driven exactly; the glide
///   then runs at the normal rate until the first collision, whose value
///   does not depend on wall-clock timing (no client packet changes the
///   motion; the second collision comes about 75 ticks later).
/// EXPECT: the first DamageEvent is `fly_into_wall` with SetHealth
///   `20.0F - wall_damage(n)`, and the watcher's first fall sound is
///   `entity.player.small_fall` for n = 79 (dmg 4.938, `(int)` 4) and
///   `entity.player.big_fall` for n = 80 (dmg 5.010, `(int)` 5).
/// DETECTS: the big/small sound threshold off by one (`> 4` on the int),
///   the sound chosen from the float.
async fn into_wall_sound(b: &Backend, n: usize) {
    let (g, w) = glide_setup(b).await;
    begin_exact(b).await;
    let gm = g.mark();
    let wm = w.mark();
    launch(b, &g, n).await;
    ticks_exact(b, 1).await;
    end_exact(b).await;
    let gid = g.entity();
    wait_bulk(b, &g, 160, 5, "fly_into_wall DamageEvent", move |st| {
        st.events[gm..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == gid))
    })
    .await;
    b.tick_bulk(2).await;
    let gev = g.events_since(gm);
    let wev = w.events_since(wm);
    let dmg = wall_damage(n);
    let first: Vec<_> = typed(&g, &gev, gid).into_iter().take(1).collect();
    assert_eq!(
        first,
        vec![("minecraft:fly_into_wall".to_string(), -1, -1)],
        "first collision:\n{}",
        quiet(&gev)
    );
    assert_eq!(
        health_after_first_hit(&gev, gid),
        Some(20.0f32 - dmg),
        "health after fly_into_wall {dmg}"
    );
    let want = if dmg as i32 > 4 {
        "entity.player.big_fall"
    } else {
        "entity.player.small_fall"
    };
    assert_eq!(
        fall_sounds(&wev).into_iter().take(1).collect::<Vec<_>>(),
        vec![(want.to_string(), SRC_PLAYERS, 1.0, 1.0)],
        "watcher's first fall sound for dmg {dmg}"
    );
    g.assert_healthy();
    w.assert_healthy();
}
async fn small_sound(b: &Backend) {
    into_wall_sound(b, 79).await;
}
async fn big_sound(b: &Backend) {
    into_wall_sound(b, 80).await;
}

// ------------------------------------------------------------ Lunge

fn lunge_sounds(ev: &[Event]) -> Vec<String> {
    sounds(ev)
        .into_iter()
        .map(|s| s.name)
        .filter(|n| n.starts_with("item.spear.lunge"))
        .collect()
}

/// VANILLA: `data/enchantment/lunge.json` `post_piercing_attack`
///   requirements include `minecraft:flags {is_fall_flying: false}`
///   (`advancements/criterion/EntityFlagsPredicate`: `isFallFlying()`);
///   its effects are `change_item_damage` 1, exhaustion, impulse and
///   `item.spear.lunge_1` (level 1). `Player.attack` runs
///   `postPiercingAttack` after the hit. Gliding setup as in the module
///   docs: the attacker (Lunge I diamond sword, elytra) stands on a pillar
///   (0, 80, 0) at (0.5, 81, 0.5) facing +x, the defender on a pillar
///   (2, 78, -1) at (2.5, 79, -0.5), below the glide path. The attacker
///   steps off to (0.5, 81, -0.5) with (`glide`) or without
///   START_FALL_FLYING, then hits the defender (eye-to-box 1.8, inside
///   reach). The non-gliding control is airborne too (not on ground, no
///   fall distance: server travel never accumulates it for a player), so
///   only the flag differs.
/// EXPECT: the defender sees the attacker's FALL_FLYING flag exactly when
///   gliding; the hit lands in both rows (one DamageEvent); gliding: no
///   `item.spear.lunge_*` sound and the sword worn 1 (the hit only);
///   control: `item.spear.lunge_1` and the sword worn 2 (hit + Lunge).
/// DETECTS: Lunge ignoring the fall-flying requirement, or requiring the
///   ground instead.
async fn lunge_airborne(b: &Backend, glide: bool) {
    let (a, d) = duelists(b, &[], &[]).await;
    fill(b, [0, 80, 0], [0, 80, 0], "stone").await;
    fill(b, [2, 78, -1], [2, 78, -1], "stone").await;
    equip(
        b,
        &a,
        ATTACKER,
        &[
            (
                HOTBAR0,
                "diamond_sword[enchantments={\"minecraft:lunge\":1}]",
                1,
            ),
            (CHEST, "elytra", 1),
        ],
    )
    .await;
    for (c, name, pos, yaw) in [
        (&a, ATTACKER, STAND, YAW_POS_X),
        (&d, DEFENDER, [2.5, 79.0, -0.5], YAW_NEG_X),
    ] {
        b.move_player(c, name, pos, Some((yaw, 0.0))).await;
        c.send_all(vec![
            out::move_pos_rot(pos, yaw, 0.0, true),
            out::client_tick_end(),
        ]);
    }
    b.quiet().await;
    b.tick_bulk(CHARGE).await;
    let start = [0.5, 81.0, -0.5];
    a.st().position = Some(start);
    let mut pk = vec![out::move_pos_rot(start, YAW_POS_X, 0.0, false)];
    if glide {
        pk.push(out::player_command(a.entity(), START_FALL_FLYING, 0));
    }
    pk.push(out::client_tick_end());
    a.send_all(pk);
    b.quiet().await;
    b.tick_bulk(3).await;
    let flags = match super::edge_audit_support::meta_of(&d, a.entity(), 0) {
        Some(MetaValue::Byte(f)) => f as u8,
        _ => 0,
    };
    assert_eq!(
        flags & FLAG_FALL_FLYING != 0,
        glide,
        "PRECONDITION: defender sees the attacker gliding = {glide} (flags {flags:#x})"
    );
    let (_, dev) = hit(b, &a, &d).await;
    assert_eq!(
        damage_events(&dev, d.entity()).len(),
        1,
        "the hit lands: {}",
        quiet(&dev)
    );
    let want: Vec<String> = if glide {
        vec![]
    } else {
        vec!["item.spear.lunge_1".into()]
    };
    assert_eq!(
        lunge_sounds(&dev),
        want,
        "Lunge while airborne (gliding {glide}): {}",
        quiet(&dev)
    );
    assert_eq!(
        super::edge_defense_support::wear(b, &a, &[HOTBAR0]).await,
        vec![Some(if glide { 1 } else { 2 })],
        "sword wear (hit + Lunge item damage)"
    );
    a.assert_healthy();
    d.assert_healthy();
}
async fn lunge_gliding(b: &Backend) {
    lunge_airborne(b, true).await;
}
async fn lunge_hovering(b: &Backend) {
    lunge_airborne(b, false).await;
}

dual! {
    fly_into_wall_below_point_three_deals_nothing / stock_fly_into_wall_below_point_three_deals_nothing => below_threshold();
    fly_into_wall_above_point_three_deals_speed_loss_damage / stock_fly_into_wall_above_point_three_deals_speed_loss_damage => above_threshold();
    fly_into_wall_damage_four_plays_small_fall / stock_fly_into_wall_damage_four_plays_small_fall => small_sound();
    fly_into_wall_damage_five_plays_big_fall / stock_fly_into_wall_damage_five_plays_big_fall => big_sound();
    lunge_blocked_while_fall_flying / stock_lunge_blocked_while_fall_flying => lunge_gliding();
    lunge_fires_while_airborne_without_gliding / stock_lunge_fires_while_airborne_without_gliding => lunge_hovering();
}
