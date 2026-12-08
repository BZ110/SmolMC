//! Shared helpers for the `edge_proj_*` player-projectile edge cases.
//! Awaiting independent validation.
//!
//! # Exact ticks with projectiles on stock
//!
//! `pvp_support`'s driver counts player ticks while the stock server is
//! frozen, but a frozen server does not tick projectiles. Window and decay
//! cases need arrows and players to advance together, so [`exact_on`] also
//! unfreezes the stock server while the driver holds it at
//! `pvp_support::DRIVER_TPS`. Each driven tick is then one full server tick
//! (`MinecraftServer.tickChildren`: levels, including every entity, then
//! player connections). [`exact_off`] freezes again (`Stock::freeze`
//! re-reads the game time so later steps are stamped correctly) and
//! restores the tick rate. On SmolMC both are plain settles.
//!
//! # Arrow speed bounds
//!
//! `Projectile.getMovementToShoot` adds `triangle(0, 0.0172275)` to each
//! axis of the unit aim vector, then scales by the shot power
//! (`BowItem.releaseUsing`: `pow * 3.0F`, uncertainty 1). For a horizontal
//! aim (1, 0, 0) the speed is therefore in
//! `[s(1-a), s*sqrt((1+a)^2 + 2a^2)]`, `a = 0.0172275`.
//! `AbstractArrow.tick` moves first, then multiplies by `(double) 0.99F`
//! and subtracts gravity 0.05, so on its k-th tick the arrow's speed is
//! bounded by [`arrow_speed_bounds`]. `AbstractArrow.onHitEntity` uses
//! that speed: `ceil(clamp(speed * baseDamage))`. Every draw used by these
//! tests is chosen so that the whole interval rounds to one integer
//! ([`point_blank_damage`] asserts this).

