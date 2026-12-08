//! Per-weapon melee damage, attack speed (charge) and weapon durability.
//!
//! VANILLA: `world/item/Items.java` registers every melee item with
//! `Item.Properties.sword/axe/pickaxe/shovel/hoe(material, attackDamageBaseline,
//! attackSpeedBaseline)`; `world/item/ToolMaterial.java` adds
//! `attackDamageBonus` (WOOD 0, STONE 1, COPPER 1, IRON 2, DIAMOND 3, GOLD 0,
//! NETHERITE 4) and creates MAINHAND ADD_VALUE modifiers
//! `ATTACK_DAMAGE += (double)(baseline + bonus)` and
//! `ATTACK_SPEED += (double)speedBaseline`. Player base values:
//! ATTACK_DAMAGE 1.0 (`Player.createAttributes`), ATTACK_SPEED 4.0
//! (`Attributes.ATTACK_SPEED`). Trident: +8.0 / -2.9 (`TridentItem.createAttributes`);
//! mace: +5.0 / -3.4 (`MaceItem.createAttributes`, no smash bonus while
//! `fallDistance <= 1.5`).
//! `Weapon` component: swords, mace and trident `new Weapon(1)`; tools
//! `new Weapon(2, disableBlockingSeconds)` (`ToolMaterial.applyToolProperties`),
//! consumed by `ItemStack.postHurtEnemy` → `hurtAndBreak(itemDamagePerAttack)`.
//! PATH: handleAttack → Player.attack → getAttackStrengthScale /
//! baseDamageScaleFactor → hurtOrSimulate → ServerPlayer.hurtServer →
//! LivingEntity.hurtServer → Player.actuallyHurt → setHealth; then
//! itemAttackInteraction → postHurtEnemy.
use super::formulas::*;
use super::*;

/// Shared body of the per-weapon tests (one module per weapon).
macro_rules! weapon {
    ($m:ident, $item:literal, $base:expr, $bonus:expr, $speed:expr, $per_hit:expr) => {
        mod $m {
            use super::*;
            /// VANILLA: full-strength, non-critical, non-sprint hit on an
            ///   unarmoured player: damage = ATTACK_DAMAGE attribute
            ///   = 1.0 + (baseline + material bonus) (see module doc).
            /// EXPECT: victim health 20 - damage, exactly.
            /// WHY: strength 1.0 after `CHARGE` ticks → factor 1.0; no armour,
            ///   no absorption, PvP damage does not scale with difficulty
            ///   (player_attack scaling `when_caused_by_living_non_player`).
            /// DETECTS: wrong base damage or material bonus for this item,
            ///   unsupported item.
            #[tokio::test(start_paused = true)]
            async fn damage() {
                let f = duel(Some($item), &[]).await;
                f.a_hits(f.b.entity()).await;
                let want = 20.0f32 - attack_damage($base, $bonus);
                assert_health(&f.b, want, concat!($item, " full-strength hit"));
                f.a.assert_healthy();
                f.b.assert_healthy();
            }
            /// VANILLA: `ItemStack.postHurtEnemy` → `hurtAndBreak(Weapon.itemDamagePerAttack)`
            ///   after a successful hit on a living target (survival attacker,
            ///   no Unbreaking).
            /// EXPECT: the attacker's hotbar-0 stack carries `minecraft:damage`
            ///   equal to the per-attack cost after one hit.
            /// DETECTS: wrong durability cost (swords/mace/trident 1, tools 2),
            ///   no durability loss.
            #[tokio::test(start_paused = true)]
            async fn durability() {
                let f = duel(Some($item), &[]).await;
                f.a_hits(f.b.entity()).await;
                f.s.tick(1).await;
                assert_eq!(
                    slot_damage(&f.a, HOTBAR0),
                    Some($per_hit),
                    concat!($item, " damage after one hit; slot: {}"),
                    slot_show(&f.a, HOTBAR0)
                );
                f.a.assert_healthy();
            }
            /// VANILLA: `Player.attack` → `onAttack` resets attackStrengthTicker
            ///   to 0; `Player.tick` adds 1 per tick. Attacking a second
            ///   (fresh) target 4 ticks later uses
            ///   s = clamp((4 + 0.5) / delay), delay = (float)(20 / ATTACK_SPEED),
            ///   damage = attr * (0.2 + s² * 0.8).
            /// EXPECT: the second target (B) loses exactly that damage.
            /// WHY: B is a different entity from the first target (C), so its
            ///   damage-cooldown window does not apply.
            /// DETECTS: wrong attack speed for this item, wrong charge curve,
            ///   charge not reset by an attack, wall-clock based charge.
            #[tokio::test(start_paused = true)]
            async fn charge_after_4_ticks() {
                let f = trio(Some($item)).await;
                f.a_hits_c_now();
                f.s.tick(4).await;
                f.a_hits_b_now();
                f.s.tick(2).await;
                let s = strength_scale(4, strength_delay(attack_speed($speed)));
                let want = 20.0f32 - melee_damage(attack_damage($base, $bonus), s, false);
                assert_health(
                    &f.b,
                    want,
                    concat!($item, " hit 4 ticks after a previous attack"),
                );
                f.a.assert_healthy();
            }
        }
    };
}

