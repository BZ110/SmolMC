//! Bow draw time against a player: exact damage per draw, the critical
//! flag boundary at 19/20 ticks, and the launch sound. Awaiting independent
//! validation.

use super::edge_proj_support::*;
use super::pvp_layers::prepare;
use super::pvp_support::{added, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: world/item/BowItem.java `releaseUsing` (timeHeld =
///   `getUseDuration - remainingTime`, `getPowerForTime`, `pow < 0.1` no
///   shot, `shoot(..., pow * 3.0F, 1.0F, pow == 1.0F, ...)`, ARROW_SHOOT
///   sound `1.0F / (nextFloat() * 0.4F + 1.2F) + pow * 0.5F`);
///   ProjectileWeaponItem.createProjectile (`setCritArrow(isCrit)`);
///   Projectile.shootFromRotation/getMovementToShoot;
///   AbstractArrow.tick/stepMoveAndHit/onHitEntity (damage
///   `ceil(clamp(|v| * 2.0))`, crit bonus `nextInt(damage / 2 + 2)`,
///   `setArrowCount + 1`, `PLAY_ARROW_HIT_SOUND` to the owner, discard);
///   LivingEntity.updatingUsingItem (one use tick per player tick).
/// PATH: exact driver: use, `draw` player ticks, release; the target stands
///   at x 2.5 (front face 2.2) on the shot line, the shooter at x 0.5.
/// EXPECT: draw 3 -> 1 damage, 10 -> 3, 15 -> 5, 19 -> 6, all without the
///   critical flag (ID_FLAGS bit 0). Draw 20 sets the critical flag and
///   deals 6..=11. Every hit: one arrow owned by the shooter, one
///   ARROW_SHOOT sound at the shooter (PLAYERS, volume 1, pitch inside the
///   formula's range for that power), DamageEvent (arrow, shooter, arrow),
///   arrow count 1, one hit marker for the shooter only, arrow removed.
/// WHY: `edge_proj_support::point_blank_damage` bounds the speed at the
///   hit tick over every spread outcome (draw 3 crosses x 2.2 on its 6th
///   tick, draw 10 on its 2nd, 15/19/20 on their 1st); each interval times
///   2 rounds up to one integer. Draw 20 has base 6 or 7 plus 0..=4.
///   Pitch: `nextFloat()` in [0, 1) gives (1/1.6, 1/1.2] plus pow/2.
/// DETECTS: linear or capped power at the wrong draw, crit on a partial
///   draw or none at full draw, damage not using the hit-time speed, crit
///   on non-full draws, missing launch sound or wrong pitch formula.
/// LIMITS: stationary horizontal shooter (known movement zero), unarmored
///   survival target outside any damage window.
async fn draw_shot(b: &Backend, draw: u64) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    let am = a.mark();
    let dm = d.mark();
    exact_on(b).await;
    let flags = draw_release(b, &a, &d, draw, YAW_POS_X, 0.0).await;
    ticks_exact(b, 10).await;
    settle_exact(b).await;
    exact_off(b).await;
    assert_eq!(flags & 1, 1, "PRECONDITION bow in use before release");
    let ae = a.events_since(am);
    let de = d.events_since(dm);

    let shot = added(&ae, "arrow");
    assert_eq!(
        shot.len(),
        1,
        "one arrow for a {draw}-tick draw:\n{}",
        quiet(&ae)
    );
    let (arrow, owner, _) = shot[0];
    assert_eq!(owner, a.entity(), "arrow owner in AddEntity data");
    let crit = arrow_flags(&ae, arrow) & 1 != 0;
    assert_eq!(
        crit,
        draw >= 20,
        "critical flag after a {draw}-tick draw (power {})",
        bow_power(draw)
    );

    let launch = one_sound(&ae, "entity.arrow.shoot");
    let pow = bow_power(draw);
    let (lo, hi) = (
        1.0f32 / 1.6f32 + pow * 0.5f32,
        1.0f32 / 1.2f32 + pow * 0.5f32,
    );
    assert_eq!(
        (launch.source, launch.volume, launch.pos),
        (SRC_PLAYERS, 1.0, sound_pos(A_POS)),
        "launch sound fields"
    );
    assert!(
        launch.pitch > lo - 1e-6 && launch.pitch <= hi + 1e-6,
        "launch pitch {} outside ({lo}, {hi}]",
        launch.pitch
    );

    if draw >= 20 {
        let hp = health(&d);
        assert!(
            (9.0..=14.0).contains(&hp) && hp.fract() == 0.0,
            "critical full-draw damage 6..=11, health {hp}"
        );
    } else {
        let damage = point_blank_damage(draw, ARROW_BASE_DAMAGE);
        assert_health(
            &d,
            20.0 - damage as f32,
            &format!("{draw}-tick draw deals {damage}"),
        );
    }
    let ty = damage_type(&d, "arrow");
    assert_eq!(
        damage_events(&de, d.entity()),
        vec![(ty, a.entity(), arrow, None)],
        "arrow DamageEvent:\n{}",
        quiet(&de)
    );
    assert_eq!(own_arrow_count(&d), 1, "one arrow lodged in the target");
    assert_eq!(
        (hit_markers(&ae), hit_markers(&de)),
        (1, 0),
        "hit marker to the shooter only"
    );
    assert!(
        removed(&ae, arrow),
        "non-piercing arrow removed after the hit"
    );
    assert_health(&a, 20.0, "shooter unharmed");
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $draw:literal)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            draw_shot(&Backend::smolmc(Spec::survival()).await, $draw).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            draw_shot(&Backend::stock("smolmc-flat").await, $draw).await;
        }
    )*};
}

cases! {
    (minimum_draw_three_ticks_deals_one, stock_minimum_draw_three_ticks_deals_one, 3),
    (ten_tick_draw_deals_three_on_second_tick, stock_ten_tick_draw_deals_three_on_second_tick, 10),
    (fifteen_tick_draw_deals_five, stock_fifteen_tick_draw_deals_five, 15),
    (nineteen_tick_draw_is_not_critical_and_deals_six, stock_nineteen_tick_draw_is_not_critical_and_deals_six, 19),
    (twenty_tick_draw_is_critical, stock_twenty_tick_draw_is_critical, 20),
}

/// VANILLA: the arithmetic behind `point_blank_damage` (see
/// `edge_proj_support`). Pure self-check of the expectations used above and
/// in `edge_proj_power`/`edge_proj_window`.
/// EXPECT: the documented exact damages for every draw and Power multiplier.
/// DETECTS: a test-design error where spread could change an expectation.
#[test]
fn point_blank_damage_port() {
    assert_eq!(bow_power(2) < 0.1, true, "two ticks cannot fire");
    assert_eq!(bow_power(20), 1.0, "full draw is exactly 1.0 (crit)");
    assert!(bow_power(19) < 1.0, "19 ticks is not a full draw");
    assert_eq!(crossing_tick(bow_speed(3), 2.2), 6);
    assert_eq!(crossing_tick(bow_speed(10), 2.2), 2);
    assert_eq!(crossing_tick(bow_speed(15), 2.2), 1);
    let table: [(u64, f64, i32); 9] = [
        (3, 2.0, 1),
        (10, 2.0, 3),
        (15, 2.0, 5),
        (19, 2.0, 6),
        (15, 3.0, 7),
        (15, 3.5, 8),
        (15, 4.0, 9),
        (15, 4.5, 10),
        (15, 5.0, 11),
    ];
    for (draw, base, want) in table {
        assert_eq!(
            point_blank_damage(draw, base),
            want,
            "draw {draw}, base {base}"
        );
    }
}
