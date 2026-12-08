//! Melee-core edges of the damage-cooldown window for players and mobs
//! (Awaiting independent validation).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/LivingEntity.java` `hurtServer`: `if ((float)
//!   damageCooldownTime > 10.0F && !BYPASSES_COOLDOWN) { if (damage <=
//!   lastHurt) return false; actuallyHurt(damage − lastHurt); lastHurt =
//!   damage; tookFullDamage = false; } else { lastHurt = damage;
//!   damageCooldownTime = 20; actuallyHurt(damage); }`. Only a full hit
//!   broadcasts the DamageEvent (`broadcastDamageEvent`), marks the victim hurt
//!   and deals default knockback.
//! - Decrement once per tick: `server/level/ServerPlayer.java` `tick` for
//!   players; `LivingEntity.baseTick` (`!(this instanceof ServerPlayer)`) for
//!   mobs.
//! - `world/entity/player/Player.java` `attack`: a hit that returns true
//!   still runs `attackVisualEffects` (crit sound and `ServerPlayer.crit` →
//!   `ClientboundAnimatePacket(target, 1)`) even when it was a difference hit.
//! PATH: handleAttack → Player.attack → hurtOrSimulate → (ServerPlayer.)hurtServer
//!   → LivingEntity.hurtServer.
use super::edge_melee_support::*;
use super::formulas::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const C_FAR: [f64; 3] = [4.5, 64.0, 0.5];

/// A (fist) and C (diamond sword, behind D) both reach D.
async fn sandwich(b: &Backend) -> Arena {
    arena(
        b,
        p(A_POS, YAW_POS_X, &[]),
        p(B_POS, YAW_NEG_X, &[]),
        Some(p(C_FAR, YAW_NEG_X, &[(HOTBAR0, "diamond_sword", 1)])),
    )
    .await
}

/// VANILLA: a 1.0 punch at t0 sets cooldown 20. C's 7.0 sword hit at t9
///   sees cooldown 11 (> 10): difference 6, no DamageEvent; at t10 cooldown
///   10 (not > 10): a full 7.0 hit with a DamageEvent.
/// EXPECT: t9 → D at 13, no DamageEvent for C's hit; t10 → D at 12, one.
/// DETECTS: window boundary off by one for a higher hit, full feedback on a
///   difference hit, difference applied after the window ended.
async fn higher_hit_at(b: &Backend, k: u64) {
    let f = sandwich(b).await;
    super::pvp_support::begin_exact(b).await;
    super::pvp_support::send_exact(b, &f.a, atk(f.d.entity())).await;
    super::pvp_support::ticks_exact(b, k).await;
    let m = f.d.mark();
    super::pvp_support::send_exact(b, f.c(), atk(f.d.entity())).await;
    super::pvp_support::ticks_exact(b, 2).await;
    super::pvp_support::settle_exact(b).await;
    super::pvp_support::end_exact(b).await;
    let ev = f.d.events_since(m);
    let n = damage_events(&ev, f.d.entity()).len();
    if k <= 9 {
        assert_health(
            &f.d,
            13.0,
            &format!("punch, sword {k} ticks later: difference 6"),
        );
        assert_eq!(n, 0, "difference hit sends no DamageEvent:\n{}", quiet(&ev));
    } else {
        assert_health(
            &f.d,
            12.0,
            &format!("punch, sword {k} ticks later: full hit"),
        );
        assert_eq!(n, 1, "full hit sends one DamageEvent:\n{}", quiet(&ev));
    }
    f.d.assert_healthy();
}

