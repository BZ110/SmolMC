//! Melee-core edges: the attack ticker, item switches, offhand swaps, zero
//! damage and the strength thresholds for sweep and crit (Awaiting
//! independent validation).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/player/Player.java` `tick`: `super.tick()` (which runs
//!   `LivingEntity.tick` → `detectEquipmentUpdates` → `collectEquipmentChanges`,
//!   the only place hand attribute modifiers are swapped), then
//!   `++attackStrengthTicker`, then `if (!ItemStack.matches(last, main)) { if
//!   (!ItemStack.isSameItem(last, main)) resetAttackStrengthTicker(); last =
//!   main.copy(); }`.
//! - `Player.attack`: `baseDamage = (float) getAttributeValue(ATTACK_DAMAGE)`,
//!   `attackingItemStack = getWeaponItem()` (the main hand,
//!   `LivingEntity.getWeaponItem`), `attackStrengthScale =
//!   getAttackStrengthScale(0.5F)`, `baseDamage *= baseDamageScaleFactor()`,
//!   `onAttack()` (resets only the attack ticker); the rest runs only `if
//!   (baseDamage > 0.0F || magicBoost > 0.0F)`. `fullStrengthAttack = scale >
//!   0.9F` gates crit, sweep and the knockback attack.
//! - `Player.isSweepAttack` reads `getItemInHand(MAIN_HAND).is(ItemTags.SWORDS)`
//!   at attack time; `itemAttackInteraction` wears `attackingItemStack`.
//! - `ServerGamePacketListenerImpl.handlePunch` → `resetAttackStrengthTicker`;
//!   `handleSetCarriedItem` only changes the selected slot;
//!   `handlePlayerAction(SWAP_ITEM_WITH_OFFHAND)` swaps the hand stacks.
//! - `MobEffects.WEAKNESS`: ATTACK_DAMAGE −4.0 ADD_VALUE; `Attributes.ATTACK_DAMAGE`
//!   range [0, 2048] (`RangedAttribute.sanitizeValue`).
//! TRAP: packets are handled between ticks, so a SetCarriedItem or offhand
//! swap followed by an Attack in the same gap attacks with the NEW main-hand
//! stack but the OLD hand attributes and ticker (they change only in the next
//! `Player.tick`).
use super::edge_melee_support::*;
use super::formulas::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const SWORD: f32 = 7.0;
fn sword_delay() -> f32 {
    strength_delay(attack_speed(-2.4))
}
fn axe_delay() -> f32 {
    strength_delay(attack_speed(-3.0))
}

