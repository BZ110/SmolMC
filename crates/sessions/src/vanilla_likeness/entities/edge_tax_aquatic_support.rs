//! Shared support and wire constants for the `entities::edge_tax_aquatic_*` slice:
//! Turtle, Squid, GlowSquid, Dolphin, Pufferfish, non-bucket Fish mechanics (Cod, Salmon,
//! TropicalFish), and 26.3 Nautilus / ZombieNautilus.
//!
//! Every expectation lives in the scenario modules and cites `unz/net/minecraft/**` and
//! `unz/data/minecraft/**` directly.

pub(super) use super::edge_leash_support::kill_one;
pub(super) use super::edge_tame2_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

pub(super) const OP: &str = "AquaOp";
pub(super) const SRC_BLOCKS: i32 = 4;

/// Shared Entity/Living/Ageable indices (`Entity.java:257-271`, `LivingEntity.java:184-190`,
/// `AgeableMob.java:30-31`).
pub(super) const IDX_SHARED_FLAGS: u8 = 0;
pub(super) const IDX_AIR: u8 = 1;
pub(super) const IDX_POSE: u8 = 6;
pub(super) const IDX_HEALTH: u8 = 9;
pub(super) const IDX_EFFECT_PARTICLES: u8 = 10;
pub(super) const IDX_BABY: u8 = 16;

pub(super) const POSE_SWIMMING: i32 = 3;

/// Turtle (`world/entity/animal/turtle/Turtle.java:71-72,122-123`): extends `Animal` (max idx 17).
pub(super) const IDX_TURTLE_HAS_EGG: u8 = 18;
pub(super) const IDX_TURTLE_LAYING_EGG: u8 = 19;

/// GlowSquid (`world/entity/animal/squid/GlowSquid.java:28,41-44`): extends `Squid` (`AgeableMob`).
pub(super) const IDX_GLOW_SQUID_DARK_TICKS: u8 = 18;

/// Dolphin (`world/entity/animal/dolphin/Dolphin.java:77-78,140-141`): extends `AgeableWaterCreature`.
pub(super) const IDX_DOLPHIN_GOT_FISH: u8 = 18;
pub(super) const IDX_DOLPHIN_MOISTNESS: u8 = 19;

/// AbstractFish / Salmon / TropicalFish / Pufferfish (extend `WaterAnimal`, NOT `AgeableMob`):
/// `AbstractFish.FROM_BUCKET` = 16 (`AbstractFish.java:37`).
pub(super) const IDX_PUFFER_STATE: u8 = 17; // `Pufferfish.java:47`
pub(super) const IDX_SALMON_TYPE: u8 = 17; // `Salmon.java:38`
pub(super) const IDX_TROPICAL_VARIANT: u8 = 17; // `TropicalFish.java:49`

/// AbstractNautilus / ZombieNautilus (`AbstractNautilus.java:75`, `ZombieNautilus.java:42`):
/// extends `TamableAnimal` (18=`DATA_FLAGS_ID`, 19=`DATA_OWNERUUID_ID`).
pub(super) const IDX_NAUTILUS_DASH: u8 = 20;
pub(super) const IDX_ZOMBIE_NAUTILUS_VARIANT: u8 = 21;

/// `ServerboundPlayerCommandPacket.Action` (`ServerboundPlayerCommandPacket.java:60`):
/// `STOP_SLEEPING=0, START_SPRINTING=1, STOP_SPRINTING=2, START_RIDING_JUMP=3`.
pub(super) const CMD_START_SPRINTING: i32 = 1;
pub(super) const CMD_START_RIDING_JUMP: i32 = 3;

pub(super) const PUFFER_STING_GAME_EVENT: u8 = 9;

pub(super) fn mob_effect_id(name: &str) -> i32 {
    vanilla::MOB_EFFECTS
        .iter()
        .position(|&s| s == name)
        .unwrap_or_else(|| panic!("unknown MOB_EFFECTS `{name}`")) as i32
}

pub(super) fn attribute_id(name: &str) -> i32 {
    vanilla::ATTRIBUTES
        .iter()
        .position(|&s| s == name)
        .unwrap_or_else(|| panic!("unknown ATTRIBUTES `{name}`")) as i32
}

pub(super) fn particle_type_id(name: &str) -> i32 {
    vanilla::PARTICLE_TYPES
        .iter()
        .position(|&s| s == name)
        .unwrap_or_else(|| panic!("unknown PARTICLE_TYPES `{name}`")) as i32
}

/// Decodes `(source_id, dest_id)` from `SetEntityLink` (`0x66`).
pub(super) fn links(ev: &[Event]) -> Vec<(i32, i32)> {
    super::edge_leash_support::links(ev)
}

