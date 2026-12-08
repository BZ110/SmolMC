//! Arrows meeting a target inside its damage cooldown window: the
//! difference rule, equal and lower damage bouncing the arrow, and Flame
//! fire rolled back on a bounce. Awaiting independent validation.

use super::edge_proj_support::*;
use super::pvp_layers::{equip_enchantment, prepare};
use super::pvp_support::{added, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// The melee attacker's spot: two blocks from the target, off the arrow line.
const C_AT: [f64; 3] = [2.5, 64.0, 2.5];
/// Yaw facing -z (towards the target).
const YAW_NEG_Z: f32 = 180.0;
/// 19-tick draw: exactly 6 damage on the first arrow tick, never critical.
const DRAW: u64 = 19;

/// VANILLA: LivingEntity.hurtServer (`damageCooldownTime > 10`: `damage <=
///   lastHurt` returns false; otherwise `actuallyHurt(damage - lastHurt)`
///   with `tookFullDamage = false`, so no DamageEvent, knockback or hurt
///   sound, and returns true); Player.attack sets the window
///   (`damageCooldownTime = 20`); MinecraftServer.tickChildren (levels,
///   so the arrow, tick before player connections, so the window is still
///   20 when the arrow lands); AbstractArrow.onHitEntity (on success:
///   arrow count + 1, `PLAY_ARROW_HIT_SOUND` to the owner, discard; on
///   failure: restore the target's fire ticks,
///   `deflect(ProjectileDeflection.REVERSE, ..., 0.2)`, keep the arrow);
///   ProjectileDeflection.REVERSE (motion times `-power * 0.5`);
///   data/minecraft/enchantment/flame.json (projectile ignite);
///   Items STONE/IRON/DIAMOND_SWORD (`sword(material, 3.0F, ...)`, bonus
///   1/2/3: 5/6/7 damage), Player base attack 1.0.
/// PATH: exact driver. A draws 19 ticks; in the same packet gap C hits the
///   target with `weapon` and A releases; the arrow hits on the next tick.
/// EXPECT: lastHurt 1 (fist) or 5 (stone): the arrow's 6 lands as the
///   difference, total health 14, only C's DamageEvent, arrow count 1,
///   one hit marker, arrow removed. lastHurt 6 (iron, equal) or 7
///   (diamond): no arrow damage (14 / 13), arrow count 0, no hit marker,
///   the arrow is not consumed and its first motion is reversed. A Flame
///   arrow bouncing off the window never sets the target's on-fire flag.
/// WHY: point_blank_damage(19, 2.0) = 6 for every spread outcome.
/// DETECTS: a missing window for projectiles, applying the full arrow
///   damage inside the window, a second DamageEvent for a difference hit,
///   consuming or counting a bounced arrow, sending the hit marker for a
///   rejected hit, keeping Flame fire after a rejected hit.
/// LIMITS: point-blank horizontal shot; melee from a stationary, fully
///   charged, grounded attacker (no crit, no sprint).
async fn window(b: &Backend, weapon: Option<&str>, flame: bool) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    if flame {
        equip_enchantment(b, &a, "flame", 1).await;
    }
    let items: Vec<(usize, &str, i32)> = weapon.map(|w| vec![(HOTBAR0, w, 1)]).unwrap_or_default();
    let c = bystander(b, C_AT, YAW_NEG_Z, &items).await;
    let melee = match weapon {
        None => 1.0f32,
        Some("stone_sword") => 5.0,
        Some("iron_sword") => 6.0,
        Some("diamond_sword") => 7.0,
        Some(other) => panic!("no expectation for {other}"),
    };
    let arrow_damage = point_blank_damage(DRAW, ARROW_BASE_DAMAGE) as f32;
    let lands = arrow_damage > melee;

    exact_on(b).await;
    send_exact(
        b,
        &a,
        vec![out::use_item(0, 1, YAW_POS_X, 0.0), out::client_tick_end()],
    )
    .await;
    ticks_exact(b, DRAW).await;
    let using = super::pvp_support::living_flags(&d, a.entity());
    let am = a.mark();
    let dm = d.mark();
    send_exact(b, &c, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    send_exact(
        b,
        &a,
        vec![
            out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
            out::client_tick_end(),
        ],
    )
    .await;
    ticks_exact(b, 4).await;
    settle_exact(b).await;
    exact_off(b).await;
    assert_eq!(using & 1, 1, "PRECONDITION bow in use before release");
    let ae = a.events_since(am);
    let de = d.events_since(dm);

    let shot = added(&ae, "arrow");
    assert_eq!(shot.len(), 1, "one arrow:\n{}", quiet(&ae));
    let arrow = shot[0].0;
    let attack = player_attack_type(&d);
    assert_eq!(
        damage_events(&de, d.entity()),
        vec![(attack, c.entity(), c.entity(), None)],
        "only the melee hit broadcasts a DamageEvent:\n{}",
        quiet(&de)
    );
    let expected_health = 20.0 - if lands { arrow_damage } else { melee };
    assert_health(
        &d,
        expected_health,
        &format!("melee {melee} then arrow {arrow_damage} inside the window"),
    );
    if lands {
        assert_eq!(
            own_arrow_count(&d),
            1,
            "the difference hit still lodges the arrow"
        );
        assert_eq!(
            hit_markers(&ae),
            1,
            "the difference hit still sends the hit marker"
        );
        assert!(removed(&ae, arrow), "the difference hit consumes the arrow");
    } else {
        assert_eq!(own_arrow_count(&d), 0, "a rejected arrow does not lodge");
        assert_eq!(hit_markers(&ae), 0, "no hit marker for a rejected arrow");
        assert!(
            !removed(&ae, arrow),
            "a rejected arrow is not consumed:\n{}",
            quiet(&ae)
        );
        assert_reversed(&ae, arrow, bow_speed(DRAW), 1);
    }
    if flame {
        assert!(
            reported_burning(&ae, arrow),
            "PRECONDITION the Flame arrow burns:\n{}",
            quiet(&ae)
        );
        assert!(
            !reported_burning(&de, d.entity()) && !reported_burning(&ae, d.entity()),
            "fire from a rejected Flame arrow is rolled back"
        );
    }
    assert_health(&a, 20.0, "the shooter is never hit by its own arrow");
    a.assert_healthy();
    d.assert_healthy();
    c.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $weapon:expr, $flame:literal)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            window(&Backend::smolmc(Spec::survival()).await, $weapon, $flame).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            window(&Backend::stock("smolmc-flat").await, $weapon, $flame).await;
        }
    )*};
}

cases! {
    (arrow_after_fist_deals_the_difference, stock_arrow_after_fist_deals_the_difference, None, false),
    (arrow_one_above_stone_sword_deals_one, stock_arrow_one_above_stone_sword_deals_one, Some("stone_sword"), false),
    (arrow_equal_to_iron_sword_bounces, stock_arrow_equal_to_iron_sword_bounces, Some("iron_sword"), false),
    (arrow_below_diamond_sword_bounces, stock_arrow_below_diamond_sword_bounces, Some("diamond_sword"), false),
    (flame_arrow_bouncing_off_window_leaves_no_fire, stock_flame_arrow_bouncing_off_window_leaves_no_fire, Some("iron_sword"), true),
}
