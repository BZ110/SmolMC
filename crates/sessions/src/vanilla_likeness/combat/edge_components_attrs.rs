//! `attribute_modifiers` on held and worn items (slot groups mainhand /
//! offhand / hand / any / armor / chest) for attack_damage, attack_speed,
//! armor, knockback_resistance, attack_knockback, sweeping_damage_ratio and
//! entity_interaction_range, and `minimum_attack_charge` on a sword.
//! Awaiting independent validation.
//!
//! HARNESS: the shared item decoder (`harness/packets.rs` `read_component`)
//! has no codec for `attribute_modifiers` or `minimum_attack_charge`; a
//! client holding such an item records a decode error. These tests need
//! `docs/vanilla-likeness/areas/combat-edge_components-harness.patch`
//! (adds `Component::{AttributeModifiers, Float}` from
//! `ItemAttributeModifiers.STREAM_CODEC` and `ByteBufCodecs.FLOAT`).
//! Without it they fail with `INFRA` decode errors on both backends.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/item/component/ItemAttributeModifiers.java` (the component
//!   replaces the item's default modifiers; entry `slot` default `any`),
//!   `world/entity/EquipmentSlotGroup.java` (`mainhand`, `offhand`, `hand` =
//!   both hands, `any`, `armor` = the four armor slots, `chest`),
//!   `world/entity/LivingEntity.java` `collectEquipmentChanges` /
//!   `ItemStack.forEachModifier` (a modifier applies only while the item
//!   sits in a slot of its group).
//! - `world/entity/ai/attributes/Attributes.java` (ranges: knockback
//!   resistance [-2, 1], attack knockback [0, 5], sweeping ratio [0, 1],
//!   entity interaction range base 3 [0, 64]), `AttributeInstance`.
//! - `world/entity/player/Player.java` `attack` (`ATTACK_DAMAGE`,
//!   `getAttackStrengthScale(0.5F)`, `baseDamageScaleFactor`,
//!   `causeExtraKnockback(getKnockback())`, `doSweepAttack`: `1 +
//!   SWEEPING_DAMAGE_RATIO * baseDamage`), `getCurrentItemAttackStrengthDelay`
//!   (`(float)(1 / ATTACK_SPEED * 20)`), `cannotAttackWithItem`
//!   (`minimum_attack_charge > 0 && (ticker + 5) / delay < it`),
//!   `world/entity/LivingEntity.java` `getKnockback` (`ATTACK_KNOCKBACK / 2`),
//!   `knockback` (`power *= 1 - KNOCKBACK_RESISTANCE`).
//! - `server/network/ServerGamePacketListenerImpl.java` attack handling
//!   (`isWithinAttackRange(mainHand, box, 3.0)`; `cannotAttackWithItem(.., 5)`
//!   returns before `attack`), `world/item/component/AttackRange.java`
//!   `defaultFor` (max = ENTITY_INTERACTION_RANGE, margin 0).
use super::edge_components_support::*;
use super::edge_melee_support::{S, arena, atk, dual_cases, exact, first_motion, p, resting};
use super::formulas::{
    DEFAULT_KNOCKBACK, after_armor, knockback, lp_vec3_roundtrip, melee_damage, mth_cos, mth_sin,
    strength_delay, strength_scale, yaw_rad,
};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Component;

/// One `attribute_modifiers` entry in item-argument SNBT.
fn modifier(attr: &str, amount: f64, slot: &str) -> String {
    format!(
        "{{type:\"minecraft:{attr}\",id:\"vl:{attr}\",amount:{amount:?},operation:\"add_value\",slot:\"{slot}\"}}"
    )
}
fn with_mods(item: &str, mods: &[String]) -> String {
    format!("{item}[attribute_modifiers=[{}]]", mods.join(","))
}
fn has_mods(n: usize) -> impl Fn(&Component) -> bool {
    move |c| matches!(c, Component::AttributeModifiers(v) if v.len() == n)
}

