//! `WindCharge.explode` TRIGGER block interaction for player-thrown wind
//! charges: the `ServerExplosion` ray set (`calculateExplodedPositions`) and
//! the `onExplosionHit` dispatch (`interactWithBlocks`), applied to the
//! redstone/openable overrides only. Blocks are never destroyed: the default
//! `BlockBehaviour.onExplosionHit` skips destruction for
//! `BlockInteraction.TRIGGER_BLOCK` (BlockBehaviour.java:160-161).
//!
//! LIMIT (deviations, accepted):
//! - SmolMC has no level RNG, so each explosion seeds a deterministic
//!   SplitMix64 from the impact coordinates, projectile id and age instead of
//!   `level.random` (vanilla draws one 24-bit `nextFloat` per shell ray).
//! - No block scheduler exists, so the pressed button's
//!   `scheduleTick(ticksToStayPressed)` release (30 ticks for oak,
//!   Blocks.java:945-947) is not modelled; the button stays powered.
//! - Per-block toggle sounds and `gameEvent`s (lever click, button click,
//!   door/trapdoor open, candle extinguish) are not sent.
//! - `BeehiveBlock`/`BellBlock`/`CreakingHeartBlock` overrides change no
//!   block state (bees/bell ring/creaking heart) and are out of scope.
//! - Waterlogged-block fluid blending is irrelevant: the calculator's immune
//!   ternary short-circuits the super block/fluid resistance path.
//! - The burst centre is the projectile sim's `impact` (last substep outside
//!   the hit box), approximating vanilla's
//!   `hitResult.getLocation() + 0.25 * normal` (AbstractWindCharge.java:
//!   107-119).

use super::entities::WorldCtx;
use super::*;
use smolmc_world::{Material, collision::TerrainSnapshot};

/// `WindCharge.RADIUS` (WindCharge.java:30).
const WIND_CHARGE_RADIUS: f32 = 1.2;

/// Deterministic per-explosion RNG (see module LIMIT). SplitMix64.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Java `RandomSource.nextFloat` resolution: 24 uniform bits in [0, 1).
    fn next_float(&mut self) -> f32 {
        (self.next_u64() as u32 >> 8) as f32 * (1.0 / 16777216.0)
    }
}

fn seed(center: [f64; 3], id: i32, age: u32) -> u64 {
    let mut h = 0x243F_6A88_85A3_08D3u64;
    for b in center
        .iter()
        .flat_map(|x| x.to_bits().to_le_bytes())
        .chain((id as u64).to_le_bytes())
        .chain(u64::from(age).to_le_bytes())
    {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3);
    }
    h ^ (h >> 29)
}

/// `SimpleExplosionDamageCalculator.getBlockExplosionResistance`
/// (SimpleExplosionDamageCalculator.java:25-31): the immune-blocks ternary
/// short-circuits — with `#blocks_wind_charge_explosions` present (barrier,
/// bedrock — tags/block/blocks_wind_charge_explosions.json) only tag members
/// get resistance (3600000.0F); every other block yields `Optional.empty()`,
/// so the `ExplosionDamageCalculator` super path (block/fluid resistance,
/// ExplosionDamageCalculator.java:16-18) is UNREACHABLE for wind charges.
fn explosion_resistance(mat: Material) -> Option<f32> {
    let name = mat.info().name;
    if name == "minecraft:barrier" || name == "minecraft:bedrock" {
        Some(3600000.0)
    } else {
        None
    }
}

