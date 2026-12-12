//! `entities::edge_sounds_support` — shared tables and helpers for the
//! `edge_sounds_*` slice: the 26.3 mob sound-event surface of the six
//! SmolMC-summonable kinds, the cow/pig sound-variant registries, and the
//! wire helpers every scenario needs (Awaiting validation).
//!
//! EXPECTATION SOURCES (only `unz/`; full citations in
//! `docs/vanilla-likeness/areas/entities-edge_sounds.md`):
//! - `sounds/SoundEvents.java` `registerCowSoundVariants` (~:1990) and
//!   `registerPigSoundVariants` (~:2000): cow sound sets are built from
//!   `CowSoundVariants.SoundSet` (`animal/cow/CowSoundVariants.java`:
//!   CLASSIC = "cow", MOODY = "cow_moody") and pig sets from
//!   `PigSoundVariants.SoundSet` (CLASSIC = "pig", MINI = "pig_mini",
//!   BIG = "pig_big"), each event id `"entity." + <set> + "." + <slot>`.
//!   The pig adult step slot is the SHARED `SoundEvents.PIG_STEP`
//!   (`entity.pig.step`, SoundEvents.java:1256) for every variant; the pig
//!   baby set is the fixed `entity.baby_pig.*` events
//!   (SoundEvents.java:1257-1261) for every variant.
//! - Fixed ids: sheep/zombie/skeleton per their class overrides
//!   (`Sheep.java:204-220`, `Zombie.java:312-340`,
//!   `Skeleton.java:74-90` + `AbstractSkeleton.java:101-103`); the creeper
//!   has NO ambient sound (`Mob.java:411-413` `getAmbientSound` returns
//!   null and `Creeper` does not override it) and no species step sound
//!   (no `playStepSound` override: the `Entity.java:1574-1578` default
//!   plays the BLOCK's step sound instead).
//! - Volume: `AbstractCow.getSoundVolume` = 0.4F (`AbstractCow.java:84-86`);
//!   every other kind inherits `LivingEntity.getSoundVolume` = 1.0F
//!   (`LivingEntity.java:2454-2456`). Step sounds pass explicit 0.15/1.0
//!   (`AbstractCow.java:80`, `Pig.java:181`, `Sheep.java:220`,
//!   `Zombie.java:340`, `AbstractSkeleton.java:102`).
//! - Source category: animals NEUTRAL = 6 (`Entity.java:4037-4039` default,
//!   `SoundSource.java` enum order), monsters HOSTILE = 5
//!   (`Monster.java:37-40`).
//! - Pitch: ambient/hurt/death go through `LivingEntity.makeSound`
//!   (`LivingEntity.java:1561-1565`) with `getVoicePitch()`
//!   (`LivingEntity.java:2457-2459`) = `(r1 - r2) * 0.2 + 1.0` with
//!   `nextFloat() ∈ [0, 1)` ⇒ strictly inside (0.8, 1.2) for adults.
//! - Variant selection: `Cow.finalizeSpawn` (:79-84) / `Pig.finalizeSpawn`
//!   (:334-337) call `pickRandomSoundVariant(registryAccess,
//!   level.getRandom())` — `Registry.getRandom` is uniform over the
//!   bootstrapped registry entries; `/summon` runs `finalizeSpawn`
//!   (`server/commands/SummonCommand.java:73`, `EntitySpawnReason.COMMAND`).
//! - The chosen variant is synched entity data (cow index 19, pig index 20 —
//!   the `edge_sync_types.rs` header index map; `Cow.defineSynchedData`
//!   defines 18 variant then 19 sound variant; `Pig` 18 boost, 19 variant,
//!   20 sound variant). Pairing sends NON-DEFAULT values only
//!   (`SynchedEntityData.getNonDefaultValues`, `SynchedEntityData.java:103-118`;
//!   `DataItem.isSetToDefault` compares against the define-time value), and
//!   both classes DEFINE the CLASSIC variant as the initial value
//!   (`Cow.defineSynchedData`, `Pig.defineSynchedData`): an absent index
//!   therefore means CLASSIC, a present Holder means that exact variant.
//!   Holder wire form: `ByteBufCodecs.holderRegistry` raw id
//!   (`CowSoundVariant.STREAM_CODEC` / `PigSoundVariant.STREAM_CODEC`),
//!   decoded by the harness as `MetaValue::Holder` (serializer names end in
//!   `_VARIANT`).
//!
//! LIMITS: this module only maps ids/fields; every scenario keeps the
//! assertions bounded (set membership, variant-oracle consistency, ranges,
//! tick windows). Single RNG outcomes (which variant a given summon draws,
//! the exact ambient tick, the seed) are never asserted.

use super::edge_sync_support::{pairing_data, registry_entry};
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event};
use crate::vanilla_likeness::vanilla;