/// VANILLA: a stick with `attack_damage +5` (ADD_VALUE): the player's
///   ATTACK_DAMAGE is 1 + 5 = 6 while the stick is in a slot of the
///   modifier's group, else 1.
/// EXPECT: (main hand, `mainhand`) 14; (off hand, `mainhand`) 19; (off
///   hand, `hand`) 14.
/// DETECTS: slot groups ignored, off-hand modifiers never applied.
async fn attack_damage_slot(b: &Backend, slot: usize, group: &str, want: f32) {
    let item = with_mods("stick", &[modifier("attack_damage", 5.0, group)]);
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(slot, item.as_str(), 1)]),
        p(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    expect_component(b, &f.a, slot, "attribute_modifiers", has_mods(1)).await;
    hit(b, &f.a, &f.d).await;
    assert_health(&f.d, want, &format!("stick in slot {slot}, group {group}"));
    f.d.assert_healthy();
}

/// VANILLA: an `armor +10` modifier on a held stick counts with group `any`
///   (ARMOR 10, toughness 0) and not with group `armor` (hands are not
///   armor slots).
/// EXPECT: any: `20 - after_armor(7, 10, 0)`; armor: 13.
/// DETECTS: armor only from armor items, `any` treated as `armor`.
async fn held_armor(b: &Backend, group: &str, counts: bool) {
    let item = with_mods("stick", &[modifier("armor", 10.0, group)]);
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(B_POS, YAW_NEG_X, &[(HOTBAR0, item.as_str(), 1)]),
        None,
    )
    .await;
    expect_component(b, &f.d, HOTBAR0, "attribute_modifiers", has_mods(1)).await;
    hit(b, &f.a, &f.d).await;
    let want = if counts {
        20.0f32 - after_armor(7.0, 10.0, 0.0)
    } else {
        13.0
    };
    assert_health(&f.d, want, &format!("held armor modifier, group {group}"));
    f.d.assert_healthy();
}

/// VANILLA: a diamond chestplate whose `attribute_modifiers` is only
///   `knockback_resistance +1` (chest): the component replaces the default
///   armor modifiers (armor 0), and `knockback` multiplies the power by
///   `1 - 1 = 0` → no change. `hurtServer` still `markHurt`s, and
///   `Player.attack` sends the target its (unchanged) motion.
/// EXPECT: health 13; first SetEntityMotion = lp(resting).
/// DETECTS: knockback resistance from item modifiers ignored, the default
///   chestplate armor kept after replacing the component.
async fn full_knockback_resistance(b: &Backend) {
    let chest = with_mods(
        "diamond_chestplate",
        &[modifier("knockback_resistance", 1.0, "chest")],
    );
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(B_POS, YAW_NEG_X, &[(CHEST, chest.as_str(), 1)]),
        None,
    )
    .await;
    expect_component(b, &f.d, CHEST, "attribute_modifiers", has_mods(1)).await;
    let m = f.d.mark();
    exact(b, vec![S::Send(&f.a, atk(f.d.entity())), S::Ticks(2)]).await;
    let ev = f.d.events_since(m);
    assert_health(&f.d, 13.0, "no armor left on the chestplate");
    assert_eq!(
        first_motion(&ev, f.d.entity()),
        Some(lp_vec3_roundtrip(resting())),
        "no knockback: {}",
        quiet(&ev)
    );
    f.d.assert_healthy();
}

/// VANILLA: a stick with `attack_knockback +2` (mainhand): `getKnockback`
///   = 2 / 2 = 1.0, so after the default knockback (0.4 from the attacker's
///   position) `causeExtraKnockback` applies `knockback(1.0, sin(yaw),
///   -cos(yaw))` with the attacker's yaw -90; the target gets the motion at
///   once (`Player.attack`, ServerPlayer target).
/// EXPECT: health 19; first SetEntityMotion = lp(extra(default(resting))).
/// DETECTS: ATTACK_KNOCKBACK from items ignored or not halved.
async fn attack_knockback(b: &Backend) {
    let item = with_mods("stick", &[modifier("attack_knockback", 2.0, "mainhand")]);
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, item.as_str(), 1)]),
        p(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    expect_component(b, &f.a, HOTBAR0, "attribute_modifiers", has_mods(1)).await;
    let m = f.d.mark();
    exact(b, vec![S::Send(&f.a, atk(f.d.entity())), S::Ticks(2)]).await;
    let ev = f.d.events_since(m);
    assert_health(&f.d, 19.0, "stick punch");
    let base = knockback(
        resting(),
        DEFAULT_KNOCKBACK,
        A_POS[0] - B_POS[0],
        A_POS[2] - B_POS[2],
        0.0,
        true,
    );
    let r = yaw_rad(YAW_POS_X);
    let want = knockback(
        base,
        f64::from(2.0f32 / 2.0f32),
        f64::from(mth_sin(r)),
        -f64::from(mth_cos(r)),
        0.0,
        true,
    );
    assert_eq!(
        first_motion(&ev, f.d.entity()),
        Some(lp_vec3_roundtrip(want)),
        "extra knockback 1.0 (wire of {want:?}): {}",
        quiet(&ev)
    );
    f.d.assert_healthy();
}

