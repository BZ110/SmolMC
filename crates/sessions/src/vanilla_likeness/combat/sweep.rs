//! Sweep attacks.
//!
//! VANILLA: `Player.isSweepAttack`: full strength && !crit && !knockback
//! (sprint) attack && `onGround()` && last known horizontal movement² <
//! (getSpeed() · 2.5)² (= 0.25² for walk speed 0.1) && main hand `is(ItemTags.SWORDS)`.
//! `Player.doSweepAttack`: PLAYER_ATTACK_SWEEP at the attacker; for every
//! LivingEntity in `target.getBoundingBox().inflate(1.0, 0.25, 1.0)` other than
//! the attacker and target, not allied, `distanceToSqr(attacker) < 9`:
//! `hurtServer(source, (1 + SWEEPING_DAMAGE_RATIO·base) · strength)` (ratio 0
//! without Sweeping Edge) and knockback 0.4 along the attacker's facing; then
//! `sendParticles(SWEEP_ATTACK, x - sin(yaw), getY(0.5), z + cos(yaw), 0,
//! -sin(yaw), 0, cos(yaw), 0)`. A sweep replaces the strong/weak sound
//! (`attackVisualEffects`: `!crit && !sweep && !stab`).
use super::crit::jump_and_fall;
use super::formulas::*;
use super::*;

/// Bystander next to B: B's box inflated reaches z 1.8; C's box z [1.2, 1.8];
/// distance² to A = 4 + 1 = 5 < 9.
const NEAR: [f64; 3] = [2.5, 64.0, 1.5];

async fn sweep_fight(weapon: &str, c_pos: [f64; 3]) -> Fight {
    let w = [(HOTBAR0, weapon, 1)];
    fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &w),
        at(B_POS, YAW_NEG_X, &[]),
        Some(at(c_pos, YAW_NEG_X, &[])),
    )
    .await
}

/// VANILLA: sweep damage 1.0 × strength 1.0 to a bystander.
/// EXPECT: C at 19.0, B at 13.0 (diamond sword).
/// DETECTS: missing sweep, sweep dealing full weapon damage.
#[tokio::test(start_paused = true)]
async fn sweep_damages_bystander_one_point() {
    let f = sweep_fight("diamond_sword", NEAR).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 13.0, "primary target");
    assert_health(f.c(), 19.0, "sweep bystander");
}

/// VANILLA: `doSweepAttack` plays PLAYER_ATTACK_SWEEP (PLAYERS, 1, 1, at A);
///   no strong sound for a sweep.
/// EXPECT: A hears sweep with those parameters and no strong/weak sound.
/// DETECTS: both sweep and strong sounds, wrong sound position/source.
#[tokio::test(start_paused = true)]
async fn sweep_sound_replaces_strong_sound() {
    let f = sweep_fight("diamond_sword", NEAR).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    let s = sounds(&f.a.events_since(m));
    let attack: Vec<_> = s
        .iter()
        .filter(|s| s.name.starts_with("entity.player.attack"))
        .map(|s| (s.name.clone(), s.source, s.pos, s.volume, s.pitch))
        .collect();
    assert_eq!(
        attack,
        vec![(
            "entity.player.attack.sweep".to_string(),
            SRC_PLAYERS,
            sound_pos(A_POS),
            1.0,
            1.0
        )],
        "attack sounds of a sweep"
    );
}

/// VANILLA: the sweep sound and particle play whenever the attack qualifies,
///   even with no bystander.
/// EXPECT: A hears the sweep sound in a plain duel with a sword.
/// DETECTS: sweep effects only when a bystander exists.
#[tokio::test(start_paused = true)]
async fn sweep_effects_without_bystander() {
    let f = duel(Some("iron_sword"), &[]).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    assert!(
        has_sound(&f.a.events_since(m), "entity.player.attack.sweep"),
        "sweep sound expected; sounds {:?}",
        sound_names(&f.a.events_since(m))
    );
}