async fn duo(b: &Backend, a_items: &[(usize, &str, i32)]) -> Arena {
    arena(
        b,
        p(A_POS, YAW_POS_X, a_items),
        p(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await
}

fn slot_is(c: &Client, slot: usize, name: &str, count: i32, damage: i32, what: &str) {
    let st = c.st();
    let s = &st.inventory[slot];
    assert_eq!(
        (s.name(), s.count, s.damage().unwrap_or(0)),
        (name, count, damage),
        "{what}: slot {slot} holds {}",
        s.show()
    );
}
fn slot_empty(c: &Client, slot: usize, what: &str) {
    let st = c.st();
    assert!(
        st.inventory[slot].is_empty(),
        "{what}: slot {slot} must be empty, holds {}",
        st.inventory[slot].show()
    );
}

/// VANILLA: `handlePunch` → `resetAttackStrengthTicker()`; an Attack `k`
///   ticks later sees ticker `k` (`Player.tick` adds 1 per tick). Empty hand:
///   delay 5 (`getCurrentItemAttackStrengthDelay`, ATTACK_SPEED 4.0).
/// EXPECT: D loses `1.0 × (0.2 + s² × 0.8)` with `s = clamp((k + 0.5) / 5)`;
///   the attack sound is weak for `s ≤ 0.9` and strong above.
/// WHY: k = 0 is a Punch and an Attack in the same packet gap (s = 0.1);
///   k = 4 gives s = 0.9 exactly (not > 0.9); k = 5 clamps to 1.
/// DETECTS: Punch not resetting the charge, reset applied one tick late, the
///   threshold compared with `>=`.
async fn punch_then_attack(b: &Backend, k: u64) {
    let f = duo(b, &[]).await;
    let m = f.a.mark();
    if k == 0 {
        exact(
            b,
            vec![
                S::Send(
                    &f.a,
                    vec![
                        out::punch(),
                        out::attack(f.d.entity()),
                        out::client_tick_end(),
                    ],
                ),
                S::Ticks(2),
            ],
        )
        .await;
    } else {
        exact(
            b,
            vec![
                S::Send(&f.a, vec![out::punch(), out::client_tick_end()]),
                S::Ticks(k),
                S::Send(&f.a, atk(f.d.entity())),
                S::Ticks(2),
            ],
        )
        .await;
    }
    let s = strength_scale(k as i32, 5.0);
    assert_health(
        &f.d,
        20.0 - melee_damage(1.0, s, false),
        &format!("punch then attack {k} ticks later (s = {s})"),
    );
    let want = if s > 0.9 {
        "entity.player.attack.strong"
    } else {
        "entity.player.attack.weak"
    };
    assert_eq!(
        attack_sounds(&f.a.events_since(m)),
        vec![want.to_string()],
        "attack sound for s = {s}"
    );
    f.a.assert_healthy();
}

/// VANILLA: SetCarriedItem and Attack in one packet gap (see module TRAP):
///   `getAttributeValue(ATTACK_DAMAGE)` and the strength delay still belong
///   to the previously held stack, while `getWeaponItem()` and the sword-tag
///   check of `isSweepAttack` already see the newly selected stack.
/// EXPECT (dirt → diamond sword): damage 1.0 (dirt has no modifiers, delay 5,
///   fully charged), a sweep (main hand is now a sword, full strength, on the
///   ground, no movement) so the only attack sound is `sweep`, and the sword
///   wears by 1 (`Weapon(1)` via `postHurtEnemy`).
/// EXPECT (diamond sword → dirt): damage 7.0 (sword modifiers still applied),
///   no sweep (main hand is dirt) so the sound is `strong`, the sword in hotbar
///   0 is not worn (the attacking stack is the dirt).
/// DETECTS: attributes swapped at selection time instead of in the tick,
///   sweep/wear decided from the previous stack.
async fn switch_same_gap(b: &Backend, to_sword: bool) {
    let items: &[(usize, &str, i32)] = if to_sword {
        &[(HOTBAR0, "dirt", 1), (HOTBAR0 + 1, "diamond_sword", 1)]
    } else {
        &[(HOTBAR0, "diamond_sword", 1), (HOTBAR0 + 1, "dirt", 1)]
    };
    let f = duo(b, items).await;
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(
                &f.a,
                vec![
                    out::set_carried_item(1),
                    out::attack(f.d.entity()),
                    out::client_tick_end(),
                ],
            ),
            S::Ticks(2),
        ],
    )
    .await;
    let snd = attack_sounds(&f.a.events_since(m));
    b.refresh_inventory(&f.a).await;
    if to_sword {
        assert_health(&f.d, 19.0, "dirt attributes, sword in hand");
        assert_eq!(
            snd,
            vec!["entity.player.attack.sweep".to_string()],
            "sweep decided from the new main hand"
        );
        slot_is(
            &f.a,
            HOTBAR0 + 1,
            "diamond_sword",
            1,
            1,
            "the newly selected sword is the attacking stack",
        );
        slot_is(&f.a, HOTBAR0, "dirt", 1, 0, "dirt untouched");
    } else {
        assert_health(&f.d, 20.0 - SWORD, "sword attributes, dirt in hand");
        assert_eq!(
            snd,
            vec!["entity.player.attack.strong".to_string()],
            "no sweep with dirt in the main hand"
        );
        slot_is(
            &f.a,
            HOTBAR0,
            "diamond_sword",
            1,
            0,
            "the sword was not the attacking stack",
        );
        slot_is(&f.a, HOTBAR0 + 1, "dirt", 1, 0, "dirt held");
    }
    f.a.assert_healthy();
}