/// VANILLA: a diamond sword whose modifiers are `attack_damage +6` and
///   `sweeping_damage_ratio +0.5` (mainhand; the default sword modifiers are
///   replaced, so ATTACK_DAMAGE 7, ATTACK_SPEED 4). A full-strength grounded
///   hit sweeps (`#swords`): bystander damage `1 + 0.5 * 7` = 4.5.
/// EXPECT: target 13, bystander (2.5, 64, 1.5) 15.5.
/// DETECTS: SWEEPING_DAMAGE_RATIO only from Sweeping Edge.
async fn sweeping_ratio(b: &Backend) {
    let sword = with_mods(
        "diamond_sword",
        &[
            modifier("attack_damage", 6.0, "mainhand"),
            modifier("sweeping_damage_ratio", 0.5, "mainhand"),
        ],
    );
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, sword.as_str(), 1)]),
        p(B_POS, YAW_NEG_X, &[]),
        Some(p([2.5, 64.0, 1.5], YAW_NEG_X, &[])),
    )
    .await;
    expect_component(b, &f.a, HOTBAR0, "attribute_modifiers", has_mods(2)).await;
    let m = f.a.mark();
    f.a.send_all(atk(f.d.entity()));
    b.quiet().await;
    b.tick_bulk(2).await;
    assert_health(&f.d, 13.0, "target");
    assert_health(f.c(), 15.5, "bystander: 1 + 0.5 * 7");
    assert!(
        has_sound(&f.a.events_since(m), "entity.player.attack.sweep"),
        "sweep sound"
    );
    f.a.assert_healthy();
}

/// VANILLA: the defender stands at (7.8, 64, 0.5): eye-to-box distance 7.0
///   from the attacker (box min x 7.5, eye x 0.5, eye y within the box).
///   Default reach `3.0 + 3.0` = 6 refuses; a stick with
///   `entity_interaction_range +2` (mainhand) gives `5 + 3` = 8 in the main
///   hand; in the off hand the modifier does not apply.
/// EXPECT: main hand: health 19; off hand: health 20 and no attack sound.
/// DETECTS: interaction range from items ignored, reach hard-coded.
async fn reach(b: &Backend, slot: usize, lands: bool) {
    let item = with_mods(
        "stick",
        &[modifier("entity_interaction_range", 2.0, "mainhand")],
    );
    let far = [7.8, 64.0, 0.5];
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(slot, item.as_str(), 1)]),
        p(far, YAW_NEG_X, &[]),
        None,
    )
    .await;
    expect_component(b, &f.a, slot, "attribute_modifiers", has_mods(1)).await;
    let m = f.a.mark();
    hit(b, &f.a, &f.d).await;
    assert_health(
        &f.d,
        if lands { 19.0 } else { 20.0 },
        &format!("attack at distance 7 with the stick in slot {slot}"),
    );
    let sounds = super::edge_melee_support::attack_sounds(&f.a.events_since(m));
    assert_eq!(sounds.is_empty(), !lands, "attack sounds: {sounds:?}");
    f.d.assert_healthy();
}