use super::pvp_support::{begin_exact, end_exact, equip, send_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

pub(super) const SHOOTER: &str = "PvpAttacker";
pub(super) const TARGET: &str = "PvpDefender";
pub(super) const BYSTANDER: &str = "PvpBystander";

/// `Projectile.getMovementToShoot` per-axis triangle spread for uncertainty 1.
pub(super) const SPREAD: f64 = 0.0172275;
/// `AbstractArrow.INERTIA` (0.99F) widened to double, as `applyInertia` does.
pub(super) const ARROW_INERTIA: f64 = 0.99f32 as f64;
/// `AbstractArrow.getDefaultGravity`.
pub(super) const ARROW_GRAVITY: f64 = 0.05;
/// `AbstractArrow.ARROW_BASE_DAMAGE`.
pub(super) const ARROW_BASE_DAMAGE: f64 = 2.0;

/// `BowItem.getPowerForTime`, float arithmetic as in vanilla.
pub(super) fn bow_power(ticks: u64) -> f32 {
    let pow = ticks as f32 / 20.0f32;
    let pow = (pow * pow + pow * 2.0f32) / 3.0f32;
    if pow > 1.0f32 { 1.0f32 } else { pow }
}

/// `BowItem.releaseUsing` shot speed: `pow * 3.0F`.
pub(super) fn bow_speed(ticks: u64) -> f32 {
    bow_power(ticks) * 3.0f32
}

/// Bounds of the arrow's speed on its `tick`-th tick (1-based) for a
/// horizontal shot of nominal speed `speed`.
pub(super) fn arrow_speed_bounds(speed: f32, tick: u32) -> (f64, f64) {
    let s = f64::from(speed);
    let decay = ARROW_INERTIA.powi(tick as i32 - 1);
    let mut gravity = 0.0;
    for _ in 1..tick {
        gravity = gravity * ARROW_INERTIA + ARROW_GRAVITY;
    }
    let lo = s * (1.0 - SPREAD) * decay;
    let side = s * SPREAD * decay;
    let hi =
        ((s * (1.0 + SPREAD) * decay).powi(2) + (side + gravity).powi(2) + side.powi(2)).sqrt();
    (lo, hi)
}

/// The tick (1-based) on which an arrow fired from x = 0.5 along +x first
/// crosses `face`, asserted to be the same for every spread outcome.
pub(super) fn crossing_tick(speed: f32, face: f64) -> u32 {
    let s = f64::from(speed);
    let (mut min, mut max) = (0.5, 0.5);
    for k in 1..=40u32 {
        let decay = ARROW_INERTIA.powi(k as i32 - 1);
        let (nmin, nmax) = (
            min + s * (1.0 - SPREAD) * decay,
            max + s * (1.0 + SPREAD) * decay,
        );
        if nmax >= face {
            assert!(
                nmin >= face && max < face,
                "test design: crossing tick of speed {speed} at x {face} depends on the spread"
            );
            return k;
        }
        (min, max) = (nmin, nmax);
    }
    panic!("test design: speed {speed} never reaches x {face}");
}

/// Exact arrow damage at `B_POS` (front face x = 2.2) for a bow drawn
/// `ticks` ticks, with the weapon's damage multiplier `base`
/// (`EnchantmentHelper.modifyDamage` result). Panics if the spread could
/// change the result, so every caller's expectation is deterministic.
pub(super) fn point_blank_damage(ticks: u64, base: f64) -> i32 {
    let speed = bow_speed(ticks);
    let tick = crossing_tick(speed, B_POS[0] - 0.3);
    let (lo, hi) = arrow_speed_bounds(speed, tick);
    // `(double) pow * arrowDamage` with pow the float speed.
    let (lo, hi) = ((lo as f32) as f64 * base, (hi as f32) as f64 * base);
    let (a, b) = (lo.ceil() as i32, hi.ceil() as i32);
    assert_eq!(
        a, b,
        "test design: damage for draw {ticks}, base {base} spans {lo}..{hi}"
    );
    a
}

/// Starts exact ticking with projectiles running (see module docs).
pub(super) async fn exact_on(b: &Backend) {
    begin_exact(b).await;
    if let Backend::Stock(s) = b {
        s.run("tick unfreeze", "The game is running normally").await;
    }
    ticks_exact(b, 1).await;
}

/// Ends exact ticking and freezes the stock server again.
pub(super) async fn exact_off(b: &Backend) {
    if let Backend::Stock(s) = b {
        s.freeze().await;
    }
    end_exact(b).await;
}

/// Inside exact mode: uses the main-hand item facing `yaw`/`pitch`, holds
/// it for exactly `ticks` player ticks and releases it. Returns the
/// shooter's living-entity flags as `observer` saw them just before the
/// release.
pub(super) async fn draw_release(
    b: &Backend,
    shooter: &Client,
    observer: &Client,
    ticks: u64,
    yaw: f32,
    pitch: f32,
) -> i8 {
    send_exact(
        b,
        shooter,
        vec![out::use_item(0, 1, yaw, pitch), out::client_tick_end()],
    )
    .await;
    ticks_exact(b, ticks).await;
    let flags = super::pvp_support::living_flags(observer, shooter.entity());
    send_exact(
        b,
        shooter,
        vec![
            out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
            out::client_tick_end(),
        ],
    )
    .await;
    flags
}

/// Joins a third player at `pos` facing `yaw` with exactly `items`, at food
/// 17 on SmolMC (natural regeneration is off on stock through `prepare`).
pub(super) async fn bystander(
    b: &Backend,
    pos: [f64; 3],
    yaw: f32,
    items: &[(usize, &str, i32)],
) -> Client {
    let c = b.join(BYSTANDER).await;
    b.move_player(&c, BYSTANDER, pos, Some((yaw, 0.0))).await;
    c.send_all(vec![
        out::move_pos_rot(pos, yaw, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(2).await;
    equip(b, &c, BYSTANDER, items).await;
    if let Backend::SmolMc(s) = b {
        s.fixture_vitals(&c, 20.0, 17, 0.0, 0.0).await;
    }
    b.tick_bulk(CHARGE).await;
    assert_health(&c, 20.0, "PRECONDITION: healthy bystander");
    c
}

/// Moves `c` to `pos` facing `yaw` with a real client position packet.
pub(super) async fn relocate(b: &Backend, c: &Client, name: &str, pos: [f64; 3], yaw: f32) {
    b.move_player(c, name, pos, Some((yaw, 0.0))).await;
    c.send_all(vec![
        out::move_pos_rot(pos, yaw, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(2).await;
}

/// Last `EntityData` value of `index` for `id` in `events`.
pub(super) fn last_meta(events: &[Event], id: i32, index: u8) -> Option<MetaValue> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: target, values } if *target == id => values
                .iter()
                .rev()
                .find(|(i, _)| *i == index)
                .map(|(_, v)| v.clone()),
            _ => None,
        })
        .next_back()
}

/// `AbstractArrow.ID_FLAGS` (index 8: Entity uses 0-7, Projectile none) as
/// sent for `arrow`, 0 when never sent (its default).
pub(super) fn arrow_flags(events: &[Event], arrow: i32) -> i8 {
    match last_meta(events, arrow, 8) {
        Some(MetaValue::Byte(b)) => b,
        None => 0,
        other => panic!("unexpected arrow ID_FLAGS {other:?}"),
    }
}

/// Whether `events` contain `AbstractArrow.IN_GROUND` (index 10) = true for `arrow`.
pub(super) fn reported_in_ground(events: &[Event], arrow: i32) -> bool {
    events.iter().any(|e| matches!(&e.pkt, Cb::EntityData { id, values } if *id == arrow && values.iter().any(|(i, v)| *i == 10 && *v == MetaValue::Bool(true))))
}

/// Whether any `EntityData` in `events` sets the on-fire shared flag
/// (`Entity.DATA_SHARED_FLAGS_ID` index 0, bit 0) for `id`.
pub(super) fn reported_burning(events: &[Event], id: i32) -> bool {
    events.iter().any(|e| matches!(&e.pkt, Cb::EntityData { id: target, values } if *target == id && values.iter().any(|(i, v)| *i == 0 && matches!(v, MetaValue::Byte(f) if f & 1 != 0))))
}

/// `LivingEntity.DATA_ARROW_COUNT_ID` (index 12) of the client's own entity.
pub(super) fn own_arrow_count(c: &Client) -> i32 {
    match c.st().self_meta.get(&12) {
        Some(MetaValue::Int(n)) => *n,
        None => 0,
        other => panic!("unexpected arrow count metadata {other:?}"),
    }
}

/// `ClientboundGameEventPacket.PLAY_ARROW_HIT_SOUND` (6) count.
pub(super) fn hit_markers(events: &[Event]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e.pkt, Cb::GameEvent { event: 6, .. }))
        .count()
}

pub(super) fn removed(events: &[Event], id: i32) -> bool {
    events
        .iter()
        .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)))
}