/// `ServerExplosion.calculateExplodedPositions` (ServerExplosion.java:116-166):
/// 16^3 shell rays, per-ray `radius * (0.7F + nextFloat() * 0.6F)` f32 power,
/// 0.22500001F decrement per step, `(resistance + 0.3F) * 0.3F` f32 subtraction
/// inside resistant blocks, f64 position advance `dir * 0.30000001192092896D`;
/// every position with positive remaining power is collected (the wind-charge
/// calculator's `shouldBlockExplode` is unconditionally true).
///
/// LIMIT: the vanilla (0,0,0) shell ray divides 0/0 into NaN; Java `(int)NaN`
/// and Rust `f64::NAN as i32` both yield 0, so the port reproduces the same
/// (harmless) origin-cell behaviour.
fn exploded_positions(center: [f64; 3], terrain: &TerrainSnapshot, rng: &mut Rng) -> Vec<[i32; 3]> {
    let mut set: HashSet<[i32; 3]> = HashSet::new();
    for xx in 0..16u32 {
        for yy in 0..16u32 {
            for zz in 0..16u32 {
                if !(xx == 0 || xx == 15 || yy == 0 || yy == 15 || zz == 0 || zz == 15) {
                    continue;
                }
                let mut xd = ((xx as f32) / 15.0f32 * 2.0f32 - 1.0f32) as f64;
                let mut yd = ((yy as f32) / 15.0f32 * 2.0f32 - 1.0f32) as f64;
                let mut zd = ((zz as f32) / 15.0f32 * 2.0f32 - 1.0f32) as f64;
                let d = (xd * xd + yd * yd + zd * zd).sqrt();
                xd /= d;
                yd /= d;
                zd /= d;
                let mut remaining = WIND_CHARGE_RADIUS * (0.7f32 + rng.next_float() * 0.6f32);
                let mut p = center;
                while remaining > 0.0f32 {
                    let pos = [
                        p[0].floor() as i32,
                        p[1].floor() as i32,
                        p[2].floor() as i32,
                    ];
                    if !terrain.base.bounds.contains(pos) {
                        break;
                    }
                    if let Some(r) = explosion_resistance(terrain.block(pos)) {
                        remaining -= (r + 0.3f32) * 0.3f32;
                    }
                    if remaining > 0.0f32 {
                        set.insert(pos);
                    }
                    p[0] += xd * 0.30000001192092896f64;
                    p[1] += yd * 0.30000001192092896f64;
                    p[2] += zd * 0.30000001192092896f64;
                    remaining -= 0.225f32;
                }
            }
        }
    }
    set.into_iter().collect()
}

/// The state with every property of `m` except `key` (which takes `value`).
/// `Material::parse` requires the full assignment (block.rs:714-720), so it is
/// rebuilt from the current state's own `key=value,...` string.
fn with_property(m: Material, key: &str, value: &str) -> Option<Material> {
    let info = m.info();
    let mut parts: Vec<String> = Vec::new();
    let current = info.properties.as_str();
    if !current.is_empty() {
        for pair in current.split(',') {
            if let Some((k, v)) = pair.split_once('=')
                && k != key
            {
                parts.push(format!("{k}={v}"));
            }
        }
    }
    parts.push(format!("{key}={value}"));
    Material::parse(info.name, Some(&parts.join(",")))
}

fn flipped(mat: Material, key: &str) -> Option<(&'static str, Material)> {
    let cur = mat.property(key)?;
    let next = if cur == "true" { "false" } else { "true" };
    Some((next, with_property(mat, key, next)?))
}

