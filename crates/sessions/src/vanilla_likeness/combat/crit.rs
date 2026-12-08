//! Critical hits.
//!
//! VANILLA: `Player.canCriticalAttack`:
//! `fallDistance > 0 && !onGround() && !onClimbable() && !isInWater() &&
//!  !isMobilityRestricted() /* BLINDNESS */ && !isPassenger() &&
//!  target instanceof LivingEntity && !isSprinting()`, and only when
//! `fullStrengthAttack` (s > 0.9). Then `baseDamage *= 1.5F`;
//! `attackVisualEffects` plays PLAYER_ATTACK_CRIT (no strong/weak sound) and
//! `ServerPlayer.crit` sends `ClientboundAnimatePacket(target, 1)` to players
//! tracking the attacker and to the attacker.
//! Fall distance on the server: `ServerGamePacketListenerImpl.handlePlayerPositionChange`
//! → `doCheckFallDamage` → `Entity.checkFallDamage`: `fallDistance -= dy` for
//! downward moves out of water, reset when the client reports on-ground;
//! `resetFallDistance` on any upward move.
use super::formulas::*;
use super::*;

/// A jumps: up 1 block (fall distance reset), then down 0.5 (fall distance
/// 0.5), both reported not on ground, one position packet per tick.
pub async fn jump_and_fall(f: &Fight) {
    place(&f.a, [0.5, 65.0, 0.5], YAW_POS_X, false);
    f.s.tick(1).await;
    place(&f.a, [0.5, 64.5, 0.5], YAW_POS_X, false);
    f.s.tick(1).await;
}

macro_rules! crit_damage {
    ($($n:ident: $item:expr, $attr:expr;)*) => {$(
        /// VANILLA: falling, full-strength attack → `baseDamage *= 1.5F`.
        /// EXPECT: victim health 20 - 1.5 × attack damage.
        /// DETECTS: missing crits, wrong multiplier, crit on the wrong weapons.
        #[tokio::test(start_paused = true)]
        async fn $n() {
            let f = duel($item, &[]).await;
            jump_and_fall(&f).await;
            f.a_hits(f.b.entity()).await;
            assert_health(&f.b, 20.0 - melee_damage($attr, 1.0, true), "critical hit");
            f.a.assert_healthy();
        }
    )*};
}
crit_damage! {
    crit_fist: None, 1.0;
    crit_wooden_sword: Some("wooden_sword"), 4.0;
    crit_diamond_sword: Some("diamond_sword"), 7.0;
    crit_netherite_axe: Some("netherite_axe"), 10.0;
    crit_trident: Some("trident"), 9.0;
    crit_mace_below_smash_threshold: Some("mace"), 6.0;
}

/// VANILLA: `attackVisualEffects(criticalAttack = true)`: PLAYER_ATTACK_CRIT
///   only (the strong/weak branch requires !crit; a crit is never a sweep).
/// EXPECT: A hears `entity.player.attack.crit` and neither strong, weak nor sweep.
/// DETECTS: crit sound missing, extra strong/sweep sounds on a crit.
#[tokio::test(start_paused = true)]
async fn crit_plays_only_crit_attack_sound() {
    let f = duel(Some("diamond_sword"), &[]).await;
    jump_and_fall(&f).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    let n: Vec<String> = sound_names(&f.a.events_since(m))
        .into_iter()
        .filter(|n| n.starts_with("entity.player.attack"))
        .collect();
    assert_eq!(n, ["entity.player.attack.crit"], "attack sounds on a crit");
}

/// VANILLA: `ServerPlayer.crit(target)` →
///   `sendToTrackingPlayersAndSelf(attacker, new ClientboundAnimatePacket(target, 1))`.
/// EXPECT: A receives Animate(B, 1) and B (tracking A) receives Animate(B, 1).
/// DETECTS: crit particles missing for the attacker or observers, animation
///   on the wrong entity.
#[tokio::test(start_paused = true)]
async fn crit_sends_critical_hit_animation() {
    let f = duel(Some("diamond_sword"), &[]).await;
    jump_and_fall(&f).await;
    let (ma, mb) = (f.a.mark(), f.b.mark());
    f.a_hits(f.b.entity()).await;
    let bid = f.b.entity();
    for (who, ev) in [("A", f.a.events_since(ma)), ("B", f.b.events_since(mb))] {
        let anim: Vec<_> = ev
            .iter()
            .filter_map(|e| match e.pkt {
                Cb::Animate { id, action } => Some((id, action)),
                _ => None,
            })
            .collect();
        assert!(
            anim.contains(&(bid, 1)),
            "{who} must receive Animate(B, CRITICAL_HIT=1); got {anim:?}"
        );
    }
}

/// VANILLA: an upward move calls `resetFallDistance`; attacking while still
///   rising has fallDistance 0 → no crit.
/// EXPECT: plain 7.0 damage (B at 13).
/// DETECTS: crits granted for merely being airborne.
#[tokio::test(start_paused = true)]
async fn no_crit_while_rising() {
    let f = duel(Some("diamond_sword"), &[]).await;
    place(&f.a, [0.5, 65.0, 0.5], YAW_POS_X, false);
    f.s.tick(1).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 13.0, "attack while rising");
}