/// Sound-source ordinals (`sounds/SoundSource.java` enum declaration order:
/// MASTER 0, MUSIC 1, RECORDS 2, WEATHER 3, BLOCKS 4, HOSTILE 5, NEUTRAL 6,
/// PLAYERS 7, AMBIENT 8, VOICE 9, UI 10).
pub(super) const SRC_HOSTILE: i32 = 5;
pub(super) const SRC_NEUTRAL: i32 = 6;

/// Every ambient/hurt/death/step/eat sound event id of one kind, as the
/// union over its sound-variant registries (fixed sets for the non-variant
/// kinds). The sets are exactly the ids `finalizeSpawn` can select plus,
/// for the pig, the variant-independent baby set.
pub(super) fn sound_ids(kind: &str, slot: &str) -> &'static [&'static str] {
    match (kind, slot) {
        ("cow", "ambient") => &["entity.cow.ambient", "entity.cow_moody.ambient"],
        ("cow", "hurt") => &["entity.cow.hurt", "entity.cow_moody.hurt"],
        ("cow", "death") => &["entity.cow.death", "entity.cow_moody.death"],
        ("cow", "step") => &["entity.cow.step", "entity.cow_moody.step"],
        ("pig", "ambient") => &[
            "entity.pig.ambient",
            "entity.pig_mini.ambient",
            "entity.pig_big.ambient",
            "entity.baby_pig.ambient",
        ],
        ("pig", "hurt") => &[
            "entity.pig.hurt",
            "entity.pig_mini.hurt",
            "entity.pig_big.hurt",
            "entity.baby_pig.hurt",
        ],
        ("pig", "death") => &[
            "entity.pig.death",
            "entity.pig_mini.death",
            "entity.pig_big.death",
            "entity.baby_pig.death",
        ],
        // The adult step slot is the SHARED `SoundEvents.PIG_STEP` for
        // every variant (`SoundEvents.java:2000-2010`: the adult set's step
        // slot is `PIG_STEP`, not a per-variant id); only the baby set
        // differs (`PIG_STEP_BABY`).
        ("pig", "step") => &["entity.pig.step", "entity.baby_pig.step"],
        // The adult EAT slot IS per-variant (unlike step): the adult
        // `PigSoundSet` registers `entity.{soundEventIdentifier}.eat`
        // (`SoundEvents.java:2005`), the baby set uses `PIG_EAT_BABY` =
        // `entity.baby_pig.eat` (`SoundEvents.java:1259`, used at `:2006`).
        ("pig", "eat") => &[
            "entity.pig.eat",
            "entity.pig_mini.eat",
            "entity.pig_big.eat",
            "entity.baby_pig.eat",
        ],
        ("sheep", "ambient") => &["entity.sheep.ambient"],
        ("sheep", "hurt") => &["entity.sheep.hurt"],
        ("sheep", "death") => &["entity.sheep.death"],
        ("sheep", "step") => &["entity.sheep.step"],
        ("zombie", "ambient") => &["entity.zombie.ambient"],
        ("zombie", "hurt") => &["entity.zombie.hurt"],
        ("zombie", "death") => &["entity.zombie.death"],
        ("zombie", "step") => &["entity.zombie.step"],
        ("skeleton", "ambient") => &["entity.skeleton.ambient"],
        ("skeleton", "hurt") => &["entity.skeleton.hurt"],
        ("skeleton", "death") => &["entity.skeleton.death"],
        ("skeleton", "step") => &["entity.skeleton.step"],
        // `Mob.getAmbientSound` returns null and `Creeper` never overrides
        // it: the creeper has NO ambient id in any set.
        ("creeper", "ambient") => &[],
        ("creeper", "hurt") => &["entity.creeper.hurt"],
        ("creeper", "death") => &["entity.creeper.death"],
        // No species step sound: `Entity.playStepSound` default plays the
        // block's step sound (`Entity.java:1574-1578`).
        ("creeper", "step") => &[],
        _ => panic!("edge_sounds_support: no {slot} id set for kind {kind}"),
    }
}

/// The sound-variant registry name and synched metadata index of the kinds
/// that carry one (`Cow.defineSynchedData`: 19; `Pig.defineSynchedData`: 20;
/// index map as established by `edge_sync_types.rs`).
pub(super) fn variant_registry(kind: &str) -> Option<(&'static str, u8)> {
    match kind {
        "cow" => Some(("cow_sound_variant", 19)),
        "pig" => Some(("pig_sound_variant", 20)),
        _ => None,
    }
}