/// `ServerExplosion.interactWithBlocks` (ServerExplosion.java:232-254,
/// 274-280, 305-307) dispatch over the ray set. Order is irrelevant: every
/// position appears once and each override toggles independently (vanilla
/// shuffles the list, :234). Overrides:
/// - `LeverBlock.onExplosionHit` (LeverBlock.java:78-84): `pull` cycles
///   POWERED unconditionally when `canTriggerBlocks()`.
/// - `ButtonBlock.onExplosionHit` (ButtonBlock.java:81-87): press when
///   `!POWERED` (sets POWERED=true, :89-95).
/// - `DoorBlock.onExplosionHit` (DoorBlock.java:78-84): only the LOWER half,
///   oak (`BlockSetType("oak")` 1-arg ctor → `canOpenByWindCharge=true`,
///   BlockSetType.java:36-38,60), `!POWERED` → `setOpen(!open)`; the upper
///   half syncs through `updateShape`, so both halves are toggled here.
/// - `TrapDoorBlock.onExplosionHit` (TrapDoorBlock.java:93-99): `!POWERED`
///   → cycle OPEN.
/// - `FenceGateBlock.onExplosionHit` (FenceGateBlock.java:165-175): `!POWERED`
///   → toggle OPEN.
/// - `AbstractCandleBlock.onExplosionHit` (AbstractCandleBlock.java:94-100):
///   LIT → extinguish (LIT=false).
/// Everything else: the default override skips TRIGGER destruction
/// (BlockBehaviour.java:160-161) — no edit.
fn collect_edits(positions: &[[i32; 3]], terrain: &TerrainSnapshot) -> Vec<([i32; 3], Material)> {
    let mut edits = Vec::new();
    for pos in positions {
        let mat = terrain.block(*pos);
        let name = mat.info().name;
        if name == "minecraft:lever" {
            if let Some((_, nm)) = flipped(mat, "powered") {
                edits.push((*pos, nm));
            }
        } else if name.ends_with("_button") {
            if mat.property("powered") != Some("true")
                && let Some(nm) = with_property(mat, "powered", "true")
            {
                edits.push((*pos, nm));
            }
        } else if mat.is_oak_door() {
            if mat.is_oak_door_lower() && mat.property("powered") != Some("true") {
                edits.push((*pos, mat.oak_door_toggle()));
                let partner = [pos[0], pos[1] + 1, pos[2]];
                let pm = terrain.block(partner);
                if pm.is_oak_door() {
                    edits.push((partner, pm.oak_door_toggle()));
                }
            }
        } else if mat.is_oak_trapdoor() {
            if mat.property("powered") != Some("true") {
                edits.push((*pos, mat.oak_trapdoor_toggle()));
            }
        } else if name.ends_with("_fence_gate") {
            if mat.property("powered") != Some("true")
                && let Some((_, nm)) = flipped(mat, "open")
            {
                edits.push((*pos, nm));
            }
        } else if name == "minecraft:candle" || name.ends_with("_candle") {
            if mat.property("lit") == Some("true")
                && let Some(nm) = with_property(mat, "lit", "false")
            {
                edits.push((*pos, nm));
            }
        }
    }
    edits
}

/// Entry point from the `ThrowableKind::WindCharge` hit branch
/// (entities.rs): `WindCharge.explode` → `ServerLevel.explode(..., TRIGGER, ...)`
/// → `ServerExplosion.explode` → `interactWithBlocks`. The source is a
/// player-thrown `wind_charge` (never `breeze_wind_charge` in this model), so
/// `canTriggerBlocks()` (ServerExplosion.java:338-340) is always true and the
/// `mob_griefing` gate does not apply.
///
/// LIMIT: a `WorldError::Busy` terrain pipeline drops this one-shot trigger
/// (same limitation as the fire-charge placement, entities.rs:1848-1861);
/// knockback/damage behaviour is owned by the caller and unchanged here.
pub(super) fn wind_charge_trigger(
    dir: &mut InstanceDir,
    ctx: &WorldCtx,
    center: [f64; 3],
    id: i32,
    age: u32,
    now: Instant,
) {
    let mut rng = Rng(seed(center, id, age));
    let positions = exploded_positions(center, &ctx.terrain, &mut rng);
    let edits = collect_edits(&positions, &ctx.terrain);
    if edits.is_empty() {
        return;
    }
    if ctx
        .blocks
        .worlds
        .try_system_edit(ctx.blocks.handle, edits.clone())
        .is_err()
    {
        return;
    }
    // `Level.sendBlockUpdated`: the chunk trackers of every changed position
    // receive the `ClientboundBlockUpdatePacket` (same recipient rule as the
    // sculk-sensor phase edits, vibration.rs:296-332).
    for (pos, mat) in edits {
        let cell_center = [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2]) + 0.5,
        ];
        let packet = pvp::block_update(pos, mat.state());
        let recipients: Vec<i32> = dir
            .members
            .iter()
            .filter(|(_, member)| {
                let pose = member.pending.lock().unwrap().latest;
                pose.ready && pose.tracks_entity(cell_center, super::PLAYER_TRACKING_CHUNKS)
            })
            .map(|(&pid, _)| pid)
            .collect();
        for viewer in recipients {
            dir.critical(
                viewer,
                gameplay::Delivery::Packets {
                    entity: None,
                    packets: Arc::from(vec![packet.clone()]),
                    at: now,
                },
            );
        }
    }
}
