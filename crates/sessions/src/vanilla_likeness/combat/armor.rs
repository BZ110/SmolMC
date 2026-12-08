//! Armour damage reduction and armour durability.
//!
//! VANILLA: `world/item/equipment/ArmorMaterials.java`
//! `makeDefense(boots, legs, chest, helm, body)` and toughness:
//! LEATHER (1,2,3,1) t0; COPPER (1,3,4,2) t0; CHAINMAIL (1,4,5,2) t0;
//! IRON (2,5,6,2) t0; GOLD (1,3,5,2) t0; DIAMOND (3,6,8,3) t2.0;
//! TURTLE_SCUTE helmet 2 t0; NETHERITE (3,6,8,3) t3.0 kb-resistance 0.1.
//! `ArmorMaterial.createAttributes` adds ARMOR / ARMOR_TOUGHNESS ADD_VALUE
//! modifiers for the piece's slot.
//! PATH: LivingEntity.hurtServer → Player.actuallyHurt →
//! LivingEntity.getDamageAfterArmorAbsorb → `hurtArmor(source, damage)` then
//! `CombatRules.getDamageAfterAbsorb(this, damage, source,
//! (float) getArmorValue() /* Mth.floor(ARMOR) */, (float) ARMOR_TOUGHNESS)`.
//! Durability: `LivingEntity.doHurtEquipment`: `(int) Math.max(1.0F, damage / 4.0F)`
//! for each worn piece (pre-armour damage), via `hurtAndBreak`.
use super::formulas::*;
use super::*;

/// Diamond sword, full strength: 7.0 (see weapons.rs).
const SWORD: f32 = 7.0;

macro_rules! piece {
    ($($n:ident: $item:literal, $slot:expr, $armor:expr, $tough:expr;)*) => {$(
        /// VANILLA: one armour piece (values in the module doc) worn by the
        ///   victim; `CombatRules.getDamageAfterAbsorb(7, armor, toughness)`.
        /// EXPECT: victim health = 20 - absorbed damage, exactly (float).
        /// DETECTS: wrong armour value or toughness for this piece, armour in
        ///   the wrong slot not counted, wrong reduction formula.
        #[tokio::test(start_paused = true)]
        async fn $n() {
            let f = duel(Some("diamond_sword"), &[($slot, $item, 1)]).await;
            f.a_hits(f.b.entity()).await;
            let want = 20.0f32 - after_armor(SWORD, $armor as f32, $tough);
            assert_health(&f.b, want, concat!("diamond sword vs ", $item));
            f.b.assert_healthy();
        }
    )*};
}
piece! {
    piece_leather_helmet: "leather_helmet", HEAD, 1, 0.0;
    piece_leather_chestplate: "leather_chestplate", CHEST, 3, 0.0;
    piece_leather_leggings: "leather_leggings", LEGS, 2, 0.0;
    piece_leather_boots: "leather_boots", FEET, 1, 0.0;
    piece_copper_helmet: "copper_helmet", HEAD, 2, 0.0;
    piece_copper_chestplate: "copper_chestplate", CHEST, 4, 0.0;
    piece_copper_leggings: "copper_leggings", LEGS, 3, 0.0;
    piece_copper_boots: "copper_boots", FEET, 1, 0.0;
    piece_chainmail_helmet: "chainmail_helmet", HEAD, 2, 0.0;
    piece_chainmail_chestplate: "chainmail_chestplate", CHEST, 5, 0.0;
    piece_chainmail_leggings: "chainmail_leggings", LEGS, 4, 0.0;
    piece_chainmail_boots: "chainmail_boots", FEET, 1, 0.0;
    piece_iron_helmet: "iron_helmet", HEAD, 2, 0.0;
    piece_iron_chestplate: "iron_chestplate", CHEST, 6, 0.0;
    piece_iron_leggings: "iron_leggings", LEGS, 5, 0.0;
    piece_iron_boots: "iron_boots", FEET, 2, 0.0;
    piece_golden_helmet: "golden_helmet", HEAD, 2, 0.0;
    piece_golden_chestplate: "golden_chestplate", CHEST, 5, 0.0;
    piece_golden_leggings: "golden_leggings", LEGS, 3, 0.0;
    piece_golden_boots: "golden_boots", FEET, 1, 0.0;
    piece_diamond_helmet: "diamond_helmet", HEAD, 3, 2.0;
    piece_diamond_chestplate: "diamond_chestplate", CHEST, 8, 2.0;
    piece_diamond_leggings: "diamond_leggings", LEGS, 6, 2.0;
    piece_diamond_boots: "diamond_boots", FEET, 3, 2.0;
    piece_netherite_helmet: "netherite_helmet", HEAD, 3, 3.0;
    piece_netherite_chestplate: "netherite_chestplate", CHEST, 8, 3.0;
    piece_netherite_leggings: "netherite_leggings", LEGS, 6, 3.0;
    piece_netherite_boots: "netherite_boots", FEET, 3, 3.0;
    piece_turtle_helmet: "turtle_helmet", HEAD, 2, 0.0;
}