// Swords: `sword(material, 3.0F, -2.4F)`.
weapon!(wooden_sword, "wooden_sword", 3.0, 0.0, -2.4, 1);
weapon!(stone_sword, "stone_sword", 3.0, 1.0, -2.4, 1);
weapon!(copper_sword, "copper_sword", 3.0, 1.0, -2.4, 1);
weapon!(iron_sword, "iron_sword", 3.0, 2.0, -2.4, 1);
weapon!(golden_sword, "golden_sword", 3.0, 0.0, -2.4, 1);
weapon!(diamond_sword, "diamond_sword", 3.0, 3.0, -2.4, 1);
weapon!(netherite_sword, "netherite_sword", 3.0, 4.0, -2.4, 1);
// Axes: wooden 6/-3.2, copper 7/-3.2, stone 7/-3.2, golden 6/-3.0,
// iron 6/-3.1, diamond 5/-3.0, netherite 5/-3.0.
weapon!(wooden_axe, "wooden_axe", 6.0, 0.0, -3.2, 2);
weapon!(stone_axe, "stone_axe", 7.0, 1.0, -3.2, 2);
weapon!(copper_axe, "copper_axe", 7.0, 1.0, -3.2, 2);
weapon!(iron_axe, "iron_axe", 6.0, 2.0, -3.1, 2);
weapon!(golden_axe, "golden_axe", 6.0, 0.0, -3.0, 2);
weapon!(diamond_axe, "diamond_axe", 5.0, 3.0, -3.0, 2);
weapon!(netherite_axe, "netherite_axe", 5.0, 4.0, -3.0, 2);
// Pickaxes: `pickaxe(material, 1.0F, -2.8F)`.
weapon!(wooden_pickaxe, "wooden_pickaxe", 1.0, 0.0, -2.8, 2);
weapon!(stone_pickaxe, "stone_pickaxe", 1.0, 1.0, -2.8, 2);
weapon!(copper_pickaxe, "copper_pickaxe", 1.0, 1.0, -2.8, 2);
weapon!(iron_pickaxe, "iron_pickaxe", 1.0, 2.0, -2.8, 2);
weapon!(golden_pickaxe, "golden_pickaxe", 1.0, 0.0, -2.8, 2);
weapon!(diamond_pickaxe, "diamond_pickaxe", 1.0, 3.0, -2.8, 2);
weapon!(netherite_pickaxe, "netherite_pickaxe", 1.0, 4.0, -2.8, 2);
// Shovels: `shovel(material, 1.5F, -3.0F)`.
weapon!(wooden_shovel, "wooden_shovel", 1.5, 0.0, -3.0, 2);
weapon!(stone_shovel, "stone_shovel", 1.5, 1.0, -3.0, 2);
weapon!(copper_shovel, "copper_shovel", 1.5, 1.0, -3.0, 2);
weapon!(iron_shovel, "iron_shovel", 1.5, 2.0, -3.0, 2);
weapon!(golden_shovel, "golden_shovel", 1.5, 0.0, -3.0, 2);
weapon!(diamond_shovel, "diamond_shovel", 1.5, 3.0, -3.0, 2);
weapon!(netherite_shovel, "netherite_shovel", 1.5, 4.0, -3.0, 2);
// Hoes: wooden 0/-3.0, copper -1/-2.0, stone -1/-2.0, golden 0/-3.0,
// iron -2/-1.0, diamond -3/0.0, netherite -4/0.0.
weapon!(wooden_hoe, "wooden_hoe", 0.0, 0.0, -3.0, 2);
weapon!(stone_hoe, "stone_hoe", -1.0, 1.0, -2.0, 2);
weapon!(copper_hoe, "copper_hoe", -1.0, 1.0, -2.0, 2);
weapon!(iron_hoe, "iron_hoe", -2.0, 2.0, -1.0, 2);
weapon!(golden_hoe, "golden_hoe", 0.0, 0.0, -3.0, 2);
weapon!(diamond_hoe, "diamond_hoe", -3.0, 3.0, 0.0, 2);
weapon!(netherite_hoe, "netherite_hoe", -4.0, 4.0, 0.0, 2);
// Trident (+8.0, -2.9000000953674316 = (double)-2.9F) and mace
// (+5.0, -3.4000000953674316 = (double)-3.4F); both `new Weapon(1)`.
weapon!(trident, "trident", 8.0, 0.0, -2.9, 1);
weapon!(mace, "mace", 5.0, 0.0, -3.4, 1);