/// VANILLA: `Player.tick` compares the main hand with `lastItemInMainHand`
///   only once per tick. Selecting hotbar 1 (dirt) and back to hotbar 0 (the
///   sword) inside one gap leaves `ItemStack.matches` true at the next tick:
///   no reset.
/// EXPECT: an attack 2 ticks later is at full strength: D at 13, sweep sound.
/// DETECTS: resetting the charge on every SetCarriedItem packet.
async fn switch_away_and_back_same_gap(b: &Backend) {
    let f = duo(
        b,
        &[(HOTBAR0, "diamond_sword", 1), (HOTBAR0 + 1, "dirt", 1)],
    )
    .await;
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(
                &f.a,
                vec![
                    out::set_carried_item(1),
                    out::set_carried_item(0),
                    out::client_tick_end(),
                ],
            ),
            S::Ticks(2),
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(2),
        ],
    )
    .await;
    assert_health(&f.d, 20.0 - SWORD, "selection restored before any tick");
    assert_eq!(
        attack_sounds(&f.a.events_since(m)),
        vec!["entity.player.attack.sweep".to_string()],
        "full-strength sword hit"
    );
    f.a.assert_healthy();
}

/// VANILLA: selecting an empty hotbar slot: the next `Player.tick` updates
///   the hand attributes (empty hand, delay 5), increments the ticker and
///   then resets it (sword ≠ empty). An attack `k` ticks after the selection
///   sees ticker `k − 1`.
/// EXPECT: k = 3 → s = 2.5/5 = 0.5 → 0.4 damage (D 19.6), weak sound;
///   k = 6 → s = 1 → 1.0 damage (D 19), strong sound.
/// DETECTS: no reset when switching to an empty hand, sword charge or
///   attributes carried over, reset before the increment.
async fn switch_to_empty(b: &Backend, k: u64) {
    let f = duo(b, &[(HOTBAR0, "diamond_sword", 1)]).await;
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(&f.a, vec![out::set_carried_item(1), out::client_tick_end()]),
            S::Ticks(k),
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(2),
        ],
    )
    .await;
    let s = strength_scale(k as i32 - 1, 5.0);
    assert_health(
        &f.d,
        20.0 - melee_damage(1.0, s, false),
        &format!("empty hand {k} ticks after selecting it"),
    );
    let want = if s > 0.9 {
        "entity.player.attack.strong"
    } else {
        "entity.player.attack.weak"
    };
    assert_eq!(attack_sounds(&f.a.events_since(m)), vec![want.to_string()]);
    f.a.assert_healthy();
}

