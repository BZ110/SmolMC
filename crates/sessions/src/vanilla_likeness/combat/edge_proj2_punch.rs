//! Punch I/II arrow knockback on players, with the plain-bow baseline and a
//! shield-blocked Punch II arrow, and every level against an airborne
//! player.
//! Awaiting independent validation.

use super::edge_proj_support::{
    SPREAD, TARGET, arrow_speed_bounds, bow_speed, crossing_tick, exact_off, exact_on,
};
use super::edge_proj2_support::*;
use super::formulas::lp_vec3_roundtrip;
use super::pvp_layers::{equip_enchantment, prepare};
use super::pvp_support::{added, living_flags, op_command, send_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: LivingEntity.hurtServer (full hit: `markHurt()` → `syncVelocity`;
///   a projectile direct entity gives the knockback direction
///   `-Projectile.calculateHorizontalHurtKnockbackDirection` = `-(v.x,
///   v.z)` of the arrow; `knockback(0.4000000059604645D, ...)`);
///   LivingEntity.knockback (`(d.x/2 - n.x*p, onGround ? min(0.4, d.y/2 +
///   p) : d.y, d.z/2 - n.z*p)`); AbstractArrow.onHitEntity → `doKnockback`
///   (`EnchantmentHelper.modifyKnockback` of the firing bow: punch.json
///   `knockback` add linear base 1, +1 per level, for `#arrows` direct
///   attackers; `push(u * level * 0.6, 0.1, ...)` with `u` the arrow's
///   normalized horizontal motion); Entity.push; resting grounded server
///   player motion `(0, -0.08 * 0.98F, 0)` (settled in wave 1);
///   MinecraftServer.tickChildren (the arrow hits in the level phase, the
///   victim's player tick then runs `LivingEntity.travelInAir` once:
///   grass friction `0.6F` and air drag `0.91F` horizontally, gravity 0.08
///   then `0.98F` vertically; `computeModifiedFriction` with the default
///   modifiers 1.0); ServerEntity.sendChanges (next tick, before player
///   ticks: `syncVelocity` → `ClientboundSetEntityMotionPacket` to the
///   victim itself).
/// PATH: full-draw arrow along +x from A_POS at the target at B_POS.
/// EXPECT: the target's first SetEntityMotion has horizontal length
///   `(0.4000000059604645 + 0.6 * level) * (0.6F * 0.91F)` and vertical
///   `((min(0.4, -0.0392 + 0.4) + (level > 0 ? 0.1 : 0)) - 0.08) * 0.98F`
///   (`punch_motion`), x > 0, and |z| at most that length times the
///   largest horizontal spread ratio.
/// WHY: the spread only rotates the horizontal direction; both pushes
///   share it, so their lengths add exactly. Tolerance: the LpVec3 step
///   `2 / 32766` per component (scale 1: every component is below 1).
/// DETECTS: Punch ignored or applied with melee knockback formulas, Punch
///   added to the vertical push incorrectly, knockback sent before or
///   without the travel step, missing velocity sync for projectile hits.
/// LIMITS: the arrow's damage (crit roll) is not asserted.
async fn punch(b: &Backend, level: i32) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    if level > 0 {
        equip_enchantment(b, &a, "punch", level).await;
    }
    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(25).await;
    let am = a.mark();
    let dm = d.mark();
    a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    for _ in 0..4 {
        b.tick(1).await;
    }
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    assert_eq!(added(&ae, "arrow").len(), 1, "one arrow:\n{}", quiet(&ae));
    assert!(health(&d) < 20.0, "PRECONDITION the arrow hit");
    let first = motions(&de, d.entity())
        .first()
        .copied()
        .unwrap_or_else(|| panic!("no SetEntityMotion for the hit player:\n{}", quiet(&de)));
    let (len, vy) = punch_motion(level);
    let q = 2.0 / 32766.0;
    let want_y = lp_vec3_roundtrip([len, vy, 0.0])[1];
    assert!(
        (first[1] - want_y).abs() <= q,
        "vertical motion {first:?}, vanilla {vy} (wire {want_y})"
    );
    let got = (first[0] * first[0] + first[2] * first[2]).sqrt();
    assert!(
        first[0] > 0.0 && (got - len).abs() <= 2.0 * q,
        "horizontal motion {first:?} (length {got}), vanilla length {len}"
    );
    // |u.z| <= a / (1 - a) for an arrow aimed along +x.
    let ratio = SPREAD / (1.0 - SPREAD);
    assert!(
        first[2].abs() <= len * ratio + q,
        "sideways motion {first:?} beyond the spread bound {}",
        len * ratio
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: LivingEntity.hurtServer (`applyItemBlocking` blocks the whole
///   arrow damage from the front: `blocked && damage <= 0` is fully
///   blocked, so neither `markHurt()` nor `dealDefaultKnockback` runs,
///   `blocksAttacks.onBlocked` replaces the DamageEvent and the method
///   returns false); LivingEntity.applyItemBlocking (arrow without
///   piercing, within the shield's arc; `damage_type/arrow` is not in
///   `#bypasses_shield`; IS_PROJECTILE skips `blockUsingItem`);
///   AbstractArrow.onHitEntity (`doKnockback`, i.e. Punch, only inside
///   `if (entity.hurtOrSimulate(...))`); ServerEntity.sendChanges (the
///   victim's own client receives SetEntityMotion only for `hurtMarked`);
///   Items.SHIELD BlocksAttacks (ItemDamageFunction(3, 1, 1): wear
///   `floor(1 + damage)`); BowItem.releaseUsing (full draw is a crit
///   arrow); AbstractArrow.onHitEntity crit roll `nextInt(damage / 2 + 2)`.
/// PATH: the target raises an offhand shield towards A for 10 ticks; A
///   draws a Punch II bow for 25 ticks and shoots it at the target 2
///   blocks away.
/// EXPECT: health 20, no DamageEvent, item.shield.block, no
///   SetEntityMotion for the target on its own client in the 4 ticks after
///   the release, shield wear in `1 + [lo, hi + hi / 2 + 1]` with `lo..hi`
///   the ported point-blank damage over the spread (6..7) and the crit
///   roll bounded for every seed.
/// DETECTS: Punch (or the default projectile knockback) applied to a
///   blocked arrow, a shielded player pushed back by a projectile.
async fn punch_blocked(b: &Backend) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[(OFFHAND, "shield", 1)],
    )
    .await;
    equip_enchantment(b, &a, "punch", 2).await;
    d.send_all(vec![
        out::use_item(1, 1, YAW_NEG_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(10).await;
    assert_eq!(
        living_flags(&a, d.entity()) & 3,
        3,
        "PRECONDITION offhand shield raised"
    );
    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(25).await;
    let am = a.mark();
    let dm = d.mark();
    a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    for _ in 0..4 {
        b.tick(1).await;
    }
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    assert_eq!(added(&ae, "arrow").len(), 1, "one arrow:\n{}", quiet(&ae));
    assert!(
        has_sound(&de, "item.shield.block"),
        "PRECONDITION the shield blocked the arrow:\n{}",
        quiet(&de)
    );
    assert_health(&d, 20.0, "a front shield blocks the whole arrow");
    assert!(
        damage_events(&de, d.entity()).is_empty(),
        "no DamageEvent for a blocked arrow:\n{}",
        quiet(&de)
    );
    assert!(
        motions(&de, d.entity()).is_empty(),
        "a fully blocked Punch II arrow pushes nobody:\n{}",
        quiet(&de)
    );
    // `ceil(pow * 2)` over the ported speed bounds at the x 2.2 face (the
    // spread decides between 6 and 7), plus the crit roll
    // `nextInt(damage / 2 + 2)`.
    let speed = bow_speed(25);
    let (lo, hi) = arrow_speed_bounds(speed, crossing_tick(speed, B_POS[0] - 0.3));
    let (min, max) = (
        ((lo as f32) as f64 * 2.0).ceil() as i32,
        ((hi as f32) as f64 * 2.0).ceil() as i32,
    );
    let (min, max) = (min, max + max / 2 + 1);
    b.refresh_inventory(&d).await;
    let wear = slot_damage(&d, OFFHAND)
        .unwrap_or_else(|| panic!("shield still in the offhand: {}", slot_show(&d, OFFHAND)));
    assert!(
        (1 + min..=1 + max).contains(&wear),
        "shield wear 1 + crit damage in {min}..={max}, got {wear}"
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// Where the airborne victim is teleported: one block above `B_POS`.
const AIR_POS: [f64; 3] = [2.5, 65.0, 0.5];

/// VANILLA: TeleportCommand.teleportToPos (absolute coordinates: no
///   DELTA relatives) → Entity.teleportTo (`TeleportTransition` delta
///   `Vec3.ZERO`) → ServerGamePacketListenerImpl.teleport →
///   Entity.teleportSetPosition (motion zeroed); `handleAcceptTeleportPacket`
///   → `handlePlayerPositionChange(..., onGround false, ...)`;
///   ServerGamePacketListenerImpl.tickPlayer (`doTick`, then
///   `absSnapTo(firstGood...)`: the server player's own travel changes its
///   motion and `onGround`, never its position); LivingEntity.travelInAir
///   (airborne: block friction 1.0F, so drag 0.91F horizontally; gravity
///   0.08 then `0.98F`); LivingEntity.knockback (`onGround() ? min(0.4,
///   y / 2 + p) : y`: an airborne victim keeps its vertical motion);
///   AbstractArrow.doKnockback (Punch: `push(u * 0.6 * level, 0.1, ...)`);
///   ServerEntity.sendChanges (next tick: `hurtMarked` → SetEntityMotion
///   to the victim); DedicatedServer.tickConnection (console commands run
///   after the player ticks of their tick).
/// PATH: exact driver; A draws a bow (Punch `level`) for 22 ticks; `/tp`
///   lifts the victim to (2.5, 65, 0.5) at the end of the next tick; one
///   more tick passes (the victim's single airborne travel step); A
///   releases, the arrow hits on its first tick.
/// EXPECT: PRECONDITION the victim's client got the teleport and was hit;
///   the victim's first SetEntityMotion has horizontal length `(0.4 + 0.6
///   * level) * 0.91F` with x > 0 and vertical `((-0.08 * 0.98F) + (level >
///   0 ? 0.1 : 0) - 0.08) * 0.98F` (`punch_motion_airborne`): no 0.4
///   vertical boost and no ground friction.
/// WHY: as `punch`: the spread rotates the horizontal direction only.
///   Tolerance: the LpVec3 step `2 * scale / 32766` (scale 2 for Punch II,
///   whose horizontal component exceeds 1).
/// DETECTS: the grounded vertical boost applied in the air, ground
///   friction for an airborne victim, Punch lifting by more than 0.1,
///   server-side fall state ignored.
async fn punch_airborne(b: &Backend, level: i32) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    if level > 0 {
        equip_enchantment(b, &a, "punch", level).await;
    }
    exact_on(b).await;
    send_exact(
        b,
        &a,
        vec![out::use_item(0, 1, YAW_POS_X, 0.0), out::client_tick_end()],
    )
    .await;
    ticks_exact(b, 22).await;
    let teleports = d.st().teleports;
    let cmd = format!(
        "tp {TARGET} {} {} {} {} 0",
        AIR_POS[0], AIR_POS[1], AIR_POS[2], YAW_NEG_X
    );
    op_command(
        b,
        &a,
        &cmd,
        &format!("Teleported {TARGET} to "),
        "commands.teleport.success.location.single",
    )
    .await;
    ticks_exact(b, 1).await;
    let am = a.mark();
    let dm = d.mark();
    send_exact(
        b,
        &a,
        vec![
            out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
            out::client_tick_end(),
        ],
    )
    .await;
    let ticks = per_tick(b, &d, 4).await;
    exact_off(b).await;
    assert_eq!(
        d.st().teleports,
        teleports + 1,
        "PRECONDITION the victim accepted one teleport"
    );
    assert_eq!(
        d.st().position,
        Some(AIR_POS),
        "PRECONDITION the victim was lifted to {AIR_POS:?}"
    );
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    assert_eq!(added(&ae, "arrow").len(), 1, "one arrow:\n{}", quiet(&ae));
    assert!(
        health(&d) < 20.0,
        "PRECONDITION the arrow hit:\n{}",
        quiet(&de)
    );
    let hit = ticks
        .iter()
        .position(|ev| !damage_events(ev, d.entity()).is_empty());
    let moved = ticks
        .iter()
        .position(|ev| !motions(ev, d.entity()).is_empty());
    assert!(
        hit.is_some() && moved >= hit,
        "PRECONDITION the hit (tick {hit:?}) precedes the first motion (tick {moved:?})"
    );
    let first = motions(&de, d.entity())
        .first()
        .copied()
        .unwrap_or_else(|| panic!("no SetEntityMotion for the hit player:\n{}", quiet(&de)));
    let (len, vy) = punch_motion_airborne(level);
    let scale = len.max(vy.abs()).ceil();
    let q = 2.0 * scale / 32766.0;
    let want_y = lp_vec3_roundtrip([len, vy, 0.0])[1];
    assert!(
        (first[1] - want_y).abs() <= q,
        "airborne vertical motion {first:?}, vanilla {vy} (wire {want_y})"
    );
    let got = (first[0] * first[0] + first[2] * first[2]).sqrt();
    assert!(
        first[0] > 0.0 && (got - len).abs() <= 2.0 * q,
        "airborne horizontal motion {first:?} (length {got}), vanilla length {len}"
    );
    let ratio = SPREAD / (1.0 - SPREAD);
    assert!(
        first[2].abs() <= len * ratio + q,
        "sideways motion {first:?} beyond the spread bound {}",
        len * ratio
    );
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $level:literal)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            punch(&Backend::smolmc(Spec::survival()).await, $level).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            punch(&Backend::stock("smolmc-flat").await, $level).await;
        }
    )*};
}

cases! {
    (plain_arrow_knockback_after_one_travel_step, stock_plain_arrow_knockback_after_one_travel_step, 0),
    (punch_one_arrow_knockback, stock_punch_one_arrow_knockback, 1),
    (punch_two_arrow_knockback, stock_punch_two_arrow_knockback, 2),
}

#[tokio::test(start_paused = true)]
async fn shield_blocks_punch_arrow_without_knockback() {
    punch_blocked(&Backend::smolmc(Spec::survival()).await).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_shield_blocks_punch_arrow_without_knockback() {
    punch_blocked(&Backend::stock("smolmc-flat").await).await;
}

macro_rules! airborne_cases {
    ($(($test:ident, $stock:ident, $level:literal)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            punch_airborne(&Backend::smolmc(Spec::survival()).await, $level).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            punch_airborne(&Backend::stock("smolmc-flat").await, $level).await;
        }
    )*};
}

airborne_cases! {
    (plain_arrow_knockback_on_airborne_player, stock_plain_arrow_knockback_on_airborne_player, 0),
    (punch_one_knockback_on_airborne_player, stock_punch_one_knockback_on_airborne_player, 1),
    (punch_two_knockback_on_airborne_player, stock_punch_two_knockback_on_airborne_player, 2),
}
