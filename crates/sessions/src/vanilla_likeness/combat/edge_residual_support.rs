//! Shared setup for the residual combat slice (`edge_residual_*`): the last
//! coverable gaps of `docs/vanilla-likeness/areas/combat-edge_audit.md`
//! (section 5 and its open question). Status: every test using these is
//! AWAITING INDEPENDENT VALIDATION.
//!
//! Nothing here computes an expected value from SmolMC. The helpers trigger
//! mechanics (commands, client packets, block fixtures), decode packets, and
//! hold one bit-faithful port of vanilla server-side elytra travel
//! (`glide_*`), derived only from `unz/net/minecraft/` (paths below are
//! relative to it).
use super::edge_mobs_support::{Diff, set_difficulty};
use super::pvp_support::{equip, op_command};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// `UUIDUtil.CODEC` int-array form `[I;a,b,c,d]` (four big-endian ints) of
/// the client's profile UUID, for `Target`, `Owner` and `angry_at` NBT.
pub(super) fn uuid_nbt(c: &Client) -> String {
    let u = c.uuid();
    let w: Vec<String> = (0..4)
        .map(|i| {
            i32::from_be_bytes([u[4 * i], u[4 * i + 1], u[4 * i + 2], u[4 * i + 3]]).to_string()
        })
        .collect();
    format!("[I;{}]", w.join(","))
}

/// DamageEvents for `victim` as (damage type name, cause id, direct id) in
/// arrival order; names from the observer's synced `minecraft:damage_type`
/// registry, ids as decoded (`-1` = none; the packet carries id + 1).
pub(super) fn typed(observer: &Client, ev: &[Event], victim: i32) -> Vec<(String, i32, i32)> {
    let table = observer
        .st()
        .registries
        .get("minecraft:damage_type")
        .cloned()
        .unwrap_or_default();
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                ..
            } if id == victim => Some((
                table
                    .get(source_type as usize)
                    .cloned()
                    .unwrap_or_else(|| format!("<unknown {source_type}>")),
                cause,
                direct,
            )),
            _ => None,
        })
        .collect()
}
/// Arrival ticks of the DamageEvents for `victim`.
pub(super) fn hit_ticks(ev: &[Event], victim: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent { id, .. } if id == victim => Some(e.tick),
            _ => None,
        })
        .collect()
}
/// Health of the first SetHealth that arrives after the first DamageEvent
/// for `victim` in `ev` (`ServerPlayer.doTick` sends it in the same player
/// tick that applied the damage).
pub(super) fn health_after_first_hit(ev: &[Event], victim: i32) -> Option<f32> {
    let i = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == victim))?;
    ev[i..].iter().find_map(|e| match e.pkt {
        Cb::Health { health, .. } => Some(health),
        _ => None,
    })
}

/// Bounded wait in bulk steps of `chunk` ticks (stock: one `tick step
/// <chunk>` per step) until `pred` holds on `c`'s state; at most `max`
/// ticks. Returns the ticks advanced. Panics with `what` on timeout.
pub(super) async fn wait_bulk(
    b: &Backend,
    c: &Client,
    max: u64,
    chunk: u64,
    what: &str,
    pred: impl Fn(&crate::vanilla_likeness::harness::ClientState) -> bool,
) -> u64 {
    b.quiet().await;
    let mut t = 0;
    loop {
        if pred(&c.st()) {
            return t;
        }
        assert!(
            t < max,
            "`{what}` not reached within {max} ticks (stock={}); last events:\n{}",
            b.is_stock(),
            tail(c, 40)
        );
        b.tick_bulk(chunk).await;
        t += chunk;
    }
}

/// Fills the box `a..=b` with `block` (stock `/fill`; SmolMC block fixture
/// per cell). A precondition only.
pub(super) async fn fill(b: &Backend, a: [i32; 3], z: [i32; 3], block: &str) {
    match b {
        Backend::Stock(s) => s.fill(a, z, &format!("minecraft:{block}")).await,
        Backend::SmolMc(_) => {
            for x in a[0].min(z[0])..=a[0].max(z[0]) {
                for y in a[1].min(z[1])..=a[1].max(z[1]) {
                    for zz in a[2].min(z[2])..=a[2].max(z[2]) {
                        b.set_block([x, y, zz], block, &[]).await;
                    }
                }
            }
        }
    }
}