/// VANILLA: a full punch (1.0) at t0; at t5 the fist is fully charged again
///   and A falls: crit 1.5 > lastHurt 1.0 inside the window (cooldown 15) →
///   `actuallyHurt(0.5)`. The hit returned true, so A still hears the crit
///   sound and A and D receive Animate(D, CRITICAL_HIT); D gets no second
///   DamageEvent.
/// EXPECT: D at 18.5; second window: no DamageEvent for D, attack sounds
///   exactly `[crit]`, Animate(D, 1) at A.
/// DETECTS: half-point differences rounded away, crit feedback suppressed on
///   difference hits, DamageEvent sent for them.
async fn half_point_difference(b: &Backend) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    let (ma, md) = (f.a.mark(), f.d.mark());
    let down = vec![
        out::move_pos_rot([0.5, 64.5, 0.5], YAW_POS_X, 0.0, false),
        out::attack(f.d.entity()),
        out::client_tick_end(),
    ];
    exact(
        b,
        vec![
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(4),
            S::Send(&f.a, mv(&f.a, [0.5, 65.0, 0.5], YAW_POS_X, false)),
            S::Ticks(1),
            S::Send(&f.a, down),
            S::Ticks(2),
        ],
    )
    .await;
    assert_health(&f.d, 18.5, "punch then crit punch 5 ticks later");
    let (ae, de) = (f.a.events_since(ma), f.d.events_since(md));
    assert_eq!(
        damage_events(&de, f.d.entity()).len(),
        1,
        "only the first (full) hit sends a DamageEvent:\n{}",
        quiet(&de)
    );
    let snd = attack_sounds(&ae);
    assert_eq!(
        snd.last().map(String::as_str),
        Some("entity.player.attack.crit"),
        "difference crit still plays the crit sound: {snd:?}"
    );
    assert_eq!(snd.len(), 2, "strong (first hit) then crit: {snd:?}");
    let did = f.d.entity();
    let anim = ae
        .iter()
        .filter(|e| matches!(e.pkt, Cb::Animate { id, action: 1 } if id == did))
        .count();
    assert_eq!(
        anim,
        1,
        "Animate(D, CRITICAL_HIT) for the difference crit:\n{}",
        quiet(&ae)
    );
    f.a.assert_healthy();
}

/// VANILLA: a full hit restarts the window (`damageCooldownTime = 20`).
///   Punches at t0 and t10 (both full), then a third punch `k` ticks after the
///   second: k = 9 → cooldown 11 → rejected (NODAMAGE); k = 10 → full.
/// EXPECT: k = 9 → D at 18 and A hears nodamage; k = 10 → D at 17.
/// DETECTS: window not restarted by the second full hit, window measured
///   from the first hit only.
async fn restarted_window(b: &Backend, k: u64) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    let begin_mark = f.a.mark();
    exact(
        b,
        vec![
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(10),
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(k),
            S::Send(&f.a, atk(f.d.entity())),
            S::Ticks(2),
        ],
    )
    .await;
    let snd = attack_sounds(&f.a.events_since(begin_mark));
    if k <= 9 {
        assert_health(&f.d, 18.0, "third punch inside the restarted window");
        assert_eq!(
            snd.last().map(String::as_str),
            Some("entity.player.attack.nodamage"),
            "rejected third punch: {snd:?}"
        );
    } else {
        assert_health(&f.d, 17.0, "third punch after the restarted window");
        assert_eq!(
            snd.last().map(String::as_str),
            Some("entity.player.attack.strong"),
            "{snd:?}"
        );
    }
    f.a.assert_healthy();
}

const MOB_POS: [f64; 3] = [2.5, 64.0, 0.5];
/// A alone with a summoned sheep in front (D stands far behind A).
async fn shepherd(b: &Backend, a_items: &[(usize, &str, i32)]) -> (Arena, i32) {
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, a_items),
        p([-4.5, 64.0, 0.5], YAW_POS_X, &[]),
        None,
    )
    .await;
    let sheep = b.summon_mob(&f.a, "sheep", MOB_POS).await;
    b.tick_bulk(1).await;
    assert_eq!(
        tracked_health(&f.a, sheep).unwrap_or(8.0),
        8.0,
        "PRECONDITION: sheep at full health"
    );
    // Mob timers only run while entities tick (stock `tick freeze` stops them).
    unfreeze(b).await;
    (f, sheep)
}

