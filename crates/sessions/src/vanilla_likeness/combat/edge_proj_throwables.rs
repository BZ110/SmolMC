//! Thrown items and the fishing hook against players: zero-damage hits,
//! the PvP rule's asymmetry with arrows, ender pearl owner teleport, a
//! hooked player, and wind charge damage. Awaiting independent validation.

use super::edge_proj_support::*;
use super::pvp_layers::prepare;
use super::pvp_support::added;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Throws the main-hand item along +x and lets `ticks` (stepped) ticks pass.
/// Returns the shooter's and target's events.
async fn throw_at(
    b: &Backend,
    a: &Client,
    d: &Client,
    seq: i32,
    ticks: u64,
) -> (Vec<Event>, Vec<Event>) {
    let am = a.mark();
    let dm = d.mark();
    a.send_all(vec![
        out::use_item(0, seq, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    for _ in 0..ticks {
        b.tick(1).await;
    }
    (a.events_since(am), d.events_since(dm))
}

/// VANILLA: throwableitemprojectile/Snowball.java `onHitEntity`
///   (`entity.hurt(thrown(this, owner), entity instanceof Blaze ? 3 : 0)`)
///   and `onHit` (entity event 3, discard); ThrownEgg `onHitEntity` (hurt
///   0.0F) and `onHit` (event 3, discard); Entity.hurt -> hurtServer;
///   ServerPlayer.hurtServer (PvP via `canHarmPlayer`); Player.hurtServer
///   (`return damage == 0.0F ? false : super.hurtServer(...)`: a zero hit
///   never reaches LivingEntity.hurtServer, so no DamageEvent, hurt
///   animation, knockback or window); Projectile.canHitEntity (no PvP or
///   team check: only AbstractArrow.canHitEntity consults
///   `canHarmPlayer`); SnowballItem/EggItem.use (power 1.5, uncertainty 1).
/// PATH: thrown along +x at a target 2 blocks away (front face x 2.2); the
///   throwable's 2nd tick crosses it (1st tick ends at most at x 2.011).
/// EXPECT: the projectile breaks on the target (entity event 3, removed
///   within 6 ticks, long before it could reach the ground) and the target
///   receives no DamageEvent, no HurtAnimation and no motion; health 20.
///   With the PvP rule off the snowball still stops at the player.
/// DETECTS: zero-damage hits producing hurt feedback or knockback (vanilla
///   player returns before LivingEntity.hurtServer), snowballs passing
///   through players when PvP is off (the arrow-only filter applied to
///   every projectile).
/// LIMITS: unteamed players, survival target. Open question recorded in
///   the area doc: `entities::projectiles::snowball_hit_on_player_*` and
///   `entities::projectiles_deep::thrown_egg_*` expect hurt feedback.
async fn zero_damage_throw(b: &Backend, item: &str, pvp: bool) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, item, 1)], &[]).await;
    if !pvp && let Backend::Stock(s) = b {
        s.run("gamerule pvp false", "pvp").await;
    }
    let (ae, de) = throw_at(b, &a, &d, 1, 6).await;
    let thrown = added(&ae, item);
    assert_eq!(thrown.len(), 1, "one {item}:\n{}", quiet(&ae));
    let (id, owner, _) = thrown[0];
    assert_eq!(owner, a.entity(), "{item} owner");
    assert!(
        entity_events(&ae, id).contains(&3),
        "{item} breaks with entity event 3:\n{}",
        quiet(&ae)
    );
    assert!(removed(&ae, id), "{item} removed on the player");
    let target = d.entity();
    assert!(
        damage_events(&de, target).is_empty() && damage_events(&ae, target).is_empty(),
        "no DamageEvent for a zero-damage hit:\n{}",
        quiet(&de)
    );
    assert!(
        !de.iter()
            .any(|e| matches!(e.pkt, Cb::HurtAnimation { id, .. } if id == target)),
        "no HurtAnimation:\n{}",
        quiet(&de)
    );
    assert!(
        motions(&de, target).is_empty(),
        "no knockback motion:\n{}",
        quiet(&de)
    );
    assert_health(&d, 20.0, "zero damage");
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: throwableitemprojectile/ThrownEnderpearl.java `onHitEntity`
///   (target hurt 0.0F) and `onHit` (owner `teleport(TeleportTransition(
///   level, oldPosition(), ZERO, 0, 0, Relative.ROTATION, ...))`, then
///   `hurtServer(enderPearl(), 5.0F)`, PLAYER_TELEPORT sound, discard);
///   ServerLevel.tickNonPassenger (`setOldPosAndRot` before `tick`, so
///   `oldPosition` is the pearl's position at the start of the hit tick);
///   ThrowableProjectile.tick (gravity 0.03 and drag 0.99 before the move);
///   ServerPlayer.teleport -> `connection.teleport` (absolute position,
///   relatives = rotation: bits 3 and 4 = 24); damage_type/ender_pearl.json.
/// PATH: pearl thrown along +x from eye height 65.52 at a target 2 blocks
///   away; the 2nd pearl tick hits it.
/// EXPECT: the thrower gets one PlayerPosition at the pearl's position
///   after tick 1: x in [1.95942, 2.01058], y in [65.4647, 65.5159], z in
///   0.5 +- 0.02559, relatives 24; then 5 ender_pearl damage with no
///   cause or direct entity (health 15). The target takes nothing.
/// WHY: tick-1 motion = (1.5 (1 + n), 1.5 n - 0.03, 1.5 n) * 0.99 with
///   |n| < 0.0172275 per axis.
/// DETECTS: teleporting the target or to the hit point, damaging the
///   target, skipping the owner's 5 damage, wrong damage source.
async fn pearl_on_player(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "ender_pearl", 1)], &[]).await;
    let (ae, de) = throw_at(b, &a, &d, 1, 6).await;
    let thrown = added(&ae, "ender_pearl");
    assert_eq!(thrown.len(), 1, "one pearl:\n{}", quiet(&ae));
    assert!(removed(&ae, thrown[0].0), "pearl removed");
    let teleports: Vec<([f64; 3], i32)> = ae
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::PlayerPosition { pos, relatives, .. } => Some((pos, relatives)),
            _ => None,
        })
        .collect();
    assert_eq!(teleports.len(), 1, "one owner teleport:\n{}", quiet(&ae));
    let (pos, relatives) = teleports[0];
    let e = 1e-9;
    let x = (
        0.5 + 1.5 * 0.99f32 as f64 * (1.0 - SPREAD),
        0.5 + 1.5 * 0.99f32 as f64 * (1.0 + SPREAD),
    );
    let y = (
        65.52 + (-1.5 * SPREAD - 0.03) * 0.99f32 as f64,
        65.52 + (1.5 * SPREAD - 0.03) * 0.99f32 as f64,
    );
    let dz = 1.5 * SPREAD * 0.99f32 as f64;
    assert!(
        pos[0] >= x.0 - e && pos[0] <= x.1 + e,
        "teleport x {pos:?} outside {x:?}"
    );
    assert!(
        pos[1] >= y.0 - 1e-6 && pos[1] <= y.1 + 1e-6,
        "teleport y {pos:?} outside {y:?}"
    );
    assert!(
        (pos[2] - 0.5).abs() <= dz + e,
        "teleport z {pos:?} outside 0.5 +- {dz}"
    );
    assert_eq!(relatives, 24, "only rotation is relative");
    assert_health(&a, 15.0, "ender pearl damage 5 to the thrower");
    let pearl = damage_type(&a, "ender_pearl");
    let own = damage_events(&ae, a.entity());
    assert_eq!(own, vec![(pearl, -1, -1, None)], "pearl damage source");
    assert_health(&d, 20.0, "the hit player takes nothing");
    assert!(
        damage_events(&de, d.entity()).is_empty(),
        "no DamageEvent for the hit player"
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: projectile/FishingHook.java constructor (start at
///   `x - sin(yaw') * 0.3`, eye height; speed `0.6 + triangle(0.5,
///   0.0103365)` along the look), `tick` (FLYING: `checkCollision` before
///   gravity 0.03 and the move, drag 0.92), `onHitEntity`
///   (`setHookedEntity`, DATA_HOOKED_ENTITY = id + 1, no damage),
///   `retrieve` (hooked entity: `pullEntity`, entity event 31, wear 5,
///   discard); FishingRodItem.use (`hurtAndBreak(retrieve(...))`).
/// PATH: cast along +x at a target 2 blocks away (the hook starts at x
///   0.8 and its 2nd tick crosses x 2.2), wait, reel in.
/// EXPECT: the hook's DATA_HOOKED_ENTITY (index 8) becomes target + 1; on
///   reeling: entity event 31 for the hook, hook removed, rod damage 5;
///   the hooked player takes no damage.
/// DETECTS: hooks passing through players, damaging the hooked player,
///   item-entity wear (3) or empty-retrieve wear (0/2) for a hooked player.
/// LIMITS: does not assert the pull motion (`setDeltaMovement` on a
///   client-authoritative player without a velocity sync; see open questions).
async fn hook_player(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "fishing_rod", 1)], &[]).await;
    let (ae, de) = throw_at(b, &a, &d, 1, 8).await;
    let hooks = added(&ae, "fishing_bobber");
    assert_eq!(hooks.len(), 1, "one hook:\n{}", quiet(&ae));
    let hook = hooks[0].0;
    assert_eq!(
        last_meta(&ae, hook, 8),
        Some(MetaValue::Int(d.entity() + 1)),
        "hook attached to the target:\n{}",
        quiet(&ae)
    );
    let (re, rde) = throw_at(b, &a, &d, 2, 3).await;
    assert!(
        entity_events(&re, hook).contains(&31),
        "reeling a hooked entity sends event 31:\n{}",
        quiet(&re)
    );
    assert!(removed(&re, hook), "hook removed after reeling");
    b.refresh_inventory(&a).await;
    assert_eq!(
        slot_damage(&a, HOTBAR0),
        Some(5),
        "rod wear for a hooked entity: {}",
        slot_show(&a, HOTBAR0)
    );
    assert_health(&d, 20.0, "hooking does not damage");
    assert!(
        damage_events(&de, d.entity()).is_empty() && damage_events(&rde, d.entity()).is_empty(),
        "no DamageEvent for the hooked player"
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: hurtingprojectile/windcharge/AbstractWindCharge.java
///   `onHitEntity` (`hurtServer(windCharge(this, owner), 1.0F)`, then
///   `explode`), WindCharge `EXPLOSION_DAMAGE_CALCULATOR`
///   (`SimpleExplosionDamageCalculator(true, false, ...)`: the burst
///   damages no entity), WindChargeItem.use (power 1.5, uncertainty 1),
///   damage_type/wind_charge.json.
/// PATH: wind charge thrown along +x at a target 2 blocks away.
/// EXPECT: exactly 1 damage (health 19) with one DamageEvent
///   (wind_charge, thrower, wind charge); the thrower takes nothing.
/// DETECTS: explosion damage added to the direct hit, missing direct hit,
///   wrong source attribution.
/// LIMITS: knockback from the burst is not asserted.
async fn wind_charge(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "wind_charge", 1)], &[]).await;
    let (ae, de) = throw_at(b, &a, &d, 1, 6).await;
    let thrown = added(&ae, "wind_charge");
    assert_eq!(thrown.len(), 1, "one wind charge:\n{}", quiet(&ae));
    assert_health(&d, 19.0, "wind charge deals exactly 1");
    let ty = damage_type(&d, "wind_charge");
    assert_eq!(
        damage_events(&de, d.entity()),
        vec![(ty, a.entity(), thrown[0].0, None)],
        "wind charge DamageEvent:\n{}",
        quiet(&de)
    );
    assert_health(&a, 20.0, "the burst damages nobody");
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $pvp:literal, $call:expr)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec { pvp: $pvp, ..Spec::survival() }).await;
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
    (snowball_breaks_on_player_without_hurt, stock_snowball_breaks_on_player_without_hurt, true, |b| zero_damage_throw(b, "snowball", true)),
    (snowball_still_stops_at_player_with_pvp_off, stock_snowball_still_stops_at_player_with_pvp_off, false, |b| zero_damage_throw(b, "snowball", false)),
    (egg_breaks_on_player_without_hurt, stock_egg_breaks_on_player_without_hurt, true, |b| zero_damage_throw(b, "egg", true)),
    (ender_pearl_hitting_player_teleports_thrower_only, stock_ender_pearl_hitting_player_teleports_thrower_only, true, pearl_on_player),
    (fishing_hook_hooks_player_and_wears_rod_five, stock_fishing_hook_hooks_player_and_wears_rod_five, true, hook_player),
    (wind_charge_deals_exactly_one, stock_wind_charge_deals_exactly_one, true, wind_charge),
}