#[derive(Clone, Copy)]
enum Swap {
    /// Main sword, offhand dirt; attack 3 ticks after the swap.
    ToDirt,
    /// Main and offhand identical pristine diamond swords; attack 1 tick later.
    Identical,
    /// Main sword, offhand empty; swap and attack in one gap.
    SameGap,
}
/// VANILLA: `SWAP_ITEM_WITH_OFFHAND` exchanges the hand stacks; the ticker
///   and attributes react in the next `Player.tick` exactly as for a hotbar
///   switch (module doc).
/// EXPECT:
/// - ToDirt: main hand dirt → reset → ticker 2 at the attack, dirt delay 5:
///   0.4 damage (D 19.6), weak sound; the sword now in the offhand is unworn.
/// - Identical: `ItemStack.matches` → no reset → 7.0 (D 13) and a sweep; the
///   main-hand stack wears 1, the offhand stack 0.
/// - SameGap: sword attributes still applied (7.0, D 13) but the main hand is
///   empty: no sweep (strong sound) and nothing is worn.
/// DETECTS: swaps not resetting the charge, identical swaps resetting it,
///   offhand weapons used for damage/wear, attributes swapped instantly.
async fn offhand_swap(b: &Backend, case: Swap) {
    let items: &[(usize, &str, i32)] = match case {
        Swap::ToDirt => &[(HOTBAR0, "diamond_sword", 1), (OFFHAND, "dirt", 1)],
        Swap::Identical => &[(HOTBAR0, "diamond_sword", 1), (OFFHAND, "diamond_sword", 1)],
        Swap::SameGap => &[(HOTBAR0, "diamond_sword", 1)],
    };
    let f = duo(b, items).await;
    let swap = out::player_action(out::SWAP_ITEM_WITH_OFFHAND, [0, 0, 0], 0, 0);
    let m = f.a.mark();
    match case {
        Swap::SameGap => {
            exact(
                b,
                vec![
                    S::Send(
                        &f.a,
                        vec![swap, out::attack(f.d.entity()), out::client_tick_end()],
                    ),
                    S::Ticks(2),
                ],
            )
            .await
        }
        _ => {
            let k = if matches!(case, Swap::ToDirt) { 3 } else { 1 };
            exact(
                b,
                vec![
                    S::Send(&f.a, vec![swap, out::client_tick_end()]),
                    S::Ticks(k),
                    S::Send(&f.a, atk(f.d.entity())),
                    S::Ticks(2),
                ],
            )
            .await
        }
    }
    let snd = attack_sounds(&f.a.events_since(m));
    b.refresh_inventory(&f.a).await;
    match case {
        Swap::ToDirt => {
            assert_health(
                &f.d,
                20.0 - melee_damage(1.0, strength_scale(2, 5.0), false),
                "dirt swapped into the main hand 3 ticks earlier",
            );
            assert_eq!(snd, vec!["entity.player.attack.weak".to_string()]);
            slot_is(&f.a, OFFHAND, "diamond_sword", 1, 0, "offhand sword unworn");
            slot_is(&f.a, HOTBAR0, "dirt", 1, 0, "dirt in the main hand");
        }
        Swap::Identical => {
            assert_health(&f.d, 20.0 - SWORD, "identical sword swapped in");
            assert_eq!(snd, vec!["entity.player.attack.sweep".to_string()]);
            slot_is(
                &f.a,
                HOTBAR0,
                "diamond_sword",
                1,
                1,
                "main-hand sword wears",
            );
            slot_is(&f.a, OFFHAND, "diamond_sword", 1, 0, "offhand sword unworn");
        }
        Swap::SameGap => {
            assert_health(&f.d, 20.0 - SWORD, "sword attributes in the swap gap");
            assert_eq!(
                snd,
                vec!["entity.player.attack.strong".to_string()],
                "empty main hand cannot sweep"
            );
            slot_empty(&f.a, HOTBAR0, "main hand after the swap");
            slot_is(
                &f.a,
                OFFHAND,
                "diamond_sword",
                1,
                0,
                "the offhand sword is not the attacking stack",
            );
        }
    }
    f.a.assert_healthy();
}

/// VANILLA: attribute modifiers of a sword apply only in the MAINHAND slot
///   group (`ToolMaterial.createSwordAttributes`, `EquipmentSlotGroup.MAINHAND`);
///   `getWeaponItem()` is the main hand.
/// EXPECT: a sword in the offhand with an empty main hand punches for 1.0
///   (D 19), strong sound (no sweep), offhand sword unworn.
/// DETECTS: offhand weapons adding damage, sweeping or wearing.
async fn offhand_sword_is_ignored(b: &Backend) {
    let f = duo(b, &[(OFFHAND, "diamond_sword", 1)]).await;
    let m = f.a.mark();
    f.a.send_all(atk(f.d.entity()));
    b.quiet().await;
    b.tick_bulk(2).await;
    assert_health(&f.d, 19.0, "punch with a sword in the offhand");
    assert_eq!(
        attack_sounds(&f.a.events_since(m)),
        vec!["entity.player.attack.strong".to_string()]
    );
    b.refresh_inventory(&f.a).await;
    slot_is(&f.a, OFFHAND, "diamond_sword", 1, 0, "offhand sword");
    f.a.assert_healthy();
}