mod fist {
    use super::*;
    /// VANILLA: an empty hand uses the player's base ATTACK_DAMAGE 1.0.
    /// EXPECT: victim health 19.0 after a full-strength punch.
    /// DETECTS: non-vanilla fist damage.
    #[tokio::test(start_paused = true)]
    async fn damage() {
        let f = duel(None, &[]).await;
        f.a_hits(f.b.entity()).await;
        assert_health(&f.b, 19.0, "empty-hand full-strength hit");
        f.a.assert_healthy();
    }
    /// VANILLA: empty hand ATTACK_SPEED 4.0 → delay 5 ticks. For each k in
    ///   0..=5 ticks after a previous attack on another target,
    ///   damage = 1.0 * (0.2 + s² * 0.8), s = clamp((k + 0.5) / 5).
    /// EXPECT: exact victim health per k (one test per k).
    /// DETECTS: wrong charge curve shape, off-by-one tick in the ticker, a
    ///   ticker starting at 1 instead of 0 after an attack.
    macro_rules! fist_charge {
        ($($n:ident: $k:expr;)*) => {$(
            #[tokio::test(start_paused = true)]
            async fn $n() {
                let f = trio(None).await;
                f.a_hits_c_now();
                if $k > 0 { f.s.tick($k).await; }
                f.a_hits_b_now();
                f.s.tick(2).await;
                let want = 20.0f32 - melee_damage(1.0, strength_scale($k, 5.0), false);
                assert_health(&f.b, want, &format!("fist hit {} ticks after a previous attack", $k));
                f.a.assert_healthy();
            }
        )*};
    }
    fist_charge! {
        charge_after_0_ticks: 0;
        charge_after_1_tick: 1;
        charge_after_2_ticks: 2;
        charge_after_3_ticks: 3;
        charge_after_4_ticks: 4;
        charge_after_5_ticks: 5;
    }
}

mod spears {
    use super::*;
    /// VANILLA: `handleAttack`: `if (!mainHandItem.has(DataComponents.PIERCING_WEAPON))`
    ///   guards `player.attack`; every spear has PIERCING_WEAPON
    ///   (`Item.Properties.spear`). A ServerboundAttackPacket with a spear in
    ///   hand therefore does nothing (spears damage through their kinetic /
    ///   stab use path instead).
    /// EXPECT: victim health stays 20, no DamageEvent, no attack sound.
    /// DETECTS: spears handled as ordinary melee weapons, unsupported spears.
    macro_rules! spear {
        ($($n:ident: $item:literal;)*) => {$(
            #[tokio::test(start_paused = true)]
            async fn $n() {
                let f = duel(Some($item), &[]).await;
                let m = f.a.mark();
                f.a_hits(f.b.entity()).await;
                let ev = f.a.events_since(m);
                assert_health(&f.b, 20.0, concat!("attack packet with ", $item));
                assert!(damage_events(&ev, f.b.entity()).is_empty(), "no DamageEvent expected:\n{}", quiet(&ev));
                let attack: Vec<_> = sound_names(&ev).into_iter().filter(|n| n.starts_with("entity.player.attack")).collect();
                assert!(attack.is_empty(), "no attack sounds expected, got {attack:?}");
                f.a.assert_healthy();
            }
        )*};
    }
    spear! {
        wooden_spear_attack_packet_ignored: "wooden_spear";
        stone_spear_attack_packet_ignored: "stone_spear";
        copper_spear_attack_packet_ignored: "copper_spear";
        iron_spear_attack_packet_ignored: "iron_spear";
        golden_spear_attack_packet_ignored: "golden_spear";
        diamond_spear_attack_packet_ignored: "diamond_spear";
        netherite_spear_attack_packet_ignored: "netherite_spear";
    }
}
