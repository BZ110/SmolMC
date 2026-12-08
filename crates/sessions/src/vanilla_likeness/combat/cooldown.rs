//! Attack-strength boundaries and the damage-cooldown (invulnerability) window.
//!
//! VANILLA:
//! - `Player.getAttackStrengthScale(0.5F)` / `baseDamageScaleFactor`; the
//!   ticker is reset by `onAttack` (every `Player.attack`), by `handlePunch`
//!   (`resetAttackStrengthTicker`) and by `Player.tick` when the main-hand item
//!   changes to a different item (`!ItemStack.isSameItem` → reset, evaluated
//!   after `++attackStrengthTicker`). `fullStrengthAttack = scale > 0.9F`
//!   selects strong vs weak sound (`attackVisualEffects`).
//! - `LivingEntity.hurtServer`: if `damageCooldownTime > 10` the hit only
//!   applies when `damage > lastHurt`, and then only `damage - lastHurt`
//!   (`tookFullDamage = false`: no DamageEvent, knockback or hurt sound);
//!   otherwise `lastHurt = damage; damageCooldownTime = 20`. ServerPlayer
//!   decrements damageCooldownTime once per tick (`ServerPlayer.tick`).
//! - A rejected hit makes `hurtOrSimulate` return false → `Player.attack`
//!   plays PLAYER_ATTACK_NODAMAGE.
use super::formulas::*;
use super::*;

fn delay_of(speed_baseline: f32) -> f32 {
    strength_delay(attack_speed(speed_baseline))
}

/// VANILLA: `fullStrengthAttack = s > 0.9F`. Fist delay 5: 4 ticks after an
///   attack s = 4.5/5 = 0.9 exactly, which is NOT > 0.9.
/// EXPECT: weak attack sound (`entity.player.attack.weak`), no strong sound.
/// DETECTS: `>=` instead of `>` at the full-strength threshold.
#[tokio::test(start_paused = true)]
async fn fist_at_exactly_point_nine_is_weak() {
    let f = trio(None).await;
    f.a_hits_c_now();
    f.s.tick(4).await;
    let m = f.a.mark();
    f.a_hits_b_now();
    f.s.tick(2).await;
    let n = sound_names(&f.a.events_since(m));
    assert!(
        n.contains(&"entity.player.attack.weak".to_string())
            && !n.contains(&"entity.player.attack.strong".to_string()),
        "vanilla plays weak (s = 0.9 is not > 0.9); sounds: {n:?}"
    );
}

/// VANILLA: diamond axe (speed 1.0, delay 20): 17 ticks → s = 0.875 (weak),
///   18 ticks → s = 0.925 (strong; no sweep since axes are not swords).
/// EXPECT: weak sound after 17 ticks, strong after 18 (one test each).
/// DETECTS: wrong axe delay, threshold misplacement.
#[tokio::test(start_paused = true)]
async fn axe_17_ticks_weak_sound() {
    let f = trio(Some("diamond_axe")).await;
    f.a_hits_c_now();
    f.s.tick(17).await;
    let m = f.a.mark();
    f.a_hits_b_now();
    f.s.tick(2).await;
    let n = sound_names(&f.a.events_since(m));
    assert!(
        n.contains(&"entity.player.attack.weak".to_string()),
        "s = 17.5/20 = 0.875 → weak; sounds: {n:?}"
    );
    assert_health(
        &f.b,
        20.0 - melee_damage(9.0, strength_scale(17, delay_of(-3.0)), false),
        "axe after 17 ticks",
    );
}
#[tokio::test(start_paused = true)]
async fn axe_18_ticks_strong_sound() {
    let f = trio(Some("diamond_axe")).await;
    f.a_hits_c_now();
    f.s.tick(18).await;
    let m = f.a.mark();
    f.a_hits_b_now();
    f.s.tick(2).await;
    let n = sound_names(&f.a.events_since(m));
    assert!(
        n.contains(&"entity.player.attack.strong".to_string())
            && !n.contains(&"entity.player.attack.weak".to_string()),
        "s = 18.5/20 = 0.925 → strong; sounds: {n:?}"
    );
    assert_health(
        &f.b,
        20.0 - melee_damage(9.0, strength_scale(18, delay_of(-3.0)), false),
        "axe after 18 ticks",
    );
}