/// VANILLA: SWEEP_ATTACK particle: position (x - sin(yaw), y + 1.8F·0.5,
///   z + cos(yaw)), distance (-sin, 0, cos) as floats, speed 0 on all axes,
///   count 0, overrideLimiter/alwaysShow false (`sendParticles` 10-arg form).
/// EXPECT: exactly that particle packet at A.
/// DETECTS: wrong particle placement, count, or offsets.
#[tokio::test(start_paused = true)]
async fn sweep_particle_packet() {
    let f = duel(Some("diamond_sword"), &[]).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    let r = yaw_rad(YAW_POS_X);
    let dx = -f64::from(mth_sin(r));
    let dz = f64::from(mth_cos(r));
    let want_pos = [
        A_POS[0] + dx,
        A_POS[1] + f64::from(1.8f32) * 0.5,
        A_POS[2] + dz,
    ];
    let got: Vec<_> =
        f.a.events_since(m)
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::Particles {
                    particle,
                    long_distance,
                    always,
                    pos,
                    dist,
                    speed,
                    count,
                    ..
                } if particle.name() == "sweep_attack" => {
                    Some((*long_distance, *always, *pos, *dist, *speed, *count))
                }
                _ => None,
            })
            .collect();
    assert_eq!(
        got,
        vec![(
            false,
            false,
            want_pos,
            [dx as f32, 0.0, dz as f32],
            [0.0; 3],
            0
        )],
        "sweep particle"
    );
}

/// VANILLA: axes are not in `ItemTags.SWORDS` → no sweep.
/// EXPECT: bystander untouched (20).
/// DETECTS: sweeping with non-sword weapons.
#[tokio::test(start_paused = true)]
async fn no_sweep_with_axe() {
    let f = sweep_fight("diamond_axe", NEAR).await;
    f.a_hits(f.b.entity()).await;
    assert_health(f.c(), 20.0, "axe hit bystander");
}

/// VANILLA: a sprint (knockback) attack is never a sweep.
/// EXPECT: bystander at 20.
/// DETECTS: sweep on sprint hits.
#[tokio::test(start_paused = true)]
async fn no_sweep_when_sprinting() {
    let f = sweep_fight("diamond_sword", NEAR).await;
    f.a.send(out::player_command(f.a.entity(), out::START_SPRINTING, 0));
    f.s.tick(1).await;
    f.a_hits(f.b.entity()).await;
    assert_health(f.c(), 20.0, "sprint hit bystander");
}

/// VANILLA: a critical attack is never a sweep (and requires !onGround).
/// EXPECT: bystander at 20 while B takes 10.5.
/// DETECTS: sweep on crits.
#[tokio::test(start_paused = true)]
async fn no_sweep_on_crit() {
    let f = sweep_fight("diamond_sword", NEAR).await;
    jump_and_fall(&f).await;
    f.a_hits(f.b.entity()).await;
    assert_health(f.c(), 20.0, "crit bystander");
}

/// VANILLA: sweep requires `fullStrengthAttack`; 2 ticks after a punch
///   s = 0.2 → no sweep.
/// EXPECT: bystander at 20.
/// DETECTS: sweep on uncharged hits.
#[tokio::test(start_paused = true)]
async fn no_sweep_when_uncharged() {
    let f = sweep_fight("diamond_sword", NEAR).await;
    f.a.send(out::punch());
    f.s.tick(2).await;
    f.a_hits(f.b.entity()).await;
    assert_health(f.c(), 20.0, "uncharged hit bystander");
}

/// VANILLA: last known client movement (0.3, 0, 0): 0.09 ≥ 0.0625 → no sweep.
/// EXPECT: bystander at 20.
/// DETECTS: sweeping while moving fast (vanilla's anti-sweep-while-running rule).
#[tokio::test(start_paused = true)]
async fn no_sweep_after_fast_move() {
    let f = sweep_fight("diamond_sword", NEAR).await;
    place(&f.a, [0.2, 64.0, 0.5], YAW_POS_X, true);
    f.s.tick(1).await;
    place(&f.a, A_POS, YAW_POS_X, true);
    f.s.tick(1).await;
    f.a_hits(f.b.entity()).await;
    assert_health(f.c(), 20.0, "hit right after a 0.3-block move");
}

