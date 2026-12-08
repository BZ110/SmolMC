//! Trident throw timing, use gates, Riptide in rain and as a passenger,
//! exact spin lifetime, collision, repeat contact and launch impulse.
//! Awaiting independent validation.

use super::formulas::{lp_vec3_roundtrip, mth_cos, mth_sin, yaw_rad};
use super::pvp_layers::{equip_enchantment, expect_slot, prepare};
use super::pvp_support::{
    added, begin_exact, end_exact, entity_sounds, equip, living_flags, op_command, send_exact,
    settle_exact, ticks_exact,
};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// `TridentItem.releaseUsing`: `if (i < 10) return false`, where `i` is the
/// number of elapsed use ticks.
///
/// VANILLA: TridentItem.use/releaseUsing, Projectile.spawnProjectileFromRotation,
/// ThrownTrident.onHitEntity (damage 8, `damageSources().trident`),
/// LivingEntity.releaseUsingItem.
/// PATH: hold use for exactly `held` player ticks with the exact-tick driver,
/// release, and let the thrown trident fly at a stationary target.
/// EXPECT: after 9 ticks the release does nothing: no thrown trident, no
/// wear, the trident stays in hand. After 10 ticks the trident leaves the
/// hand, a `trident` entity spawns with the throw sound, and the target
/// takes 8 trident damage with the thrower as cause and the trident as
/// direct entity.
/// DETECTS: an off-by-one throw threshold, throwing on any release, keeping
/// the trident in hand, and wrong thrown-trident damage attribution.
/// LIMITS: unenchanted trident, survival thrower, horizontal throw.
async fn throw(b: &Backend, held: u64) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "trident", 1)], &[]).await;
    let target = [5.5, 64.0, 0.5];
    b.move_player(&d, "PvpDefender", target, Some((YAW_NEG_X, 0.0)))
        .await;
    d.send_all(vec![
        out::move_pos_rot(target, YAW_NEG_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.tick_bulk(2).await;
    let am = a.mark();
    let dm = d.mark();
    begin_exact(b).await;
    send_exact(
        b,
        &a,
        vec![out::use_item(0, 1, YAW_POS_X, 0.0), out::client_tick_end()],
    )
    .await;
    ticks_exact(b, held).await;
    let using = living_flags(&d, a.entity());
    send_exact(
        b,
        &a,
        vec![
            out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
            out::client_tick_end(),
        ],
    )
    .await;
    ticks_exact(b, 1).await;
    end_exact(b).await;
    b.tick_bulk(10).await;
    assert_eq!(using & 1, 1, "PRECONDITION trident in use before release");
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let thrown = added(&ae, "trident");
    b.refresh_inventory(&a).await;
    if held < 10 {
        assert!(
            thrown.is_empty(),
            "no throw before 10 use ticks:\n{}",
            quiet(&ae)
        );
        expect_slot(
            &a,
            HOTBAR0,
            "trident",
            0,
            "early release keeps the trident without wear",
        );
        assert_health(&d, 20.0, "no throw, no damage");
    } else {
        assert_eq!(thrown.len(), 1, "one thrown trident:\n{}", quiet(&ae));
        // TridentItem.releaseUsing: playSound(null, trident, ..., PLAYERS, 1, 1).
        assert_eq!(
            entity_sounds(&ae, thrown[0].0, "item.trident.throw"),
            vec![(SRC_PLAYERS, 1.0, 1.0)],
            "throw sound at the trident"
        );
        assert!(
            a.st().inventory[HOTBAR0].is_empty(),
            "the thrown trident leaves the hand: {}",
            slot_show(&a, HOTBAR0)
        );
        assert_health(&d, 12.0, "thrown trident damage 8");
        let ty = d
            .st()
            .registry_index("minecraft:damage_type", "minecraft:trident")
            .expect("trident damage type");
        assert_eq!(
            damage_events(&de, d.entity()),
            vec![(ty, a.entity(), thrown[0].0, None)],
            "thrown trident damage source"
        );
    }
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: TridentItem.use (`nextDamageWillBreak` returns FAIL),
/// ItemStack.nextDamageWillBreak (`damage >= maxDamage - 1`), Items.TRIDENT
/// durability 250.
/// EXPECT: a trident at damage 249 never enters use, so release throws
/// nothing and the stack is unchanged. At damage 248 the same sequence
/// throws, as a positive control.
/// DETECTS: allowing a throw that would break the trident, or blocking a
/// trident that still has two uses.
async fn worn(b: &Backend, damage: i32) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    let spec = format!("trident[damage={damage}]");
    equip(b, &a, "PvpAttacker", &[(HOTBAR0, &spec, 1)]).await;
    let am = a.mark();
    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(15).await;
    let using = living_flags(&d, a.entity()) & 1 != 0;
    a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(3).await;
    let thrown = added(&a.events_since(am), "trident");
    b.refresh_inventory(&a).await;
    if damage >= 249 {
        assert!(!using, "a trident one use from breaking cannot be used");
        assert!(thrown.is_empty(), "no throw");
        expect_slot(
            &a,
            HOTBAR0,
            "trident",
            damage,
            "near-broken trident unchanged",
        );
    } else {
        assert!(using, "a trident with two uses left can be used");
        assert_eq!(thrown.len(), 1, "positive control throws");
    }
    a.assert_healthy();
    d.assert_healthy();
}

/// The spinning player's position as the observer last saw it.
fn tracked_pos(observer: &Client, id: i32) -> [f64; 3] {
    observer.st().entities.get(&id).expect("tracked player").pos
}

#[derive(Clone, Copy, PartialEq)]
enum Spin {
    /// Dry land in rain.
    Rain,
    /// Riding a boat on dry land in rain.
    PassengerRain,
    /// Exact spin lifetime in water.
    Lifetime,
    /// A wall in the launch direction, or only a client-reported collision.
    Collision { wall: bool },
    /// A second contact after the first one ended the spin.
    RepeatContact,
    /// Launch impulse for a Riptide level.
    Impulse(i32),
}

/// Riptide strength (`enchantment/riptide.json`
/// `trident_spin_attack_strength`: linear base 1.5, +0.75 per level).
fn strength(level: i32) -> f32 {
    1.5_f32 + 0.75_f32 * (level - 1) as f32
}

/// `TridentItem.releaseUsing` push for a player facing `yaw`, `pitch`.
fn push(yaw: f32, pitch: f32, level: i32) -> [f64; 3] {
    let x_rot = f64::from(pitch * 0.017453292_f32);
    let mut xd = -mth_sin(yaw_rad(yaw)) * mth_cos(x_rot);
    let mut yd = -mth_sin(x_rot);
    let mut zd = mth_cos(yaw_rad(yaw)) * mth_cos(x_rot);
    let dist = (xd * xd + yd * yd + zd * zd).sqrt();
    let s = strength(level);
    xd *= s / dist;
    yd *= s / dist;
    zd *= s / dist;
    [f64::from(xd), f64::from(yd), f64::from(zd)]
}

/// VANILLA: TridentItem.use/releaseUsing (`isInWaterOrRain`, `isPassenger`,
/// push, `startAutoSpinAttack(20, 8.0F, ...)`, 1.2-block lift on ground),
/// Player.startAutoSpinAttack (living flag 4), LivingEntity.aiStep and
/// checkAutoSpinAttack (decrement, contact, horizontal collision),
/// Player.doAutoAttackOnTouch, Entity.push (needsSync), ServerEntity
/// .sendChanges (SetEntityMotion to trackers), Entity.isInRain,
/// data/minecraft/enchantment/riptide.json.
/// EXPECT: rain counts as wet, so Riptide spins on dry land under rain. A
/// passenger can start use in rain, but release does nothing: no spin, no
/// sound, no wear. The spin flag is set for exactly 20 player ticks; the
/// clear reaches observers in the tick after the 20th. A move packet with
/// A wall in the launch direction ends the spin on the first player tick:
/// the server's own travel (LivingEntity.aiStep runs travel for a server
/// player) moves into it and sets horizontalCollision before
/// checkAutoSpinAttack. A client move that only reports horizontal
/// collision does not end it, because Entity.move recomputes the flag in
/// that same travel. After contact ends the spin, a second overlap deals
/// nothing. Observers receive SetEntityMotion equal to the push of strength
/// 1.5, 2.25 or 3.0 along the look vector, added to the resting motion.
/// WHY: push() ports the float arithmetic, and lp_vec3_roundtrip the wire
/// quantization. A player standing on the bottom of still water rests at
/// (0, -0.005, 0): travelInWater moves into the floor (vertical collision
/// zeroes y, Block.updateEntityMovementAfterFallOn), scales by 0.8, then
/// getFluidFallingAdjustedMovement subtracts gravity 0.08 / 16.
/// DETECTS: water-only Riptide, spinning passengers, wrong spin lifetime,
/// ignoring collisions, repeated contact damage and wrong impulse.
/// LIMITS: facing +x with pitch 0. Stock exact ticks use the driver.
async fn riptide(b: &Backend, case: Spin) {
    let level = if let Spin::Impulse(level) = case {
        level
    } else {
        1
    };
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "trident", 1)], &[]).await;
    equip_enchantment(b, &a, "riptide", level).await;
    let clear = [5.5, 64.0, 0.5];
    b.move_player(&d, "PvpDefender", clear, Some((YAW_NEG_X, 0.0)))
        .await;
    d.send_all(vec![
        out::move_pos_rot(clear, YAW_NEG_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    match case {
        Spin::Rain | Spin::PassengerRain => {
            op_command(
                b,
                &a,
                "weather rain",
                "Set the weather to rain",
                "commands.weather.set.rain",
            )
            .await;
            // ServerLevel.advanceWeatherCycle raises rainLevel by 0.01 per
            // normally running tick, and Level.isRaining needs > 0.2.
            b.tick_bulk(30).await;
        }
        _ => {
            for y in [64, 65] {
                b.set_block([0, y, 0], "water", &[("level", "0")]).await;
            }
            if case == (Spin::Collision { wall: true }) {
                // The launch lifts the player to y 65.2 (box up to 67.0),
                // so this wall stands in the +x launch path.
                for y in [65, 66] {
                    b.set_block([1, y, 0], "stone", &[]).await;
                }
            }
            b.tick_bulk(4).await;
        }
    }
    if case == Spin::PassengerRain {
        op_command(
            b,
            &a,
            "summon minecraft:oak_boat 0.5 64 0.5",
            "Summoned new",
            "commands.summon.success[",
        )
        .await;
        op_command(
            b,
            &a,
            "ride PvpAttacker mount @e[type=minecraft:oak_boat,limit=1]",
            "started riding",
            "commands.ride.mount.success[",
        )
        .await;
        b.tick_bulk(2).await;
    }

    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(13).await;
    assert_eq!(
        living_flags(&d, a.entity()) & 1,
        1,
        "PRECONDITION Riptide use began (wet or raining)"
    );
    let release = d.mark();
    begin_exact(b).await;
    send_exact(
        b,
        &a,
        vec![
            out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
            out::client_tick_end(),
        ],
    )
    .await;
    ticks_exact(b, 1).await;
    settle_exact(b).await;
    let spinning = living_flags(&d, a.entity()) & 4 != 0;
    let launch = d.events_since(release);
    let sound = format!("item.trident.riptide_{level}");
    // TridentItem.releaseUsing: playSound(null, player, ..., PLAYERS, 1, 1).
    let launched = entity_sounds(&launch, a.entity(), &sound) == vec![(SRC_PLAYERS, 1.0, 1.0)];

    if case == Spin::PassengerRain {
        end_exact(b).await;
        assert!(
            !spinning && !launched,
            "a passenger never spins:\n{}",
            quiet(&launch)
        );
        b.refresh_inventory(&a).await;
        expect_slot(
            &a,
            HOTBAR0,
            "trident",
            0,
            "rejected Riptide costs no durability",
        );
        a.assert_healthy();
        d.assert_healthy();
        return;
    }
    assert!(
        spinning && launched,
        "Riptide spins and plays {sound}:\n{}",
        quiet(&launch)
    );

    match case {
        Spin::Lifetime => {
            // The release counts as tick 0. The 20th player tick clears the
            // flag, and the next tick's sendChanges publishes it.
            ticks_exact(b, 19).await;
            settle_exact(b).await;
            assert_ne!(
                living_flags(&d, a.entity()) & 4,
                0,
                "still spinning when the 20th player tick has not been published"
            );
            ticks_exact(b, 1).await;
            settle_exact(b).await;
            assert_eq!(
                living_flags(&d, a.entity()) & 4,
                0,
                "spin flag cleared after exactly 20 player ticks"
            );
        }
        Spin::Collision { wall } => {
            if !wall {
                let pos = tracked_pos(&d, a.entity());
                send_exact(
                    b,
                    &a,
                    vec![
                        out::move_pos_flags(pos, false, true),
                        out::client_tick_end(),
                    ],
                )
                .await;
            }
            ticks_exact(b, 2).await;
            settle_exact(b).await;
            assert_eq!(
                living_flags(&d, a.entity()) & 4 != 0,
                !wall,
                "only a server-side collision ends the spin (wall {wall})"
            );
        }
        Spin::RepeatContact => {
            let pos = tracked_pos(&d, a.entity());
            send_exact(
                b,
                &d,
                vec![
                    out::move_pos_rot(pos, YAW_NEG_X, 0.0, false),
                    out::client_tick_end(),
                ],
            )
            .await;
            ticks_exact(b, 2).await;
            settle_exact(b).await;
            assert_eq!(
                living_flags(&d, a.entity()) & 4,
                0,
                "PRECONDITION first contact ended the spin"
            );
            assert_health(&d, 12.0, "first contact deals 8");
            let second = d.mark();
            send_exact(
                b,
                &d,
                vec![
                    out::move_pos_rot(clear, YAW_NEG_X, 0.0, true),
                    out::client_tick_end(),
                ],
            )
            .await;
            ticks_exact(b, 2).await;
            send_exact(
                b,
                &d,
                vec![
                    out::move_pos_rot(tracked_pos(&d, a.entity()), YAW_NEG_X, 0.0, false),
                    out::client_tick_end(),
                ],
            )
            .await;
            ticks_exact(b, 3).await;
            settle_exact(b).await;
            assert_health(
                &d,
                12.0,
                "no damage from a second overlap after the spin ended",
            );
            assert!(
                damage_events(&d.events_since(second), d.entity()).is_empty(),
                "no second damage event"
            );
        }
        Spin::Impulse(level) => {
            let motion = motions(&launch, a.entity());
            let p = push(YAW_POS_X, 0.0, level);
            let expected = lp_vec3_roundtrip([p[0], p[1] - 0.08 / 16.0, p[2]]);
            assert_eq!(
                motion.first().copied(),
                Some(expected),
                "Riptide {level} launch motion:\n{}",
                quiet(&launch)
            );
        }
        Spin::Rain | Spin::PassengerRain => {}
    }
    end_exact(b).await;
    b.refresh_inventory(&a).await;
    let wear = if case == Spin::RepeatContact { 2 } else { 1 };
    expect_slot(&a, HOTBAR0, "trident", wear, "Riptide wear");
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $call:expr)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec::survival()).await;
            ($call)(&b).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            ($call)(&b).await;
        }
    )*};
}

