//! Melee-core edges of critical hits (Awaiting independent validation).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/player/Player.java` `canCriticalAttack`: `fallDistance > 0
//!   && !onGround() && !onClimbable() && !isInWater() &&
//!   !isMobilityRestricted() && !isPassenger() && target instanceof
//!   LivingEntity && !isSprinting()`; `attack`: crit only when
//!   `fullStrengthAttack`, then `baseDamage *= 1.5F`, PLAYER_ATTACK_CRIT.
//! - Fall distance of a server player changes only through its move packets:
//!   `ServerGamePacketListenerImpl.handlePlayerPositionChange` →
//!   `doCheckFallDamage` → `Entity.checkFallDamage` (`fallDistance -=
//!   (float) ya` for downward moves out of water; reset when the packet says
//!   on-ground) and `resetFallDistance()` after an upward move. Server-side
//!   travel does not call `checkFallDamage` for players
//!   (`Entity.move`: only when `isLocalInstanceAuthoritative()`, false for a
//!   client-authoritative player).
//! - `LivingEntity.aiStep`: `if (hasEffect(SLOW_FALLING) ||
//!   hasEffect(LEVITATION)) resetFallDistance();` once per tick, so the reset
//!   happens only at the next tick after the falling packet.
//! - `LivingEntity.onClimbable`: the block at the feet is in
//!   `#minecraft:climbable` (`data/minecraft/tags/block/climbable.json`:
//!   ladder, vine, scaffolding, weeping/twisting/cave vines and plants).
//! - `ServerGamePacketListenerImpl.handlePlayerCommand`: START/STOP_SPRINTING
//!   → `setSprinting`.
//! TIMING: the downward move and the Attack are sent in the same packet gap
//!   unless a row says otherwise, so the attack sees exactly the fall state
//!   that packet produced.
use super::edge_melee_support::*;
use super::formulas::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const SWORD: f32 = 7.0;
const UP: [f64; 3] = [0.5, 65.0, 0.5];
const DOWN: [f64; 3] = [0.5, 64.5, 0.5];

async fn duo(b: &Backend) -> Arena {
    arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_sword", 1)]),
        p(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await
}
fn falling_attack(target: i32) -> Vec<Vec<u8>> {
    vec![
        out::move_pos_rot(DOWN, YAW_POS_X, 0.0, false),
        out::attack(target),
        out::client_tick_end(),
    ]
}
fn expect(f: &Arena, ev: &[Event], crit: bool, what: &str) {
    assert_health(&f.d, 20.0 - melee_damage(SWORD, 1.0, crit), what);
    let snd = attack_sounds(ev);
    if crit {
        assert_eq!(
            snd,
            vec!["entity.player.attack.crit".to_string()],
            "{what}: crit sound only"
        );
    } else {
        assert!(
            !snd.iter().any(|s| s.ends_with(".crit")),
            "{what}: no crit sound, got {snd:?}"
        );
    }
    f.a.assert_healthy();
}

/// VANILLA: a move packet at the same height with `onGround = false`:
///   `checkFallDamage(ya = 0)` adds nothing (fall distance stays 0, it was
///   reset while grounded), `setOnGroundWithMovement(false)`, and no upward
///   move (no `jumpFromGround`). The attack in the same gap is therefore
///   neither a crit (`fallDistance > 0` fails) nor a sweep (`onGround()`
///   fails): plain 7.0 with the strong sound.
/// EXPECT: D at 13; attack sounds exactly `[strong]`.
/// DETECTS: crits for merely being airborne, sweeps while airborne.
async fn airborne_without_fall(b: &Backend) {
    let f = duo(b).await;
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(
                &f.a,
                vec![
                    out::move_pos_rot(A_POS, YAW_POS_X, 0.0, false),
                    out::attack(f.d.entity()),
                    out::client_tick_end(),
                ],
            ),
            S::Ticks(2),
        ],
    )
    .await;
    assert_health(&f.d, 13.0, "airborne, zero fall distance");
    assert_eq!(
        attack_sounds(&f.a.events_since(m)),
        vec!["entity.player.attack.strong".to_string()]
    );
    f.a.assert_healthy();
}

/// VANILLA: STOP_SPRINTING → `setSprinting(false)`, so `!isSprinting()` holds
///   again and a falling full-strength hit crits (7 × 1.5 = 10.5); no
///   knockback attack (no PLAYER_ATTACK_KNOCKBACK).
/// EXPECT: D at 9.5; sounds exactly `[crit]`.
/// DETECTS: sprint state not cleared by STOP_SPRINTING, crit permanently
///   disabled after sprinting.
async fn stop_sprint_restores_crit(b: &Backend) {
    let f = duo(b).await;
    let ae = f.a.entity();
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(
                &f.a,
                vec![
                    out::player_command(ae, out::START_SPRINTING, 0),
                    out::client_tick_end(),
                ],
            ),
            S::Ticks(1),
            S::Send(
                &f.a,
                vec![
                    out::player_command(ae, out::STOP_SPRINTING, 0),
                    out::client_tick_end(),
                ],
            ),
            S::Ticks(1),
            S::Send(&f.a, mv(&f.a, UP, YAW_POS_X, false)),
            S::Ticks(1),
            S::Send(&f.a, falling_attack(f.d.entity())),
            S::Ticks(2),
        ],
    )
    .await;
    expect(
        &f,
        &f.a.events_since(m),
        true,
        "falling hit after STOP_SPRINTING",
    );
}

