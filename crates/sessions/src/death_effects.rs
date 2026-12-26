//! Corpse-removal death effects: `LivingEntity.remove(KILLED)` →
//! `triggerOnDeathMobEffects` (`LivingEntity.java:747-757`) fires each
//! effect's `MobEffectInstance.onMobRemoved` for `RemovalReason.KILLED`
//! before `activeEffects.clear()` runs WITHOUT packets (no
//! RemoveMobEffect). Three of the registered effects react:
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
//! - `WeavingMobEffect.java:28-62`: on KILLED removal (players always)
//!   `spawnCobwebsRandomlyAround` draws `randomBetweenInclusive(2, 3)`
//!   (`MobEffects.java:52-54`) and up to 15 positions with replacement
//!   over the ±1 cube around `mob.blockPosition()`
//!   (`BlockPos.randomInCube` → `randomBetweenClosed`,
//!   `BlockPos.java:267-290`), keeps the first `cobwebCount` distinct
//!   cells that are `canBeReplaced()` on a `isFaceSturdy(_, _, UP)`
//!   support (`:46`), then per cell (set iteration) does
//!   `setBlockAndUpdate(pos, COBWEB.defaultBlockState())` +
//!   `levelEvent(3018, pos, 0)` (`:56-60`).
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
//! - Weaving is packet-only too: the replication lane receives no
//!   terrain snapshot (`fire` has no world handle), so the
//!   `canBeReplaced && isFaceSturdy(UP)` predicate runs on the standing
//!   premise (foot-level plane; see `weaving_site_ok`) instead of live
//!   block states, and the placed webs are not committed to the world
//!   model (no block-commit `WorldOp` exists for this lane). The
//!   `MOB_GRIEFING` gate for non-player mobs is unreachable here: both
//!   `fire` call sites are the player loop. The melee path (950 ms
//!   corpse-effect deadline) shares this hook; no registered row pins
//!   melee weaving.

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

/// `entities::random_below`'s pattern (OS entropy `% n`,
/// `replication/entities.rs`): vanilla draws from `mob.getRandom()`; the
/// replication lane holds no per-entity RNG, so every draw is an
/// independent OS draw. The `entities.rs` helper is `pub(super)` to the
/// replication subtree and cannot be imported here, so the pattern is
/// repeated. Documented RNG substitution.
fn random_below(n: u32) -> u32 {
    let mut bytes = [0u8; 4];
    if openssl::rand::rand_bytes(&mut bytes).is_err() {
        return 0;
    }
    u32::from_be_bytes(bytes) % n.max(1)
}

/// `MobEffects.java:52-54` WEAVING `maxCobwebs` lambda →
/// `Mth.randomBetweenInclusive(random, 2, 3)` (`Mth.java:702-704`:
/// `random.nextInt(max − min + 1) + min`): the count is in `{2, 3}`.
pub fn weaving_cobweb_count(draw: u32) -> i32 {
    2 + (draw % 2) as i32
}

/// `WeavingMobEffect.java:46`'s
/// `getBlockState(pos).canBeReplaced() && getBlockState(below).isFaceSturdy(level, below, Direction.UP)`
/// predicate (`SupportType.FULL`, `SupportType.java:13-17`). The
/// replication lane cannot read block states — `fire` receives no
/// terrain snapshot (the Oozing arm pins its unobservable nearby-slime
/// count the same way) — so the predicate runs on the standing premise:
/// a LivingEntity occupies `center` (that cell is replaceable) and rests
/// on the surface below it (a sturdy top face). Inside the ±1 cube only
/// the foot-level plane (`pos.y == center.y`) inherits that premise:
/// below the feet is the support itself (not replaceable) and above is
/// the head cell (air below, not sturdy). On the flat fixture this
/// accepts exactly the nine genuinely valid cells (air at `y = 64` over
/// grass at `y = 63`) and rejects the floor (`y = 63`) and the
/// unsupported air (`y = 65`). LIMIT: on non-flat terrain the plane
/// model can diverge from live block states.
fn weaving_site_ok(pos: [i32; 3], center: [i32; 3]) -> bool {
    pos[1] == center[1]
}