/// VANILLA: diamond sword delay (float)(20 / 1.5999999046325684) = 12.500001:
///   a hit 12 ticks after a previous attack is s = 12.5 / 12.500001 < 1, so
///   damage is very slightly below 7; 13 ticks → s clamps to 1.0 → 7.
/// EXPECT: exact float health for both (one test each).
/// DETECTS: rounding the delay to 12.5 or to whole ticks.
#[tokio::test(start_paused = true)]
async fn sword_12_ticks_not_quite_full() {
    let f = trio(Some("diamond_sword")).await;
    f.a_hits_c_now();
    f.s.tick(12).await;
    f.a_hits_b_now();
    f.s.tick(2).await;
    assert_health(
        &f.b,
        20.0 - melee_damage(7.0, strength_scale(12, delay_of(-2.4)), false),
        "sword after 12 ticks",
    );
}
#[tokio::test(start_paused = true)]
async fn sword_13_ticks_full() {
    let f = trio(Some("diamond_sword")).await;
    f.a_hits_c_now();
    f.s.tick(13).await;
    f.a_hits_b_now();
    f.s.tick(2).await;
    assert_health(&f.b, 13.0, "sword after 13 ticks");
}

/// VANILLA: `handlePunch` → `resetAttackStrengthTicker()` (a swing at air).
///   An attack 2 ticks after a Punch with a diamond sword:
///   s = 2.5 / 12.500001.
/// EXPECT: exact reduced damage on B.
/// DETECTS: punches (missed swings) not resetting the attack charge.
#[tokio::test(start_paused = true)]
async fn punch_resets_charge() {
    let f = duel(Some("diamond_sword"), &[]).await;
    f.a.send(out::punch());
    f.s.tick(2).await;
    f.a_hits(f.b.entity()).await;
    assert_health(
        &f.b,
        20.0 - melee_damage(7.0, strength_scale(2, delay_of(-2.4)), false),
        "attack 2 ticks after a punch",
    );
}

/// VANILLA: `Player.tick`: `++attackStrengthTicker` then, if the main-hand
///   item changed to a different item, `resetAttackStrengthTicker()`. After
///   selecting a diamond sword (SetCarriedItem) and attacking 3 ticks later,
///   the ticker is 2 (reset on the first tick, +1 on the next two).
/// EXPECT: damage = 7 * factor(2.5 / 12.500001).
/// DETECTS: no reset on item switch, reset applied before the increment
///   (ticker 3), charge carried over from the previous item.
#[tokio::test(start_paused = true)]
async fn switching_item_resets_charge() {
    let f = fight_with(
        Spec::survival(),
        at(
            A_POS,
            YAW_POS_X,
            &[(HOTBAR0, "dirt", 1), (37, "diamond_sword", 1)],
        ),
        at(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    f.a.send(out::set_carried_item(1));
    f.s.tick(3).await;
    f.a_hits(f.b.entity()).await;
    assert_health(
        &f.b,
        20.0 - melee_damage(7.0, strength_scale(2, delay_of(-2.4)), false),
        "attack 3 ticks after selecting the sword",
    );
}

/// VANILLA: a second equal hit 9 ticks after the first: damageCooldownTime
///   = 20 - 9 = 11 > 10 and 1.0 <= lastHurt 1.0 → rejected.
/// EXPECT: B stays at 19 and A hears `entity.player.attack.nodamage`.
/// DETECTS: invulnerability window too short, no NODAMAGE feedback.
#[tokio::test(start_paused = true)]
async fn equal_hit_inside_window_rejected() {
    let f = duel(None, &[]).await;
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(9).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 19.0, "second punch 9 ticks later");
    let n = sound_names(&f.a.events_since(m));
    assert!(
        n.contains(&"entity.player.attack.nodamage".to_string()),
        "rejected hit plays nodamage; sounds: {n:?}"
    );
}

/// VANILLA: 10 ticks after the first hit damageCooldownTime = 10, not > 10,
///   so the hit applies in full.
/// EXPECT: B at 18 after two punches 10 ticks apart.
/// DETECTS: window of 20 ticks / 11 ticks instead of 10.
#[tokio::test(start_paused = true)]
async fn equal_hit_after_window_applies() {
    let f = duel(None, &[]).await;
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(10).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 18.0, "second punch 10 ticks later");
}

/// Attacker C stands on the far side of B for window tests with two attackers.
async fn sandwich(c_weapon: Option<&str>, a_weapon: Option<&str>) -> Fight {
    let aw: Vec<(usize, &str, i32)> = a_weapon.map(|w| vec![(HOTBAR0, w, 1)]).unwrap_or_default();
    let cw: Vec<(usize, &str, i32)> = c_weapon.map(|w| vec![(HOTBAR0, w, 1)]).unwrap_or_default();
    fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &aw),
        at(B_POS, YAW_NEG_X, &[]),
        Some(at([4.5, 64.0, 0.5], YAW_NEG_X, &cw)),
    )
    .await
}

