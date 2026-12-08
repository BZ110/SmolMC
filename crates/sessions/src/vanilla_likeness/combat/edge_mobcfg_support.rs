//! Shared setup for the configured-mob and mob-side combat follow-ups
//! (`edge_mobcfg_*`). Status: awaiting independent validation.
//!
//! Builds on `edge_mobs_support` (arena, difficulty, `summon` /
//! `summon_configured`, decoders, `dual!`). Everything here sets
//! preconditions or ports a vanilla formula; nothing computes an expectation
//! from SmolMC.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `server/level/ServerPlayer.java` `tick` (level entity list: decrements
//!   `damageCooldownTime`) vs `doTick` (called from
//!   `server/network/ServerGamePacketListenerImpl.java` `tickPlayer`, i.e.
//!   after every level has ticked): `doTick` runs `Player.tick` →
//!   `LivingEntity.baseTick` (fire, effects) and `aiStep` → `travel`, then
//!   `absSnapTo(firstGood…)` restores the position but keeps the motion.
//!   A mob hit in the level phase of tick T is therefore followed by the
//!   victim's own fire/effect tick and travel step in the same tick T.
//! - `server/level/ServerEntity.java` `sendChanges` (start of the next tick's
//!   `ChunkMap` pass): `syncVelocity` (set by `Entity.markHurt`) sends
//!   `ClientboundSetEntityMotionPacket(entity)` to trackers and self with the
//!   motion as it is then, i.e. after the travel step of tick T.
//! - `world/entity/LivingEntity.java` `aiStep` (players: horizontal motion
//!   zeroed below `9.0E-6` squared, |y| below 0.003), `travelInAir`
//!   (`computeModifiedFriction(f, 1.0F) = clamp(1 − (1 − f)·1, 0, 1)`; block
//!   friction of grass 0.6F (`BlockBehaviour` default) while on ground, air
//!   drag 0.91F, vertical drag 0.98F, gravity attribute 0.08).
//! - `world/entity/Entity.java` `baseTick`: `remainingFireTicks > 0` and not
//!   fire immune → `hurtServer(onFire, 1.0F)` when `remaining % 20 == 0`,
//!   then `remaining − 1`; afterwards `setSharedFlagOnFire(remaining > 0)`.
//!   Fire-immune entities `clearFire()` instead.
use super::edge_mobs_support::*;
use super::formulas::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Mob spawn 3 blocks in front of the victim on the +x axis.
pub(super) const MOB_POS: [f64; 3] = [3.5, 64.0, 0.5];
/// NBT that only suppresses `finalizeSpawn` randomness (see `edge_mobs_support`).
pub(super) const PLAIN: &str = "{PersistenceRequired:1b}";
/// A fixed `UUID` (`Entity.load` reads `UUID` as an int array) for owners
/// that projectiles / fangs reference through their `Owner` int array.
pub(super) const OWNER_UUID: &str = "[I;1129,2258,3387,4516]";

/// `kill @e[type=minecraft:<kind>]` (`KillCommand`, gamemaster): stops a
/// configured attacker once its first hit has been observed. SmolMC has no
/// command source for it, so this panics there with MISSING FUNCTIONALITY
/// (after the assertions on the first hit have already run).
pub(super) async fn kill_all(b: &Backend, kind: &str) {
    match b {
        Backend::Stock(s) => {
            s.run(&format!("kill @e[type=minecraft:{kind}]"), "Killed")
                .await;
        }
        Backend::SmolMc(s) => s.console(&format!("kill @e[type=minecraft:{kind}]")).await,
    }
}

/// Runs a console-only setup command (gamerules, fills). SmolMC: MISSING.
pub(super) async fn console(b: &Backend, cmd: &str, expect: &str) {
    match b {
        Backend::Stock(s) => {
            s.run(cmd, expect).await;
        }
        Backend::SmolMc(s) => s.console(cmd).await,
    }
}

/// A player's UUID as the NBT int array (`UUIDUtil.uuidToIntArray`: four
/// big-endian ints, most significant first).
pub(super) fn uuid_nbt(u: [u8; 16]) -> String {
    let w = |i: usize| i32::from_be_bytes([u[i], u[i + 1], u[i + 2], u[i + 3]]);
    format!("[I;{},{},{},{}]", w(0), w(4), w(8), w(12))
}

/// `LivingEntity.computeModifiedFriction` with modifier 1.0F (float math).
fn modified_friction(f: f32) -> f32 {
    (1.0f32 - (1.0f32 - f) * 1.0f32).clamp(0.0, 1.0)
}

/// One server-side travel step of a grounded, input-less player on grass:
/// `aiStep` zeroing, then `travelInAir` (no collision: the motion leaves the
/// ground). Bit-faithful in the float/double mix of the source.
pub(super) fn grounded_player_travel(m: [f64; 3]) -> [f64; 3] {
    let mut m = m;
    if m[0] * m[0] + m[2] * m[2] < 9.0E-6 {
        m[0] = 0.0;
        m[2] = 0.0;
    }
    if m[1].abs() < 0.003 {
        m[1] = 0.0;
    }
    let friction = modified_friction(0.6f32) * modified_friction(0.91f32);
    let vertical = modified_friction(0.98f32);
    [
        m[0] * f64::from(friction),
        (m[1] - 0.08) * f64::from(vertical),
        m[2] * f64::from(friction),
    ]
}

