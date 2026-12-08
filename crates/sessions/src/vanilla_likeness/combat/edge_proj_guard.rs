//! Arrows against shields from the front and back, armor, and Projectile
//! Protection, with an exact 6-damage arrow. Awaiting independent
//! validation.

use super::edge_proj_support::*;
use super::formulas::after_armor;
use super::pvp_layers::prepare;
use super::pvp_support::{added, equip, living_flags, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// 19-tick draw: exactly 6 damage on the first arrow tick, never critical.
const DRAW: u64 = 19;

/// VANILLA: LivingEntity.applyItemBlocking (source position is the arrow's
///   position, `angle = acos(dot(horizontal direction to source,
///   calculateViewVector(0, yHeadRot)))`; a non-piercing arrow is
///   blockable); Items.SHIELD BlocksAttacks (delay 0.25 s, one reduction
///   with 90 degree arc, base 0, factor 1; ItemDamageFunction(3, 1, 1):
///   `floor(1 + damageBlocked)` wear when blocked >= 3, else 0);
///   LivingEntity.hurtServer (fully blocked: `onBlocked` sound, no
///   DamageEvent, returns false); AbstractArrow.onHitEntity (false:
///   deflect REVERSE 0.2 and keep the arrow).
/// PATH: the target raises an offhand shield for more than 5 ticks, then
///   takes a 19-tick point-blank arrow.
/// EXPECT: facing the shooter: health 20, shield damage exactly 7, shield
///   block sound, no DamageEvent, no arrow lodged, no hit marker, the
///   arrow kept and reversed. Facing away: the arrow comes from behind
///   (angle 180 degrees), full 6 damage (health 14), shield damage 0, no
///   block sound, arrow DamageEvent, one lodged arrow and one hit marker.
/// DETECTS: blocking regardless of facing, approximate or ranged shield
///   wear, consuming or counting a blocked arrow, wearing a shield that
///   did not block.
/// LIMITS: horizontal shot, offhand shield, unenchanted bow.
async fn shield(b: &Backend, facing_shooter: bool) {
    let yaw = if facing_shooter { YAW_NEG_X } else { YAW_POS_X };
    let (a, d) = prepare(
        b,
        yaw,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[(OFFHAND, "shield", 1)],
    )
    .await;
    d.send_all(vec![out::use_item(1, 1, yaw, 0.0), out::client_tick_end()]);
    b.quiet().await;
    b.tick_bulk(10).await;
    let am = a.mark();
    let dm = d.mark();
    exact_on(b).await;
    let flags = draw_release(b, &a, &d, DRAW, YAW_POS_X, 0.0).await;
    ticks_exact(b, 4).await;
    settle_exact(b).await;
    exact_off(b).await;
    assert_eq!(flags & 1, 1, "PRECONDITION bow in use before release");
    assert_eq!(
        living_flags(&a, d.entity()) & 3,
        3,
        "PRECONDITION offhand shield raised"
    );
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let shot = added(&ae, "arrow");
    assert_eq!(shot.len(), 1, "one arrow:\n{}", quiet(&ae));
    let arrow = shot[0].0;
    let damage = point_blank_damage(DRAW, ARROW_BASE_DAMAGE);
    b.refresh_inventory(&d).await;
    let wear = slot_damage(&d, OFFHAND).expect("shield still held");
    if facing_shooter {
        assert_health(&d, 20.0, "front shield blocks the whole arrow");
        assert_eq!(wear, 1 + damage, "shield wear floor(1 + {damage})");
        assert!(
            has_sound(&de, "item.shield.block"),
            "shield block sound:\n{}",
            quiet(&de)
        );
        assert!(
            damage_events(&de, d.entity()).is_empty(),
            "no DamageEvent for a blocked arrow"
        );
        assert_eq!(
            (own_arrow_count(&d), hit_markers(&ae)),
            (0, 0),
            "a blocked arrow neither lodges nor marks a hit"
        );
        assert!(!removed(&ae, arrow), "a blocked arrow is not consumed");
        assert_reversed(&ae, arrow, bow_speed(DRAW), 1);
    } else {
        assert_health(
            &d,
            20.0 - damage as f32,
            "an arrow from behind ignores the raised shield",
        );
        assert_eq!(wear, 0, "a shield that blocked nothing is not worn");
        assert!(
            !has_sound(&de, "item.shield.block"),
            "no block sound from behind"
        );
        let ty = damage_type(&d, "arrow");
        assert_eq!(
            damage_events(&de, d.entity()),
            vec![(ty, a.entity(), arrow, None)],
            "arrow DamageEvent"
        );
        assert_eq!(
            (own_arrow_count(&d), hit_markers(&ae)),
            (1, 1),
            "the arrow lodges and marks a hit"
        );
        assert!(removed(&ae, arrow), "the arrow is consumed");
    }
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: LivingEntity.getDamageAfterArmorAbsorb (`hurtArmor` with the
///   pre-armor damage, then `CombatRules.getDamageAfterAbsorb`),
///   LivingEntity.doHurtEquipment (`(int) max(1, damage / 4)` wear),
///   LivingEntity.getDamageAfterMagicAbsorb and
///   `CombatRules.getDamageAfterMagicAbsorb` (`damage * (1 - clamp(epf, 0,
///   20) / 25)`), data/minecraft/enchantment/projectile_protection.json
///   (damage_protection add linear base 2, +2 per level, for
///   `#minecraft:is_projectile` sources), ArmorMaterials.DIAMOND (chest 8,
///   toughness 2), Player.actuallyHurt (`setHealth(getHealth() - damage)`).
/// PATH: the target wears one diamond chestplate (optionally with
///   Projectile Protection IV) and takes a 19-tick point-blank arrow.
/// EXPECT: health `20 - afterArmor(6, 8, 2)` = 15.344 (float), or with
///   Projectile Protection IV `20 - afterArmor(6, 8, 2) * (1 - 8/25)`.
///   The chestplate takes exactly 1 durability (6 / 4 truncated, at least 1).
/// WHY: float arithmetic in vanilla order; `formulas::after_armor` is the
///   bit-faithful CombatRules port.
/// DETECTS: arrows bypassing armor, armor reduction on the wrong damage,
///   Projectile Protection ignored for arrows or applied as Protection,
///   wrong armor wear for projectiles.
/// LIMITS: one armor piece; the enchanted piece needs `/item` (operator).
async fn armored(b: &Backend, projectile_protection: bool) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    let chest = if projectile_protection {
        "diamond_chestplate[enchantments={\"minecraft:projectile_protection\":4}]"
    } else {
        "diamond_chestplate"
    };
    equip(b, &d, TARGET, &[(CHEST, chest, 1)]).await;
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
    let raw = point_blank_damage(DRAW, ARROW_BASE_DAMAGE) as f32;
    let mut dealt = after_armor(raw, 8.0, 2.0);
    if projectile_protection {
        dealt *= 1.0f32 - 8.0f32 / 25.0f32;
    }
    assert_health(
        &d,
        20.0f32 - dealt,
        &format!(
            "arrow {raw} after diamond chestplate (Projectile Protection IV: {projectile_protection})"
        ),
    );
    let ty = damage_type(&d, "arrow");
    assert_eq!(
        damage_events(&de, d.entity()),
        vec![(ty, a.entity(), shot[0].0, None)],
        "arrow DamageEvent"
    );
    b.refresh_inventory(&d).await;
    assert_eq!(
        slot_damage(&d, CHEST),
        Some(1),
        "chestplate wear (int) max(1, {raw} / 4): {}",
        slot_show(&d, CHEST)
    );
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $run:expr)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec::survival()).await;
            ($run)(&b).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            ($run)(&b).await;
        }
    )*};
}

cases! {
    (front_shield_blocks_arrow_with_exact_wear, stock_front_shield_blocks_arrow_with_exact_wear, |b| shield(b, true)),
    (arrow_from_behind_ignores_raised_shield, stock_arrow_from_behind_ignores_raised_shield, |b| shield(b, false)),
    (diamond_chestplate_reduces_arrow, stock_diamond_chestplate_reduces_arrow, |b| armored(b, false)),
    (projectile_protection_four_reduces_arrow, stock_projectile_protection_four_reduces_arrow, |b| armored(b, true)),
}