/// VANILLA: punch (1.0) then, 5 ticks later, a 7.0 sword hit from another
///   player: cooldown 15 > 10, 7 > lastHurt 1 → `actuallyHurt(7 - 1)`.
/// EXPECT: B at 20 - 1 - 6 = 13.
/// DETECTS: higher hit rejected, or applied in full (B 12).
#[tokio::test(start_paused = true)]
async fn higher_hit_inside_window_applies_difference() {
    let f = sandwich(Some("diamond_sword"), None).await;
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(5).await;
    f.c().send(out::attack(f.b.entity()));
    f.s.tick(2).await;
    assert_health(&f.b, 13.0, "punch then sword 5 ticks later");
}

/// VANILLA: the difference hit has `tookFullDamage = false`: no
///   `broadcastDamageEvent`, no `markHurt`, no default knockback, no hurt sound.
/// EXPECT: no DamageEvent and no SetEntityMotion for B after the second hit.
/// DETECTS: full hit feedback on partial (difference) damage.
#[tokio::test(start_paused = true)]
async fn difference_hit_has_no_damage_event_or_knockback() {
    let f = sandwich(Some("diamond_sword"), None).await;
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(5).await;
    let m = f.b.mark();
    f.c().send(out::attack(f.b.entity()));
    f.s.tick(2).await;
    let ev = f.b.events_since(m);
    assert!(
        damage_events(&ev, f.b.entity()).is_empty(),
        "no DamageEvent for a difference hit:\n{}",
        quiet(&ev)
    );
    assert!(
        motions(&ev, f.b.entity()).is_empty(),
        "no knockback for a difference hit:\n{}",
        quiet(&ev)
    );
}

/// VANILLA: a difference hit does not restart the window
///   (damageCooldownTime only set to 20 on a full hit). Punch at t0, sword at
///   t5 (difference 6), punch at t10: cooldown 10 → full hit 1.0.
/// EXPECT: B at 12.
/// DETECTS: window restarted by the partial hit.
#[tokio::test(start_paused = true)]
async fn difference_hit_does_not_restart_window() {
    let f = sandwich(Some("diamond_sword"), None).await;
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(5).await;
    f.c().send(out::attack(f.b.entity()));
    f.s.tick(5).await;
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(2).await;
    assert_health(&f.b, 12.0, "punch t0, sword t5, punch t10");
}

/// VANILLA: sword (7) then punch 5 ticks later: 1.0 <= lastHurt 7 → rejected.
/// EXPECT: B stays at 13; the punching player hears nodamage.
/// DETECTS: lower hits inside the window dealing damage.
#[tokio::test(start_paused = true)]
async fn lower_hit_inside_window_rejected() {
    let f = sandwich(Some("diamond_sword"), None).await;
    f.c().send(out::attack(f.b.entity()));
    f.s.tick(5).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 13.0, "sword then punch 5 ticks later");
    assert!(
        has_sound(&f.a.events_since(m), "entity.player.attack.nodamage"),
        "nodamage expected"
    );
}

/// VANILLA: two players hit B with diamond swords in the same tick: the
///   first sets lastHurt 7 / cooldown 20; the second (7 <= 7) is rejected.
/// EXPECT: B at 13, not 6.
/// DETECTS: simultaneous hits both applying, races in damage accounting.
#[tokio::test(start_paused = true)]
async fn simultaneous_equal_hits_apply_once() {
    let f = sandwich(Some("diamond_sword"), Some("diamond_sword")).await;
    f.a.send(out::attack(f.b.entity()));
    f.c().send(out::attack(f.b.entity()));
    f.s.tick(2).await;
    assert_health(&f.b, 13.0, "two simultaneous sword hits");
}

/// VANILLA: after a difference hit `lastHurt = 7`. Punch t0 (A), sword t5
///   (C, difference 6), C again at t9: C's ticker is 4, damage
///   7 * factor(4.5 / 12.500001) ≈ 2.13 <= lastHurt 7 → rejected. (Had
///   lastHurt stayed at 1, 1.13 would have been applied.)
/// EXPECT: B stays at 13.
/// DETECTS: lastHurt not updated by the difference hit.
#[tokio::test(start_paused = true)]
async fn difference_hit_updates_last_hurt() {
    let f = sandwich(Some("diamond_sword"), None).await;
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(5).await;
    f.c().send(out::attack(f.b.entity()));
    f.s.tick(4).await;
    f.c().send(out::attack(f.b.entity()));
    f.s.tick(2).await;
    assert_health(&f.b, 13.0, "punch t0, sword t5, weaker sword t9");
}

/// VANILLA: a punch 1 tick after a full-strength punch on the same target:
///   cooldown 19 > 10; damage 1.0 * factor(1.5/5) = 0.272 <= 1 → rejected.
/// EXPECT: B stays at 19.
/// DETECTS: spam-clicking bypassing the window.
#[tokio::test(start_paused = true)]
async fn rapid_second_hit_rejected() {
    let f = duel(None, &[]).await;
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(1).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 19.0, "two punches one tick apart");
}