macro_rules! set {
    ($($n:ident, $dur:ident: $mat:literal, $armor:expr, $tough:expr;)*) => {$(
        /// VANILLA: full four-piece set: armour = sum of the four defenses,
        ///   toughness = 4 × material toughness.
        /// EXPECT: victim health = 20 - getDamageAfterAbsorb(7, armor, toughness).
        /// DETECTS: per-set aggregation errors, toughness ignored.
        #[tokio::test(start_paused = true)]
        async fn $n() {
            let items = [
                (HEAD, concat!($mat, "_helmet"), 1),
                (CHEST, concat!($mat, "_chestplate"), 1),
                (LEGS, concat!($mat, "_leggings"), 1),
                (FEET, concat!($mat, "_boots"), 1),
            ];
            let f = duel(Some("diamond_sword"), &items).await;
            f.a_hits(f.b.entity()).await;
            let want = 20.0f32 - after_armor(SWORD, $armor as f32, 4.0 * $tough);
            assert_health(&f.b, want, concat!("diamond sword vs full ", $mat));
            f.b.assert_healthy();
        }
        /// VANILLA: `doHurtEquipment(source, 7.0, FEET, LEGS, CHEST, HEAD)`:
        ///   each piece takes `(int) max(1, 7 / 4)` = 1 durability.
        /// EXPECT: every worn piece carries damage 1 after one hit.
        /// DETECTS: armour never wearing, wear after reduction, wrong divisor.
        #[tokio::test(start_paused = true)]
        async fn $dur() {
            let items = [
                (HEAD, concat!($mat, "_helmet"), 1),
                (CHEST, concat!($mat, "_chestplate"), 1),
                (LEGS, concat!($mat, "_leggings"), 1),
                (FEET, concat!($mat, "_boots"), 1),
            ];
            let f = duel(Some("diamond_sword"), &items).await;
            f.a_hits(f.b.entity()).await;
            f.s.tick(1).await;
            let got: Vec<Option<i32>> = [HEAD, CHEST, LEGS, FEET].iter().map(|s| slot_damage(&f.b, *s)).collect();
            assert_eq!(got, vec![Some(1); 4], "armour damage (head, chest, legs, feet) after a 7-damage hit; slots: {:?}", [HEAD, CHEST, LEGS, FEET].iter().map(|s| slot_show(&f.b, *s)).collect::<Vec<_>>());
            f.b.assert_healthy();
        }
    )*};
}
set! {
    set_leather, set_leather_durability: "leather", 7, 0.0;
    set_copper, set_copper_durability: "copper", 10, 0.0;
    set_chainmail, set_chainmail_durability: "chainmail", 12, 0.0;
    set_iron, set_iron_durability: "iron", 15, 0.0;
    set_golden, set_golden_durability: "golden", 11, 0.0;
    set_diamond, set_diamond_durability: "diamond", 20, 2.0;
    set_netherite, set_netherite_durability: "netherite", 20, 3.0;
}

const IRON_SET: [(usize, &str, i32); 4] = [
    (HEAD, "iron_helmet", 1),
    (CHEST, "iron_chestplate", 1),
    (LEGS, "iron_leggings", 1),
    (FEET, "iron_boots", 1),
];

/// VANILLA: `doHurtEquipment`: `(int) Math.max(1.0F, damage / 4.0F)` with
///   damage 9 (diamond axe, full strength) → 2 per piece.
/// EXPECT: each iron piece carries damage 2.
/// DETECTS: constant 1 durability per hit, durability from reduced damage
///   (9 after iron armour is ~5.1 → would give 1).
#[tokio::test(start_paused = true)]
async fn armor_durability_scales_with_incoming_damage() {
    let f = duel(Some("diamond_axe"), &IRON_SET).await;
    f.a_hits(f.b.entity()).await;
    f.s.tick(1).await;
    let got: Vec<Option<i32>> = [HEAD, CHEST, LEGS, FEET]
        .iter()
        .map(|s| slot_damage(&f.b, *s))
        .collect();
    assert_eq!(
        got,
        vec![Some(2); 4],
        "iron armour damage after a 9-damage hit"
    );
}

/// VANILLA: the `Math.max(1.0F, ...)` floor: a 1-damage punch still costs
///   each worn piece 1 durability.
/// EXPECT: each iron piece carries damage 1 after a fist hit.
/// DETECTS: `(int)(damage / 4)` without the floor (would give 0).
#[tokio::test(start_paused = true)]
async fn armor_durability_minimum_one() {
    let f = duel(None, &IRON_SET).await;
    f.a_hits(f.b.entity()).await;
    f.s.tick(1).await;
    let got: Vec<Option<i32>> = [HEAD, CHEST, LEGS, FEET]
        .iter()
        .map(|s| slot_damage(&f.b, *s))
        .collect();
    assert_eq!(
        got,
        vec![Some(1); 4],
        "iron armour damage after a 1-damage hit"
    );
}

/// VANILLA: `getDamageAfterAbsorb(1.0, 20, 8)`: real armour clamps to
///   20 - 1/4 = 19.75 → fraction 0.79 → 0.21 damage.
/// EXPECT: victim with full diamond armour at 20 - 0.21 (float) after a punch.
/// DETECTS: integer/rounded damage, minimum-damage rules not in vanilla.
#[tokio::test(start_paused = true)]
async fn diamond_set_vs_fist() {
    let items = [
        (HEAD, "diamond_helmet", 1),
        (CHEST, "diamond_chestplate", 1),
        (LEGS, "diamond_leggings", 1),
        (FEET, "diamond_boots", 1),
    ];
    let f = duel(None, &items).await;
    f.a_hits(f.b.entity()).await;
    assert_health(
        &f.b,
        20.0 - after_armor(1.0, 20.0, 8.0),
        "fist vs full diamond",
    );
}

/// VANILLA: armour in the hotbar is not worn: `getArmorValue` reads only the
///   ARMOR attribute, whose modifiers come from equipped slots
///   (`EquipmentSlotGroup.bySlot(type.getSlot())`).
/// EXPECT: a chestplate in hotbar slot 1 gives no reduction: health 13.
/// DETECTS: armour counted from the wrong slots.
#[tokio::test(start_paused = true)]
async fn armor_in_hotbar_not_counted() {
    let f = duel(Some("diamond_sword"), &[(37, "diamond_chestplate", 1)]).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 13.0, "diamond chestplate carried in the hotbar");
}