#[derive(Clone, Copy)]
enum Effect {
    None,
    SlowFalling,
    Levitation,
}
/// VANILLA: Slow Falling and Levitation reset the fall distance in
///   `LivingEntity.aiStep`, i.e. at the next tick, not when the falling move
///   packet is handled.
/// EXPECT:
/// - same gap (move down + attack): the fall distance from the packet is
///   still positive → crit 10.5 (D 9.5) with either effect.
/// - one tick between the move and the attack: the effect reset it → no
///   crit (D 13).
/// - control without an effect, one tick between: the fall distance is kept
///   (server travel never changes it) → crit.
/// LIMITS: in the one-tick rows the server-side travel keeps the player
///   airborne (jump impulse 0.42 upward, or levitation), so `onGround()`
///   stays false and only the reset decides the crit.
/// DETECTS: effects ignored, reset applied at packet time, fall distance
///   decaying with time.
async fn fall_reset_effect(b: &Backend, effect: Effect, same_gap: bool) {
    let f = duo(b).await;
    match effect {
        Effect::None => {}
        Effect::SlowFalling => super::pvp_layers::effect(b, &f.a, NA, "slow_falling", 0).await,
        Effect::Levitation => super::pvp_layers::effect(b, &f.a, NA, "levitation", 0).await,
    }
    let m = f.a.mark();
    let mut steps = vec![S::Send(&f.a, mv(&f.a, UP, YAW_POS_X, false)), S::Ticks(1)];
    if same_gap {
        steps.push(S::Send(&f.a, falling_attack(f.d.entity())));
    } else {
        steps.push(S::Send(&f.a, mv(&f.a, DOWN, YAW_POS_X, false)));
        steps.push(S::Ticks(1));
        steps.push(S::Send(&f.a, atk(f.d.entity())));
    }
    steps.push(S::Ticks(2));
    exact(b, steps).await;
    let crit = same_gap || matches!(effect, Effect::None);
    expect(
        &f,
        &f.a.events_since(m),
        crit,
        "falling hit with a fall-resetting effect",
    );
}

/// VANILLA: `onClimbable()` for every block in `#minecraft:climbable` at the
///   feet; the falling attack happens inside the block column.
/// EXPECT: no crit: D at 13.
/// DETECTS: only ladders treated as climbable.
async fn climbable(b: &Backend, block: &str, props: &[(&str, &str)]) {
    let f = duo(b).await;
    b.set_block([0, 64, 0], block, props).await;
    b.set_block([0, 65, 0], block, props).await;
    b.tick_bulk(1).await;
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(&f.a, mv(&f.a, UP, YAW_POS_X, false)),
            S::Ticks(1),
            S::Send(&f.a, falling_attack(f.d.entity())),
            S::Ticks(2),
        ],
    )
    .await;
    expect(
        &f,
        &f.a.events_since(m),
        false,
        &format!("falling hit inside {block}"),
    );
}

/// VANILLA: positive control for the climbable rows: the same falling hit in
///   open air crits.
/// EXPECT: D at 9.5, sounds `[crit]`.
/// DETECTS: a harness or timing problem that would make every climbable row
///   pass for the wrong reason.
async fn open_air_control(b: &Backend) {
    let f = duo(b).await;
    let m = f.a.mark();
    exact(
        b,
        vec![
            S::Send(&f.a, mv(&f.a, UP, YAW_POS_X, false)),
            S::Ticks(1),
            S::Send(&f.a, falling_attack(f.d.entity())),
            S::Ticks(2),
        ],
    )
    .await;
    expect(&f, &f.a.events_since(m), true, "falling hit in open air");
}

const VINE: &[(&str, &str)] = &[
    ("east", "false"),
    ("north", "false"),
    ("south", "false"),
    ("up", "false"),
    ("west", "true"),
];

dual_cases! {
    airborne_without_fall_no_crit_no_sweep: airborne_without_fall();
    stop_sprinting_restores_crit: stop_sprint_restores_crit();
    no_effect_fall_kept_across_tick_crits: fall_reset_effect(Effect::None, false);
    slow_falling_same_gap_crits: fall_reset_effect(Effect::SlowFalling, true);
    slow_falling_after_tick_no_crit: fall_reset_effect(Effect::SlowFalling, false);
    levitation_same_gap_crits: fall_reset_effect(Effect::Levitation, true);
    levitation_after_tick_no_crit: fall_reset_effect(Effect::Levitation, false);
    open_air_falling_hit_crits: open_air_control();
    no_crit_in_vine: climbable("vine", VINE);
    no_crit_in_twisting_vines: climbable("twisting_vines", &[("age", "0")]);
    no_crit_in_weeping_vines: climbable("weeping_vines", &[("age", "0")]);
}