/// VANILLA: mobs decrement `damageCooldownTime` in `LivingEntity.baseTick`.
///   Punch at t0 (sheep 8 → 7), equal punch at t9: cooldown 11 → rejected.
/// EXPECT: sheep health metadata 7.0; A hears nodamage.
/// DETECTS: a shorter mob window than vanilla's (the 10-tick boundary is
///   covered by `mobs::mob_window_ends_after_ten_ticks`).
async fn mob_equal_at_9(b: &Backend) {
    let (f, sheep) = shepherd(b, &[]).await;
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(&f.a, atk(sheep)),
            S::Ticks(9),
            S::Send(&f.a, atk(sheep)),
            S::Ticks(2),
        ],
    )
    .await;
    b.freeze().await;
    b.tick_bulk(1).await;
    assert_eq!(
        tracked_health(&f.a, sheep),
        Some(7.0),
        "sheep after punches 9 ticks apart:\n{}",
        tail(&f.a, 20)
    );
    assert_eq!(
        attack_sounds(&f.a.events_since(m))
            .last()
            .map(String::as_str),
        Some("entity.player.attack.nodamage")
    );
}

/// VANILLA: punch (1.0) then a crit punch (1.5) 5 ticks later on a sheep:
///   difference 0.5, no DamageEvent for the second hit.
/// EXPECT: sheep 6.5; exactly one DamageEvent for the sheep at A.
/// DETECTS: mob windows without the difference rule.
async fn mob_half_point(b: &Backend) {
    let (f, sheep) = shepherd(b, &[]).await;
    let m = f.a.mark();
    let down = vec![
        out::move_pos_rot([0.5, 64.5, 0.5], YAW_POS_X, 0.0, false),
        out::attack(sheep),
        out::client_tick_end(),
    ];
    exact(
        b,
        vec![
            S::Send(&f.a, atk(sheep)),
            S::Ticks(4),
            S::Send(&f.a, mv(&f.a, [0.5, 65.0, 0.5], YAW_POS_X, false)),
            S::Ticks(1),
            S::Send(&f.a, down),
            S::Ticks(2),
        ],
    )
    .await;
    b.freeze().await;
    b.tick_bulk(1).await;
    assert_eq!(
        tracked_health(&f.a, sheep),
        Some(6.5),
        "sheep after punch + crit punch:\n{}",
        tail(&f.a, 20)
    );
    assert_eq!(
        damage_events(&f.a.events_since(m), sheep).len(),
        1,
        "only the full hit sends a DamageEvent"
    );
}

/// VANILLA: diamond sword 7.0 at t0 (sheep 8 → 1); the same sword 5 ticks
///   later is uncharged: `7 × factor(5.5 / 12.500001)` ≈ 2.48 ≤ lastHurt 7 →
///   rejected, NODAMAGE.
/// EXPECT: sheep stays at 1.0; the last attack sound is nodamage.
/// DETECTS: lower hits on mobs dealing damage inside the window.
async fn mob_lower_rejected(b: &Backend) {
    let (f, sheep) = shepherd(b, &[(HOTBAR0, "diamond_sword", 1)]).await;
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(&f.a, atk(sheep)),
            S::Ticks(5),
            S::Send(&f.a, atk(sheep)),
            S::Ticks(2),
        ],
    )
    .await;
    b.freeze().await;
    b.tick_bulk(1).await;
    let second = melee_damage(
        7.0,
        strength_scale(5, strength_delay(attack_speed(-2.4))),
        false,
    );
    assert!(
        second <= 7.0,
        "PRECONDITION: second hit {second} is not higher"
    );
    assert_eq!(
        tracked_health(&f.a, sheep),
        Some(1.0),
        "sheep after sword then weak sword:\n{}",
        tail(&f.a, 20)
    );
    assert_eq!(
        attack_sounds(&f.a.events_since(m))
            .last()
            .map(String::as_str),
        Some("entity.player.attack.nodamage")
    );
}

dual_cases! {
    higher_hit_9_ticks_is_difference: higher_hit_at(9);
    higher_hit_10_ticks_is_full: higher_hit_at(10);
    crit_half_point_difference_keeps_crit_feedback: half_point_difference();
    restarted_window_rejects_at_9: restarted_window(9);
    restarted_window_accepts_at_10: restarted_window(10);
    mob_equal_hit_9_ticks_rejected: mob_equal_at_9();
    mob_crit_half_point_difference: mob_half_point();
    mob_weaker_sword_hit_rejected: mob_lower_rejected();
}
