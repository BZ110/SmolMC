//! Damage-type tags through the defensive pipeline: which sources armor
//! reduces and wears, which ones only status effects reduce, and the fire
//! gates (`is_fire` + Fire Resistance, `DamageResistant`). Each tag gets a
//! source that has it and one that lacks it. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/entity/LivingEntity.java` `hurtServer` (`IS_FIRE` +
//!   `FIRE_RESISTANCE` returns false before anything else),
//!   `getDamageAfterArmorAbsorb` (`BYPASSES_ARMOR` skips both `hurtArmor`
//!   and `CombatRules.getDamageAfterAbsorb`), `getDamageAfterMagicAbsorb`
//!   (`BYPASSES_EFFECTS`, Resistance `(amp + 1) * 5`), `doHurtEquipment`
//!   (`(int) Math.max(1.0F, damage / 4.0F)`, `ItemStack.canBeHurtBy`).
//! - `world/entity/player/Player.java` `hurtArmor` (FEET, LEGS, CHEST, HEAD).
//! - `world/item/ItemStack.java` `canBeHurtBy` (`DamageResistant`),
//!   `world/item/Item.java` `fireResistant()` (`DamageResistant(#is_fire)`),
//!   `world/item/Items.java` NETHERITE_* (`fireResistant()`).
//! - `tags/damage_type/{bypasses_armor,bypasses_effects,is_fire}.json`:
//!   `hot_floor`, `lava` and `cactus` are NOT in `bypasses_armor`;
//!   `in_wall`, `magic`, `wither` and `fall` are; `hot_floor` and `lava` are
//!   in `is_fire`, `cactus` is not.
//! - Sources: `world/level/block/MagmaBlock.java` `stepOn` (1.0 hot_floor),
//!   `world/entity/Entity.java` `lavaHurt` (4.0 lava),
//!   `world/level/block/CactusBlock.java` `entityInside` (1.0 cactus),
//!   `world/effect/PoisonMobEffect.java` (1.0 magic, interval `25 >> amp`),
//!   `world/effect/WitherMobEffect.java` (1.0 wither, interval `40 >> amp`),
//!   `world/effect/HealOrHarmMobEffect.java` (`6 << amp` magic).
//!
//! Float expectations use `formulas::after_armor` (bit-faithful
//! `CombatRules.getDamageAfterAbsorb`) and the same f32 operation order as
//! vanilla, so equality is exact.
use super::edge_defense_support::*;
use super::formulas::after_armor;
use super::pvp_layers::{effect, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Places a magma block at (4, 63, 0) and walks the defender from `B_POS`
/// next to it.
async fn near_magma(b: &Backend, d: &Client) {
    b.set_block([4, 63, 0], "magma_block", &[]).await;
    b.tick_bulk(2).await;
    step(b, d, [3.5, 64.0, 0.5], true).await;
}
/// Walks the defender onto the magma for exactly one player tick and back.
pub(super) async fn magma_one_tick(b: &Backend, d: &Client) {
    near_magma(b, d).await;
    one_tick_in(b, d, [4.5, 64.0, 0.5], [3.5, 64.0, 0.5], true).await;
}
/// Lava source replacing the grass at (4, 63, 0); the defender moves over
/// it (airborne), down into it for exactly one player tick, and straight
/// back onto the grass beside it. (An airborne exit above the pit lets the
/// server-side player sink back into the lava: stock witness evidence.)
pub(super) async fn lava_one_tick(b: &Backend, d: &Client) {
    b.set_block([4, 63, 0], "lava", &[("level", "0")]).await;
    b.tick_bulk(2).await;
    step(b, d, [3.5, 64.0, 0.5], true).await;
    step(b, d, [4.5, 64.0, 0.5], false).await;
    one_tick_in(b, d, [4.5, 63.0, 0.5], [3.5, 64.0, 0.5], true).await;
}

/// VANILLA: MagmaBlock.stepOn → `hurt(hotFloor(), 1.0F)`. `hot_floor` is not
///   in `bypasses_armor`, so `getDamageAfterArmorAbsorb` calls
///   `Player.hurtArmor` (each worn piece `(int) max(1, 1/4) = 1` unless
///   `canBeHurtBy` is false) and then `CombatRules.getDamageAfterAbsorb`.
///   `hot_floor` is in `is_fire`; netherite pieces carry
///   `DamageResistant(#is_fire)`, so `canBeHurtBy` is false for them.
/// PATH: Entity.move → MagmaBlock.stepOn → Player.hurtServer →
///   LivingEntity.hurtServer → Player.actuallyHurt.
/// EXPECT: the SetHealth after the first hot_floor hit is 20 -
///   after_armor(1, armor, toughness): diamond (20, 8) and netherite (20,
///   12); the armor slots synced after that hit (before any later hit) show
///   diamond pieces at 1 each, netherite pieces at 0.
/// WHY: one hit only: the defender stands on the magma for exactly one
///   player tick (exact driver), well inside the 10-tick window.
/// DETECTS: environmental damage treated as armor-bypassing, armor not worn
///   by block damage, fire-resistant items worn by fire damage.
async fn magma_through_armor(
    b: &Backend,
    set: &[(usize, &str, i32)],
    armor: f32,
    toughness: f32,
    piece_wear: i32,
) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], set).await;
    let hot = dtype(&d, "hot_floor");
    let m = d.mark();
    magma_one_tick(b, &d).await;
    let ev = d.events_since(m);
    let want = 20.0f32 - after_armor(1.0, armor, toughness);
    assert_eq!(
        health_after_first(&ev, d.entity(), hot),
        Some(want),
        "first hot_floor hit through armor: {}",
        quiet(&ev)
    );
    assert_eq!(
        armor_after_first(&ev, d.entity(), hot, [0; 4]),
        vec![piece_wear; 4],
        "armor durability synced after one 1.0 hot_floor hit: {}",
        quiet(&ev)
    );
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn magma_reduced_by_diamond_armor_and_wears_each_piece() {
    let b = Backend::smolmc(Spec::survival()).await;
    magma_through_armor(&b, &DIAMOND_SET, 20.0, 8.0, 1).await;
}
#[tokio::test(start_paused = true)]
async fn magma_reduced_by_netherite_armor_without_wear() {
    let b = Backend::smolmc(Spec::survival()).await;
    magma_through_armor(&b, &NETHERITE_SET, 20.0, 12.0, 0).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_magma_reduced_by_diamond_armor_and_wears_each_piece() {
    let b = Backend::stock("smolmc-flat").await;
    magma_through_armor(&b, &DIAMOND_SET, 20.0, 8.0, 1).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_magma_reduced_by_netherite_armor_without_wear() {
    let b = Backend::stock("smolmc-flat").await;
    magma_through_armor(&b, &NETHERITE_SET, 20.0, 12.0, 0).await;
}

/// VANILLA: Entity.lavaHurt → `hurtServer(lava(), 4.0F)`. `lava` is not in
///   `bypasses_armor` (armor reduces and wears: `(int) max(1, 4/4) = 1` per
///   piece) and is in `is_fire` (netherite `DamageResistant` blocks wear).
///   The lava hit also ignites; `on_fire` (1.0, bypasses_armor) cannot land
///   within the 10-tick window of the 4.0 hit, and never wears armor.
/// EXPECT: the SetHealth after the first lava hit is 20 - after_armor(4,
///   armor, toughness) (diamond 19.04, netherite 19.072 in f32); the armor
///   slots synced after that hit (before any later hit) show diamond pieces
///   at 1 each, netherite at 0.
/// DETECTS: lava bypassing armor, lava not wearing armor, netherite worn by
///   fire.
/// LIMITS: only the first hit is judged. On stock the server-side player
///   was observed to stay at the pit (x 4.5, y 63.1-63.4) after the exit
///   packet, so later ticks combine an `on_fire` full hit with an in-window
///   lava difference hit (both burn-sound and wear evidence); those are not
///   asserted.
async fn lava_through_armor(
    b: &Backend,
    set: &[(usize, &str, i32)],
    armor: f32,
    toughness: f32,
    piece_wear: i32,
) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], set).await;
    let lava = dtype(&d, "lava");
    let m = d.mark();
    lava_one_tick(b, &d).await;
    let ev = d.events_since(m);
    let want = 20.0f32 - after_armor(4.0, armor, toughness);
    assert_eq!(
        health_after_first(&ev, d.entity(), lava),
        Some(want),
        "first lava hit through armor: {}",
        quiet(&ev)
    );
    assert_eq!(
        armor_after_first(&ev, d.entity(), lava, [0; 4]),
        vec![piece_wear; 4],
        "armor durability synced after the first 4.0 lava hit: {}",
        quiet(&ev)
    );
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn lava_reduced_by_diamond_armor_and_wears_each_piece() {
    let b = Backend::smolmc(Spec::survival()).await;
    lava_through_armor(&b, &DIAMOND_SET, 20.0, 8.0, 1).await;
}
#[tokio::test(start_paused = true)]
async fn lava_reduced_by_netherite_armor_without_wear() {
    let b = Backend::smolmc(Spec::survival()).await;
    lava_through_armor(&b, &NETHERITE_SET, 20.0, 12.0, 0).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_lava_reduced_by_diamond_armor_and_wears_each_piece() {
    let b = Backend::stock("smolmc-flat").await;
    lava_through_armor(&b, &DIAMOND_SET, 20.0, 8.0, 1).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_lava_reduced_by_netherite_armor_without_wear() {
    let b = Backend::stock("smolmc-flat").await;
    lava_through_armor(&b, &NETHERITE_SET, 20.0, 12.0, 0).await;
}

/// VANILLA: LivingEntity.hurtServer returns false for an `is_fire` source
///   while FIRE_RESISTANCE is active, before blocking, armor or any packet.
///   `hot_floor` is in `is_fire`.
/// EXPECT: Fire Resistance, full diamond armor, 15 ticks on magma: health
///   20, no DamageEvent, armor durability 0.
/// DETECTS: Fire Resistance applied as a reduction (armor still worn), or
///   ignored for block fire damage.
async fn fire_resistance_on_magma(b: &Backend) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &DIAMOND_SET).await;
    effect(b, &d, DEFENDER, "fire_resistance", 0).await;
    let m = d.mark();
    near_magma(b, &d).await;
    step(b, &d, [4.5, 64.0, 0.5], true).await;
    step(b, &d, [4.6, 64.0, 0.5], true).await;
    b.tick_bulk(12).await;
    let ev = d.events_since(m);
    assert!(
        damage_events(&ev, d.entity()).is_empty(),
        "no DamageEvent on magma with Fire Resistance: {}",
        quiet(&ev)
    );
    assert_health(&d, 20.0, "magma with Fire Resistance");
    assert_eq!(
        wear(b, &d, &ARMOR_SLOTS).await,
        vec![Some(0); 4],
        "no armor wear when hurtServer returns early"
    );
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn fire_resistance_prevents_magma_damage_and_armor_wear() {
    let b = Backend::smolmc(Spec::survival()).await;
    fire_resistance_on_magma(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_fire_resistance_prevents_magma_damage_and_armor_wear() {
    let b = Backend::stock("smolmc-flat").await;
    fire_resistance_on_magma(&b).await;
}

/// VANILLA: `cactus` is not in `is_fire`, so Fire Resistance does not stop
///   CactusBlock.entityInside's `hurt(cactus(), 1.0F)`; `cactus` is not in
///   `bypasses_armor`, so full diamond armor reduces it to after_armor(1, 20,
///   8) and every piece wears 1.
/// EXPECT: with Fire Resistance and full diamond armor, the first cactus hit
///   leaves 20 - after_armor(1, 20, 8) and wears each piece by 1.
/// DETECTS: Fire Resistance blocking all block damage; cactus bypassing armor.
/// LIMITS: SmolMC only (no stock witness): it reuses the cactus-top contact
///   used by `damage_types_deep::cactus_contact_deals_one_damage_with_cactus_type`,
///   whose geometry has no stock witness.
#[tokio::test(start_paused = true)]
async fn fire_resistance_does_not_prevent_cactus_and_armor_reduces_it() {
    let b = Backend::smolmc(Spec::survival()).await;
    let (_a, d) = prepare(&b, YAW_NEG_X, &[], &DIAMOND_SET).await;
    effect(&b, &d, DEFENDER, "fire_resistance", 0).await;
    b.set_block([4, 63, 0], "sand", &[]).await;
    b.set_block([4, 64, 0], "cactus", &[]).await;
    b.tick(1).await;
    let cactus = dtype(&d, "cactus");
    let m = d.mark();
    step(&b, &d, [4.5, 64.9375, 0.5], true).await;
    b.until(&d, 5, "first cactus DamageEvent", |st| {
        st.events[m..].iter().any(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == st.entity && source_type == cactus))
    })
    .await;
    assert_health(
        &d,
        20.0f32 - after_armor(1.0, 20.0, 8.0),
        "cactus through diamond armor with Fire Resistance",
    );
    step(&b, &d, [2.5, 64.0, 0.5], true).await;
    assert_eq!(
        wear(&b, &d, &ARMOR_SLOTS).await,
        vec![Some(1); 4],
        "cactus wears every diamond piece by 1"
    );
    d.assert_healthy();
}

/// VANILLA: `magic` (Poison) and `wither` (Wither) are in `bypasses_armor`
///   but not in `bypasses_effects`: no armor reduction and no armor wear,
///   but Resistance I scales `1.0 * 20 / 25 = 0.8`. Poison ticks when
///   `duration % (25 >> amp) == 0`, Wither when `duration % (40 >> amp) == 0`;
///   both durations here are multiples, so the first tick hurts at once.
///   The wait allows 30 ticks: only the amount is under test here.
/// EXPECT: full diamond armor + Resistance I: first effect tick leaves 19.2,
///   DamageEvent type `magic` / `wither`, armor durability 0.
/// DETECTS: armor reducing or wearing on magic, Resistance ignored for
///   effect damage, wrong damage type.
async fn effect_damage_through_armor_and_resistance(b: &Backend, kind: &str, type_name: &str) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &DIAMOND_SET).await;
    effect(b, &d, DEFENDER, "resistance", 0).await;
    let m = d.mark();
    give_effect(b, &d, DEFENDER, kind, 0, 60, false).await;
    b.until(&d, 30, "first effect damage tick", |st| {
        st.health.is_some_and(|(h, ..)| h < 20.0)
    })
    .await;
    let want = 20.0f32 - (1.0f32 * 20.0) / 25.0;
    let ev = d.events_since(m);
    assert_eq!(
        dtype_names(&d, &ev, d.entity()).first().map(String::as_str),
        Some(type_name),
        "damage type: {}",
        quiet(&ev)
    );
    let ty = dtype(&d, type_name.trim_start_matches("minecraft:"));
    assert_eq!(
        health_after_first(&ev, d.entity(), ty),
        Some(want),
        "first {kind} tick through diamond armor and Resistance I: {}",
        quiet(&ev)
    );
    assert_eq!(
        wear(b, &d, &ARMOR_SLOTS).await,
        vec![Some(0); 4],
        "bypasses_armor damage never wears armor"
    );
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn poison_bypasses_armor_but_not_resistance() {
    let b = Backend::smolmc(Spec::survival()).await;
    effect_damage_through_armor_and_resistance(&b, "poison", "minecraft:magic").await;
}
#[tokio::test(start_paused = true)]
async fn wither_bypasses_armor_but_not_resistance() {
    let b = Backend::smolmc(Spec::survival()).await;
    effect_damage_through_armor_and_resistance(&b, "wither", "minecraft:wither").await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_wither_bypasses_armor_but_not_resistance() {
    let b = Backend::stock("smolmc-flat").await;
    effect_damage_through_armor_and_resistance(&b, "wither", "minecraft:wither").await;
}

/// VANILLA: HealOrHarmMobEffect.applyEffectTick (via `/effect give ...
///   instant_damage 1 0`, duration 1 tick) → `hurtServer(magic(), 6 << 0)`.
///   `magic` bypasses armor; Resistance II: `v = 6 * 15`, `v / 25 = 3.6`.
/// EXPECT: health 16.4 with full diamond armor + Resistance II; armor 0.
/// DETECTS: armor applied to instant damage, Resistance level mapping.
async fn instant_damage_resistance_ii(b: &Backend) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &DIAMOND_SET).await;
    effect(b, &d, DEFENDER, "resistance", 1).await;
    give_effect(b, &d, DEFENDER, "instant_damage", 0, 1, true).await;
    b.until(&d, 5, "instant damage tick", |st| {
        st.health.is_some_and(|(h, ..)| h < 20.0)
    })
    .await;
    b.tick(2).await;
    let want = 20.0f32 - (6.0f32 * 15.0) / 25.0;
    assert_health(
        &d,
        want,
        "instant damage I through diamond armor and Resistance II",
    );
    assert_eq!(
        wear(b, &d, &ARMOR_SLOTS).await,
        vec![Some(0); 4],
        "magic never wears armor"
    );
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn instant_damage_ignores_armor_but_resistance_ii_scales_it() {
    let b = Backend::smolmc(Spec::survival()).await;
    instant_damage_resistance_ii(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_instant_damage_ignores_armor_but_resistance_ii_scales_it() {
    let b = Backend::stock("smolmc-flat").await;
    instant_damage_resistance_ii(&b).await;
}

/// VANILLA: `fall` is in `bypasses_armor` but not `bypasses_effects`: a
///   7-block fall (4.0) ignores full diamond armor (no wear) and Resistance
///   amp `r` scales it `4 * (25 - 5(r+1)) / 25`. Resistance V (amp 4) gives
///   0, yet `Player.hurtServer` only rejects an incoming damage of exactly 0
///   (the 4.0 before mitigation), so `LivingEntity.hurtServer` still runs
///   `broadcastDamageEvent` (tookFullDamage).
/// EXPECT: amp 1 → 17.6; amp 2 → 18.4; amp 3 → 19.2; amp 4 → 20.0 with a
///   `minecraft:fall` DamageEvent; armor durability 0 in every case.
/// DETECTS: armor reducing fall damage, Resistance not scaling fall, a fully
///   resisted hit suppressed before the damage event.
async fn fall_with_armor_and_resistance(b: &Backend, amp: i32) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &DIAMOND_SET).await;
    effect(b, &d, DEFENDER, "resistance", amp).await;
    let ev = fall_seven(b, &d, B_POS[0], B_POS[2]).await;
    let absorb = 25 - (amp + 1) * 5;
    let want = 20.0f32 - ((4.0f32 * absorb as f32) / 25.0).max(0.0);
    assert_health(
        &d,
        want,
        &format!("7-block fall, diamond armor, Resistance amp {amp}"),
    );
    assert_eq!(
        dtype_names(&d, &ev, d.entity()),
        vec!["minecraft:fall".to_string()],
        "one fall DamageEvent: {}",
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
async fn fall_with_armor_and_resistance_ii() {
    let b = Backend::smolmc(Spec::survival()).await;
    fall_with_armor_and_resistance(&b, 1).await;
}
#[tokio::test(start_paused = true)]
async fn fall_with_armor_and_resistance_iii() {
    let b = Backend::smolmc(Spec::survival()).await;
    fall_with_armor_and_resistance(&b, 2).await;
}
#[tokio::test(start_paused = true)]
async fn fall_with_armor_and_resistance_iv() {
    let b = Backend::smolmc(Spec::survival()).await;
    fall_with_armor_and_resistance(&b, 3).await;
}
#[tokio::test(start_paused = true)]
async fn fall_with_resistance_v_still_sends_damage_event() {
    let b = Backend::smolmc(Spec::survival()).await;
    fall_with_armor_and_resistance(&b, 4).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_fall_with_armor_and_resistance_ii() {
    let b = Backend::stock("smolmc-flat").await;
    fall_with_armor_and_resistance(&b, 1).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_fall_with_resistance_v_still_sends_damage_event() {
    let b = Backend::stock("smolmc-flat").await;
    fall_with_armor_and_resistance(&b, 4).await;
}

/// VANILLA: LivingEntity.baseTick `isInWall()` → `hurtServer(inWall(),
///   1.0F)`; `in_wall` is in `bypasses_armor`. The stone is placed into the
///   standing defender's head (`/setblock` analogue), because a client move
///   into stone is rejected by `ServerGamePacketListenerImpl.handleMovePlayer`
///   (`isEntityCollidingWithAnythingNew` → teleport back).
/// EXPECT: first in_wall hit with full diamond armor: 19.0, armor wear 0.
/// DETECTS: armor reducing or wearing on suffocation.
async fn in_wall_with_armor(b: &Backend) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &DIAMOND_SET).await;
    let in_wall = dtype(&d, "in_wall");
    let m = d.mark();
    b.set_block([2, 65, 0], "stone", &[]).await;
    b.until(&d, 10, "first in_wall DamageEvent", |st| {
        st.events[m..].iter().any(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == st.entity && source_type == in_wall))
    })
    .await;
    assert_health(&d, 19.0, "in_wall through diamond armor");
    b.set_block([2, 65, 0], "air", &[]).await;
    assert_eq!(
        wear(b, &d, &ARMOR_SLOTS).await,
        vec![Some(0); 4],
        "in_wall never wears armor"
    );
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn in_wall_ignores_armor_and_does_not_wear_it() {
    let b = Backend::smolmc(Spec::survival()).await;
    in_wall_with_armor(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_in_wall_ignores_armor_and_does_not_wear_it() {
    let b = Backend::stock("smolmc-flat").await;
    in_wall_with_armor(&b).await;
}
