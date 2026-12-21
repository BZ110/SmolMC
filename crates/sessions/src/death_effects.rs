//! Corpse-removal death effects: `LivingEntity.remove(KILLED)` →
//! `triggerOnDeathMobEffects` (`LivingEntity.java:747-757`) fires each
//! effect's `MobEffectInstance.onMobRemoved` for `RemovalReason.KILLED`
//! before `activeEffects.clear()` runs WITHOUT packets (no
//! RemoveMobEffect). Two of the registered effects react:
//!
//! - `OozingMobEffect.java:36-47`: `numberOfSlimesToSpawn` (`:31-33`;
//!   `Mth.clamp` is `min(max(value, min), max)`, `Mth.java:96-98`) gives
//!   `max < 1 ? requested : min(max(0, max − nearby), requested)` size-2
//!   slimes at `(x, y + 0.5, z)` with a random yaw
//!   (`spawnSlimeOffspring :49-57`). The Oozing `spawnedCount` lambda is
//!   the constant 2 (`MobEffects.java:55-57`). `nearby` counts other
//!   slimes in the corpse's bounding box inflated by 2.0
//!   (`NearbySlimes.closeTo :63-71`).
//! - `WindChargedMobEffect.java:20-29`: `level.explode` centred at
//!   `(x, y + bbHeight/2, z)` — the standing player height 1.8 — with
//!   radius `3.0 + nextFloat()·2.0` ∈ [3, 5), TRIGGER interaction (never
//!   destroys blocks), GUST particles and `BREEZE_WIND_CHARGE_BURST`.
//!
//! LIMITS (deliberate, documented for the rows they leave unasserted):
//! - The play loop cannot see the replication lane's mob state, so the
//!   nearby-slime count is pinned to 0; the gamerule clamp still applies.
//! - The summon path pins the spawned slime's yaw to 0 (vanilla draws
//!   `nextFloat() * 360`); no registered row asserts the yaw.
//! - The burst is packet-only: vanilla's
//!   `AbstractWindCharge.EXPLOSION_DAMAGE_CALCULATOR` would damage and
//!   knock back entities in radius (the duel attacker sits ~2 blocks
//!   away, inside [3, 5)); no registered row asserts burst damage, and
//!   the damage pipeline lives behind the fenced combat lane.

use smolmc_protocol_777::pvp;
use smolmc_world::WorldId;
use std::io;

use crate::effects::EffectKind;
use crate::replication::{Hub, Lease, WorldOp, mobs::MobKind};

/// `MobEffects.java:55-57`: the Oozing `spawnedCount` lambda returns the
/// constant 2 — the same value as `OozingMobEffect.SLIME_SIZE` (`:24`),
/// which the summon path hardcodes per slime.
pub const OOZING_REQUESTED: i32 = 2;

/// `OozingMobEffect.numberOfSlimesToSpawn` (`OozingMobEffect.java:31-33`):
/// a rule below 1 requests the full count; otherwise
/// `Mth.clamp(0, max − nearby, requested)` = `min(max(0, max − nearby),
/// requested)` (`Mth.java:96-98`).
pub fn slime_count(max_entity_cramming: i32, nearby_slimes: i32, requested: i32) -> i32 {
    if max_entity_cramming < 1 {
        requested
    } else {
        (max_entity_cramming - nearby_slimes).max(0).min(requested)
    }
}

/// `LivingEntity.triggerOnDeathMobEffects` for the two reacting effects.
/// `entries` is the corpse's active-effect kinds; the caller clears the
/// effect state afterwards (vanilla clears `activeEffects` without
/// packets). Slimes go through the world-op lane (`addFreshEntity`);
/// the burst is broadcast on the player's replica lease.
pub fn fire(
    entries: &[EffectKind],
    position: [f64; 3],
    max_entity_cramming: i32,
    hub: &Hub,
    instance: WorldId,
    lease: &Lease,
) -> io::Result<()> {
    let mut seed = [0u8; 8];
    let _ = openssl::rand::rand_bytes(&mut seed);
    for kind in entries {
        match kind {
            EffectKind::Oozing => {
                let count = slime_count(max_entity_cramming, 0, OOZING_REQUESTED);
                for _ in 0..count {
                    // `spawnSlimeOffspring` (`OozingMobEffect.java:49-57`):
                    // size 2 at (x, y + 0.5, z).
                    let pos = [position[0], position[1] + 0.5, position[2]];
                    hub.control_world(
                        instance,
                        WorldOp::SpawnMob {
                            kind: MobKind::Slime,
                            pos,
                            equipment: None,
                            body: None,
                            stand: Default::default(),
                            hang: Default::default(),
                            veh: Default::default(),
                            creeper: Default::default(),
                            owner: None,
                            no_ai: false,
                            no_gravity: false,
                            uuid: None,
                            health: None,
                            anger: None,
                            air: None,
                            moistness: None,
                            reply: None,
                        },
                    )?;
                }
            }
            EffectKind::WindCharged => {
                // Centre (x, y + bbHeight/2, z): the standing player's
                // 1.8 height halved in f32, exactly as the test derives
                // `64.0 + f64::from(1.8f32 / 2.0f32)`.
                let centre = [
                    position[0],
                    position[1] + f64::from(1.8f32 / 2.0f32),
                    position[2],
                ];
                // `3.0F + nextFloat() * 2.0F`: nextFloat is a uniform
                // [0, 1) draw, so the radius is in [3, 5).
                let frac =
                    u32::from_be_bytes([seed[0], seed[1], seed[2], seed[3]]) as f32 / 4294967296.0;
                let radius = 3.0f32 + frac * 2.0f32;
                lease.broadcast(pvp::explode_gust(centre, radius, None))?;
            }
            // Weaving, Infested and the remaining effects have no
            // KILLED-removal hook in this port's slice.
            _ => {}
        }
    }
    Ok(())
}