/// VANILLA: last movement 0.2 → 0.04 < 0.0625 → sweep still applies.
/// EXPECT: bystander at 19.
/// DETECTS: any movement disabling sweeps.
#[tokio::test(start_paused = true)]
async fn sweep_after_slow_move() {
    let f = sweep_fight("diamond_sword", NEAR).await;
    place(&f.a, [0.3, 64.0, 0.5], YAW_POS_X, true);
    f.s.tick(1).await;
    place(&f.a, A_POS, YAW_POS_X, true);
    f.s.tick(1).await;
    f.a_hits(f.b.entity()).await;
    assert_health(f.c(), 19.0, "hit right after a 0.2-block move");
}

/// VANILLA: bystander box z [1.9, 2.5] does not intersect B's box inflated
///   to z ≤ 1.8 → not swept.
/// EXPECT: bystander at 20.
/// DETECTS: sweep radius larger than the inflated box.
#[tokio::test(start_paused = true)]
async fn no_sweep_outside_inflated_box() {
    let f = sweep_fight("diamond_sword", [2.5, 64.0, 2.2]).await;
    f.a_hits(f.b.entity()).await;
    assert_health(f.c(), 20.0, "bystander just outside the sweep box");
}

/// VANILLA: `isSweepAttack` requires `onGround()`; an attacker rising (no
///   crit: fallDistance 0) does not sweep.
/// EXPECT: bystander at 20, B at 13.
/// DETECTS: airborne sweeps.
#[tokio::test(start_paused = true)]
async fn no_sweep_while_airborne() {
    let f = sweep_fight("diamond_sword", NEAR).await;
    place(&f.a, [0.5, 65.0, 0.5], YAW_POS_X, false);
    f.s.tick(1).await;
    f.a_hits(f.b.entity()).await;
    assert_health(f.c(), 20.0, "bystander of an airborne hit");
    assert_health(&f.b, 13.0, "target of an airborne non-crit hit");
}

/// VANILLA: sweep damage = 1.0 × attackStrengthScale. 12 ticks after a punch
///   s = 12.5/12.500001 (> 0.9 so the sweep happens) → bystander loses s.
/// EXPECT: C at 20 - s, B at 20 - 7·factor(s).
/// DETECTS: sweep damage not scaled by charge.
#[tokio::test(start_paused = true)]
async fn sweep_damage_scaled_by_strength() {
    let f = sweep_fight("diamond_sword", NEAR).await;
    f.a.send(out::punch());
    f.s.tick(12).await;
    f.a_hits(f.b.entity()).await;
    let s = strength_scale(12, strength_delay(attack_speed(-2.4)));
    assert_health(f.c(), 20.0 - 1.0f32 * s, "bystander, s just below 1");
    assert_health(
        &f.b,
        20.0 - melee_damage(7.0, s, false),
        "target, s just below 1",
    );
}

/// VANILLA: the sweep calls `nearby.hurtServer(serverLevel, damageSource, ...)`
///   with the attack's damage source (player_attack, cause and direct = A).
/// EXPECT: C receives a DamageEvent(C, player_attack, A, A, no position).
/// DETECTS: sweep using a different damage type or anonymous source.
#[tokio::test(start_paused = true)]
async fn sweep_damage_event_names_attacker() {
    let f = sweep_fight("diamond_sword", NEAR).await;
    let m = f.c().mark();
    f.a_hits(f.b.entity()).await;
    let a = f.a.entity();
    let got = damage_events(&f.c().events_since(m), f.c().entity());
    assert_eq!(
        got,
        vec![(player_attack_type(f.c()), a, a, None)],
        "sweep DamageEvent"
    );
}