/// Joins `who` (name, feet position, yaw), freezes stock, applies the
/// `edge_mobs_support::arena` environment (natural regeneration off, no
/// natural monsters, time 18000) and `diff`, places every player with a
/// teleport plus one on-ground position packet, clears the inventories
/// and ends with every player at 20 health.
pub(super) async fn crowd(b: &Backend, diff: Diff, who: &[(&str, [f64; 3], f32)]) -> Vec<Client> {
    let mut cs = Vec::new();
    for (name, _, _) in who {
        cs.push(b.join(name).await);
    }
    b.freeze().await;
    match b {
        Backend::Stock(s) => {
            s.run(
                "gamerule natural_health_regeneration false",
                "natural_health_regeneration",
            )
            .await;
            s.run("gamerule spawn_monsters false", "spawn_monsters")
                .await;
            s.time_set(18_000).await;
            s.step(1).await;
        }
        Backend::SmolMc(s) => s.fixture_time(18_000, true).await,
    }
    set_difficulty(b, &cs[0], diff).await;
    for (c, (name, pos, yaw)) in cs.iter().zip(who) {
        b.move_player(c, name, *pos, Some((*yaw, 0.0))).await;
        c.send_all(vec![
            out::move_pos_rot(*pos, *yaw, 0.0, true),
            out::client_tick_end(),
        ]);
    }
    b.quiet().await;
    for (c, (name, _, _)) in cs.iter().zip(who) {
        equip(b, c, name, &[]).await;
        if let Backend::SmolMc(s) = b {
            s.fixture_vitals(c, 20.0, 17, 0.0, 0.0).await;
        }
    }
    b.tick_bulk(2).await;
    for c in &cs {
        assert_health(c, 20.0, "PRECONDITION: player starts at full health");
        c.assert_healthy();
    }
    cs
}

/// `/gamerule <rule> <value>` (console on stock, operator gate on SmolMC).
pub(super) async fn rule(b: &Backend, op: &Client, name: &str, value: &str) {
    op_command(
        b,
        op,
        &format!("gamerule {name} {value}"),
        &format!("is now set to {value}"),
        &format!("commands.gamerule.set[{name},{value}]"),
    )
    .await;
}

// --------------------------------------------------------------- elytra

/// `ServerboundPlayerCommandPacket.Action.START_FALL_FLYING` ordinal
/// (`STOP_SLEEPING, START_SPRINTING, STOP_SPRINTING, START_RIDING_JUMP,
/// STOP_RIDING_JUMP, OPEN_INVENTORY, START_FALL_FLYING`).
pub(super) const START_FALL_FLYING: i32 = 6;
/// `Entity.FLAG_FALL_FLYING` = 7: shared-flags bit `1 << 7`.
pub(super) const FLAG_FALL_FLYING: u8 = 1 << 7;
/// Half the player width: `EntityDimensions` width `0.6F` halved in
/// double (`Entity.makeBoundingBox`), so the box face sits this far in
/// front of the feet position.
pub(super) const HALF_WIDTH: f64 = 0.6f32 as f64 / 2.0;

/// The resting server-player motion of wave 1 (stock-proven):
/// `LivingEntity.travelInAir` on the ground: the move collides, the block
/// zeroes y (`Block.updateEntityMovementAfterFallOn`), then
/// `(0 - 0.08) * 0.98F` (`computeModifiedFriction(0.98F, 1.0F)`).
pub(super) fn resting_y() -> f64 {
    (0.0 - 0.08) * (0.98f32 as f64)
}