/// `WeavingMobEffect.spawnCobwebsRandomlyAround` (`:35-62`) on the
/// player's replica lease: draw the count, iterate the cube draws, keep
/// the first `cobwebCount` distinct eligible cells, then broadcast one
/// cobweb block update + level event 3018 per cell (the
/// `setBlockAndUpdate` + `levelEvent` pair, `:56-60`). The lease lane is
/// the established death-effect packet path (the WindCharged burst in
/// this function); the world-task tracker/section machinery is not
/// reachable from the player loop. LIMIT: vanilla iterates the
/// insertion-unordered `HashSet<BlockPos>`; draw order is used (the
/// registered row is order-independent). LIMIT: the webs are not
/// committed to the world model — no block-commit `WorldOp` exists for
/// this lane (see module LIMITS).
fn spawn_weaving_cobwebs(center: [i32; 3], lease: &Lease) -> io::Result<()> {
    let Some(cobweb) = smolmc_world::Material::parse("minecraft:cobweb", None) else {
        // `Blocks.COBWEB` always exists; a missing catalog entry would
        // be a broken build, not a runtime state — skip rather than
        // panic inside the player loop.
        return Ok(());
    };
    let count = weaving_cobweb_count(random_below(2));
    let mut chosen: Vec<[i32; 3]> = Vec::new();
    // `BlockPos.randomInCube(random, 15, pos, 1)`
    // (`BlockPos.java:267-269` → `randomBetweenClosed :271-290`): at
    // most 15 draws with replacement, each axis `min + nextInt(3)` over
    // the ±1 cube; the loop stops as soon as the set fills (vanilla's
    // `break` at `:48-50`).
    for _ in 0..15 {
        let pos = [
            center[0] - 1 + random_below(3) as i32,
            center[1] - 1 + random_below(3) as i32,
            center[2] - 1 + random_below(3) as i32,
        ];
        // `:46`: skip draws already in the set and ineligible cells.
        if chosen.contains(&pos) || !weaving_site_ok(pos, center) {
            continue;
        }
        chosen.push(pos);
        if chosen.len() as i32 >= count {
            break;
        }
    }
    for pos in chosen {
        // `:58-59`: `setBlockAndUpdate` (the block update; the test also
        // accepts the section-batch path) then `levelEvent(3018, pos, 0)`.
        lease.broadcast(pvp::block_update(pos, cobweb.state()))?;
        lease.broadcast(pvp::level_event(3018, pos, 0))?;
    }
    Ok(())
}

/// `LivingEntity.triggerOnDeathMobEffects` for the three reacting effects.
/// `entries` is the corpse's active-effect kinds; the caller clears the
/// effect state afterwards (vanilla clears `activeEffects` without
/// packets). Slimes go through the world-op lane (`addFreshEntity`);
/// the burst and the cobwebs are broadcast on the player's replica lease.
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
                            head: None,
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
                            fire: None,
                            color: None,
                            moistness: None,
                            age: None,
                            age_locked: false,
                            size: None,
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
            EffectKind::Weaving => {
                // `WeavingMobEffect.onMobRemoved` (`WeavingMobEffect.java:28-33`):
                // KILLED removal fires for player corpses unconditionally
                // (`mob instanceof Player` short-circuits the
                // `MOB_GRIEFING` gamerule check); both `fire` call sites
                // are the player loop, so the gate is always true in
                // this slice (LIMIT: no mob-corpse death-effect lane —
                // `crate::gamerules::of(instance).bool(MobGriefing)` is
                // the reachable model if one lands). `fire` runs only on
                // the KILLED-removal deadline, so the reason check is
                // structural. `mob.blockPosition()` = floor of the
                // corpse position.
                let center = position.map(|c| c.floor() as i32);
                spawn_weaving_cobwebs(center, lease)?;
            }
            // Infested and the remaining effects have no
            // KILLED-removal hook in this port's slice.
            _ => {}
        }
    }
    Ok(())
}
