//! Throwables and the fishing hook against creative and spectator
//! targets. Awaiting independent validation.

use super::edge_proj_support::{TARGET, last_meta, removed};
use super::edge_proj2_support::*;
use super::pvp_layers::prepare;
use super::pvp_support::added;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: Projectile.canHitEntity → Entity.canBeHitByProjectile
///   (`isAlive() && isPickable()`); Player.isPickable (`!isSpectator()`):
///   a spectator is never hit, a creative player is. Player.hurtServer
///   (`abilities.invulnerable` without `#bypasses_invulnerability` returns
///   false): a creative target takes nothing. Snowball/ThrownEgg `onHit`
///   (entity event 3, discard); ThrownEnderpearl `onHit` (owner teleported,
///   5 ender_pearl damage to the owner, discard); AbstractWindCharge
///   `onHitEntity` (hurt 1.0, explode) and `onHit` (discard); FishingHook
///   `canHitEntity` (super, or an item entity) and `onHitEntity`
///   (DATA_HOOKED_ENTITY = id + 1). Throw speeds: snowball, egg, pearl and
///   wind charge 1.5, so the target 2 blocks away is crossed on the 2nd
///   tick and nothing reaches the ground or a block within 6 ticks.
/// PATH: the item is used along +x at a target at B_POS in `mode`; 6
///   stepped ticks.
/// EXPECT: creative: the projectile stops at the target (snowball/egg:
///   event 3 and removal; pearl: removal, one owner teleport and owner
///   health 15; wind charge: removal; hook: attached to the target), and
///   the target gets no DamageEvent and stays at 20. Spectator: the
///   projectile passes (not removed, no event 3, no teleport, hook never
///   attached), target untouched.
/// DETECTS: projectiles hitting spectators, creative players damaged by
///   throwables or wind charges, creative players treated as untargetable.
async fn thrown_at(b: &Backend, item: &str, mode: &str, mode_id: u8) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, item, 1)], &[]).await;
    game_mode(b, &d, TARGET, mode, mode_id).await;
    let am = a.mark();
    let dm = d.mark();
    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    for _ in 0..6 {
        b.tick(1).await;
    }
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let kind = if item == "fishing_rod" {
        "fishing_bobber"
    } else {
        item
    };
    let thrown = added(&ae, kind);
    assert_eq!(thrown.len(), 1, "one {kind}:\n{}", quiet(&ae));
    let id = thrown[0].0;
    let hit = mode == "creative";
    let teleports = ae
        .iter()
        .filter(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
        .count();
    match kind {
        "snowball" | "egg" => {
            assert_eq!(
                entity_events(&ae, id).contains(&3),
                hit,
                "{kind} breaks only on a pickable target:\n{}",
                quiet(&ae)
            );
            assert_eq!(removed(&ae, id), hit, "{kind} removed only when it hits");
        }
        "ender_pearl" => {
            assert_eq!(removed(&ae, id), hit, "pearl removed only when it hits");
            assert_eq!(
                teleports,
                usize::from(hit),
                "owner teleported only when the pearl hits:\n{}",
                quiet(&ae)
            );
            assert_health(
                &a,
                if hit { 15.0 } else { 20.0 },
                "ender pearl damage to the owner",
            );
        }
        "wind_charge" => {
            assert_eq!(
                removed(&ae, id),
                hit,
                "wind charge removed only when it hits"
            );
            assert_health(&a, 20.0, "the burst never damages the thrower");
        }
        "fishing_bobber" => {
            let hooked = last_meta(&ae, id, 8) == Some(MetaValue::Int(d.entity() + 1));
            assert_eq!(
                hooked,
                hit,
                "hook attached only to a pickable target:\n{}",
                quiet(&ae)
            );
        }
        other => panic!("no expectation for {other}"),
    }
    assert!(
        damage_events(&de, d.entity()).is_empty(),
        "no DamageEvent for a {mode} target:\n{}",
        quiet(&de)
    );
    assert_health(&d, 20.0, &format!("{mode} target untouched"));
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $item:literal, $mode:literal, $id:literal)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec::survival()).await;
            thrown_at(&b, $item, $mode, $id).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            thrown_at(&b, $item, $mode, $id).await;
        }
    )*};
}

cases! {
    (snowball_breaks_on_creative_target, stock_snowball_breaks_on_creative_target, "snowball", "creative", 1),
    (snowball_passes_spectator_target, stock_snowball_passes_spectator_target, "snowball", "spectator", 3),
    (egg_breaks_on_creative_target, stock_egg_breaks_on_creative_target, "egg", "creative", 1),
    (egg_passes_spectator_target, stock_egg_passes_spectator_target, "egg", "spectator", 3),
    (ender_pearl_hits_creative_target, stock_ender_pearl_hits_creative_target, "ender_pearl", "creative", 1),
    (ender_pearl_passes_spectator_target, stock_ender_pearl_passes_spectator_target, "ender_pearl", "spectator", 3),
    (wind_charge_cannot_hurt_creative_target, stock_wind_charge_cannot_hurt_creative_target, "wind_charge", "creative", 1),
    (wind_charge_passes_spectator_target, stock_wind_charge_passes_spectator_target, "wind_charge", "spectator", 3),
    (fishing_hook_hooks_creative_target, stock_fishing_hook_hooks_creative_target, "fishing_rod", "creative", 1),
    (fishing_hook_passes_spectator_target, stock_fishing_hook_passes_spectator_target, "fishing_rod", "spectator", 3),
}