pub(super) fn self_meta_int(c: &Client, idx: u8) -> Option<i32> {
    match c.st().self_meta.get(&idx) {
        Some(MetaValue::Int(v)) => Some(*v),
        _ => None,
    }
}

pub(super) fn self_meta_byte(c: &Client, idx: u8) -> Option<i8> {
    match c.st().self_meta.get(&idx) {
        Some(MetaValue::Byte(v)) => Some(*v),
        _ => None,
    }
}

/// Sends `/kill <selector>` and awaits `Cb::RemoveEntities` for `entity_id`
/// without expecting `commands.kill.success.single` as the first chat packet
/// (tamed pets emit `death.attack.genericKill` to their owner first).
pub(super) async fn kill_entity_quiet(b: &Backend, c: &Client, selector: &str, entity_id: i32) {
    let m = c.mark();
    c.send(out::chat_command(&format!("kill {selector}")));
    await_event(
        b,
        c,
        m,
        25,
        &format!("entity {entity_id} removed after /kill"),
        move |ev| removed_at(ev, entity_id).is_some(),
    )
    .await;
}

pub(super) fn any_meta(
    ev: &[Event],
    id: i32,
    idx: u8,
    mut pred: impl FnMut(&MetaValue) -> bool,
) -> bool {
    ev.iter().any(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => {
            values.iter().any(|(k, v)| *k == idx && pred(v))
        }
        _ => false,
    })
}

pub(super) fn damage_events_for(ev: &[Event], entity_id: i32) -> Vec<(u64, i32, i32, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                ..
            } if id == entity_id => Some((e.tick, source_type, cause, direct)),
            _ => None,
        })
        .collect()
}

pub(super) fn mob_effects_for(ev: &[Event], entity_id: i32) -> Vec<(u64, i32, i32, i32, u8)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::UpdateMobEffect {
                id,
                effect,
                amplifier,
                duration,
                flags,
            } if id == entity_id => Some((e.tick, effect, amplifier, duration, flags)),
            _ => None,
        })
        .collect()
}

pub(super) fn assert_sound_range(
    ev: &[Event],
    name: &str,
    want_source: i32,
    want_vol: f32,
    pitch_range: (f32, f32),
    ctx: &str,
) {
    let hits = sounds_named(ev, name);
    assert!(
        !hits.is_empty(),
        "{ctx}: expected `{name}` sound:\n{}",
        fmt_events(ev)
    );
    let ok = hits.iter().any(|(_, pkt)| match pkt {
        Cb::Sound {
            source,
            volume,
            pitch,
            ..
        }
        | Cb::SoundEntity {
            source,
            volume,
            pitch,
            ..
        } => {
            *source == want_source
                && (*volume - want_vol).abs() < 1e-4
                && *pitch >= pitch_range.0
                && *pitch <= pitch_range.1
        }
        _ => false,
    });
    assert!(
        ok,
        "{ctx}: `{name}` did not match src={want_source}, vol={want_vol}, pitch in {pitch_range:?}: {hits:?}"
    );
}

pub(super) fn spawn_mobs_off_cmd() -> &'static str {
    "gamerule minecraft:spawn_mobs false"
}

pub(super) async fn setup_aqua_world(b: &Backend, c: &Client) {
    cmd(b, c, spawn_mobs_off_cmd(), "commands.gamerule.set").await;
}

/// Fills a walled pen (`glass` walls y=64..=66 around an interior floor `[x0+1..=x1-1, z0+1..=z1-1]`).
pub(super) async fn fill_pen(
    b: &Backend,
    c: &Client,
    min_xz: [i32; 2],
    max_xz: [i32; 2],
    floor: Option<&str>,
    interior_fill: &str,
    ceiling: bool,
) {
    let y_top = if ceiling { 67 } else { 66 };
    cmd(
        b,
        c,
        &format!(
            "fill {} 64 {} {} {y_top} {} minecraft:glass",
            min_xz[0], min_xz[1], max_xz[0], max_xz[1]
        ),
        "commands.fill.success",
    )
    .await;
    let y_int_top = if ceiling { 66 } else { 66 };
    cmd(
        b,
        c,
        &format!(
            "fill {} 64 {} {} {y_int_top} {} {interior_fill}",
            min_xz[0] + 1,
            min_xz[1] + 1,
            max_xz[0] - 1,
            max_xz[1] - 1
        ),
        "commands.fill.success",
    )
    .await;
    if let Some(blk) = floor {
        cmd(
            b,
            c,
            &format!(
                "fill {} 63 {} {} 63 {} {blk}",
                min_xz[0] + 1,
                min_xz[1] + 1,
                max_xz[0] - 1,
                max_xz[1] - 1
            ),
            "commands.fill.success",
        )
        .await;
    }
}
