//! Power I-V on a player at point-blank range. Awaiting independent
//! validation.

use super::edge_proj_support::*;
use super::pvp_layers::{equip_enchantment, prepare};
use super::pvp_support::{added, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Draw length used for every level: a first-tick hit at which every Power
/// level's damage is spread-independent (14 and 15 qualify; see
/// `edge_proj_draw::point_blank_damage_port`).
const DRAW: u64 = 15;

/// VANILLA: data/minecraft/enchantment/power.json (`minecraft:damage` add
///   linear base 1.0, +0.5 per level above the first, when the direct
///   attacker is in `#minecraft:arrows`); AbstractArrow.onHitEntity
///   (`EnchantmentHelper.modifyDamage(level, getWeaponItem(), ...)` on
///   `baseDamage` 2.0, then `ceil(|v| * damage)`); AbstractArrow
///   constructor copies the firing bow (`firedFromWeapon`).
/// PATH: `/enchant` the shooter's bow, 15-tick exact draw, point-blank hit.
/// EXPECT: Power I..V deal exactly 7, 8, 9, 10, 11 (base 3.0, 3.5, 4.0,
///   4.5, 5.0 times a 15-tick speed of 2.0625 +- spread), against 5 without
///   Power (`edge_proj_draw`). One arrow DamageEvent each.
/// WHY: `point_blank_damage(15, 2 + 1 + 0.5 (level - 1))`.
/// DETECTS: Power ignored, applied as a multiplier, off by one level,
///   applied to the speed instead of the base damage.
/// LIMITS: needs `/enchant` (operator); SmolMC stops at the operator gate.
async fn powered(b: &Backend, level: i32) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    equip_enchantment(b, &a, "power", level).await;
    let am = a.mark();
    let dm = d.mark();
    exact_on(b).await;
    let flags = draw_release(b, &a, &d, DRAW, YAW_POS_X, 0.0).await;
    ticks_exact(b, 4).await;
    settle_exact(b).await;
    exact_off(b).await;
    assert_eq!(flags & 1, 1, "PRECONDITION bow in use before release");
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let shot = added(&ae, "arrow");
    assert_eq!(shot.len(), 1, "one arrow:\n{}", quiet(&ae));
    let base = ARROW_BASE_DAMAGE + f64::from(1.0f32 + 0.5f32 * (level - 1) as f32);
    let damage = point_blank_damage(DRAW, base);
    assert_health(
        &d,
        20.0 - damage as f32,
        &format!("Power {level} arrow deals {damage}"),
    );
    let ty = damage_type(&d, "arrow");
    assert_eq!(
        damage_events(&de, d.entity()),
        vec![(ty, a.entity(), shot[0].0, None)],
        "arrow DamageEvent"
    );
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $level:literal)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            powered(&Backend::smolmc(Spec::survival()).await, $level).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            powered(&Backend::stock("smolmc-flat").await, $level).await;
        }
    )*};
}

cases! {
    (power_one_deals_seven, stock_power_one_deals_seven, 1),
    (power_two_deals_eight, stock_power_two_deals_eight, 2),
    (power_three_deals_nine, stock_power_three_deals_nine, 3),
    (power_four_deals_ten, stock_power_four_deals_ten, 4),
    (power_five_deals_eleven, stock_power_five_deals_eleven, 5),
}