cases! {
    (throw_released_at_nine_ticks, stock_throw_released_at_nine_ticks, |b| throw(b, 9)),
    (throw_released_at_ten_ticks, stock_throw_released_at_ten_ticks, |b| throw(b, 10)),
    (near_broken_trident_cannot_be_used, stock_near_broken_trident_cannot_be_used, |b| worn(b, 249)),
    (trident_with_two_uses_left_throws, stock_trident_with_two_uses_left_throws, |b| worn(b, 248)),
    (riptide_in_rain, stock_riptide_in_rain, |b| riptide(b, Spin::Rain)),
    (riptide_passenger_rejected, stock_riptide_passenger_rejected, |b| riptide(b, Spin::PassengerRain)),
    (riptide_spin_lasts_twenty_ticks, stock_riptide_spin_lasts_twenty_ticks, |b| riptide(b, Spin::Lifetime)),
    (riptide_wall_collision_ends_spin, stock_riptide_wall_collision_ends_spin, |b| riptide(b, Spin::Collision { wall: true })),
    (riptide_client_collision_flag_alone_keeps_spin, stock_riptide_client_collision_flag_alone_keeps_spin, |b| riptide(b, Spin::Collision { wall: false })),
    (riptide_second_overlap_after_contact, stock_riptide_second_overlap_after_contact, |b| riptide(b, Spin::RepeatContact)),
    (riptide_one_impulse, stock_riptide_one_impulse, |b| riptide(b, Spin::Impulse(1))),
    (riptide_two_impulse, stock_riptide_two_impulse, |b| riptide(b, Spin::Impulse(2))),
    (riptide_three_impulse, stock_riptide_three_impulse, |b| riptide(b, Spin::Impulse(3))),
}

#[test]
fn riptide_push_ports() {
    // Facing +x: Mth tables give an x component within float rounding of
    // the strength and no vertical part.
    for level in 1..=3 {
        let p = push(YAW_POS_X, 0.0, level);
        assert!(
            (p[0] - f64::from(strength(level))).abs() < 1e-6 && p[1] == 0.0 && p[2].abs() < 1e-6,
            "{p:?}"
        );
    }
}