/// VANILLA: `checkFallDamage(dy, onGround = true)` resets fallDistance, and
///   `onGround()` is true → no crit even after a downward move.
/// EXPECT: B at 13.
/// DETECTS: crit computed from vertical motion alone.
#[tokio::test(start_paused = true)]
async fn no_crit_when_client_reports_on_ground() {
    let f = duel(Some("diamond_sword"), &[]).await;
    place(&f.a, [0.5, 65.0, 0.5], YAW_POS_X, false);
    f.s.tick(1).await;
    place(&f.a, [0.5, 64.5, 0.5], YAW_POS_X, true);
    f.s.tick(1).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 13.0, "falling but on-ground flag set");
}

/// VANILLA: `!this.isSprinting()` in canCriticalAttack; a sprinting
///   full-strength hit is a knockback attack instead.
/// EXPECT: B at 13 and A hears `entity.player.attack.knockback`, not crit.
/// DETECTS: sprint-crits (not possible in vanilla).
#[tokio::test(start_paused = true)]
async fn no_crit_while_sprinting() {
    let f = duel(Some("diamond_sword"), &[]).await;
    f.a.send(out::player_command(f.a.entity(), out::START_SPRINTING, 0));
    f.s.tick(1).await;
    jump_and_fall(&f).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 13.0, "sprinting falling hit");
    let n = sound_names(&f.a.events_since(m));
    assert!(
        n.contains(&"entity.player.attack.knockback".to_string())
            && !n.contains(&"entity.player.attack.crit".to_string()),
        "sounds: {n:?}"
    );
}

/// VANILLA: `isMobilityRestricted()` = `hasEffect(MobEffects.BLINDNESS)`.
/// EXPECT: blinded falling attacker deals 7 (B at 13).
/// DETECTS: blindness ignored for crits.
#[tokio::test(start_paused = true)]
async fn no_crit_while_blind() {
    let f = duel(Some("diamond_sword"), &[]).await;
    f.s.fixture_effect(&f.a, "blindness", 0, 400).await;
    f.s.tick(1).await;
    jump_and_fall(&f).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 13.0, "blind falling hit");
}

/// VANILLA: `!isInWater()`; in water `checkFallDamage` also does not grow
///   fallDistance.
/// EXPECT: falling through a water block deals 7 (B at 13).
/// DETECTS: crits in water.
#[tokio::test(start_paused = true)]
async fn no_crit_in_water() {
    let f = duel(Some("diamond_sword"), &[]).await;
    f.s.fixture_block([0, 64, 0], "water", &[]).await;
    f.s.fixture_block([0, 65, 0], "water", &[]).await;
    f.s.tick(1).await;
    jump_and_fall(&f).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 13.0, "falling hit inside water");
}

/// VANILLA: `!onClimbable()` (`BlockTags.CLIMBABLE` contains ladder).
/// EXPECT: falling on a ladder deals 7 (B at 13).
/// DETECTS: crits while climbing.
#[tokio::test(start_paused = true)]
async fn no_crit_on_ladder() {
    let f = duel(Some("diamond_sword"), &[]).await;
    f.s.fixture_block([0, 64, 0], "ladder", &[("facing", "east")])
        .await;
    f.s.fixture_block([0, 65, 0], "ladder", &[("facing", "east")])
        .await;
    f.s.tick(1).await;
    jump_and_fall(&f).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 13.0, "falling hit on a ladder");
}

/// VANILLA: `criticalAttack = fullStrengthAttack && canCriticalAttack(...)`:
///   2 ticks after another attack (s = 2.5/12.500001 ≤ 0.9) no crit.
/// EXPECT: B loses 7 × factor(s), without ×1.5.
/// DETECTS: crits on uncharged hits.
#[tokio::test(start_paused = true)]
async fn no_crit_when_not_charged() {
    let f = trio(Some("diamond_sword")).await;
    f.a_hits_c_now();
    jump_and_fall(&f).await;
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(2).await;
    let s = strength_scale(2, strength_delay(attack_speed(-2.4)));
    assert_health(
        &f.b,
        20.0 - melee_damage(7.0, s, false),
        "uncharged falling hit",
    );
}

/// VANILLA: 12 ticks after another attack s = 12.5/12.500001 > 0.9 → crit
///   with the scaled base: 7 × factor(s) × 1.5.
/// EXPECT: exact float health.
/// DETECTS: crit computed on unscaled damage, or ×1.5 applied before scaling.
#[tokio::test(start_paused = true)]
async fn crit_multiplies_scaled_damage() {
    let f = trio(Some("diamond_sword")).await;
    f.a_hits_c_now();
    f.s.tick(10).await;
    jump_and_fall(&f).await;
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(2).await;
    let s = strength_scale(12, strength_delay(attack_speed(-2.4)));
    assert_health(
        &f.b,
        20.0 - melee_damage(7.0, s, true),
        "crit at s just below 1",
    );
}