/// Motion sent to a resting, grounded, unarmoured player hit by a mob that
/// stands on the +x side on the same z (`dealDefaultKnockback` direction
/// (1, 0)), plus `extra` from `causeExtraKnockback` along the mob's yaw,
/// plus `push_y` (`IronGolem.doHurtTarget`), after one travel step.
pub(super) fn mob_hit_motion(extra: f64, mob_yaw: f32, push_y: f64) -> [f64; 3] {
    let resting = [0.0, -0.08 * f64::from(0.98f32), 0.0];
    let mut m = knockback(resting, DEFAULT_KNOCKBACK, 1.0, 0.0, 0.0, true);
    if extra > 0.0 {
        let r = yaw_rad(mob_yaw);
        m = knockback(
            m,
            extra,
            f64::from(mth_sin(r)),
            -f64::from(mth_cos(r)),
            0.0,
            true,
        );
    }
    m[1] += push_y;
    grounded_player_travel(m)
}

/// SetEntityMotion values for `id` with arrival ticks.
pub(super) fn motions_at(ev: &[Event], id: i32) -> Vec<(u64, [f64; 3])> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityMotion { id: i, vel } if i == id => Some((e.tick, vel)),
            _ => None,
        })
        .collect()
}

/// Ticks at which entity `id`'s shared flags (index 0) were sent, with the
/// on-fire bit (`Entity.FLAG_ONFIRE` = bit 0).
pub(super) fn fire_flags(ev: &[Event], id: i32) -> Vec<(u64, bool)> {
    ev.iter()
        .flat_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => values
                .iter()
                .filter_map(|(k, v)| match (k, v) {
                    (0, MetaValue::Byte(b)) => Some((e.tick, b & 1 != 0)),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect()
}

/// (first tick the on-fire bit was sent set, first later tick it was sent clear).
pub(super) fn fire_window(ev: &[Event], id: i32) -> (Option<u64>, Option<u64>) {
    let f = fire_flags(ev, id);
    let on = f.iter().find(|x| x.1).map(|x| x.0);
    let off = on.and_then(|t| f.iter().find(|x| x.0 > t && !x.1).map(|x| x.0));
    (on, off)
}

/// DamageEvents for `victim` of damage type `name`, as ticks.
pub(super) fn hits_of(c: &Client, ev: &[Event], victim: i32, name: &str) -> Vec<u64> {
    let t = dmg_type(c, name);
    hits(ev, victim)
        .iter()
        .filter(|h| h.1 == t)
        .map(|h| h.0)
        .collect()
}

/// SetEquipment main-hand stacks for `id`: (tick, item, damage).
pub(super) fn mainhand_updates(ev: &[Event], id: i32) -> Vec<(u64, String, Option<i32>)> {
    let mut out = Vec::new();
    for e in ev {
        if let Cb::Equipment { id: target, slots } = &e.pkt
            && *target == id
        {
            for (slot, stack) in slots {
                if *slot == 0 {
                    out.push((e.tick, stack.name().to_string(), stack.damage()));
                }
            }
        }
    }
    out
}

/// Health from the last SetHealth at or before tick `t` in `ev`.
pub(super) fn health_at(ev: &[Event], t: u64) -> Option<f32> {
    ev.iter()
        .filter(|e| e.tick <= t)
        .filter_map(|e| match e.pkt {
            Cb::Health { health, .. } => Some(health),
            _ => None,
        })
        .last()
}

/// Distinct consecutive SetHealth values in `ev`.
pub(super) fn health_sequence(ev: &[Event]) -> Vec<f32> {
    let mut out: Vec<f32> = Vec::new();
    for e in ev {
        if let Cb::Health { health, .. } = e.pkt
            && out.last() != Some(&health)
        {
            out.push(health);
        }
    }
    out
}

/// `ClientboundEntityEventPacket`s for `id`: (tick, event).
pub(super) fn entity_events_at(ev: &[Event], id: i32) -> Vec<(u64, i8)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityEvent { id: i, event } if i == id => Some((e.tick, event)),
            _ => None,
        })
        .collect()
}

/// Waits for the first DamageEvent on the victim after `m`; returns its tick.
pub(super) async fn first_hit(b: &Backend, v: &Client, m: usize, max: u64, what: &str) -> u64 {
    let me = v.entity();
    b.until(v, max, what, move |st| {
        !hits(&st.events[m..], me).is_empty()
    })
    .await;
    hits(&v.events_since(m), me)[0].0
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Anchors hand-derived from the cited source.
    #[test]
    fn edge_mobcfg_support_anchors() {
        // Resting motion survives one travel step unchanged (floor collision
        // is not modelled here, so start from y = 0 as after the collision).
        let r = grounded_player_travel([0.0, 0.0, 0.0]);
        assert_eq!(r[1], -0.08 * f64::from(0.98f32));
        // Plain zombie hit: (−0.4·0.546, (0.3608 − 0.08)·0.98, 0); stock
        // wave 1 observed (−0.218, 0.275, 0).
        let m = mob_hit_motion(0.0, 90.0, 0.0);
        assert!(
            (m[0] + 0.2184).abs() < 1e-6 && (m[1] - 0.275184).abs() < 1e-5 && m[2] == 0.0,
            "{m:?}"
        );
        // Knockback I / II: x −0.7·0.546 / −1.2·0.546, y (0.4 − 0.08)·0.98.
        let k1 = mob_hit_motion(0.5, 90.0, 0.0);
        let k2 = mob_hit_motion(1.0, 90.0, 0.0);
        assert!(
            (k1[0] + 0.3822).abs() < 1e-5 && (k1[1] - 0.3136).abs() < 1e-5,
            "{k1:?}"
        );
        assert!(
            (k2[0] + 0.6552).abs() < 1e-5 && (k2[1] - 0.3136).abs() < 1e-5,
            "{k2:?}"
        );
        assert_eq!(
            uuid_nbt([0, 0, 0, 1, 255, 255, 255, 255, 0, 0, 0, 0, 128, 0, 0, 0]),
            "[I;1,-1,0,-2147483648]"
        );
    }
}
