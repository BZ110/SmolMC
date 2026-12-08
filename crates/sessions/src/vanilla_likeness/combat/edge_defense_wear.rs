//! Armor wear and absorption-pool edge cases: which slots `hurtArmor`
//! touches, `Equippable.damageOnHurt`, the helmet path of `damages_helmet`,
//! wear and reduction of an in-window difference hit, and the Absorption
//! effect's life cycle. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/player/Player.java` `hurtArmor` (FEET, LEGS, CHEST, HEAD
//!   only), `hurtHelmet` (HEAD), `actuallyHurt` (absorption after armor and
//!   magic absorb).
//! - `world/entity/LivingEntity.java` `hurtServer` (`DAMAGES_HELMET`: when a
//!   head item exists, `hurtHelmet(source, damage)` then `damage *= 0.75F`;
//!   window branch `actuallyHurt(damage - lastHurt)`), `doHurtEquipment`
//!   (`Equippable.damageOnHurt()`, `(int) max(1, damage / 4)`),
//!   `getDamageAfterArmorAbsorb`.
//! - `world/item/Items.java` ELYTRA (`Equippable ... setDamageOnHurt(false)`),
//!   armor items (`Item.Properties.humanoidArmor` → attribute modifiers for
//!   the armor slot group only).
//! - `world/entity/item/FallingBlockEntity.java` `causeFallDamage`
//!   (`ceil(fallDistance - 1)`, `floor(n * perDistance)`, max),
//!   `world/level/block/AnvilBlock.java` (`setHurtsEntities(2.0F, 40)`,
//!   `falling_anvil`), `world/entity/Entity.java` `checkFallDamage`
//!   (`fallDistance -= (float) ya` for every downward move including the
//!   landing one).
//! - `world/effect/AbsorptionMobEffect.java` (`applyEffectTick` returns
//!   `absorption > 0`), `world/effect/MobEffectInstance.java` `tickServer`,
//!   `LivingEntity.tickEffects` (removal → RemoveMobEffect).
use super::edge_defense_support::*;
use super::formulas::after_armor;
use super::pvp_layers::{effect, hit, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: a diamond chestplate in the off hand gets its ARMOR modifiers
///   only for the chest slot group, and `Player.hurtArmor` iterates FEET,
///   LEGS, CHEST, HEAD, never OFFHAND.
/// EXPECT: a 7.0 sword hit deals 7.0 (health 13.0) and the off-hand
///   chestplate stays at damage 0.
/// DETECTS: armor counted or worn from a hand slot.
async fn offhand_chestplate(b: &Backend) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "diamond_sword", 1)],
        &[(OFFHAND, "diamond_chestplate", 1)],
    )
    .await;
    hit(b, &a, &d).await;
    assert_health(&d, 13.0, "chestplate held in the off hand gives no armor");
    assert_eq!(
        wear(b, &d, &[OFFHAND]).await,
        vec![Some(0)],
        "off-hand chestplate is not worn by hits"
    );
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn chestplate_in_offhand_gives_no_armor_and_takes_no_wear() {
    let b = Backend::smolmc(Spec::survival()).await;
    offhand_chestplate(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_chestplate_in_offhand_gives_no_armor_and_takes_no_wear() {
    let b = Backend::stock("smolmc-flat").await;
    offhand_chestplate(&b).await;
}

/// VANILLA: ELYTRA's `Equippable` has `damageOnHurt = false`, so
///   `doHurtEquipment` skips it in the chest slot; it has no ARMOR modifier.
/// EXPECT: a 7.0 sword hit deals 7.0 (13.0) and the worn elytra stays at 0.
/// DETECTS: every damageable chest item being worn by hits.
async fn elytra_no_wear(b: &Backend) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "diamond_sword", 1)],
        &[(CHEST, "elytra", 1)],
    )
    .await;
    hit(b, &a, &d).await;
    assert_health(&d, 13.0, "elytra gives no armor");
    assert_eq!(
        wear(b, &d, &[CHEST]).await,
        vec![Some(0)],
        "elytra is not worn by hits (damageOnHurt false)"
    );
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn worn_elytra_takes_no_hit_wear() {
    let b = Backend::smolmc(Spec::survival()).await;
    elytra_no_wear(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_worn_elytra_takes_no_hit_wear() {
    let b = Backend::stock("smolmc-flat").await;
    elytra_no_wear(&b).await;
}

/// VANILLA: an anvil placed at (4, 69, 0) falls onto a bottom slab at
///   (4, 64, 0) (top 64.5) where the defender stands. Its fall distance is
///   the sum of the float-cast downward moves, 4.5 (float rounding is far
///   below the 0.5 margin), so `ceil(4.5 - 1) = 4` and damage
///   `min(floor(4 * 2.0), 40) = 8`, type `falling_anvil` (in
///   `damages_helmet`, not in `bypasses_armor`). With an iron helmet:
///   `hurtHelmet(8)` wears the helmet `(int) max(1, 2) = 2`, damage becomes
///   `8 * 0.75 = 6`, then `hurtArmor(6)` wears every armor slot
///   `(int) max(1, 1.5) = 1` (helmet again → 3 total) and armor (2, 0)
///   reduces it to after_armor(6, 2, 0). Without a head item neither the
///   helmet wear nor the 0.75 factor applies: 8.0.
/// EXPECT: helmet: health 20 - after_armor(6, 2, 0), helmet damage 3,
///   one `falling_anvil` DamageEvent. No helmet: health 12.0.
/// DETECTS: missing helmet branch, 0.75 applied without a helmet, helmet
///   worn only once, anvils that do not hurt.
async fn anvil_on_head(b: &Backend, helmet: bool) {
    let items: Vec<(usize, &str, i32)> = if helmet {
        vec![(HEAD, "iron_helmet", 1)]
    } else {
        vec![]
    };
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &items).await;
    b.set_block([4, 64, 0], "smooth_stone_slab", &[("type", "bottom")])
        .await;
    b.tick_bulk(2).await;
    step(b, &d, [2.5, 65.0, 0.5], false).await;
    step(b, &d, [4.5, 65.0, 0.5], false).await;
    step(b, &d, [4.5, 64.5, 0.5], true).await;
    let m = d.mark();
    b.set_block([4, 69, 0], "anvil", &[]).await;
    b.until(&d, 60, "anvil lands on the defender", |st| {
        st.health.is_some_and(|(h, ..)| h < 20.0)
    })
    .await;
    b.tick(1).await;
    let ev = d.events_since(m);
    assert_eq!(
        dtype_names(&d, &ev, d.entity()),
        vec!["minecraft:falling_anvil".to_string()],
        "one anvil hit: {}",
        quiet(&ev)
    );
    if helmet {
        assert_health(
            &d,
            20.0f32 - after_armor(6.0, 2.0, 0.0),
            "anvil on an iron helmet",
        );
        assert_eq!(
            wear(b, &d, &[HEAD]).await,
            vec![Some(3)],
            "helmet worn by hurtHelmet(8) and hurtArmor(6)"
        );
    } else {
        assert_health(&d, 12.0, "anvil on a bare head");
    }
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn falling_anvil_wears_helmet_twice_and_quarters_damage() {
    let b = Backend::smolmc(Spec::survival()).await;
    anvil_on_head(&b, true).await;
}
#[tokio::test(start_paused = true)]
async fn falling_anvil_on_bare_head_deals_full_damage() {
    let b = Backend::smolmc(Spec::survival()).await;
    anvil_on_head(&b, false).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_falling_anvil_wears_helmet_twice_and_quarters_damage() {
    let b = Backend::stock("smolmc-flat").await;
    anvil_on_head(&b, true).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_falling_anvil_on_bare_head_deals_full_damage() {
    let b = Backend::stock("smolmc-flat").await;
    anvil_on_head(&b, false).await;
}

/// VANILLA: A (wooden sword, 4.0) hits B in full iron (15 armor, 0
///   toughness); 5 ticks later C (diamond axe, 9.0) hits B inside the window
///   (`damageCooldownTime` 15 > 10, 9 > lastHurt 4): `actuallyHurt(9 - 4 = 5)`.
///   Armor reduces the difference (after_armor(5, 15, 0)) and
///   `doHurtEquipment(5)` wears each piece `(int) max(1, 1.25) = 1`.
/// EXPECT: health `(20 - after_armor(4, 15, 0)) - after_armor(5, 15, 0)` in
///   f32 order; every iron piece at damage 2 (1 + 1).
/// DETECTS: armor reduction or wear computed from the full 9.0 (wear 2 for
///   the second hit) instead of the difference.
#[tokio::test(start_paused = true)]
async fn in_window_difference_hit_is_armor_reduced_and_wears_by_difference() {
    let f = fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &[(HOTBAR0, "wooden_sword", 1)]),
        at(B_POS, YAW_NEG_X, &IRON_SET),
        Some(at(
            [4.5, 64.0, 0.5],
            YAW_NEG_X,
            &[(HOTBAR0, "diamond_axe", 1)],
        )),
    )
    .await;
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(5).await;
    let h1 = 20.0f32 - after_armor(4.0, 15.0, 0.0);
    assert_health(&f.b, h1, "PRECONDITION: wooden sword through iron armor");
    f.c().send(out::attack(f.b.entity()));
    f.s.tick(2).await;
    assert_health(
        &f.b,
        h1 - after_armor(5.0, 15.0, 0.0),
        "in-window difference 5.0 through iron armor",
    );
    f.s.push_inventory(&f.b).await;
    let w: Vec<Option<i32>> = ARMOR_SLOTS.iter().map(|s| slot_damage(&f.b, *s)).collect();
    assert_eq!(
        w,
        vec![Some(2); 4],
        "each iron piece worn 1 by the first hit and 1 by the difference"
    );
    f.b.assert_healthy();
}

/// VANILLA: Absorption I gives 4.0 absorption (`onEffectStarted`). A 1.0
///   punch is fully absorbed (`max(1 - 4, 0) = 0` health damage, absorption
///   3.0). `AbsorptionMobEffect.applyEffectTick` returns true while
///   absorption > 0, so the effect is not removed.
/// EXPECT: health 20, absorption (index 17) 3.0, no RemoveMobEffect for
///   absorption over the next 10 ticks, effect still listed.
/// DETECTS: the effect ending on the first absorbed hit; absorption reduced
///   by the pre-armor or wrong amount.
async fn partial_absorption(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    effect(b, &d, DEFENDER, "absorption", 0).await;
    assert_eq!(
        own_absorption(&d),
        Some(4.0),
        "PRECONDITION: Absorption I amount"
    );
    let dm = d.mark();
    hit(b, &a, &d).await;
    b.tick_bulk(10).await;
    let ev = d.events_since(dm);
    assert_health(&d, 20.0, "punch fully absorbed");
    assert_eq!(own_absorption(&d), Some(3.0), "absorption 4 - 1");
    assert_eq!(
        removed(&ev, d.entity(), "absorption"),
        0,
        "effect kept while absorption > 0: {}",
        quiet(&ev)
    );
    assert!(
        d.st()
            .effects
            .contains_key(&vanilla::mob_effect("absorption")),
        "absorption still active"
    );
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn partially_used_absorption_keeps_the_effect() {
    let b = Backend::smolmc(Spec::survival()).await;
    partial_absorption(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_partially_used_absorption_keeps_the_effect() {
    let b = Backend::stock("smolmc-flat").await;
    partial_absorption(&b).await;
}

/// VANILLA: Resistance I and Absorption I with full diamond armor, 7-block
///   fall (4.0): `fall` bypasses armor (no wear), Resistance scales it to
///   `4 * 20 / 25 = 3.2` (magic absorb runs before absorption), absorption
///   takes all of it: health 20, absorption `4.0 - (3.2 - 0) = 0.8` (f32),
///   effect kept (absorption > 0).
/// EXPECT: health 20, absorption index 17 equals `4.0f32 - 3.2f32`, armor 0,
///   no RemoveMobEffect for absorption.
/// DETECTS: absorption applied before Resistance (it would drain to 0).
async fn resistance_before_absorption_on_fall(b: &Backend) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &DIAMOND_SET).await;
    effect(b, &d, DEFENDER, "resistance", 0).await;
    effect(b, &d, DEFENDER, "absorption", 0).await;
    let ev = fall_seven(b, &d, B_POS[0], B_POS[2]).await;
    assert_eq!(
        dtype_names(&d, &ev, d.entity()),
        vec!["minecraft:fall".to_string()],
        "PRECONDITION: one fall hit: {}",
        quiet(&ev)
    );
    assert_health(&d, 20.0, "fall fully absorbed after Resistance");
    let scaled = (4.0f32 * 20.0) / 25.0;
    assert_eq!(
        own_absorption(&d),
        Some(4.0f32 - scaled),
        "absorption left after Resistance-scaled fall"
    );
    assert_eq!(
        removed(&ev, d.entity(), "absorption"),
        0,
        "effect kept: {}",
        quiet(&ev)
    );
    assert_eq!(
        wear(b, &d, &ARMOR_SLOTS).await,
        vec![Some(0); 4],
        "fall never wears armor"
    );
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn resistance_scales_fall_before_absorption_takes_it() {
    let b = Backend::smolmc(Spec::survival()).await;
    resistance_before_absorption_on_fall(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_resistance_scales_fall_before_absorption_takes_it() {
    let b = Backend::stock("smolmc-flat").await;
    resistance_before_absorption_on_fall(&b).await;
}
