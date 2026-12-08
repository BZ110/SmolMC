//! Thrown trident against players: one damaging hit per throw and Impaling
//! not applying to players. Awaiting independent validation.

use super::edge_proj_support::*;
use super::pvp_layers::{equip_enchantment, prepare};
use super::pvp_support::added;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const FIRST: [f64; 3] = [5.5, 64.0, 0.5];
const SECOND: [f64; 3] = [7.5, 64.0, 0.5];

/// VANILLA: projectile/arrow/ThrownTrident.java `onHitEntity` (8.0 through
///   `EnchantmentHelper.modifyDamage`, `dealtDamage = true`, TRIDENT_HIT
///   sound, deflect REVERSE with power (0.02, 0.2, 0.02)) and
///   `findHitEntity` (null once `dealtDamage`), TridentItem.releaseUsing
///   (>= 10 use ticks, power 2.5), data/minecraft/enchantment/impaling.json
///   (damage +2.5 per level only for `#minecraft:sensitive_to_impaling`,
///   which is `#minecraft:aquatic`: players are excluded),
///   damage_type/trident.json.
/// PATH: thrown along +x; a first player at x 5.5 and a second directly
///   behind it at x 7.5.
/// EXPECT: the first player takes exactly 8 (health 12) with DamageEvent
///   (trident, thrower, trident) and the hit sound; the second player is
///   never hit (health 20, no DamageEvent). With Impaling V the first
///   player still takes exactly 8.
/// DETECTS: tridents piercing or hitting twice, Impaling applied to
///   players or to every target.
/// LIMITS: dry weather, survival thrower, no Loyalty.
async fn throw_through(b: &Backend, impaling: i32) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "trident", 1)], &[]).await;
    if impaling > 0 {
        equip_enchantment(b, &a, "impaling", impaling).await;
    }
    relocate(b, &d, TARGET, FIRST, YAW_NEG_X).await;
    let c = bystander(b, SECOND, YAW_NEG_X, &[]).await;
    let am = a.mark();
    let dm = d.mark();
    let cm = c.mark();
    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(15).await;
    a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    for _ in 0..10 {
        b.tick(1).await;
    }
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let ce = c.events_since(cm);
    let thrown = added(&ae, "trident");
    assert_eq!(thrown.len(), 1, "one thrown trident:\n{}", quiet(&ae));
    let trident = thrown[0].0;
    assert_health(
        &d,
        12.0,
        &format!("trident deals 8 (Impaling {impaling} does not apply to players)"),
    );
    let ty = damage_type(&d, "trident");
    assert_eq!(
        damage_events(&de, d.entity()),
        vec![(ty, a.entity(), trident, None)],
        "trident DamageEvent"
    );
    assert!(
        has_sound(&ae, "item.trident.hit"),
        "trident hit sound:\n{}",
        quiet(&ae)
    );
    assert_health(&c, 20.0, "a trident that dealt damage hits nothing else");
    assert!(
        damage_events(&ce, c.entity()).is_empty(),
        "no DamageEvent for the second player"
    );
    a.assert_healthy();
    d.assert_healthy();
    c.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $level:literal)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            throw_through(&Backend::smolmc(Spec::survival()).await, $level).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            throw_through(&Backend::stock("smolmc-flat").await, $level).await;
        }
    )*};
}

cases! {
    (trident_damages_only_the_first_player_in_line, stock_trident_damages_only_the_first_player_in_line, 0),
    (impaling_five_does_not_boost_damage_to_players, stock_impaling_five_does_not_boost_damage_to_players, 5),
}