/// Sound-variant name a summoned `kind` drew, read from its pairing
/// metadata: the Holder at the kind's sound-variant index, resolved through
/// the registry the SERVER synchronised (`ClientboundRegistryDataPacket`);
/// an absent index means the CLASSIC default (`getNonDefaultValues`).
/// `ev` must span the summon's AddEntity (the caller's own mark window).
pub(super) fn variant_from_events(c: &Client, ev: &[Event], kind: &str, id: i32) -> String {
    let (registry, index) =
        variant_registry(kind).expect("variant_from_events: kind without a sound-variant registry");
    let data = pairing_data(ev, id);
    let Some(values) = data else {
        return "classic".to_string();
    };
    // A pairing SetEntityData may exist for OTHER non-default indices
    // (e.g. health) while the sound-variant index stays at its CLASSIC
    // define-time default and is therefore absent (getNonDefaultValues).
    match values.iter().find(|(i, _)| *i == index).map(|(_, v)| v) {
        None => "classic".to_string(),
        Some(MetaValue::Holder(raw)) => registry_entry(c, registry, *raw as usize),
        Some(other) => panic!(
            "{kind} #{id}: sound-variant index {index} decoded as {other:?}, expected a \
             holderRegistry id"
        ),
    }
}

/// One decoded sound packet (`ClientboundSoundPacket` or
/// `ClientboundSoundEntityPacket`), with the event name resolved from the
/// inline identifier (a backend that sends `sound: -1` plus a name) or from
/// the synchronised SOUND_EVENT registry id (`vanilla::sound_name`).
#[derive(Clone, Debug)]
pub(super) struct SoundHit {
    pub tick: u64,
    pub name: String,
    pub source: i32,
    pub volume: f32,
    pub pitch: f32,
    /// Raw wire position of `ClientboundSoundPacket` (`(int)(coord * 8.0)`
    /// per its constructor); `None` for the entity-anchored variant
    /// (`ClientboundSoundEntityPacket`, which carries an anchor id instead).
    /// Divide by 8.0 to compare with world coordinates.
    pub pos: Option<[i32; 3]>,
}

fn sound_name(sound: i32, inline: &Option<String>) -> String {
    match inline {
        Some(name) => name.trim_start_matches("minecraft:").to_string(),
        None => vanilla::sound_name(sound).to_string(),
    }
}

/// Every sound packet in `ev`, in arrival order.
pub(super) fn sound_hits(ev: &[Event]) -> Vec<SoundHit> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                sound,
                inline,
                source,
                pos,
                volume,
                pitch,
                ..
            } => Some(SoundHit {
                tick: e.tick,
                name: sound_name(*sound, inline),
                source: *source,
                volume: *volume,
                pitch: *pitch,
                pos: Some(*pos),
            }),
            Cb::SoundEntity {
                sound,
                inline,
                source,
                volume,
                pitch,
                ..
            } => Some(SoundHit {
                tick: e.tick,
                name: sound_name(*sound, inline),
                source: *source,
                volume: *volume,
                pitch: *pitch,
                pos: None,
            }),
            _ => None,
        })
        .collect()
}

/// Hits whose name is in `names`.
pub(super) fn hits_named<'a>(hits: &'a [SoundHit], names: &[&str]) -> Vec<&'a SoundHit> {
    hits.iter()
        .filter(|h| names.contains(&h.name.as_str()))
        .collect()
}

/// Horizontal distance (blocks) between a wire sound position (raw
/// `(int)(coord * 8)` per `ClientboundSoundPacket`'s constructor) and a
/// world position.
pub(super) fn pos_disp(wire: [i32; 3], world: [f64; 3]) -> f64 {
    let dx = wire[0] as f64 / 8.0 - world[0];
    let dz = wire[2] as f64 / 8.0 - world[2];
    (dx * dx + dz * dz).sqrt()
}

/// `true` when `pitch` lies strictly inside the adult `getVoicePitch`
/// range `(0.8, 1.2)` (`LivingEntity.java:2457-2459`: the float difference
/// of two `nextFloat()` values is strictly inside (-1, 1), so the product
/// with 0.2 and the +1.0 keep it strictly inside (0.8, 1.2)).
pub(super) fn voice_pitch_ok(pitch: f32) -> bool {
    pitch > 0.8 && pitch < 1.2
}

/// `true` when `pitch` lies strictly inside the BABY `getVoicePitch`
/// range `(1.3, 1.7)` (same formula with +1.5 for babies,
/// `LivingEntity.java:2457-2459`).
pub(super) fn baby_voice_pitch_ok(pitch: f32) -> bool {
    pitch > 1.3 && pitch < 1.7
}

/// Horizontal distance (blocks) between two world positions.
pub(super) fn hdisp(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dz = a[2] - b[2];
    (dx * dx + dz * dz).sqrt()
}

/// Sound event registry id of a name, for failure messages.
#[allow(dead_code)]
pub(super) fn sound_id(name: &str) -> i32 {
    vanilla::sound(name)
}