/// VANILLA: a stick with `attack_damage +6` and `attack_speed -3`
///   (mainhand): ATTACK_SPEED 1.0 → delay `(float)(1/1 * 20)` = 20. The
///   first hit resets the ticker; a second hit exactly 10 ticks later sees
///   cooldown 20 - 10 = 10 (not > 10: a full hit) and scale
///   `clamp((10 + 0.5) / 20)` = 0.525 → `7 * (0.2 + 0.525² * 0.8)`.
/// EXPECT: health `13 - melee_damage(7, 0.525)` after the second hit.
/// DETECTS: ATTACK_SPEED from item modifiers ignored (default 4: full
///   charge, health 6).
async fn attack_speed(b: &Backend) {
    let item = with_mods(
        "stick",
        &[
            modifier("attack_damage", 6.0, "mainhand"),
            modifier("attack_speed", -3.0, "mainhand"),
        ],
    );
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, item.as_str(), 1)]),
        p(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    expect_component(b, &f.a, HOTBAR0, "attribute_modifiers", has_mods(2)).await;
    exact(
        b,
        vec![
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(10),
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(2),
        ],
    )
    .await;
    let s = strength_scale(10, strength_delay(4.0 - 3.0));
    assert_health(
        &f.d,
        13.0f32 - melee_damage(7.0, s, false),
        &format!("second hit at scale {s}"),
    );
    f.d.assert_healthy();
}

/// VANILLA: `diamond_sword[minimum_attack_charge=1.0]`: ATTACK_SPEED 1.6
///   (`4 - 2.4`) → delay ≈ 12.5. After a hit resets the ticker, an attack
///   `k` ticks later is dropped by `cannotAttackWithItem(.., 5)` when
///   `(k + 5) / 12.5 < 1`: k = 7 (0.96) dropped before `Player.attack` (no
///   sound at all); k = 8 (1.04) reaches `attack`, where the damage window
///   (cooldown 12 > 10, smaller damage than 7) rejects it → nodamage sound.
/// EXPECT: health 13 after both; attack sounds: the first full-strength
///   grounded sword hit sweeps (`entity.player.attack.sweep`), then nothing
///   (k = 7) or `entity.player.attack.nodamage` (k = 8).
/// DETECTS: minimum charge ignored, tolerance 5 missing.
async fn minimum_charge(b: &Backend, k: u64) {
    let f = arena(
        b,
        p(
            A_POS,
            YAW_POS_X,
            &[(HOTBAR0, "diamond_sword[minimum_attack_charge=1.0f]", 1)],
        ),
        p(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    expect_component(b, &f.a, HOTBAR0, "minimum_attack_charge", |c| {
        *c == Component::Float(1.0)
    })
    .await;
    let delay = strength_delay(super::formulas::attack_speed(-2.4));
    assert_eq!(
        ((k + 5) as f32 / delay) < 1.0,
        k == 7,
        "row choice matches cannotAttackWithItem"
    );
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(k),
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(2),
        ],
    )
    .await;
    let sounds = super::edge_melee_support::attack_sounds(&f.a.events_since(m));
    let mut want = vec!["entity.player.attack.sweep".to_string()];
    if k == 8 {
        want.push("entity.player.attack.nodamage".into());
    }
    assert_eq!(
        sounds, want,
        "first hit (full-strength sweep), then the attack {k} ticks later"
    );
    assert_health(&f.d, 13.0, "only the first hit lands");
    f.d.assert_healthy();
}

dual_cases! {
    attack_damage_mainhand_modifier_in_mainhand_applies: attack_damage_slot(HOTBAR0, "mainhand", 14.0);
    attack_damage_mainhand_modifier_in_offhand_is_ignored: attack_damage_slot(OFFHAND, "mainhand", 19.0);
    attack_damage_hand_modifier_in_offhand_applies: attack_damage_slot(OFFHAND, "hand", 14.0);
    armor_modifier_any_on_held_item_counts: held_armor("any", true);
    armor_modifier_armor_group_on_held_item_ignored: held_armor("armor", false);
    knockback_resistance_one_on_chestplate_cancels_knockback: full_knockback_resistance();
    attack_knockback_two_adds_extra_knockback_one: attack_knockback();
    sweeping_damage_ratio_half_scales_bystander_damage: sweeping_ratio();
    interaction_range_plus_two_mainhand_reaches_seven: reach(HOTBAR0, true);
    interaction_range_modifier_in_offhand_does_not_extend_reach: reach(OFFHAND, false);
    attack_speed_minus_three_scales_second_hit: attack_speed();
    minimum_attack_charge_one_drops_attack_at_seven_ticks: minimum_charge(7);
    minimum_attack_charge_one_allows_attack_at_eight_ticks: minimum_charge(8);
}