/// VANILLA: Weakness I: ATTACK_DAMAGE `1 + bonus − 4`, clamped to ≥ 0 by
///   `RangedAttribute.sanitizeValue`. With an empty hand (−3 → 0) or a wooden
///   sword (4 − 4 = 0) `baseDamage` is 0, so `Player.attack` skips the whole
///   `if (baseDamage > 0.0F || magicBoost > 0.0F)` block: no hurt, no
///   NODAMAGE, no attack sound, no knockback. A stone sword leaves 1.0.
/// EXPECT: zero rows: D at 20, no attack sound, no DamageEvent;
///   stone sword: D at 19 with the sweep sound.
/// DETECTS: zero-damage attacks still hurting/animating or playing sounds,
///   attribute not clamped at 0, the weakness modifier ignored.
async fn weakness(b: &Backend, item: Option<&str>, want: f32) {
    let w: Vec<(usize, &str, i32)> = item.map(|i| vec![(HOTBAR0, i, 1)]).unwrap_or_default();
    let f = duo(b, &w).await;
    super::pvp_layers::effect(b, &f.a, NA, "weakness", 0).await;
    b.tick_bulk(CHARGE).await;
    let (ma, md) = (f.a.mark(), f.d.mark());
    f.a.send_all(atk(f.d.entity()));
    b.quiet().await;
    b.tick_bulk(2).await;
    assert_health(
        &f.d,
        20.0 - want,
        &format!("weakened attacker with {item:?}"),
    );
    let snd = attack_sounds(&f.a.events_since(ma));
    let dmg = damage_events(&f.d.events_since(md), f.d.entity());
    if want == 0.0 {
        assert!(
            snd.is_empty(),
            "zero base damage skips every attack sound, got {snd:?}"
        );
        assert!(
            dmg.is_empty(),
            "zero base damage sends no DamageEvent: {dmg:?}"
        );
    } else {
        assert_eq!(snd, vec!["entity.player.attack.sweep".to_string()]);
        assert_eq!(dmg.len(), 1, "one DamageEvent");
    }
    f.a.assert_healthy();
}

/// VANILLA: items without attribute modifiers (a stick) use the player's
///   base ATTACK_SPEED 4.0 (delay 5) and ATTACK_DAMAGE 1.0.
/// EXPECT: an attack 4 ticks after a punch: s = 0.9 → 0.848 damage, weak.
/// DETECTS: non-weapon items given a weapon speed, or uncharged punches.
async fn stick_after_punch(b: &Backend) {
    let f = duo(b, &[(HOTBAR0, "stick", 1)]).await;
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(&f.a, vec![out::punch(), out::client_tick_end()]),
            S::Ticks(4),
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(2),
        ],
    )
    .await;
    assert_health(
        &f.d,
        20.0 - melee_damage(1.0, strength_scale(4, 5.0), false),
        "stick 4 ticks after a punch",
    );
    assert_eq!(
        attack_sounds(&f.a.events_since(m)),
        vec!["entity.player.attack.weak".to_string()]
    );
    f.a.assert_healthy();
}

/// VANILLA: sweep requires `fullStrengthAttack` (`s > 0.9F`). Diamond sword
///   delay 12.500001: 10 ticks after a Punch s = 10.5/12.500001 ≈ 0.84 (no
///   sweep, weak sound), 11 ticks s ≈ 0.92 (sweep; bystander loses
///   `1.0 × s`, `doSweepAttack`).
/// EXPECT: per row, D loses `7 × factor(s)`; bystander C at 20 or `20 − s`.
/// DETECTS: sweep threshold misplaced, sweep damage not scaled by strength.
async fn sweep_strength_edge(b: &Backend, k: u64) {
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(B_POS, YAW_NEG_X, &[]),
        Some(p([2.5, 64.0, 1.5], YAW_NEG_X, &[])),
    )
    .await;
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(&f.a, vec![out::punch(), out::client_tick_end()]),
            S::Ticks(k),
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(2),
        ],
    )
    .await;
    let s = strength_scale(k as i32, sword_delay());
    assert_health(
        &f.d,
        20.0 - melee_damage(SWORD, s, false),
        &format!("target, s = {s}"),
    );
    if s > 0.9 {
        assert_health(f.c(), 20.0 - 1.0f32 * s, "swept bystander");
        assert_eq!(
            attack_sounds(&f.a.events_since(m)),
            vec!["entity.player.attack.sweep".to_string()]
        );
    } else {
        assert_health(f.c(), 20.0, "bystander of a non-sweep hit");
        assert_eq!(
            attack_sounds(&f.a.events_since(m)),
            vec!["entity.player.attack.weak".to_string()]
        );
    }
    f.a.assert_healthy();
}