/// Tick stamp of the first `RemoveEntities` naming `id`.
pub(super) fn removal_tick(events: &[Event], id: i32) -> Option<u64> {
    events
        .iter()
        .find(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)))
        .map(|e| e.tick)
}

pub(super) fn damage_type(c: &Client, name: &str) -> i32 {
    c.st()
        .registry_index("minecraft:damage_type", &format!("minecraft:{name}"))
        .unwrap_or_else(|| panic!("damage_type registry lacks minecraft:{name}"))
}

/// Exactly one `ClientboundSoundPacket` named `name`, returned.
pub(super) fn one_sound(events: &[Event], name: &str) -> Snd {
    let all: Vec<Snd> = sounds(events)
        .into_iter()
        .filter(|s| s.name == name)
        .collect();
    assert_eq!(all.len(), 1, "exactly one {name} sound: {all:?}");
    all[0].clone()
}

/// Asserts the first `EntityMotion` of `arrow` in `events` is the reversed
/// motion `ProjectileDeflection.REVERSE` (power 0.2: each component times
/// -0.1) produces from a hit at nominal speed `speed` on the arrow's
/// `tick`-th tick, after that tick's inertia and gravity. Tolerance: the
/// LpVec3 step `2 / 32766` (scale 1).
pub(super) fn assert_reversed(events: &[Event], arrow: i32, speed: f32, tick: u32) {
    let first = motions(events, arrow).first().copied().unwrap_or_else(|| {
        panic!(
            "no EntityMotion for the deflected arrow {arrow}:\n{}",
            quiet(events)
        )
    });
    let s = f64::from(speed) * ARROW_INERTIA.powi(tick as i32 - 1);
    let q = 2.0 / 32766.0;
    let (x_lo, x_hi) = (
        -0.1 * s * (1.0 + SPREAD) * ARROW_INERTIA,
        -0.1 * s * (1.0 - SPREAD) * ARROW_INERTIA,
    );
    assert!(
        first[0] >= x_lo - q && first[0] <= x_hi + q,
        "deflected arrow x motion {first:?} outside [{x_lo}, {x_hi}]"
    );
    assert!(
        first[1] < 0.0 && first[2].abs() <= 0.1 * s * SPREAD + q,
        "deflected arrow motion {first:?}: falling, negligible z"
    );
}