/// One `LivingEntity.updateFallFlyingMovement` for a player looking along
/// +z with pitch 0 (yaw 0, xRot 0): `Entity.calculateViewVector` reads
/// `Mth.SIN[0] = 0` and `Mth.SIN[16384] = 1`, so the look vector is
/// exactly (0, -0.0, 1), its horizontal length 1, `leanAngle` 0 and
/// `liftForce = cos(0)^2 = 1`; gravity is the `minecraft:gravity`
/// attribute default 0.08. Same operation order as the Java source.
pub(super) fn glide_update(m: [f64; 3]) -> [f64; 3] {
    let (lx, lz, look_hor) = (0.0f64, 1.0f64, 1.0f64);
    let lift = 1.0f64;
    let gravity = 0.08f64;
    let move_hor = (m[0] * m[0] + m[2] * m[2]).sqrt();
    let (mut x, mut y, mut z) = (m[0], m[1], m[2]);
    y += gravity * (-1.0 + lift * 0.75);
    if y < 0.0 && look_hor > 0.0 {
        let convert = y * -0.1 * lift;
        x += lx * convert / look_hor;
        y += convert;
        z += lz * convert / look_hor;
    }
    // leanAngle < 0 branch skipped: leanAngle is exactly 0.
    x += (lx / look_hor * move_hor - x) * 0.1;
    z += (lz / look_hor * move_hor - z) * 0.1;
    [
        x * 0.9900000095367432,
        y * 0.9800000190734863,
        z * 0.9900000095367432,
    ]
}

/// Free glide (no collision) from the resting motion: for each player tick
/// `t = 1..=n` the horizontal speed at the start of `travelFallFlying`
/// (`lastSpeed`, after `LivingEntity.aiStep`'s player clamp
/// `horizontalDistanceSqr < 9.0E-6 → 0` and `|y| < 0.003 → 0`) and the z
/// motion that `move` then applies.
pub(super) fn glide_sequence(n: usize) -> Vec<(f64, f64)> {
    let mut m = [0.0, resting_y(), 0.0];
    let mut out = Vec::new();
    for _ in 0..n {
        if m[0] * m[0] + m[2] * m[2] < 9.0E-6 {
            m[0] = 0.0;
            m[2] = 0.0;
        }
        if m[1].abs() < 0.003 {
            m[1] = 0.0;
        }
        let last = (m[0] * m[0] + m[2] * m[2]).sqrt();
        m = glide_update(m);
        out.push((last, m[2]));
    }
    out
}
/// Gap between the player's box face and the wall that makes the first
/// collision happen on player tick `n` (1-based): the midpoint between the
/// z distances moved on ticks `n - 1` and `n`.
pub(super) fn wall_gap(n: usize) -> f64 {
    let s = glide_sequence(n);
    (s[n - 2].1 + s[n - 1].1) / 2.0
}
/// `LivingEntity.handleFallFlyingCollisions` for the tick-`n` collision:
/// the motion is +z only and the collision zeroes it
/// (`Entity.restituteMovementAfterCollisions` with bounciness 0), so the
/// speed loss is `lastSpeed`; `dmg = (float) (diff * 10.0 - 3.0)`.
pub(super) fn wall_damage(n: usize) -> f32 {
    let s = glide_sequence(n);
    (s[n - 1].0 * 10.0 - 3.0) as f32
}

#[test]
fn edge_residual_glide_port_anchors() {
    // Independent hand run of the same source (double arithmetic):
    // tick 1 from rest: y -0.0784 - 0.02 = -0.0984; convert 0.00984;
    // z = (0.00984 - 0.000984) * 0.99F.
    let s = glide_sequence(80);
    assert_eq!(s[0].0, 0.0);
    assert!((s[0].1 - 0.00876744022041321).abs() < 1e-17, "{}", s[0].1);
    // Threshold pair: lastSpeed crosses 0.3 between ticks 26 and 27.
    assert!(s[25].0 < 0.3 && s[26].0 > 0.3, "{:?} {:?}", s[25], s[26]);
    assert_eq!(wall_damage(26), -0.07551258f32);
    assert_eq!(wall_damage(27), 0.043515377f32);
    // Sound pair: (int) dmg 4 vs 5 (`getFallDamageSound`: dmg > 4 → big).
    assert_eq!(wall_damage(79) as i32, 4);
    assert_eq!(wall_damage(80) as i32, 5);
    // Every chosen gap separates the free move of tick n - 1 from the
    // colliding move of tick n by far more than `Mth.equal`'s 1.0E-5.
    for n in [26, 27, 79, 80] {
        let g = wall_gap(n);
        let s = glide_sequence(n);
        assert!(
            g - s[n - 2].1 > 1e-3 && s[n - 1].1 - g > 1e-3,
            "tick {n}: gap {g} vs {:?}",
            &s[n - 2..]
        );
    }
    assert_eq!(resting_y(), -0.0784000015258789);
}