/// VANILLA: `criticalAttack = fullStrengthAttack && canCriticalAttack`. A
///   Punch at t0, an upward move at t(k−1) (resets fall distance), and a
///   downward move plus the Attack in one gap at tk: falling, ticker `k`.
/// EXPECT: fist k = 4 (s = 0.9): no crit, 0.848, weak sound; fist k = 5:
///   crit 1.5, crit sound; diamond axe k = 17 (s = 0.875): no crit, weak;
///   k = 18 (s = 0.925): `9 × factor(s) × 1.5`, crit sound.
/// DETECTS: crits at s = 0.9, crits on uncharged hits, ×1.5 applied to the
///   unscaled damage.
async fn crit_strength_edge(b: &Backend, axe: bool, k: u64) {
    let w: Vec<(usize, &str, i32)> = if axe {
        vec![(HOTBAR0, "diamond_axe", 1)]
    } else {
        vec![]
    };
    let f = duo(b, &w).await;
    let (attr, delay) = if axe { (9.0, axe_delay()) } else { (1.0, 5.0) };
    let m = f.a.mark();
    let down = vec![
        out::move_pos_rot([0.5, 64.5, 0.5], YAW_POS_X, 0.0, false),
        out::attack(f.d.entity()),
        out::client_tick_end(),
    ];
    exact(
        b,
        vec![
            S::Send(&f.a, vec![out::punch(), out::client_tick_end()]),
            S::Ticks(k - 1),
            S::Send(&f.a, mv(&f.a, [0.5, 65.0, 0.5], YAW_POS_X, false)),
            S::Ticks(1),
            S::Send(&f.a, down),
            S::Ticks(2),
        ],
    )
    .await;
    let s = strength_scale(k as i32, delay);
    let crit = s > 0.9;
    assert_health(
        &f.d,
        20.0 - melee_damage(attr, s, crit),
        &format!("falling hit {k} ticks after a punch (s = {s})"),
    );
    let want = if crit {
        "entity.player.attack.crit"
    } else {
        "entity.player.attack.weak"
    };
    assert_eq!(attack_sounds(&f.a.events_since(m)), vec![want.to_string()]);
    f.a.assert_healthy();
}

dual_cases! {
    punch_and_attack_same_gap: punch_then_attack(0);
    punch_4_ticks_before_is_weak: punch_then_attack(4);
    punch_5_ticks_before_is_strong: punch_then_attack(5);
    select_sword_and_attack_same_gap_uses_old_attributes: switch_same_gap(true);
    select_dirt_and_attack_same_gap_uses_old_attributes: switch_same_gap(false);
    select_away_and_back_same_gap_keeps_charge: switch_away_and_back_same_gap();
    empty_slot_3_ticks_after_select: switch_to_empty(3);
    empty_slot_6_ticks_after_select: switch_to_empty(6);
    offhand_swap_to_dirt_resets_charge: offhand_swap(Swap::ToDirt);
    offhand_swap_identical_sword_keeps_charge: offhand_swap(Swap::Identical);
    offhand_swap_and_attack_same_gap: offhand_swap(Swap::SameGap);
    offhand_sword_gives_fist_damage: offhand_sword_is_ignored();
    weakness_fist_skips_attack: weakness(None, 0.0);
    weakness_wooden_sword_skips_attack: weakness(Some("wooden_sword"), 0.0);
    weakness_stone_sword_deals_one: weakness(Some("stone_sword"), 1.0);
    stick_4_ticks_after_punch: stick_after_punch();
    sword_10_ticks_no_sweep: sweep_strength_edge(10);
    sword_11_ticks_sweeps: sweep_strength_edge(11);
    fist_4_ticks_falling_no_crit: crit_strength_edge(false, 4);
    fist_5_ticks_falling_crit: crit_strength_edge(false, 5);
    axe_17_ticks_falling_no_crit: crit_strength_edge(true, 17);
    axe_18_ticks_falling_crit: crit_strength_edge(true, 18);
}
