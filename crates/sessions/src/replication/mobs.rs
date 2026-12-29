//! Bounded zero-idle mobs, collision physics, AI, combat, and loot drops.
mod husbandry;
use super::entities::WorldCtx;
use super::*;
use crate::extensions::{
    EMPTY_AIR, EMPTY_CATALOG, EMPTY_DAMAGE, EMPTY_DURABILITY, EMPTY_FALL, EMPTY_HAZARD,
    EMPTY_HUNGER, EMPTY_MINING, FireInput, ForkContext, ForkId, ForkPayload, ForkRegistry,
};
use smolmc_protocol_777::{
    items as wire,
    presence::{self, EntitySnapshot},
    pvp::{self, Item},
    ui,
};
use smolmc_world::{
    ChunkPos, Material,
    collision::{Aabb, TerrainSnapshot, resolve_box},
};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet, VecDeque},
    sync::atomic::AtomicI32,
    time::Duration,
};
use tokio::time::Instant;

pub(crate) const MAX_MOBS: usize = 64;
static NEXT_MOB: AtomicI32 = AtomicI32::new(1_800_000_000);

/// `EntityTypes.SPIDER` wire id: the synced registry index of `"spider"` in
/// `commands/registries.rs` `ENTITY_TYPES` (index 127; the list's other
/// indices match the `pvp::ENTITY_*` constants — armor_stand 5, arrow 6,
/// cow 30, iron_golem 71, zombie 154). `pvp.rs` has no spider constant.
const ENTITY_SPIDER: i32 = 127;

/// `experience_orb` wire id: the synced registry index in
/// `commands/registries.rs` `ENTITY_TYPES` (index 50, generated
/// `ids.rs` `ENTITY_TYPES`).
const ENTITY_EXPERIENCE_ORB: i32 = 50;

/// `EntityTypes.SLIME` wire id: the synced registry index of `"slime"` in
/// `commands/registries.rs` `ENTITY_TYPES` (index 120; the field order of
/// `EntityTypes.java` matches the generated `ids.rs` table — cow 30,
/// armor_stand 5). `pvp.rs` has no slime constant.
const ENTITY_SLIME: i32 = 120;

fn alloc_mob_id() -> Option<i32> {
    NEXT_MOB
        .try_update(Relaxed, Relaxed, |n| n.checked_add(1))
        .ok()
}

fn mob_cell(pos: [f64; 3]) -> ChunkPos {
    ChunkPos {
        x: (pos[0].floor() as i32).div_euclid(16),
        z: (pos[2].floor() as i32).div_euclid(16),
    }
}

fn angle_u8(deg: f32) -> u8 {
    (f64::from(deg) * (256.0 / 360.0)).floor() as i32 as u8
}

/// `ClientboundUpdateAttributesPacket` (0x86) for the single
/// `Attributes.MOVEMENT_SPEED` attribute (index 26, `Attributes.java`):
/// the Bane slowness modifier when `slowness` —
/// `MobEffects.SLOWNESS` (`MobEffects.java:17`): key
/// `minecraft:effect.slowness`, amount `-0.15000000596046448 * (amplifier
/// + 1)` with the amplifier pinned to 3 by `bane_of_arthropods.json`
/// (`min_amplifier == max_amplifier == 3`), operation ADD_MULTIPLIED_TOTAL
/// (2). Wire layout: entity id, attribute count, then per attribute index,
/// base, modifier count, modifier key/amount/operation (the harness
/// decoder in `vanilla_likeness/harness/packets.rs` and
/// `pvp::attributes_with_speed` agree).
/// `AgeableMob` baby flag: data index 16, `EntityDataSerializers.BOOLEAN` (id 8; `AgeableMob.java` declares baby after the Entity, LivingEntity and Mob fields).
pub(super) fn baby_meta(id: i32, baby: bool) -> Vec<u8> {
    let mut o = smolmc_protocol_777::login::Encoder::new(0x65);
    o.varint(id);
    o.byte(16);
    o.varint(8);
    o.boolean(baby);
    o.byte(255);
    o.finish()
}

/// A generic INT entity-data sync (serializer id 1): `DATA_AIR_SUPPLY`
/// (index 1), `DATA_TICKS_FROZEN_ID` (index 7) and friends.
pub(super) fn int_meta(id: i32, index: u8, value: i32) -> Vec<u8> {
    let mut o = smolmc_protocol_777::login::Encoder::new(0x65);
    o.varint(id);
    o.byte(index);
    o.varint(1);
    o.varint(value);
    o.byte(255);
    o.finish()
}

/// A generic BYTE entity-data sync (serializer id 0):
/// `DATA_SPELL_CASTING_ID` (index 17) and friends.
pub(super) fn byte_meta(id: i32, index: u8, value: i8) -> Vec<u8> {
    let mut o = smolmc_protocol_777::login::Encoder::new(0x65);
    o.varint(id);
    o.byte(index);
    o.varint(0);
    o.byte(value as u8);
    o.byte(255);
    o.finish()
}

/// `Zombie` DATA_DROWNED_CONVERSION_ID: data index 18, BOOLEAN (id 8;
/// `Zombie.java:84,144`).
pub(super) fn drowned_converting_meta(id: i32, converting: bool) -> Vec<u8> {
    let mut o = smolmc_protocol_777::login::Encoder::new(0x65);
    o.varint(id);
    o.byte(18);
    o.varint(8);
    o.boolean(converting);
    o.byte(255);
    o.finish()
}

/// `AgeableMob` AGE_LOCKED flag: data index 17, BOOLEAN (id 8;
/// `AgeableMob.java:31`).
pub(super) fn age_locked_meta(id: i32, locked: bool) -> Vec<u8> {
    let mut o = smolmc_protocol_777::login::Encoder::new(0x65);
    o.varint(id);
    o.byte(17);
    o.varint(8);
    o.boolean(locked);
    o.byte(255);
    o.finish()
}

/// `AbstractCubeMob.ID_SIZE`: data index 18, INT (id 1; declared after
/// AgeableMob 16-17, `AbstractCubeMob.java:30`).
pub(super) fn cube_size_meta(id: i32, size: u32) -> Vec<u8> {
    let mut o = smolmc_protocol_777::login::Encoder::new(0x65);
    o.varint(id);
    o.byte(18);
    o.varint(1);
    o.varint(size as i32);
    o.byte(255);
    o.finish()
}

/// `TamableAnimal.DATA_FLAGS_ID`: data index 18, BYTE (id 0). Bit `0x04`
/// tame (`TamableAnimal.java:124-136`), bit `0x01` sitting (:150-163).
pub(super) fn tamable_flags_meta(id: i32, tamed: bool, sitting: bool) -> Vec<u8> {
    let flags = (0x04 * u8::from(tamed)) | u8::from(sitting);
    let mut o = smolmc_protocol_777::login::Encoder::new(0x65);
    o.varint(id);
    o.byte(18);
    o.varint(0);
    o.byte(flags);
    o.byte(255);
    o.finish()
}

/// `TamableAnimal` owner sync: data index 19, OPTIONAL_LIVING_ENTITY_REFERENCE
/// (serializer 13: presence bool + 16 raw UUID bytes).
pub(super) fn owner_uuid_meta(id: i32, uuid: [u8; 16]) -> Vec<u8> {
    let mut o = smolmc_protocol_777::login::Encoder::new(0x65);
    o.varint(id);
    o.byte(19);
    o.varint(13);
    o.boolean(true);
    o.raw(&uuid);
    o.byte(255);
    o.finish()
}

/// `ParticleTypes` registry ids (generated PARTICLE_TYPES index; the
/// `/particle` name table in `commands/registries.rs` pins the order —
/// cross-checked by `PARTICLE_CRIT = 13` / `PARTICLE_SMOKE = 72`).
const PARTICLE_HAPPY_VILLAGER: i32 = 53;
const PARTICLE_PAUSE_MOB_GROWTH: i32 = 60;
const PARTICLE_RESET_MOB_GROWTH: i32 = 61;

fn bane_attributes(id: i32, base: f64, slowness: bool) -> Vec<u8> {
    let mut o = smolmc_protocol_777::login::Encoder::new(0x86);
    o.varint(id);
    o.varint(1);
    o.varint(26);
    o.raw(&base.to_be_bytes());
    if slowness {
        o.varint(1);
        o.string("minecraft:effect.slowness");
        let amount: f64 = -0.15000000596046448 * 4.0;
        o.raw(&amount.to_be_bytes());
        o.varint(2);
    } else {
        o.varint(0);
    }
    o.finish()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MobKind {
    Cow,
    Pig,
    Sheep,
    /// `EntityTypes.WOLF`: a tameable animal — 8 health, `ATTACK_DAMAGE`
    /// 4. Neutral until provoked: a tamed wolf with an owner retaliates
    /// against whoever hurt its owner (`OwnerHurtByTargetGoal`), and only
    /// then closes to melee-bite it.
    Wolf,
    Zombie,
    /// `EntityTypes.HUSK`: a desert `Zombie` subclass — same damage,
    /// armor, drops and daylight burning; a landed hit with an empty
    /// main hand applies `HUNGER` (`Husk.doHurtTarget`).
    Husk,
    /// `EntityTypes.SPIDER`: `sized(1.4F, 0.9F)`, `MAX_HEALTH` 16,
    /// `MOVEMENT_SPEED` 0.3 (`Spider.createAttributes`); no ATTACK_DAMAGE
    /// value, so the `Attributes` default 2 applies (`Monster` adds the
    /// attribute without a value). `#minecraft:arthropod` — the roster's
    /// only arthropod, the one `#sensitive_to_bane_of_arthropods` victim
    /// Bane's damage bonus and slowness post-attack effect apply to.
    Spider,
    /// `EntityTypes.GUARDIAN`: water-bound hostile, 30 health, 6 attack
    /// damage; `Guardian.hurtServer` reflects `thorns` at a direct
    /// living attacker while it is not moving.
    Guardian,
    /// `EntityTypes.IRON_GOLEM`: 100 health, `ATTACK_DAMAGE` 15,
    /// knockback resistance 1.0; `doHurtTarget` overrides the damage
    /// (`15/2 + nextInt(15)`, no item modifiers), broadcasts entity
    /// event 4 and pushes the victim vertically.
    IronGolem,
    /// `EntityTypes.DROWNED`: an amphibious `Zombie` subclass — same
    /// health/armor/damage/dims, undead, no daylight burning; with a
    /// trident in hand it throws it at a player within 10 blocks
    /// (`DrownedTridentAttackGoal`, a `RangedAttackGoal`).
    Drowned,
    Vindicator,
    /// `EntityTypes.EVOKER`: 24 health, 0.6×1.95; no melee `ATTACK_DAMAGE`
    /// override (the `Attributes` default 2 applies) — it attacks with
    /// `EvokerFangs` and a spell, never a bite.
    Evoker,
    /// `EntityTypes.WITCH`: 26 health; `Witch.getDamageAfterMagicAbsorb`:
    /// damage types in `#witch_resistant_to` (magic, indirect_magic,
    /// sonic_boom, thorns) take 15% of the post-armor amount.
    Witch,
    /// `EntityTypes.SULFUR_CUBE`: a neutral cube mob — `setCubeMobHealth`
    /// (SulfurCube.java:973) := 4 × size = 4.0. While it carries a swallowed
    /// block (body slot), damage types in `#sulfur_cube_with_block_immune_to`
    /// (cactus, arrow, fall, explosion, ...) deal no damage.
    SulfurCube,
    /// `EntityTypes.HORSE`: `sized(1.3964844F, 1.6F)`; `Horse
    /// .randomizeAttributes` materialises MAX_HEALTH := 15 + rand(8) +
    /// rand(9) (15–30) — SmolMC pins the minimum base, the rows read the
    /// synced spawn health. BODY slot carries horse armor.
    Horse,
    /// `EntityTypes.LLAMA`: `sized(0.9F, 1.87F)` (EntityTypes.java:254);
    /// the llama row only needs it as the fixed-`UUID` spit owner.
    Llama,
    /// `EntityTypes.SHULKER`: `sized(1.0F, 1.0F)`, MAX_HEALTH 30
    /// (Shulker.java:155); the bullet row only needs it as the fixed-`UUID`
    /// bullet owner.
    Shulker,
    /// `EntityTypes.GOAT`: `sized(0.9F, 1.3F)`, MAX_HEALTH 10,
    /// ATTACK_DAMAGE 2 (Goat.java:106); `RamTarget` rams with
    /// `mob_attack_no_aggro`.
    Goat,
    /// `EntityTypes.BEE`: `sized(0.55F, 0.5F)`, MAX_HEALTH 10,
    /// ATTACK_DAMAGE 2 (Bee.java:548); `doHurtTarget` stings with
    /// `sting` + poison, and the stung bee dies within 1200 ticks.
    Bee,
    /// `EntityTypes.AXOLOTL`: `sized(0.75F, 0.42F)`, MAX_HEALTH 14
    /// (Axolotl.java:415); out of water its air supply drains and at
    /// `<= -20` it takes `dry_out` 2.0 every 20 ticks.
    Axolotl,
    /// `EntityTypes.DOLPHIN`: `sized(0.9F, 0.6F)`, MAX_HEALTH 10
    /// (Dolphin.java:178); out of water its moistness drains and at
    /// `<= 0` it takes `dry_out` 1.0 (full hit every 10 ticks).
    Dolphin,
    /// `EntityTypes.WARDEN`: `sized(0.9F, 2.9F)`, MAX_HEALTH 500,
    /// ATTACK_DAMAGE 30 (Warden.java:180); a direct hurt sets the attack
    /// target with a 200-tick sonic-boom cooldown, then the boom hits for
    /// `sonic_boom` 10.0 and pushes the victim.
    Warden,
    /// `EntityTypes.NAUTILUS`: `AbstractNautilus.createAttributes` MAX_HEALTH
    /// 15, `sized(0.875F, 0.95F)`; BODY slot carries nautilus armor.
    Nautilus,
    /// `EntityTypes.ENDER_DRAGON`: 200 health, `sized(16.0F, 8.0F)`,
    /// fire-immune boss; `EnderDragon.hurt` reaches `reallyHurt` only for a
    /// player cause or `#always_hurts_ender_dragons`, and body hits take
    /// `d / 4 + min(d, 1)`.
    EnderDragon,
    /// `EntityTypes.STRIDER`: 20 health, `sized(0.9F, 1.7F)`, fire-immune;
    /// `#freeze_hurts_extra_types` (freeze damage ×5).
    Strider,
    /// `EntityTypes.STRAY`: 20 health (Skeleton base), `sized(0.6F, 1.99F)`,
    /// undead, burns in daylight; `#freeze_immune_entity_types`
    /// (`canFreeze` false).
    Stray,
    /// `EntityTypes.ELDER_GUARDIAN`: an `ElderGuardian` — 80 health,
    /// `ATTACK_DAMAGE` 8, `sized(1.9975, 1.9975)`; the same
    /// `GuardianAttackGoal` beam with a 60-tick duration, a +2 magic
    /// part and no >3-block `canContinueToUse` condition.
    ElderGuardian,
    /// `EntityTypes.CHICKEN`: a `CREATURE` animal — 4 health, 0.4×0.7,
    /// not hostile; no registered row asserts its egg/feather drops.
    Chicken,
    /// `EntityTypes.PARROT` (`EntityTypes.java:286`): a `CREATURE`
    /// `ShoulderRidingEntity` — 6 health, `sized(0.5F, 0.9F)`,
    /// `ATTACK_DAMAGE` 3 (`Parrot.createAttributes`).
    /// `LandOnOwnersShoulderGoal` sits it on its owner once
    /// `rideCooldownCounter > 100` and the two boxes intersect;
    /// `ServerPlayer.removeEntitiesOnShoulder` (via `Player.hurtServer`)
    /// respawns it only when `timeEntitySatOnShoulder + 20 < gameTime`.
    Parrot,
    /// `EntityTypes.WITHER`: the boss — 300 health, `ARMOR` 4, 0.9×3.5,
    /// `fireImmune`, `notInPeaceful`; its attack is the wither-skull
    /// barrage (no registered row asserts the barrage).
    WitherBoss,
    Skeleton,
    Creeper,
    /// `EntityTypes.BLAZE`: `fireImmune`, 6 attack damage.
    Blaze,
    /// `EntityTypes.WITHER_SKELETON`: `fireImmune`, undead; the `/summon`
    /// path skips `finalizeSpawn`, so the `Attributes` default 2 attack
    /// damage applies (4.0 only after finalize).
    WitherSkeleton,
    /// `EntityTypes.ARMOR_STAND`: `MobCategory.MISC` decoration entity,
    /// 20 health, 0.5×1.975. Damage goes through `ArmorStand.hurtServer`,
    /// never the generic mob pipeline.
    ArmorStand,
    /// `EntityTypes.ITEM_FRAME`: block-attached, holds one item
    /// (`DATA_ITEM` index 9). Hits go through `skipAttackInteraction`.
    ItemFrame,
    /// `EntityTypes.GLOW_ITEM_FRAME`: as `ItemFrame`, glow sounds/drops.
    GlowItemFrame,
    /// `EntityTypes.PAINTING`: block-attached wall art.
    Painting,
    /// `EntityTypes.LEASH_KNOT`: block-attached leash anchor.
    LeashKnot,
    /// `EntityTypes.OAK_BOAT`: `VehicleEntity` — damage model
    /// (`damage += dmg·10`, `> 40` destroys), no health, no AI.
    OakBoat,
    /// `EntityTypes.MINECART`: as `OakBoat` plus off-track coast physics.
    Minecart,
    /// `EntityTypes.SLIME` (`EntityTypes.java:311`): `sized(0.52F, 0.52F)`,
    /// `MobCategory.MONSTER` (`is_hostile`), not undead, not fire-immune.
    /// `AbstractCubeMob.setSize` (AbstractCubeMob.java:80-96): MAX_HEALTH
    /// := size² and MOVEMENT_SPEED := 0.2 + 0.1·size; `Slime.setSize`
    /// (Slime.java:120-128): ATTACK_DAMAGE := size. The only producer is
    /// the Oozing corpse effect (`OozingMobEffect.spawnSlimeOffspring`,
    /// size 2 → health 4.0, attack damage 2); LIMIT: the registered rows
    /// assert position and count only, and the size-1 hitbox stands for
    /// every size (no per-size dimension scaling is modeled).
    Slime,
    /// A registry-driven mob: any summonable `EntityTypes` class without a
    /// hand-written variant above. Carries its vanilla facts (attributes,
    /// dimensions, network id, experience, loot bounds) derived from `unz/`
    /// by `scripts/vanilla_likeness/entity_specs_derive.py`. Behavior beyond
    /// the spawned facts (AI goals, interactions) is not modelled here.
    Spec(&'static super::entity_specs::EntitySpec),
}

impl MobKind {
    pub fn from_name(name: &str) -> Option<Self> {
        let stripped = name.strip_prefix("minecraft:").unwrap_or(name);
        match stripped {
            "cow" => Some(Self::Cow),
            "pig" => Some(Self::Pig),
            "sheep" => Some(Self::Sheep),
            "wolf" => Some(Self::Wolf),
            "zombie" => Some(Self::Zombie),
            "husk" => Some(Self::Husk),
            "spider" => Some(Self::Spider),
            "guardian" => Some(Self::Guardian),
            "iron_golem" => Some(Self::IronGolem),
            "drowned" => Some(Self::Drowned),
            "vindicator" => Some(Self::Vindicator),
            "evoker" => Some(Self::Evoker),
            "elder_guardian" => Some(Self::ElderGuardian),
            "chicken" => Some(Self::Chicken),
            "parrot" => Some(Self::Parrot),
            "wither" => Some(Self::WitherBoss),
            "witch" => Some(Self::Witch),
            "sulfur_cube" => Some(Self::SulfurCube),
            "horse" => Some(Self::Horse),
            "llama" => Some(Self::Llama),
            "shulker" => Some(Self::Shulker),
            "goat" => Some(Self::Goat),
            "bee" => Some(Self::Bee),
            "axolotl" => Some(Self::Axolotl),
            "dolphin" => Some(Self::Dolphin),
            "warden" => Some(Self::Warden),
            "nautilus" => Some(Self::Nautilus),
            "ender_dragon" => Some(Self::EnderDragon),
            "strider" => Some(Self::Strider),
            "stray" => Some(Self::Stray),
            "skeleton" => Some(Self::Skeleton),
            "creeper" => Some(Self::Creeper),
            "blaze" => Some(Self::Blaze),
            "wither_skeleton" => Some(Self::WitherSkeleton),
            "armor_stand" => Some(Self::ArmorStand),
            "item_frame" => Some(Self::ItemFrame),
            "glow_item_frame" => Some(Self::GlowItemFrame),
            "painting" => Some(Self::Painting),
            "leash_knot" => Some(Self::LeashKnot),
            "oak_boat" => Some(Self::OakBoat),
            "minecart" => Some(Self::Minecart),
            "slime" => Some(Self::Slime),
            // Registry fallback: any other summonable `EntityTypes` class
            // (villager, rabbit, allay, hoglin, ...) spawns with its derived
            // vanilla facts. Explicit variants above keep priority so their
            // special behaviour is preserved.
            _ => super::entity_specs::entity_spec(stripped).map(Self::Spec),
        }
    }

    pub fn from_entity_type(id: i32) -> Option<Self> {
        match id {
            pvp::ENTITY_COW => Some(Self::Cow),
            pvp::ENTITY_PIG => Some(Self::Pig),
            pvp::ENTITY_SHEEP => Some(Self::Sheep),
            pvp::ENTITY_WOLF => Some(Self::Wolf),
            pvp::ENTITY_ZOMBIE => Some(Self::Zombie),
            pvp::ENTITY_HUSK => Some(Self::Husk),
            ENTITY_SPIDER => Some(Self::Spider),
            pvp::ENTITY_GUARDIAN => Some(Self::Guardian),
            pvp::ENTITY_IRON_GOLEM => Some(Self::IronGolem),
            pvp::ENTITY_DROWNED => Some(Self::Drowned),
            pvp::ENTITY_VINDICATOR => Some(Self::Vindicator),
            pvp::ENTITY_EVOKER => Some(Self::Evoker),
            pvp::ENTITY_ELDER_GUARDIAN => Some(Self::ElderGuardian),
            pvp::ENTITY_CHICKEN => Some(Self::Chicken),
            pvp::ENTITY_PARROT => Some(Self::Parrot),
            pvp::ENTITY_WITHER => Some(Self::WitherBoss),
            pvp::ENTITY_WITCH => Some(Self::Witch),
            pvp::ENTITY_SULFUR_CUBE => Some(Self::SulfurCube),
            pvp::ENTITY_HORSE => Some(Self::Horse),
            pvp::ENTITY_LLAMA => Some(Self::Llama),
            pvp::ENTITY_SHULKER => Some(Self::Shulker),
            pvp::ENTITY_GOAT => Some(Self::Goat),
            pvp::ENTITY_BEE => Some(Self::Bee),
            pvp::ENTITY_AXOLOTL => Some(Self::Axolotl),
            pvp::ENTITY_DOLPHIN => Some(Self::Dolphin),
            pvp::ENTITY_WARDEN => Some(Self::Warden),
            pvp::ENTITY_NAUTILUS => Some(Self::Nautilus),
            pvp::ENTITY_ENDER_DRAGON => Some(Self::EnderDragon),
            pvp::ENTITY_STRAY => Some(Self::Stray),
            pvp::ENTITY_STRIDER => Some(Self::Strider),
            pvp::ENTITY_SKELETON => Some(Self::Skeleton),
            pvp::ENTITY_CREEPER => Some(Self::Creeper),
            pvp::ENTITY_BLAZE => Some(Self::Blaze),
            pvp::ENTITY_WITHER_SKELETON => Some(Self::WitherSkeleton),
            pvp::ENTITY_OAK_BOAT => Some(Self::OakBoat),
            pvp::ENTITY_MINECART => Some(Self::Minecart),
            ENTITY_SLIME => Some(Self::Slime),
            // Registry fallback: explicit variants above keep priority; any
            // other wire id resolves to its derived spec.
            _ => super::entity_specs::ENTITY_SPECS
                .iter()
                .find(|s| s.network_id == id)
                .map(Self::Spec),
        }
    }

    pub const fn entity_type(self) -> i32 {
        match self {
            Self::Cow => pvp::ENTITY_COW,
            Self::Pig => pvp::ENTITY_PIG,
            Self::Sheep => pvp::ENTITY_SHEEP,
            Self::Wolf => pvp::ENTITY_WOLF,
            Self::Zombie => pvp::ENTITY_ZOMBIE,
            Self::Husk => pvp::ENTITY_HUSK,
            Self::Spider => ENTITY_SPIDER,
            Self::Guardian => pvp::ENTITY_GUARDIAN,
            Self::IronGolem => pvp::ENTITY_IRON_GOLEM,
            Self::Drowned => pvp::ENTITY_DROWNED,
            Self::Vindicator => pvp::ENTITY_VINDICATOR,
            Self::Evoker => pvp::ENTITY_EVOKER,
            Self::ElderGuardian => pvp::ENTITY_ELDER_GUARDIAN,
            Self::Chicken => pvp::ENTITY_CHICKEN,
            Self::Parrot => pvp::ENTITY_PARROT,
            Self::WitherBoss => pvp::ENTITY_WITHER,
            Self::Witch => pvp::ENTITY_WITCH,
            Self::SulfurCube => pvp::ENTITY_SULFUR_CUBE,
            Self::Horse => pvp::ENTITY_HORSE,
            Self::Llama => pvp::ENTITY_LLAMA,
            Self::Shulker => pvp::ENTITY_SHULKER,
            Self::Goat => pvp::ENTITY_GOAT,
            Self::Bee => pvp::ENTITY_BEE,
            Self::Axolotl => pvp::ENTITY_AXOLOTL,
            Self::Dolphin => pvp::ENTITY_DOLPHIN,
            Self::Warden => pvp::ENTITY_WARDEN,
            Self::Nautilus => pvp::ENTITY_NAUTILUS,
            Self::EnderDragon => pvp::ENTITY_ENDER_DRAGON,
            Self::Stray => pvp::ENTITY_STRAY,
            Self::Strider => pvp::ENTITY_STRIDER,
            Self::Skeleton => pvp::ENTITY_SKELETON,
            Self::Creeper => pvp::ENTITY_CREEPER,
            Self::Blaze => pvp::ENTITY_BLAZE,
            Self::WitherSkeleton => pvp::ENTITY_WITHER_SKELETON,
            Self::ArmorStand => pvp::ENTITY_ARMOR_STAND,
            Self::ItemFrame => pvp::ENTITY_ITEM_FRAME,
            Self::GlowItemFrame => pvp::ENTITY_GLOW_ITEM_FRAME,
            Self::Painting => pvp::ENTITY_PAINTING,
            Self::LeashKnot => pvp::ENTITY_LEASH_KNOT,
            Self::OakBoat => pvp::ENTITY_OAK_BOAT,
            Self::Minecart => pvp::ENTITY_MINECART,
            Self::Slime => ENTITY_SLIME,
            Self::Spec(s) => s.network_id,
        }
    }

    /// `VehicleEntity` kinds: damage model, no health, no AI.
    pub const fn is_vehicle(self) -> bool {
        matches!(self, Self::OakBoat | Self::Minecart)
    }

    /// `BlockAttachedEntity` kinds: no health data, no AI, no fire.
    pub const fn is_hanging(self) -> bool {
        matches!(
            self,
            Self::ItemFrame | Self::GlowItemFrame | Self::Painting | Self::LeashKnot
        )
    }

    pub const fn max_health(self) -> f32 {
        match self {
            Self::Cow | Self::Pig => 10.0,
            Self::Sheep => 8.0,
            // `Wolf.createAttributes`: MAX_HEALTH 8.
            Self::Wolf => 8.0,
            // `Spider.createAttributes`: MAX_HEALTH 16.
            Self::Spider => 16.0,
            Self::Zombie | Self::Husk | Self::Drowned | Self::Skeleton | Self::Creeper => 20.0,
            // `Vindicator.createAttributes`: MAX_HEALTH 24.
            Self::Vindicator => 24.0,
            // `Guardian.createAttributes`: MAX_HEALTH 30.
            Self::Guardian => 30.0,
            // `Evoker.createAttributes`: MAX_HEALTH 24.
            Self::Evoker => 24.0,
            // `ElderGuardian.createAttributes`: MAX_HEALTH 80.
            Self::ElderGuardian => 80.0,
            // `Chicken.createAttributes`: MAX_HEALTH 4.
            Self::Chicken => 4.0,
            // `Parrot.createAttributes` (Parrot.java:176): MAX_HEALTH 6.
            Self::Parrot => 6.0,
            // `WitherBoss.createAttributes`: MAX_HEALTH 300.
            Self::WitherBoss => 300.0,
            // `Witch.createAttributes`: MAX_HEALTH 26.
            Self::Witch => 26.0,
            // `SulfurCube.setCubeMobHealth` (SulfurCube.java:973): 4 × size.
            Self::SulfurCube => 4.0,
            // `Horse.randomizeAttributes`: 15 + rand(8) + rand(9); SmolMC
            // pins the minimum base (rows read the synced spawn health).
            Self::Horse => 15.0,
            // No `MAX_HEALTH` override in `Llama.java`; the rows read the
            // spawn health only as the spit owner's existence.
            Self::Llama => 15.0,
            // `Shulker.createAttributes`: MAX_HEALTH 30 (Shulker.java:155).
            Self::Shulker => 30.0,
            // `Goat.createAttributes`: MAX_HEALTH 10 (Goat.java:106).
            Self::Goat => 10.0,
            // `Bee.createAttributes`: MAX_HEALTH 10 (Bee.java:548).
            Self::Bee => 10.0,
            // `Axolotl.createAttributes`: MAX_HEALTH 14 (Axolotl.java:415).
            Self::Axolotl => 14.0,
            // `Dolphin.createAttributes`: MAX_HEALTH 10 (Dolphin.java:178).
            Self::Dolphin => 10.0,
            // `Warden.createAttributes`: MAX_HEALTH 500 (Warden.java:180).
            Self::Warden => 500.0,
            // `AbstractNautilus.createAttributes`: MAX_HEALTH 15.
            Self::Nautilus => 15.0,
            // `EnderDragon.createAttributes`: MAX_HEALTH 200.
            Self::EnderDragon => 200.0,
            // `Strider.createAttributes`: MAX_HEALTH 20; `Stray` inherits
            // the Skeleton base 20.
            Self::Strider | Self::Stray => 20.0,
            // `IronGolem.createAttributes`: MAX_HEALTH 100.
            Self::IronGolem => 100.0,
            Self::Blaze | Self::WitherSkeleton => 20.0,
            Self::ArmorStand => 20.0,
            // `BlockAttachedEntity` extends `Entity`: no health attribute;
            // the value only feeds the (skipped) spawn metadata.
            Self::ItemFrame | Self::GlowItemFrame | Self::Painting | Self::LeashKnot => 0.0,
            // `VehicleEntity` extends `Entity`: no health attribute.
            Self::OakBoat | Self::Minecart => 0.0,
            // `AbstractCubeMob.setCubeMobHealth` (AbstractCubeMob.java:94-96):
            // size² — the Oozing offspring are size 2 (`SLIME_SIZE`,
            // OozingMobEffect.java:24) → 4.0.
            Self::Slime => 4.0,
            Self::Spec(s) => s.max_health,
        }
    }

    pub const fn dims(self) -> (f64, f64) {
        match self {
            Self::Cow => (0.45, 1.4),
            Self::Pig => (0.45, 0.9),
            Self::Sheep => (0.45, 1.3),
            // `EntityTypes` registered wolf size.
            Self::Wolf => (0.6, 0.8),
            Self::Zombie | Self::Husk | Self::Drowned => (0.3, 1.95),
            // `EntityTypes.SPIDER`: `sized(1.4F, 0.9F)`.
            Self::Spider => (1.4, 0.9),
            // LIMIT: the vanilla `EntityType` builder dimensions; no row
            // asserts the guardian hitbox.
            Self::Guardian => (0.85, 0.93),
            // `EntityTypes.IRON_GOLEM`: `sized(1.4F, 2.7F)`.
            Self::IronGolem => (1.4, 2.7),
            Self::Vindicator => (0.6, 1.95),
            // `EntityTypes.EVOKER`: `sized(0.6F, 1.95F)`.
            Self::Evoker => (0.6, 1.95),
            // `EntityTypes.WITCH`: `sized(0.6F, 1.95F)`.
            Self::Witch => (0.6, 1.95),
            // `AbstractCubeMob` size-1 cube hitbox.
            Self::SulfurCube => (0.6, 0.6),
            // `EntityTypes.HORSE`: `sized(1.3964844F, 1.6F)`.
            Self::Horse => (1.3964844, 1.6),
            // `EntityTypes.LLAMA`: `sized(0.9F, 1.87F)`.
            Self::Llama => (0.9, 1.87),
            // `EntityTypes.SHULKER`: `sized(1.0F, 1.0F)`.
            Self::Shulker => (1.0, 1.0),
            // `EntityTypes.GOAT`: `sized(0.9F, 1.3F)`.
            Self::Goat => (0.9, 1.3),
            // `EntityTypes.BEE`: `sized(0.55F, 0.5F)`.
            Self::Bee => (0.55, 0.5),
            // `EntityTypes.AXOLOTL`: `sized(0.75F, 0.42F)`.
            Self::Axolotl => (0.75, 0.42),
            // `EntityTypes.DOLPHIN`: `sized(0.9F, 0.6F)`.
            Self::Dolphin => (0.9, 0.6),
            // `EntityTypes.WARDEN`: `sized(0.9F, 2.9F)`.
            Self::Warden => (0.9, 2.9),
            // `EntityTypes.NAUTILUS`: `sized(0.875F, 0.95F)`.
            Self::Nautilus => (0.875, 0.95),
            // `EntityTypes.ENDER_DRAGON`: `sized(16.0F, 8.0F)`.
            Self::EnderDragon => (16.0, 8.0),
            // `EntityTypes.STRIDER`: `sized(0.9F, 1.7F)`.
            Self::Strider => (0.9, 1.7),
            // `EntityTypes.STRAY`: `sized(0.6F, 1.99F)`.
            Self::Stray => (0.6, 1.99),
            // `EntityTypes.ELDER_GUARDIAN`: `sized(1.9975F, 1.9975F)`.
            Self::ElderGuardian => (1.9975, 1.9975),
            // `EntityTypes.CHICKEN`: `sized(0.4F, 0.7F)`.
            Self::Chicken => (0.4, 0.7),
            // `EntityTypes.PARROT` (EntityTypes.java:286): `sized(0.5F, 0.9F)`.
            Self::Parrot => (0.5, 0.9),
            // `EntityTypes.WITHER`: `sized(0.9F, 3.5F)`.
            Self::WitherBoss => (0.9, 3.5),
            Self::Skeleton => (0.3, 1.99),
            Self::Creeper => (0.3, 1.7),
            Self::Blaze => (0.6, 1.8),
            Self::WitherSkeleton => (0.7, 2.4),
            Self::ArmorStand => (0.5, 1.975),
            // `EntityTypes` registered sizes (the 1×1 painting variant).
            Self::ItemFrame | Self::GlowItemFrame | Self::LeashKnot => (0.5, 0.5),
            Self::Painting => (1.0, 1.0),
            // `EntityTypes` registered vehicle sizes.
            Self::OakBoat => (1.75, 0.7),
            Self::Minecart => (0.98, 0.7),
            // `EntityTypes.SLIME`: `sized(0.52F, 0.52F)` (the size-1 base;
            // no per-size scaling is modeled).
            Self::Slime => (0.52, 0.52),
            Self::Spec(s) => (s.width, s.height),
        }
    }

    pub const fn is_hostile(self) -> bool {
        match self {
            Self::Zombie
            | Self::Husk
            | Self::Spider
            | Self::Guardian
            | Self::IronGolem
            | Self::Drowned
            | Self::Vindicator
            | Self::Evoker
            | Self::ElderGuardian
            | Self::WitherBoss
            | Self::Skeleton
            | Self::Stray
            | Self::Creeper
            | Self::Blaze
            | Self::WitherSkeleton
            | Self::EnderDragon
            | Self::Warden
            | Self::Slime => true,
            Self::Spec(s) => s.is_monster,
            _ => false,
        }
    }

    pub fn burns_in_daylight(self) -> bool {
        match self {
            // `Husk` is an undead that does NOT burn in daylight
            // (`Husk.java`); `Phantom` burns (registry spec arm).
            Self::Zombie | Self::Vindicator | Self::Skeleton | Self::Stray => true,
            Self::Spec(s) => s.id == "phantom",
            _ => false,
        }
    }

    /// `AbstractCubeMob` subclasses: `Slime` plus the `MagmaCube` registry
    /// spec (`AbstractCubeMob.java:80-117`: `Size` tag, `size²` health).
    pub fn is_cube(self) -> bool {
        match self {
            Self::Slime => true,
            Self::Spec(s) => s.id == "magma_cube",
            _ => false,
        }
    }

    /// `SkeletonRangedAttackGoal` carriers: the `Skeleton` registry kind
    /// plus the `Bogged`/`Stray` spec archers (`Bogged.java`/`Stray.java`
    /// extend `Skeleton`, which carries the bow goal).
    pub fn is_bow_archer(self) -> bool {
        matches!(self, Self::Skeleton) || self.status_arrow().is_some()
    }

    /// `Bogged.getArrow` (:114-121) poison 100t / `Stray.getArrow`
    /// (:58-66) slowness 600t — the status arrows these archers carry
    /// (registry specs; amp 0 at default duration).
    pub fn status_arrow(self) -> Option<(crate::effects::EffectKind, u8, i32)> {
        if self == MobKind::Stray {
            // `Stray.getArrow` (:58-66): registry-variant stray.
            return Some((crate::effects::EffectKind::Slowness, 0, 600));
        }
        let id = match self {
            Self::Spec(s) => s.id,
            _ => return None,
        };
        match id {
            "bogged" => Some((crate::effects::EffectKind::Poison, 0, 100)),
            _ => None,
        }
    }

    /// `EntityTypes` `fireImmune()` builders (BLAZE, WITHER_SKELETON,
    /// WITHER, ENDER_DRAGON).
    pub const fn fire_immune(self) -> bool {
        match self {
            Self::Blaze
            | Self::WitherSkeleton
            | Self::WitherBoss
            | Self::EnderDragon
            | Self::Strider
            | Self::Warden => true,
            Self::Spec(s) => s.fire_immune,
            _ => false,
        }
    }

    /// `LivingEntity.dropExperience` animal family: `Animal` (and its
    /// `TamableAnimal` / `AbstractHorse` / `ShoulderRidingEntity`
    /// subclasses) plus `AgeableWaterCreature` override
    /// `getBaseExperienceReward` to `1 + random.nextInt(3)`
    /// (`animal/Animal.java:137`, `animal/AgeableWaterCreature.java`).
    /// `shouldDropExperience()` is `!isBaby()`; summoned animals are
    /// adults (`AgeableMob.finalizeSpawn`: the first of a group never
    /// spawns as a baby). LIMIT: the monster `Mob.xpReward` NBT family
    /// (default 0), the `SulfurCube` 1..2 override and the chicken
    /// jockey's 10 are separate families with no row here.
    pub const fn animal_experience(self) -> bool {
        match self {
            Self::Cow
            | Self::Pig
            | Self::Sheep
            | Self::Wolf
            | Self::Horse
            | Self::Llama
            | Self::Goat
            | Self::Bee
            | Self::Chicken
            | Self::Parrot
            | Self::Axolotl
            | Self::Dolphin
            | Self::Nautilus
            | Self::Strider => true,
            // Registry mobs drop the animal 1–3 XP family when passive.
            Self::Spec(s) => !s.is_monster,
            _ => false,
        }
    }

    /// `#minecraft:undead` (`#sensitive_to_smite`).
    pub const fn undead(self) -> bool {
        match self {
            Self::Zombie
            | Self::Husk
            | Self::Drowned
            | Self::Skeleton
            | Self::WitherSkeleton
            | Self::Stray => true,
            Self::Spec(s) => s.undead,
            _ => false,
        }
    }

    /// `CombatTracker.shouldEnterCombat` and
    /// `LivingEntity.resolveMobResponsibleForDamage` both gate on
    /// `source.getEntity() instanceof LivingEntity`. Every roster kind is a
    /// `LivingEntity` except the block-attached/hanging entities
    /// (`ItemFrame`, `GlowItemFrame`, `Painting`, `LeashKnot` —
    /// `HangingEntity`/`BlockAttachedEntity` extend `Entity`, not
    /// `LivingEntity`) and the `VehicleEntity` carts (`OakBoat`, `Minecart` —
    /// `AbstractBoat`/`AbstractMinecart` extend `VehicleEntity`). A damage
    /// `by` such a kind therefore never enters combat and never sets
    /// `lastHurtByMob`.
    pub const fn living(self) -> bool {
        !matches!(
            self,
            Self::ItemFrame
                | Self::GlowItemFrame
                | Self::Painting
                | Self::LeashKnot
                | Self::OakBoat
                | Self::Minecart
        )
    }

    /// `#minecraft:arthropod` (`#sensitive_to_bane_of_arthropods` via
    /// `tags/entity_type/sensitive_to_bane_of_arthropods.json`). The tag
    /// lists bee, endermite, silverfish, spider and cave_spider; the roster
    /// registers only spider, so the predicate covers exactly that kind.
    pub const fn is_arthropod(self) -> bool {
        matches!(self, Self::Spider)
    }

    /// `Attributes.MOVEMENT_SPEED` base for the Bane slowness
    /// `UpdateAttributes` sync — the whole attribute is replaced on the
    /// client, so the base must be the kind's own. Only the roster's
    /// arthropod can be slowed: `Spider.createAttributes`
    /// (Spider.java:93-95): 0.30000001192092896.
    pub const fn bane_speed_base(self) -> Option<f64> {
        match self {
            Self::Spider => Some(0.30000001192092896),
            _ => None,
        }
    }

    /// `Entity.canFreeze`: `#minecraft:freeze_immune_entity_types`
    /// (stray, polar_bear, snow_golem, wither) never freeze.
    pub const fn can_freeze(self) -> bool {
        !matches!(self, Self::Stray | Self::WitherBoss)
    }

    /// `#minecraft:freeze_hurts_extra_types` (strider, blaze, magma_cube):
    /// freeze damage ×5.
    pub const fn freeze_extra(self) -> bool {
        matches!(self, Self::Strider | Self::Blaze)
    }

    /// `LivingEntity.isSensitiveToWater` — true for `Blaze`
    /// (`Blaze.java:106-108`), `Strider` (`Strider.java:405-407`),
    /// `Enderman` (`Enderman.java:234-236`) and `SnowGolem`
    /// (`SnowGolem.java:91-93`) take `drown` 1.0 every entity tick via
    /// `hurtServer` (`LivingEntity.aiStep :3357-3361`), AI-state-
    /// independent; the registry kinds carry the spec ids.
    pub fn is_sensitive_to_water(self) -> bool {
        match self {
            Self::Blaze | Self::Strider => true,
            Self::Spec(s) => s.id == "enderman" || s.id == "snow_golem",
            _ => false,
        }
    }

    /// `Enderman.java` registry kinds carry the id.
    pub fn is_enderman(self) -> bool {
        matches!(self, Self::Spec(s) if s.id == "enderman")
    }

    /// `Attributes.ARMOR` (`Zombie.createAttributes`: 2).
    pub const fn armor(self) -> f32 {
        match self {
            Self::Zombie | Self::Husk | Self::Drowned => 2.0,
            // `WitherBoss.createAttributes`: ARMOR 4.
            Self::WitherBoss => 4.0,
            Self::Spec(s) => s.armor,
            _ => 0.0,
        }
    }

    /// Base `Attributes.ATTACK_DAMAGE` (`Zombie`: 3, `Vindicator`: 5,
    /// `Blaze`: 6); the held item's main-hand modifier adds on top
    /// (`Mob.doHurtTarget`). `WitherSkeleton`: 2 — the `/summon` path skips
    /// `finalizeSpawn`, so the `Attributes.ATTACK_DAMAGE` default
    /// (`Monster`: 2.0) applies, not the finalize value 4.0.
    pub const fn attack_damage(self) -> f32 {
        match self {
            Self::Zombie | Self::Husk | Self::Drowned => 3.0,
            // `Guardian.createAttributes`: ATTACK_DAMAGE 6.
            Self::Guardian => 6.0,
            // `IronGolem.createAttributes`: ATTACK_DAMAGE 15 (the
            // `doHurtTarget` override rolls `15/2 + nextInt(15)`).
            Self::IronGolem => 15.0,
            Self::Vindicator => 5.0,
            // `ElderGuardian.createAttributes`: ATTACK_DAMAGE 8.
            Self::ElderGuardian => 8.0,
            // No `ATTACK_DAMAGE` override in `Evoker.createAttributes` —
            // the `Attributes` default 2 applies (it never melee-bites;
            // its attack is `EvokerFangs`).
            Self::Evoker => 2.0,
            Self::Blaze => 6.0,
            Self::WitherSkeleton => 2.0,
            // `Spider.createAttributes` adds `ATTACK_DAMAGE` without a
            // value: the `Attributes` default 2 applies (the `Monster`
            // base attribute, `Monster.java:116-118`).
            Self::Spider => 2.0,
            // `Wolf.createAttributes`: ATTACK_DAMAGE 4.
            Self::Wolf => 4.0,
            // `Goat.createAttributes`: ATTACK_DAMAGE 2 (Goat.java:106).
            Self::Goat => 2.0,
            // `Bee.createAttributes`: ATTACK_DAMAGE 2 (Bee.java:548).
            Self::Bee => 2.0,
            // `Axolotl.createAttributes`: ATTACK_DAMAGE 2 (Axolotl.java:415).
            Self::Axolotl => 2.0,
            // `Dolphin.createAttributes`: ATTACK_DAMAGE 3 (Dolphin.java:178).
            Self::Dolphin => 3.0,
            // `Warden.createAttributes`: ATTACK_DAMAGE 30 (Warden.java:180).
            Self::Warden => 30.0,
            // `Parrot.createAttributes` (Parrot.java:176): ATTACK_DAMAGE 3.
            Self::Parrot => 3.0,
            // `AbstractNautilus.createAttributes`: ATTACK_DAMAGE 3.
            Self::Nautilus => 3.0,
            // `Slime.setSize` (Slime.java:120-128): ATTACK_DAMAGE := size;
            // the Oozing offspring are size 2.
            Self::Slime => 2.0,
            Self::Spec(s) => s.attack_damage,
            _ => 0.0,
        }
    }

    pub const fn sound_prefix(self) -> &'static str {
        match self {
            Self::Cow => "cow",
            Self::Pig => "pig",
            Self::Sheep => "sheep",
            Self::Wolf => "wolf",
            Self::Zombie => "zombie",
            Self::Husk => "husk",
            Self::Spider => "spider",
            Self::Guardian => "guardian",
            Self::IronGolem => "iron_golem",
            Self::Drowned => "drowned",
            Self::Vindicator => "vindicator",
            Self::Evoker => "evoker",
            Self::ElderGuardian => "elder_guardian",
            Self::Chicken => "chicken",
            Self::Parrot => "parrot",
            Self::WitherBoss => "wither",
            Self::Witch => "witch",
            Self::SulfurCube => "sulfur_cube",
            Self::Horse => "horse",
            Self::Llama => "llama",
            Self::Shulker => "shulker",
            Self::Goat => "goat",
            Self::Bee => "bee",
            Self::Axolotl => "axolotl",
            Self::Dolphin => "dolphin",
            Self::Warden => "warden",
            Self::Nautilus => "nautilus",
            Self::EnderDragon => "ender_dragon",
            Self::Stray => "stray",
            Self::Strider => "strider",
            Self::Skeleton => "skeleton",
            Self::Creeper => "creeper",
            Self::Blaze => "blaze",
            Self::WitherSkeleton => "wither_skeleton",
            Self::ArmorStand => "armor_stand",
            Self::ItemFrame => "item_frame",
            Self::GlowItemFrame => "glow_item_frame",
            Self::Painting => "painting",
            Self::LeashKnot => "leash_knot",
            Self::OakBoat => "boat",
            Self::Minecart => "minecart",
            // `SoundEvents.SLIME_*`: the `entity.slime.*` family.
            Self::Slime => "slime",
            // Registry mobs use the entity id as the sound namespace
            // (`entity.<id>.*`); refined per-family as sound rows land.
            Self::Spec(s) => s.id,
        }
    }

    fn drops(self, rng: u32, burning: bool) -> Vec<Item> {
        let rng = rng.to_ne_bytes();
        let count = 1 + rng[0] % 3;
        match self {
            Self::Cow => {
                let beef = if burning {
                    Item::CookedBeef
                } else {
                    Item::Beef
                };
                let mut drops = vec![beef.with_count(count)];
                let leather = rng[1] % 3;
                if leather > 0 {
                    drops.push(Item::Leather.with_count(leather));
                }
                drops
            }
            Self::Pig => {
                let porkchop = if burning {
                    Item::CookedPorkchop
                } else {
                    Item::Porkchop
                };
                vec![porkchop.with_count(count)]
            }
            Self::Sheep => {
                let mutton = if burning {
                    Item::CookedMutton
                } else {
                    Item::Mutton
                };
                vec![mutton.with_count(1 + rng[0] % 2)]
            }
            // LIMIT: no wolf loot table yet; no combat row asserts wolf drops.
            Self::Wolf => vec![],
            Self::Zombie | Self::Husk | Self::Drowned => {
                vec![Item::RottenFlesh.with_count(1 + (rng[0] % 2))]
            }
            // LIMIT: no spider loot table yet (string 0–2 + rare
            // `loot_table/entities/spider.json` spider_eye); no combat row
            // asserts spider drops.
            Self::Spider => vec![],
            // LIMIT: no guardian loot table yet (raw fish); no combat row
            // asserts guardian drops.
            Self::Guardian => vec![],
            // LIMIT: no golem loot table yet (iron nuggets + poppy); the
            // combat row asserts only the hit, not drops.
            Self::IronGolem => vec![],
            // LIMIT: no illager loot table yet (emeralds + held axe); no
            // combat row asserts vindicator drops.
            Self::Vindicator => vec![],
            // LIMIT: the evoker totem/enchanter loot table is the drops
            // lane's; no combat row asserts it.
            Self::Evoker => vec![],
            // LIMIT: the witch loot table is not modelled; no row asserts
            // witch drops.
            Self::Witch => vec![],
            // LIMIT: the sulfur cube loot table is the drops lane's; no
            // combat row asserts sulfur cube drops.
            Self::SulfurCube => vec![],
            // LIMIT: the horse/nautilus/dragon loot tables are the drops
            // lane's; no combat row asserts them.
            Self::Horse => vec![],
            Self::Llama => vec![],
            Self::Shulker => vec![],
            Self::Goat => vec![],
            Self::Bee => vec![],
            Self::Axolotl => vec![],
            Self::Dolphin => vec![],
            Self::Warden => vec![],
            Self::Nautilus => vec![],
            Self::EnderDragon => vec![],
            // LIMIT: the strider/stray loot tables are the drops lane's;
            // no combat row asserts them.
            Self::Stray => vec![],
            Self::Strider => vec![],
            // LIMIT: the elder guardian loot table is the drops lane's;
            // no combat row asserts it.
            Self::ElderGuardian => vec![],
            // LIMIT: the chicken egg/feather drops are the drops lane's;
            // no combat row asserts them.
            Self::Chicken => vec![],
            // LIMIT: the parrot feather drops (1–2, `loot_table/entities/
            // parrot.json`) are the drops lane's; no combat row asserts them.
            Self::Parrot => vec![],
            // LIMIT: the wither nether-star drops are the drops lane's;
            // no combat row asserts them.
            Self::WitherBoss => vec![],
            Self::Skeleton => vec![Item::Bone, Item::Arrow],
            Self::Creeper => vec![Item::Gunpowder],
            // LIMIT: no blaze_rod in the item catalog; no combat row
            // asserts blaze drops.
            Self::Blaze => vec![],
            // LIMIT: catalog lacks coal/skull drops; bones only.
            Self::WitherSkeleton => vec![Item::Bone],
            // `ArmorStand`: empty death loot; the `armor_stand` item only
            // comes from `brokenByPlayer` (a player/arrow break).
            Self::ArmorStand => vec![],
            // Hanging kinds drop through their `dropItem` break paths only.
            Self::ItemFrame | Self::GlowItemFrame | Self::Painting | Self::LeashKnot => vec![],
            // `VehicleEntity`: the destroy path drops the vehicle item
            // (`getDropItem`), never death loot.
            Self::OakBoat | Self::Minecart => vec![],
            // `loot_table/entities/slime.json`: slime_ball 0–2 (+ looting).
            // LIMIT: this port's per-kind counts model the animal 1–3 draw
            // only, and no registered row kills an Oozing slime — empty
            // rather than a wrong distribution.
            Self::Slime => vec![],
            // LIMIT: registry-mob loot tables (`EntitySpec.loot`) are the
            // drops lane's; the item-entity pickup/merge sim that asserts
            // them is not built yet, so death loot is empty rather than a
            // wrong distribution. Summon/attribute rows are unblocked here.
            Self::Spec(_) => vec![],
        }
    }
}

/// `SpellcasterIllager` spell-cast state: the byte timeline laws are
/// locked in the support derivation (byte = spell id AT T_s; cast fires
/// at T_s + 2·(ceil(w/2)−1); byte → 0 at T_s + CT; the same goal
/// re-arms at T_s + interval).
pub(super) struct SpellCast {
    /// `IllagerSpell` id (1 = SUMMON_VEX, 2 = FANGS, 3 = WOLOLO).
    pub id: i8,
    /// Ticks since T_s (the start tick itself is age 0).
    pub age: u32,
    /// The age at which `performSpellCasting` fires (18 fangs/summon,
    /// 38 wololo — the parity-gated warmup law).
    pub fire_age: u32,
    /// The casting time CT (byte → 0 at this age): fangs 40, summon 100,
    /// wololo 60.
    pub ct: u32,
    /// The goal index (0 = summon, 1 = fangs, 2 = wololo) whose
    /// `nextAttackTickCount` re-arms at T_s + interval.
    #[allow(dead_code)]
    pub goal: usize,
    /// `EvokerWololoSpellGoal.wololoTarget`: the blue sheep picked at
    /// T_s (canUse :345) and turned RED at the fire age (:364-371).
    pub wololo_sheep: Option<i32>,
}

pub(super) struct Mob {
    pub kind: MobKind,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub on_ground: bool,
    /// `EquipmentSlot.MAINHAND` stack from `/summon` NBT (`Equipment`);
    /// `None` for natural spawns without equipment.
    pub equipment: Option<Item>,
    /// `EquipmentSlot.BODY` stack from `/summon` NBT (`Equipment.body`):
    /// wolf armor, horse/nautilus armor, or a sulfur cube's swallowed
    /// block. `None` when the tag carries no body slot.
    pub body: Option<Item>,
    /// `EquipmentSlot.HEAD` stack from `/summon` NBT (`Equipment.head`):
    /// the sun-protection helmet `Mob.burnUndead` wears (`sunProtectionSlot`
    /// = HEAD for zombies and skeletons). `None` when the tag carries no
    /// head slot.
    pub head: Option<Item>,
    /// `Entity.tickCount`: incremented once per entity tick (the evoker
    /// spell cooldowns compare against it — `SpellcasterUseSpellGoal`
    /// `nextAttackTickCount`).
    pub ticks: u32,
    /// `SpellcasterIllager` spell state: `None` while not casting. The
    /// byte timeline laws (support derivation, LOCKED round-6/7): byte =
    /// spell id AT T_s; the cast fires at T_s + 2·(ceil(w/2)−1) (fangs/
    /// summon w=20 → +18; wololo w=40 → +38); byte → 0 at T_s + CT.
    pub spell: Option<SpellCast>,
    /// Per-goal `nextAttackTickCount` (`SpellcasterUseSpellGoal`):
    /// [summon, fangs, wololo]. Each goal owns its own cooldown.
    pub spell_cd: [u32; 3],
    /// `LivingEntity` freezing: ticks accumulated while in powder snow
    /// (capped at `getTicksRequiredToFreeze` = 140) and the mob's own
    /// tick counter for the `tickCount % 40` freeze-damage cadence.
    ticks_frozen: u16,
    hazard_tick: u32,
    /// `TamableAnimal.owner`: the player entity id recorded by `Owner:[I;..]`
    /// summon NBT. Only a tamed wolf retaliates for its owner, so this is
    /// set at spawn and never changes.
    pub owner: Option<i32>,
    /// `ShoulderRidingEntity.rideCooldownCounter`: incremented once per
    /// entity tick (`ShoulderRidingEntity.tick`); `canSitOnShoulder()` is
    /// `counter > 100` (RIDE_COOLDOWN = 100).
    pub ride_cooldown: u32,
    /// `Entity.noAi` (`NoAI:1b`): the mob never runs AI goals (no chase,
    /// attack or wander); physics, fire and damage still tick.
    pub no_ai: bool,
    /// `Entity.noGravity` (`NoGravity:1b`): `setNoGravity` also sets
    /// `noPhysics` — the mob skips its physics tick entirely (no gravity,
    /// no motion integration).
    pub no_gravity: bool,
    /// `Entity.UUID` (`UUID:[I;..]`): a fixed UUID recorded at spawn so a
    /// projectile's `Owner` UUID resolves back to this entity.
    pub uuid: Option<[u8; 16]>,
    /// `GuardianAttackGoal.attackTime`: `None` while the goal is inactive;
    /// otherwise the beam charge (`start` sets −10, `tick` pre-increments,
    /// entity event 21 at 0, the beam fires at the duration).
    pub beam_ticks: Option<i32>,
    /// `LivingEntity.lastHurtByMob` (the `getKillCredit` reference): the
    /// causing entity recorded by `resolveMobResponsibleForDamage` — a
    /// `WitherBoss` here plants a wither rose on death.
    pub last_hurt_by: Option<i32>,
    /// `ArmorStand` NBT flags (see [`super::StandFlags`]); false for mobs.
    pub stand_invisible: bool,
    pub stand_marker: bool,
    pub stand_invulnerable: bool,
    /// `ArmorStand.lastHit`: game time of the previous wobble. Starts far
    /// negative so the first hit always wobbles (`gameTime - lastHit > 5`).
    pub last_hit: i64,
    /// `BlockAttachedEntity` state: the frame's content (`ItemFrame`
    /// `DATA_ITEM`), `Fixed:1b` and `Invulnerable:1b` from `/summon` NBT.
    pub hang_item: Option<Item>,
    pub hang_fixed: bool,
    pub hang_invulnerable: bool,
    /// `ItemFrame.facing` from the `/summon` NBT `Facing` tag
    /// (`Direction.LEGACY_ID_CODEC` 3D data value, `ItemFrame.java:366-382`;
    /// default DOWN when absent). Only the frame-path map decoration
    /// rotation reads it (`tickCarriedBy:216-217` → `get2DDataValue() * 90`).
    pub hang_facing: Option<i32>,
    /// `VehicleEntity` damage model: accumulated `damage` (DATA_ID_DAMAGE,
    /// index 10), `hurtTime` (index 8) and `hurtDir` (index 9, flips per
    /// hit, starts 1).
    pub veh_damage: f32,
    pub veh_hurt_time: i32,
    pub veh_hurt_dir: i32,
    /// `Invulnerable:1b`: refuses non-creative sources.
    pub veh_invulnerable: bool,
    /// `NoGravity:1b`: the cart never falls.
    pub veh_no_gravity: bool,
    /// `Animal.loveTime` (NBT `InLove`): ticks of breeding love left after
    /// `setInLove(600)`; decremented once per entity tick by `sim_tick_mobs`.
    pub in_love: u32,
    /// `AgeableMob` baby flag (wire index 16, BOOLEAN): babies never breed,
    /// drop no XP and grow up (growth unmodelled — LIMIT: summoned animals
    /// are always adults, `AgeableMob.finalizeSpawn`).
    pub baby: bool,
    /// `AgeableMob.age` breeding cooldown: `finalizeSpawnChildFromBreeding`
    /// does `setAge(6000)` on both parents and `customServerAiStep` zeroes
    /// `inLove` while `age != 0` (`Animal.java:69-76`).
    pub breed_cd: u32,
    /// `AnimalMakeLove` BREED_TARGET memory: the paired partner's entity id
    /// (paired by the pre-pass, validated and consumed by `sim_breed_step`).
    pub breed_partner: Option<i32>,
    /// Ticks left until the pair may spawn: `60 + random(50)` from
    /// `AnimalMakeLove.start` (:39).
    pub breed_wait: u32,
    /// `AgeableMob.age` baby growth countdown (remaining ticks to adult;
    /// vanilla counts `age` up toward 0, mirrored as remaining).
    pub growth: i32,
    /// Set for a mob summoned this tick: the growth increment does not run
    /// on the summon tick (`ServerLevel.tickChildren` ticks freshly added
    /// entities from the next pass — the `±1` convention of the growth
    /// rows).
    pub born: bool,
    /// `AgeableMob` AGE_LOCKED (wire index 17): halts growth entirely
    /// (`canAgeUp` :225-227); the golden dandelion toggles it.
    pub age_locked: bool,
    /// `ageLockParticleTimer` (:86): the 40-tick PAUSE/RESET burst window
    /// opened by a dandelion (`makeAgeLockedParticle` :229-243).
    pub lock_timer: u32,
    /// `forcedAgeTimer` (:129): the 40-tick HAPPY_VILLAGER burst window
    /// opened by a forced feed (only when already 0).
    pub forced_timer: u32,
    /// `AbstractCubeMob.size` (Slime/MagmaCube; 0 for every other kind):
    /// the summon `Size` tag plus one, `size²` max health.
    pub cube_size: u32,
    pub(super) coat: Option<husbandry::SheepCoat>,
    hurt_until: Instant,
    last_damage: f32,
    motion_sync: MotionSync,
    death_at: Option<Instant>,
    path: VecDeque<[i32; 3]>,
    repath_at: Instant,
    pub(super) fire_ticks: i32,
    next_fire_damage: Instant,
    on_fire_flag: bool,
    panic_until: Option<Instant>,
    /// `ApplyMobEffect` from Bane of Arthropods: the instant the slowness
    /// (amplifier 3) expires. `Some` while the `minecraft:effect.slowness`
    /// movement-speed modifier is active; the expiry broadcast goes out on
    /// the first mob tick at or after it.
    bane_until: Option<Instant>,
    wander_dir: [f64; 2],
    wander_until: Instant,
    attack_cd_until: Instant,
    /// `AbstractSkeleton.reassessWeaponGoal`: the post-shot cooldown is
    /// fixed when the skeleton spawns (HARD 20 ticks, otherwise 40), then
    /// the 20-tick draw produces the full 40/60-tick cadence.
    post_shot_cooldown: Duration,
    chasing_since: Option<Instant>,
    aggressive: bool,
    /// `HurtByTargetGoal` / `Mob.lastHurtByMob`: an `IronGolem` only
    /// engages the entity that hurt it (it is otherwise neutral). Holds
    /// `(attacker, expiry)`; `None` until a golem takes a hit. A tamed
    /// `Wolf` uses the same field for `OwnerHurtByTargetGoal` retaliation
    /// and the `universal_anger`-off `HurtByTargetGoal` persistent target.
    pub(super) anger_target: Option<(i32, Instant)>,
    /// `NeutralMob.isAngryAtAllPlayers` window: `universal_anger` on +
    /// a player attacker makes `ResetUniversalAngerTargetGoal.start`
    /// (`Wolf.java:147`) run `forgetCurrentTargetAndRefreshUniversalAnger`
    /// — no persistent target — plus `startPersistentAngerTimer`
    /// (`TimeUtil.rangeOfSeconds(20, 39)` = 400..780 ticks; SmolMC pins
    /// the mid-range 600). While it holds, the wolf's
    /// `NearestAttackableTargetGoal<Player>` (`isAngryAt`) hates every
    /// valid player.
    anger_players_until: Option<Instant>,
    /// `OwnerHurtByTargetGoal.timestamp`: the owner `lastHurtByMob`
    /// timestamp this wolf already retaliated for (`ts != this.timestamp`).
    owner_hurt_seen: u64,
    /// `TamableAnimal` DATA_FLAGS_ID (index 18): bit `0x04` tamed, bit
    /// `0x01` sitting (`TamableAnimal.java:124-136,150-163`).
    pub tamed: bool,
    pub sitting: bool,
    /// `TamableAnimal` owner UUID for the index-19 OPTIONAL_LIVING_ENTITY_REFERENCE
    /// sync (`setOwner`).
    pub owner_uuid: [u8; 16],
    /// `OwnerHurtTargetGoal` timestamp memory (`ts != this.timestamp`).
    owner_hurt_target_seen: u64,
    /// `NameTagItem.interactLivingEntity` -> `Mob.setPersistenceRequired`:
    /// a name-tagged mob survives the 128-block instant despawn.
    pub named: bool,
    /// `LivingEntity.lastHurtByPlayerMemoryTime` mirror (100-tick memory,
    /// `resolvePlayerResponsibleForDamage`): `dropExperience` requires
    /// `> 0` at death for a player kill credit.
    last_hurt_by_player_at: Option<Instant>,
    /// `Bee.timeSinceSting`: `Some(t)` once the bee has stung — the death
    /// roll counts up and kills the bee with `generic` within 1200 ticks.
    pub(super) stung_time: Option<i32>,
    /// `Axolotl` air supply (`Air` summon NBT): out of water it drains and
    /// at `<= -20` the axolotl takes `dry_out` 2.0 and resets to 0.
    pub(super) air: Option<i32>,
    /// `Dolphin` moistness level (`Moistness` summon NBT): out of water it
    /// drains and at `<= 0` the dolphin takes `dry_out` 1.0.
    pub(super) moistness: Option<i32>,
    /// `Warden.setAttackTarget` → `SonicBoom.setCooldown(200)`: the boom
    /// fires 234 ticks later (200 cooldown + 34 charge); after firing the
    /// next boom is 134 ticks out (60 duration + 40 cooldown + 34 charge).
    pub(super) sonic_boom_at: Option<Instant>,
    bow: Option<BowGoal>,
    swell_ticks: i32,
    swelling: bool,
    /// `Creeper.isIgnited` (:133-135): an ignited creeper keeps
    /// `setSwellDir(1)` every tick regardless of proximity/targets.
    ignited: bool,
    /// `Creeper.DATA_IS_POWERED` (entity data 17): doubles the blast radius.
    powered: bool,
    /// `Zombie.drowningTracker` (`ConversionTracker.java:44-68`): eye-in-
    /// water ticks count to 600, then DATA_DROWNED_CONVERSION_ID (index
    /// 18) flips true and `conversion_time` counts down 300; at < 0 the
    /// zombie is replaced by a drowned. Out of water both reset.
    in_water_ticks: i32,
    drowned_converting: bool,
    conversion_time: i32,
    /// `Creeper.droppedSkulls`: set once a charged blast has dropped the
    /// victim's `charged_creeper` head — at most one head per creeper
    /// (`Creeper.killedEntity` sets it in the loot consumer).
    dropped_skulls: bool,
    /// `Creeper.maxSwell` (`Fuse` NBT, default 30).
    max_swell: i32,
    /// `Creeper.explosionRadius` (`ExplosionRadius` NBT, default 3).
    blast_radius: f32,
    pub viewers: HashSet<i32>,
    /// `Entity.passengers`: entity ids riding this one (a `VehicleEntity`
    /// holds at most one player).
    pub passengers: Vec<i32>,
    rng: u64,
}

struct MotionSync {
    pose: EntitySnapshot,
    velocity: [f64; 3],
    next: Instant,
    impact: bool,
    /// Vanilla `ServerEntity` movement state, shared by every viewer: all of
    /// them get the same packets (or are dropped as slow viewers), and a new
    /// viewer is spawned at `tracker.base()`.
    tracker: presence::MoveTracker,
    /// Mob ticks since spawn (`ServerEntity.tickCount`).
    ticks: u32,
    /// `ticks` at the previous update opportunity.
    synced_at: u32,
}

#[derive(Default)]
struct BowGoal {
    visible_ticks: i32,
    drawing_since: Option<Instant>,
    strafe_ticks: u8,
    right: bool,
    retreat: bool,
}

/// One tick's batched `VehicleEntity` synched data: `ChunkMap.sendChanges`
/// sends each changed index once, after the entity tick and any packet
/// handling of the same tick (a hit merges with the decay).
#[derive(Default)]
pub(super) struct VehSync {
    pub(super) viewers: HashSet<i32>,
    /// `DATA_ID_HURT_TIME` (index 8).
    pub(super) hurt: Option<i32>,
    /// `DATA_ID_HURT_DIRECTION` (index 9).
    pub(super) dir: Option<i32>,
    /// `DATA_ID_DAMAGE` (index 10).
    pub(super) damage: Option<f32>,
    /// The post-`markHurt` velocity packet, if the hit pushed the hull.
    pub(super) velocity: Option<Vec<u8>>,
}

/// An `Action::Attack` on a `VehicleEntity`, queued for the next world
/// tick's action phase (after that tick's `tick_vehicle` decay).
pub(super) struct PendingVehHit {
    pub(super) attacker: i32,
    pub(super) target: i32,
    pub(super) state: EntitySnapshot,
    pub(super) ready: bool,
}

impl Mob {
    /// `death_at.is_some()`: the mob is on its death animation (the
    /// `RemoveEntities` follows one second later). Sibling modules read it
    /// through this accessor; the field stays private.
    pub fn dying(&self) -> bool {
        self.death_at.is_some()
    }

    fn next_u8(&mut self) -> u8 {
        self.next_random() as u8
    }
    fn next_random(&mut self) -> u32 {
        self.rng = self
            .rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.rng >> 32) as u32
    }

    fn random_fraction(&mut self) -> f64 {
        f64::from(self.next_random()) / (f64::from(u32::MAX) + 1.0)
    }

    fn tick_fire(
        &mut self,
        now: Instant,
        sun: bool,
        water: bool,
        lava: bool,
        forks: &ForkRegistry,
    ) -> Option<f32> {
        if self.kind.fire_immune() {
            // `Entity.isFireProof`: fire-immune mobs neither ignite nor
            // take lava/fire damage (`EntityTypes` `fireImmune()` builders;
            // registry kinds carry the flag in `EntitySpec.fire_immune`).
            self.fire_ticks = 0;
            return None;
        }
        if water {
            self.fire_ticks = 0;
        } else if lava || sun {
            if self.fire_ticks == 0 || lava {
                self.next_fire_damage = now + Duration::from_secs(1);
            }
            self.fire_ticks = self.fire_ticks.max(if lava { 300 } else { 160 });
        }
        // `Entity.baseTick` (:582-592): while `remainingFireTicks > 0`,
        // the `% 20 == 0` check runs BEFORE the decrement (and the hurt
        // is gated by `!isInLava()`); the decrement happens every tick.
        let fire_hit = if self.fire_ticks > 0 {
            let hit = self.fire_ticks % 20 == 0 && !lava;
            self.fire_ticks -= 1;
            hit
        } else {
            false
        };
        // EXT-6d F10 — the single fork consult for this mob's fire/lava
        // damage: after the existing guards (the fire-immune early return,
        // the water extinguish, the lava/sun ignition and the %20
        // decrement above), before the damage decision the provider
        // replaces. Empty registry = disabled identity: one len check,
        // zero allocation, no counter movement (the EXT-5 D6 pattern);
        // the snapshot is built ONLY on the non-empty path (P8). The
        // provider callback runs with the registry lock released (the Mob
        // state is borrowed here — the callback sees the immutable
        // snapshot only, the ForkProvider contract). Decline / validation
        // failure / a foreign payload fall back to the vanilla computation
        // below (P6).
        let fork_damage: Option<f32> = if forks.is_empty() {
            None
        } else {
            let input = FireInput {
                fire_ticks: self.fire_ticks,
                lava,
                burn_hit: fire_hit,
            };
            forks
                .consult(&ForkContext {
                    fork: ForkId::F10,
                    orbs: &[],
                    thorns: &[],
                    air: &EMPTY_AIR,
                    // EXT-6d: the F10 site passes the empty per-fork
                    // snapshots (the F13/F14/F9/F7 sites do the same).
                    fall: &EMPTY_FALL,
                    fire: &input,
                    // EXT-6e: mechanical context growth only — the F10
                    // inputs and computation are untouched (the ext6d
                    // witnesses pin the fire behaviour).
                    damage: &EMPTY_DAMAGE,
                    // EXT-6f: mechanical context growth only — the F10
                    // inputs and computation are untouched (the ext6d
                    // witnesses pin the fire behaviour).
                    durability: &EMPTY_DURABILITY,
                    mining: &EMPTY_MINING,
                    // EXT-6g: mechanical context growth only — the F10 site's inputs and
                    // computation are untouched (the ext6g/ext6 witnesses pin them).
                    hunger: &EMPTY_HUNGER,
                    catalog: &EMPTY_CATALOG,
                    // EXT-6g2: mechanical context growth only — the
                    // untouched sites' inputs and computation stay pinned by
                    // their own witnesses (the ext6a..ext6g evidence).
                    hazard: &EMPTY_HAZARD,
                })
                .and_then(|payload| match payload {
                    ForkPayload::FireDamage(update) => Some(update.damage),
                    // The payload enum grew additively; a foreign variant
                    // on an F10 consult deterministically runs the vanilla
                    // computation (the site-side P5 boundary, the F13
                    // unknown-id discipline).
                    ForkPayload::OrbUpdates { .. }
                    | ForkPayload::ThornsProcs { .. }
                    | ForkPayload::Drowning(_)
                    | ForkPayload::FallDamage(_)
                    // EXT-6e: the payload enum grew additively; a foreign
                    // variant on an F10 consult deterministically runs the
                    // vanilla computation (the site-side P5 boundary).
                    | ForkPayload::MeleeDamage(_)
                    | ForkPayload::ArmorAbsorb(_)
                    | ForkPayload::ProtectionAbsorb(_)
                    | ForkPayload::Resistance(_)
                    | ForkPayload::Absorption(_)
                    | ForkPayload::DamageEvent(_)
                    // EXT-6f: the payload enum grew additively; a foreign
                    // variant on an F10 consult deterministically runs the
                    // vanilla computation (the site-side P5 boundary).
                    | ForkPayload::Knockback(_)
                    | ForkPayload::Durability(_)
                    | ForkPayload::MiningSpeed(_)
                    | ForkPayload::Hunger(_)
                    | ForkPayload::DamageType(_) => None,
                    | ForkPayload::HazardFireDamage(_) => None,
                })
        };
        if let Some(damage) = fork_damage {
            // The validated replacement owns this tick's damage: the
            // vanilla lava/burn decision below is SKIPPED for it.
            // `damage` 0.0 means no damage this tick (the caller's
            // `accepts_damage` `> 0.0` gate filters it exactly like the
            // vanilla `None`). Engine-owned mechanisms stay: the
            // fire_ticks decrement/ignition/extinguish state above, the
            // on-fire flag sync, the hurt path and the `on_fire`/`lava`
            // damage type at the caller (the F13 despawn-path / F9
            // damage-type / F7 death-attribution precedents).
            return Some(damage);
        }
        if lava {
            Some(4.0)
        } else if fire_hit {
            Some(1.0)
        } else {
            None
        }
    }

    /// `Skeleton.performRangedAttack` → `Projectile.shoot(.., 1.6F,
    /// 14 - difficulty * 4)`: each axis gets `triangle(0, 0.0172275 *
    /// uncertainty)`.
    fn skeleton_arrow(&mut self, target: [f64; 3], uncertainty: f64) -> ([f64; 3], [f64; 3]) {
        let origin = [self.position[0], self.position[1] + 1.64, self.position[2]];
        let dx = target[0] - origin[0];
        let dz = target[2] - origin[2];
        let dy = target[1] + 0.6 - origin[1] + dx.hypot(dz) * 0.2;
        let length = dx.hypot(dz).hypot(dy).max(0.01);
        let velocity = [dx, dy, dz].map(|axis| {
            let spread =
                (self.random_fraction() - self.random_fraction()) * (0.0172275 * uncertainty);
            (axis / length + spread) * 1.6
        });
        (origin, velocity)
    }

    /// `Entity.isAlive`: not yet inside the death window.
    pub fn is_alive(&self) -> bool {
        self.death_at.is_none()
    }

    /// `Creeper.readAdditionalSaveData` applied at summon time: `powered`
    /// → DATA_IS_POWERED, `Fuse` → `maxSwell`, `ExplosionRadius` → blast
    /// radius, `ignited` → the creeper starts swelling (swell dir 1).
    pub(super) fn apply_creeper_nbt(&mut self, flags: crate::replication::CreeperFlags) {
        self.powered = flags.powered;
        self.max_swell = flags.fuse.unwrap_or(30).max(1);
        self.blast_radius = flags.radius.unwrap_or(3.0).max(0.0);
        if flags.ignited {
            self.ignited = true;
            self.swelling = true;
            self.swell_ticks = 0;
        }
    }

    fn accepts_damage(&self, damage: f32, now: Instant) -> bool {
        self.death_at.is_none()
            && damage.is_finite()
            && damage > 0.0
            && (now >= self.hurt_until || damage > self.last_damage)
    }

    fn movement_packets(&mut self, id: i32, now: Instant) -> Vec<Vec<u8>> {
        let pose = EntitySnapshot {
            position: self.position,
            rotation: [self.yaw, self.pitch],
            on_ground: self.on_ground,
            crouching: false,
            sprinting: false,
        };
        let sync = &mut self.motion_sync;
        sync.ticks = sync.ticks.wrapping_add(1);
        if now < sync.next && !sync.impact && sync.pose.on_ground == pose.on_ground {
            return Vec::new();
        }
        sync.next = now + Duration::from_millis(150);
        sync.impact = false;
        // `tickCount % FORCED_POS_UPDATE_PERIOD == 0` on an update tick: a
        // multiple of 60 passed since the previous opportunity.
        let period = presence::FORCED_POS_UPDATE_PERIOD;
        let force_position = sync.ticks / period != sync.synced_at / period;
        sync.synced_at = sync.ticks;
        let mut packets = Vec::new();
        let velocity_delta = (0..3)
            .map(|i| (sync.velocity[i] - self.velocity[i]).powi(2))
            .sum::<f64>();
        if velocity_delta > 1.0e-7 || (velocity_delta > 0.0 && self.velocity == [0.0; 3]) {
            packets.push(pvp::velocity(id, self.velocity));
            sync.velocity = self.velocity;
        }
        // `ServerEntity.sendChanges`: motion, the movement packet, then the
        // head rotation (a mob's head yaw follows its body yaw here).
        let mut buffer = Vec::with_capacity(presence::MAX_MOVE_PACKET);
        if sync.tracker.update(id, pose, force_position, &mut buffer) != presence::Move::None {
            packets.push(buffer);
            buffer = Vec::with_capacity(presence::MAX_MOVE_PACKET);
        }
        if sync.tracker.head(id, self.yaw, &mut buffer) {
            packets.push(buffer);
        }
        sync.pose = pose;
        packets
    }

    pub(super) fn aabb(&self) -> Aabb {
        mob_box(self.kind, self.position)
    }

    fn spawn_packets(&self, id: i32) -> Vec<Vec<u8>> {
        let mut packets = vec![pvp::spawn_entity(
            id,
            self.kind.entity_type(),
            // `ClientboundAddEntityPacket(entity, serverEntity)`: the
            // tracker's position base, so later deltas line up.
            self.motion_sync.tracker.base(),
            self.velocity,
            angle_u8(self.pitch),
            angle_u8(self.yaw),
            0,
        )];
        if self.kind.is_hanging() {
            // `BlockAttachedEntity` extends `Entity`: no health data, no
            // head yaw. A frame announces its content at `DATA_ITEM` (9).
            if let Some(item) = self.hang_item {
                packets.push(wire::metadata_at(id, 9, item));
            }
            return packets;
        }
        if self.kind.is_vehicle() {
            // `VehicleEntity` extends `Entity`: no health data, no head yaw;
            // the hurt/damage synched data starts at its defaults (LIMIT:
            // the fixture assertions read post-hit values only).
            return packets;
        }
        packets.push(pvp::metadata(id, self.health));
        packets.push(ui::rotate_head(id, self.yaw));
        if self.on_fire_flag {
            packets.push(pvp::entity_shared_flags(id, 1));
        }
        if self.aggressive {
            packets.push(pvp::mob_aggressive(id, true));
        }
        if let Some(bow) = &self.bow {
            packets.push(pvp::equipment(id, Item::Bow, Item::Empty));
            if bow.drawing_since.is_some() {
                packets.push(pvp::living_flags(id, 1));
            }
        }
        // `ServerEntity.sendPairingData`: only non-empty equipment is sent.
        if let Some(main) = self.equipment {
            packets.push(pvp::equipment(id, main, Item::Empty));
        }
        // `ServerEntity.sendPairingData`: the body slot (wolf armor,
        // horse/nautilus armor, a sulfur cube's swallowed block) is sent
        // as its own SetEquipment entry.
        if let Some(body) = self.body {
            packets.push(pvp::equipment_slot(id, 6, body));
        }
        if self.swelling {
            packets.push(pvp::creeper_meta(id, 1, self.powered, self.ignited));
        }
        if let Some(coat) = &self.coat {
            packets.push(coat.packet(id));
            if coat.is_grazing() {
                packets.push(pvp::sheep_grazing(id));
            }
        }
        packets
    }

    pub(super) fn can_be_hit(
        &self,
        source: EntitySnapshot,
        terrain: Option<&TerrainSnapshot>,
        reach: f64,
    ) -> bool {
        // LIMIT: a dying mob stays reachable — `Player.attack` reaches
        // `hurtServer`, whose `isDeadOrDying()` early return makes
        // `hurtOrSimulate` false and plays PLAYER_ATTACK_NODAMAGE; the
        // damage itself stays gated by `accepts_damage`'s `death_at`.
        let mut eye = source.position;
        eye[1] += if source.crouching { 1.27 } else { 1.62 };
        let bounds = self.aabb();
        let closest: [f64; 3] = std::array::from_fn(|i| eye[i].clamp(bounds.min[i], bounds.max[i]));
        let mut center = self.position;
        center[1] = eye[1].clamp(bounds.min[1] + 0.1, bounds.max[1] - 0.1);
        (0..3).map(|i| (eye[i] - closest[i]).powi(2)).sum::<f64>() <= reach.powi(2)
            && terrain.is_none_or(|terrain| visible_line(terrain, eye, center))
    }

    /// `Player.isWithinEntityInteractionRange` (`Player.java:1983-1988`):
    /// the interact gate is eye-position-to-AABB distance only — vanilla
    /// runs no block line-of-sight raycast here (contrast [`Self::can_be_hit`],
    /// which adds `visible_line` for the attack path).
    pub(super) fn can_be_reached(&self, source: EntitySnapshot, reach: f64) -> bool {
        let mut eye = source.position;
        eye[1] += if source.crouching { 1.27 } else { 1.62 };
        let bounds = self.aabb();
        let closest: [f64; 3] = std::array::from_fn(|i| eye[i].clamp(bounds.min[i], bounds.max[i]));
        (0..3).map(|i| (eye[i] - closest[i]).powi(2)).sum::<f64>() <= reach * reach
    }
}

#[derive(Default)]
pub(super) struct MobStore {
    pub entities: HashMap<i32, Mob>,
}

impl MobStore {
    pub(super) fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    pub(super) fn remove_viewer(&mut self, viewer: i32) {
        for m in self.entities.values_mut() {
            m.viewers.remove(&viewer);
        }
    }
}

/// `ClientboundSetEntityData` for `Wolf.DATA_ANGER_END_TIME` — entity
/// data index 22, `EntityDataSerializers.LONG` (id 2; `Wolf.java:98`,
/// declared after Entity 0-7, LivingEntity 8-14, Mob 15, AgeableMob
/// 16-17 and TamableAnimal 18-19; default -1L, `Wolf.java:223`). The
/// value is a VarLong (unsigned LEB128 of the two's-complement 64-bit
/// value; -1 is nine 0xFF bytes then 0x01), entry terminated by 255.
fn wolf_anger_end(id: i32, end: i64) -> Vec<u8> {
    let mut o = smolmc_protocol_777::login::Encoder::new(0x65);
    o.varint(id);
    o.byte(22);
    o.varint(2);
    let mut v = end as u64;
    loop {
        if v & !0x7f == 0 {
            o.byte(v as u8);
            break;
        }
        o.byte((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    o.byte(255);
    o.finish()
}

impl InstanceDir {
    /// `ServerPlayer.die` → `tellNeutralMobsThatIDied`
    /// (`ServerPlayer.java:1027-1029, 1056-1064`, gated by
    /// FORGIVE_DEAD_PLAYERS): neutral mobs within the victim's block
    /// position ±(32, 10, 32) that are angry at the victim stop being
    /// angry — `NeutralMob.playerDied` → `stopBeingAngry`
    /// (`NeutralMob.java:143-151, 160-165`): the anger target is cleared
    /// and the persistent anger end time set to -1, synced to the
    /// wolf's viewers as index 22. LIMIT: only wolf anger is tracked and
    /// synced; bee / iron-golem anger-end indices are not modelled.
    pub(super) fn forgive_dead_player(&mut self, dead: i32) {
        let Some(member) = self.members.get(&dead) else {
            return;
        };
        let pos = member.pending.lock().unwrap().latest.state.position;
        let bp = [
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        ];
        let mut angry: Vec<i32> = Vec::new();
        for (id, mob) in self.mobs.entities.iter() {
            if mob.kind == MobKind::Wolf
                && mob.anger_target.is_some_and(|(t, _)| t == dead)
                && (bp[0] - 32..bp[0] + 33).contains(&(mob.position[0].floor() as i32))
                && (bp[1] - 10..bp[1] + 11).contains(&(mob.position[1].floor() as i32))
                && (bp[2] - 32..bp[2] + 33).contains(&(mob.position[2].floor() as i32))
            {
                angry.push(*id);
            }
        }
        for id in angry {
            let Some(mob) = self.mobs.entities.get_mut(&id) else {
                continue;
            };
            mob.anger_target = None;
            let viewers = mob.viewers.clone();
            self.broadcast_mob(&viewers, vec![wolf_anger_end(id, -1)]);
        }
    }
    pub(super) fn sim_spawn_mob(
        &mut self,
        kind: MobKind,
        position: [f64; 3],
        equipment: Option<Item>,
        body: Option<Item>,
        now: Instant,
    ) -> Option<i32> {
        if self.mobs.entities.len() >= MAX_MOBS {
            return None;
        }
        let id = alloc_mob_id()?;
        let mut seed_bytes = [0u8; 8];
        let _ = openssl::rand::rand_bytes(&mut seed_bytes);
        let rng = u64::from_le_bytes(seed_bytes).max(1);
        let health = kind.max_health();
        let mob = Mob {
            kind,
            position,
            velocity: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            health,
            on_ground: false,
            equipment,
            body,
            head: None,
            ticks: 0,
            spell: None,
            spell_cd: [0; 3],
            ticks_frozen: 0,
            hazard_tick: 0,
            owner: None,
            tamed: false,
            sitting: false,
            owner_uuid: [0; 16],
            owner_hurt_target_seen: 0,
            named: false,
            ride_cooldown: 0,
            no_ai: false,
            no_gravity: false,
            uuid: None,
            beam_ticks: None,
            last_hurt_by: None,
            stand_invisible: false,
            stand_marker: false,
            stand_invulnerable: false,
            last_hit: -(1i64 << 40),
            hang_item: None,
            hang_fixed: false,
            hang_invulnerable: false,
            hang_facing: None,
            veh_damage: 0.0,
            veh_hurt_time: 0,
            veh_hurt_dir: 1,
            veh_invulnerable: false,
            veh_no_gravity: false,
            in_love: 0,
            baby: false,
            breed_cd: 0,
            breed_partner: None,
            breed_wait: 0,
            growth: 0,
            born: true,
            age_locked: false,
            lock_timer: 0,
            forced_timer: 0,
            cube_size: 0,
            coat: (kind == MobKind::Sheep).then(husbandry::SheepCoat::default),
            hurt_until: now,
            last_damage: 0.0,
            motion_sync: MotionSync {
                pose: EntitySnapshot {
                    position,
                    rotation: [0.0; 2],
                    on_ground: false,
                    crouching: false,
                    sprinting: false,
                },
                velocity: [0.0; 3],
                next: now + Duration::from_millis(150),
                impact: false,
                tracker: presence::MoveTracker::new(
                    EntitySnapshot {
                        position,
                        rotation: [0.0; 2],
                        on_ground: false,
                        crouching: false,
                        sprinting: false,
                    },
                    0.0,
                ),
                ticks: 0,
                synced_at: 0,
            },
            death_at: None,
            path: VecDeque::new(),
            repath_at: now,
            fire_ticks: 0,
            next_fire_damage: now,
            on_fire_flag: false,
            panic_until: None,
            bane_until: None,
            wander_dir: [0.0, 0.0],
            wander_until: now + Duration::from_secs(2),
            attack_cd_until: now,
            post_shot_cooldown: Duration::from_secs(
                if kind == MobKind::Skeleton && self.rules.difficulty() == 3 {
                    1
                } else {
                    2
                },
            ),
            chasing_since: None,
            aggressive: false,
            anger_target: None,
            anger_players_until: None,
            owner_hurt_seen: 0,
            last_hurt_by_player_at: None,
            stung_time: None,
            air: Some(300),
            moistness: None,
            sonic_boom_at: None,
            bow: kind.is_bow_archer().then(BowGoal::default),
            swell_ticks: 0,
            swelling: false,
            ignited: false,
            powered: false,
            in_water_ticks: 0,
            drowned_converting: false,
            conversion_time: 0,
            dropped_skulls: false,
            max_swell: 30,
            blast_radius: 3.0,
            viewers: HashSet::new(),
            passengers: Vec::new(),
            rng,
        };
        let spawn = mob.spawn_packets(id);
        self.mobs.entities.insert(id, mob);
        if kind == MobKind::EnderDragon {
            // `EnderDragon` constructor: the eight parts are constructed
            // right after the dragon, so they hold the consecutive ids
            // dragon+1..+8 (head, neck, body, tail×3, wing×2). They are
            // registered entities (`getEntity` resolves them) but their
            // `getAddEntityPacket` throws — never sent — and `NoAI` never
            // runs `tickPart`, so they stay at the origin. LIMIT: an AI
            // dragon's parts also stay at the origin.
            for _ in 0..8 {
                if let Some(pid) = alloc_mob_id() {
                    self.dragon_parts.insert(pid, id);
                }
            }
        }
        let mut viewers = self.mobs.entities[&id].viewers.clone();
        self.sync_mob_viewers(id, position, &mut viewers, &spawn, &[]);
        if let Some(m) = self.mobs.entities.get_mut(&id) {
            m.viewers = viewers;
        }
        Some(id)
    }

    fn sync_mob_viewers(
        &self,
        id: i32,
        pos: [f64; 3],
        viewers: &mut HashSet<i32>,
        spawn_packets: &[Vec<u8>],
        update_packets: &[Vec<u8>],
    ) {
        let cell_pos = mob_cell(pos);
        let mut candidates: Vec<i32> = self
            .subscribers
            .get(&cell_pos)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        candidates.extend(viewers.iter().copied());
        candidates.sort_unstable();
        candidates.dedup();
        let now = Instant::now();
        for viewer in candidates {
            let Some(member) = self.members.get(&viewer) else {
                viewers.remove(&viewer);
                continue;
            };
            let pose = member.pending.lock().unwrap().latest;
            let visible = pose.tracks_entity(pos, super::MOB_TRACKING_CHUNKS);
            let had = viewers.contains(&viewer);
            if visible && !had {
                viewers.insert(viewer);
                // `ServerEntity.addPairing:322-329` → `sendPairingData`:
                // AddEntity + metadata + equipment + SetPassengers (when
                // the entity has passengers) ride ONE live bundle packet;
                // the outbound encoder frames it as
                // `[delimiter, ..., delimiter]` (`BundlerInfo.
                // unbundlePacket:22-33`).
                let mut framed = vec![smolmc_protocol_777::play::bundle_delimiter()];
                framed.extend(spawn_packets.iter().cloned());
                if let Some(m) = self.mobs.entities.get(&id)
                    && !m.passengers.is_empty()
                {
                    framed.push(pvp::set_passengers(id, &m.passengers));
                }
                framed.push(smolmc_protocol_777::play::bundle_delimiter());
                self.critical(
                    viewer,
                    gameplay::Delivery::Packets {
                        entity: None,
                        packets: Arc::from(framed),
                        at: now,
                    },
                );
            } else if !visible && had {
                viewers.remove(&viewer);
                self.critical(
                    viewer,
                    gameplay::Delivery::packets(None, vec![presence::entity_remove(id)]),
                );
            } else if visible && !update_packets.is_empty() {
                self.critical(
                    viewer,
                    gameplay::Delivery::Packets {
                        entity: None,
                        packets: Arc::from(update_packets.to_vec()),
                        at: now,
                    },
                );
            }
        }
    }

    pub(super) fn mob_despawn(&self, id: i32, viewers: HashSet<i32>) {
        if viewers.is_empty() {
            return;
        }
        let pkt: Arc<[Vec<u8>]> = Arc::from([presence::entity_remove(id)]);
        let now = Instant::now();
        for viewer in viewers {
            if self.members.contains_key(&viewer) {
                self.critical(
                    viewer,
                    gameplay::Delivery::Packets {
                        entity: None,
                        packets: Arc::clone(&pkt),
                        at: now,
                    },
                );
            }
        }
    }

    pub(super) fn broadcast_mob(&self, viewers: &HashSet<i32>, packets: Vec<Vec<u8>>) {
        let pkt: Arc<[Vec<u8>]> = Arc::from(packets);
        let now = Instant::now();
        for &v in viewers {
            if self.members.contains_key(&v) {
                self.critical(
                    v,
                    gameplay::Delivery::Packets {
                        entity: None,
                        packets: Arc::clone(&pkt),
                        at: now,
                    },
                );
            }
        }
    }

    /// `EvokerFangs.dealDamageTo` target scan: every living mob whose AABB
    /// intersects `[min, max]`, excluding `skip` (the fangs' owner).
    pub(super) fn sim_mobs_in_box(
        &self,
        min: [f64; 3],
        max: [f64; 3],
        skip: Option<i32>,
    ) -> Vec<i32> {
        self.mobs
            .entities
            .iter()
            .filter(|(id, m)| Some(**id) != skip && m.death_at.is_none())
            .filter(|(_, m)| {
                let a = m.aabb();
                a.max[0] >= min[0]
                    && a.min[0] <= max[0]
                    && a.max[2] >= min[2]
                    && a.min[2] <= max[2]
                    && a.max[1] >= min[1]
                    && a.min[1] <= max[1]
            })
            .map(|(&id, _)| id)
            .collect()
    }

    pub(super) fn sim_find_mob_target(&self, shooter: i32, probe: [f64; 3]) -> Option<i32> {
        for (&id, mob) in &self.mobs.entities {
            if id == shooter || mob.death_at.is_some() {
                continue;
            }
            let aabb = mob.aabb();
            if probe[0] >= aabb.min[0] - 0.1
                && probe[0] <= aabb.max[0] + 0.1
                && probe[1] >= aabb.min[1] - 0.1
                && probe[1] <= aabb.max[1] + 0.1
                && probe[2] >= aabb.min[2] - 0.1
                && probe[2] <= aabb.max[2] + 0.1
            {
                return Some(id);
            }
        }
        None
    }

    /// `data/minecraft/loot_table/charged_creeper/root.json` → the victim's
    /// table: one head/skull per victim type, rolls 1, no conditions —
    /// zombie → zombie_head, creeper → creeper_head, skeleton →
    /// skeleton_skull, wither_skeleton → wither_skeleton_skull (piglin →
    /// piglin_head; LIMIT: no Piglin kind is modelled). The root has no
    /// other entries, and a player victim never reaches `killedEntity`
    /// (`ServerPlayer.die` overrides `LivingEntity.die`).
    fn charged_creeper_head(kind: MobKind) -> Option<Item> {
        let name = match kind {
            MobKind::Zombie => "minecraft:zombie_head",
            MobKind::Creeper => "minecraft:creeper_head",
            MobKind::Skeleton => "minecraft:skeleton_skull",
            MobKind::WitherSkeleton => "minecraft:wither_skeleton_skull",
            _ => return None,
        };
        Item::named(name, 1)
    }

    pub(super) fn mob_hurt(
        &mut self,
        id: i32,
        damage: f32,
        impulse: [f64; 3],
        now: Instant,
    ) -> bool {
        self.hurt_mob(id, damage, false, false, now, None, |mob, fresh| {
            let velocity = if fresh {
                std::array::from_fn(|i| mob.velocity[i] + impulse[i])
            } else {
                mob.velocity
            };
            (velocity, Vec::new())
        })
    }

    /// `hurtServer` on a mob victim with attribution (`/damage … by`, a
    /// hurting projectile): the causing entity becomes the kill credit and
    /// the fresh hit broadcasts its DamageEvent, then the same window,
    /// armor and knockback path as [`Self::mob_hurt`].
    pub(super) fn mob_hurt_attribution(
        &mut self,
        id: i32,
        damage: f32,
        impulse: [f64; 3],
        attribution: (i32, i32, i32),
        now: Instant,
    ) -> bool {
        self.hurt_mob(
            id,
            damage,
            true,
            false,
            now,
            Some(attribution),
            |mob, fresh| {
                let velocity = if fresh {
                    std::array::from_fn(|i| mob.velocity[i] + impulse[i])
                } else {
                    mob.velocity
                };
                (velocity, Vec::new())
            },
        )
    }

    /// `ArmorStand.brokenByAnything` (+ `brokenByPlayer`'s item when
    /// `drop_item`) + the kill: the break sound to nearby players, the
    /// optional BLOCK(oak_planks)×10 particles at `y + 2/3`, and
    /// `RemoveEntities`. LIMIT: equipment/death-loot drops (a summoned
    /// stand carries none).
    pub(super) fn break_stand(
        &mut self,
        id: i32,
        position: [f64; 3],
        viewers: HashSet<i32>,
        drop_item: bool,
        particles: bool,
        config: gameplay::ItemConfig,
    ) {
        if drop_item && let Some(reservation) = self.reserve_item(config) {
            self.item_spawn(
                pvp::Item::ArmorStand,
                position,
                [0.0; 3],
                std::time::Duration::from_secs(2),
                reservation,
            );
        }
        self.sim_sound_near(position, "minecraft:entity.armor_stand.break", 1.0);
        if particles {
            self.broadcast_mob(
                &viewers,
                vec![pvp::block_particles(
                    [position[0], position[1] + 2.0 / 3.0, position[2]],
                    15, // `oak_planks` default block state
                    10,
                )],
            );
        }
        self.mob_despawn(id, viewers);
    }

    /// `BlockAttachedEntity.hurtServer`'s kill + `dropItem`: the kind's
    /// break/untie sound, its drops (`fixed` frames drop nothing, a
    /// creative attacker — `hasInfiniteMaterials` — drops nothing), and
    /// `RemoveEntities`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn break_hanging(
        &mut self,
        id: i32,
        kind: MobKind,
        position: [f64; 3],
        viewers: HashSet<i32>,
        content: Option<Item>,
        fixed: bool,
        drops: bool,
        config: gameplay::ItemConfig,
    ) {
        let (sound, items): (&str, Vec<Item>) = if !drops || fixed {
            match kind {
                MobKind::ItemFrame => ("minecraft:entity.item_frame.break", vec![]),
                MobKind::GlowItemFrame => ("minecraft:entity.glow_item_frame.break", vec![]),
                MobKind::Painting => ("minecraft:entity.painting.break", vec![]),
                _ => ("minecraft:item.lead.untied", vec![]),
            }
        } else {
            match kind {
                MobKind::ItemFrame => (
                    "minecraft:entity.item_frame.break",
                    content.into_iter().chain([Item::ItemFrame]).collect(),
                ),
                MobKind::GlowItemFrame => (
                    "minecraft:entity.glow_item_frame.break",
                    content.into_iter().chain([Item::GlowItemFrame]).collect(),
                ),
                MobKind::Painting => ("minecraft:entity.painting.break", vec![Item::Painting]),
                // `LeashFenceKnotEntity.dropItem`: the untie sound only.
                _ => ("minecraft:item.lead.untied", vec![]),
            }
        };
        self.sim_sound_near(position, sound, 1.0);
        for item in items {
            if let Some(reservation) = self.reserve_item(config) {
                self.item_spawn(
                    item,
                    position,
                    [0.0; 3],
                    std::time::Duration::from_secs(2),
                    reservation,
                );
            }
        }
        self.mob_despawn(id, viewers);
    }

    /// One `ArmorStand` tick: `Entity.baseTick` (`% 20 == 0` → `on_fire`
    /// 4.0, then decrement), then `applyEffectsFromBlocks` (fire ignition
    /// to 160, then `in_fire` 0.15). Health updates coalesce into one
    /// broadcast per tick (`ServerEntity.sendChanges`). Marker stands have
    /// no physics and get no block effects. Returns false when broken.
    /// `AbstractBoat.tick` / `AbstractMinecart.tick`: `hurtTime` and
    /// `damage` each decay by 1 per tick while positive; the changed synched
    /// data goes to viewers (`ChunkMap.sendChanges` ran before this tick).
    /// Returns false when the vehicle was destroyed (never here — decay
    /// only breaks nothing; kept for symmetry with the other tick arms).
    fn tick_vehicle(&mut self, id: i32, mob: &mut Mob) -> bool {
        let sync = self.veh_pending.entry(id).or_default();
        sync.viewers = mob.viewers.clone();
        if mob.veh_hurt_time > 0 {
            mob.veh_hurt_time -= 1;
            sync.hurt = Some(mob.veh_hurt_time);
        }
        if mob.veh_damage > 0.0 {
            mob.veh_damage -= 1.0;
            sync.damage = Some(mob.veh_damage);
        }
        true
    }

    /// `Entity.addPassenger` through the interact path: the riding player's
    /// `ServerPlayer.setPassenger` sends `ClientboundSetPassengersPacket`
    /// to itself only (`ServerEntity.startRiding`).
    pub(super) fn mount_vehicle(&mut self, player: i32, vehicle: i32, now: Instant) -> bool {
        let Some(mob) = self.mobs.entities.get(&vehicle) else {
            return false;
        };
        if !mob.kind.is_vehicle() || mob.passengers.contains(&player) {
            return false;
        }
        let veh_pos = mob.position;
        let veh_height = mob.kind.dims().1;
        let mut vehicle_passengers: Vec<i32> = Vec::new();
        if let Some(m) = self.mobs.entities.get_mut(&vehicle) {
            m.passengers.push(player);
            vehicle_passengers = m.passengers.clone();
        }
        // The `SetPassengers` waits for the next tick's flush (a `/ride`
        // command's feedback precedes the packet).
        self.ride_sync_pending.push((player, vehicle));
        // `Entity.positionRider`: the rider sits at the vehicle position
        // plus one third of its height (boat `rideHeight`). LIMIT: a
        // one-time snap; vanilla re-positions every entity tick. Only the
        // position moves — `onGround` keeps the last reported value (a
        // standing rider stays grounded for attack classification).
        let seat = [veh_pos[0], veh_pos[1] + veh_height / 3.0, veh_pos[2]];
        if let Some(shared) = self.members.get(&player).and_then(|m| m.game.clone()) {
            let mut game = shared.lock().unwrap();
            game.vehicle = Some(vehicle);
            game.mounted_at = Some(now);
            // Mirror for the pairing pump (`sendPairingData:377-379`).
            game.vehicle_passengers = vehicle_passengers;
        }
        // `Entity.positionRider` replica sync: the riding entity's tracked
        // position becomes the vehicle seat (so rays/targeting hit the
        // seated entity). The gameplay physics State keeps its pre-mount
        // ground/motion — vanilla's `setPos` does not recompute onGround,
        // and `Player.tick` clears it only a full player tick into the ride.
        if let Some(m) = self.members.get(&player) {
            m.pending.lock().unwrap().latest.state.position = seat;
        }
        true
    }

    /// `Entity.stopRiding` → `ServerPlayer.removeVehicle`: every ejected
    /// rider receives `SetPassengers(vehicle, [])` and stops riding.
    pub(super) fn eject_passengers(&mut self, vehicle: i32) {
        // A queued mount packet for the dying hull must not follow the eject.
        self.ride_sync_pending.retain(|(_, v)| *v != vehicle);
        let Some(mob) = self.mobs.entities.get(&vehicle) else {
            return;
        };
        let passengers = mob.passengers.clone();
        let pkt = pvp::set_passengers(vehicle, &[]);
        for &p in &passengers {
            self.critical(p, gameplay::Delivery::packets(None, vec![pkt.clone()]));
            if let Some(shared) = self.members.get(&p).and_then(|m| m.game.clone()) {
                let mut game = shared.lock().unwrap();
                if game.vehicle == Some(vehicle) {
                    game.vehicle = None;
                    game.mounted_at = None;
                }
            }
        }
        if let Some(m) = self.mobs.entities.get_mut(&vehicle) {
            m.passengers.clear();
        }
    }

    /// The world tick's passenger phase (after the action phase): a riding
    /// player's `getKnownMovement` is the vehicle's delta movement
    /// (`ServerPlayer.getKnownMovement`).
    pub(super) fn tick_ride_state(&mut self) {
        let riders: Vec<(i32, i32)> = self
            .members
            .iter()
            .filter_map(|(&pid, m)| {
                let game = m.game.as_ref()?.lock().unwrap();
                (game.vehicle.is_some()).then_some((pid, game.vehicle?))
            })
            .collect();
        for (pid, veh) in riders {
            let vel = self
                .mobs
                .entities
                .get(&veh)
                .map(|m| m.velocity)
                .unwrap_or([0.0; 3]);
            if let Some(shared) = self.members.get(&pid).and_then(|m| m.game.clone()) {
                let mut game = shared.lock().unwrap();
                game.vehicle_motion = vel;
            }
        }
    }

    /// The world tick's action phase: `tickChildren` handles packets after
    /// the entity ticks, so a queued vehicle hit sees this tick's decayed
    /// values. Runs before [`InstanceDir::flush_vehicle_sync`].
    pub(super) fn process_pending_vehicle_hits(&mut self, now: Instant) {
        if self.pending_vehicle_hits.is_empty() {
            return;
        }
        let hits = std::mem::take(&mut self.pending_vehicle_hits);
        for hit in hits {
            if !hit.ready {
                continue;
            }
            let Some(shared) = self.members.get(&hit.attacker).and_then(|m| m.game.clone()) else {
                continue;
            };
            self.vehicle_attacked(hit.attacker, hit.target, hit.state, shared, now);
        }
    }

    /// The tick's `SetPassengers` flush: queued mounts go to their rider
    /// (a vanished hull or a since-ejected rider drops silently).
    pub(super) fn flush_ride_sync(&mut self) {
        if self.ride_sync_pending.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.ride_sync_pending);
        for (rider, veh) in pending {
            let still = self
                .mobs
                .entities
                .get(&veh)
                .is_some_and(|m| m.passengers.contains(&rider));
            if still {
                let pkt = pvp::set_passengers(veh, &[rider]);
                // `ServerLevel.sendChanges`: every player tracking the
                // vehicle learns of the new passenger, not just the rider.
                let mut recipients: Vec<i32> = self
                    .mobs
                    .entities
                    .get(&veh)
                    .map_or_else(Vec::new, |m| m.viewers.iter().copied().collect());
                if !recipients.contains(&rider) {
                    recipients.push(rider);
                }
                for pid in recipients {
                    self.critical(pid, gameplay::Delivery::packets(None, vec![pkt.clone()]));
                }
            }
        }
    }

    /// One `ChunkMap.sendChanges` pass: the tick's batched `VehicleEntity`
    /// data goes to its viewers once, merged across decay and hits.
    pub(super) fn flush_vehicle_sync(&mut self) {
        if self.veh_pending.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.veh_pending);
        for (target, sync) in pending {
            let mut pkts = Vec::new();
            if let Some(hurt) = sync.hurt {
                pkts.push(pvp::entity_data_int(target, 8, hurt));
            }
            if let Some(dir) = sync.dir {
                pkts.push(pvp::entity_data_int(target, 9, dir));
            }
            if let Some(damage) = sync.damage {
                pkts.push(pvp::metadata_float_at(target, 10, damage));
            }
            if let Some(velocity) = sync.velocity {
                pkts.push(velocity);
            }
            if !pkts.is_empty() {
                self.broadcast_mob(&sync.viewers, pkts);
            }
        }
    }

    fn tick_armor_stand(&mut self, id: i32, mob: &mut Mob, ctx: &WorldCtx) -> bool {
        if mob.stand_marker {
            return true;
        }
        let mut damaged = false;
        if mob.fire_ticks > 0 && mob.fire_ticks % 20 == 0 && mob.health > 0.5 {
            let health = mob.health - 4.0;
            if health <= 0.5 {
                self.break_stand(
                    id,
                    mob.position,
                    mob.viewers.clone(),
                    false,
                    false,
                    gameplay::ItemConfig::default(),
                );
                return false;
            }
            mob.health = health;
            damaged = true;
        }
        if mob.fire_ticks > 0 {
            mob.fire_ticks -= 1;
        }
        let p = mob.position;
        let cells = [
            [
                p[0].floor() as i32,
                p[1].floor() as i32,
                p[2].floor() as i32,
            ],
            [
                p[0].floor() as i32,
                (p[1] + 1.0).floor() as i32,
                p[2].floor() as i32,
            ],
        ];
        let in_fire = cells.iter().any(|b| {
            matches!(
                ctx.terrain.block(*b).block().name,
                "minecraft:fire" | "minecraft:soul_fire"
            )
        });
        if in_fire {
            // `BaseFireBlock.fireIgnite`: `igniteForSeconds(8)` = 160 ticks.
            mob.fire_ticks = mob.fire_ticks.max(160);
            if !mob.stand_invisible {
                // `hurtServer` B5 while on fire: `causeDamage(0.15)`.
                let health = mob.health - 0.15;
                if health <= 0.5 {
                    self.break_stand(
                        id,
                        mob.position,
                        mob.viewers.clone(),
                        false,
                        false,
                        gameplay::ItemConfig::default(),
                    );
                    return false;
                }
                mob.health = health;
                damaged = true;
            }
        }
        if damaged {
            // `sendChanges`: the post-tick health, once per tick.
            self.broadcast_mob(&mob.viewers, vec![pvp::metadata(id, mob.health)]);
        }
        true
    }

    /// `Wolf` is a `NeutralMob`; a landed hit records `lastHurtByMob`
    /// (`LivingEntity.hurtServer` → `resolveMobResponsibleForDamage`) and
    /// the target goals decide whom it hates:
    /// - `universal_anger` on + a player attacker: `HurtByTargetGoal.canUse`
    ///   returns false for a player (`HurtByTargetGoal.java`), and
    ///   `ResetUniversalAngerTargetGoal.start` runs
    ///   `forgetCurrentTargetAndRefreshUniversalAnger` — no persistent
    ///   target — plus `startPersistentAngerTimer`
    ///   (`TimeUtil.rangeOfSeconds(20, 39)` = 400..780 ticks; SmolMC pins
    ///   the mid-range 600). `NeutralMob.isAngryAtAllPlayers` then arms
    ///   the wolf's `NearestAttackableTargetGoal<Player>` (`isAngryAt`).
    /// - otherwise: `HurtByTargetGoal` (goal 3, `Wolf.java:142`) targets
    ///   the attacker and `aiStep`'s `updatePersistentAnger(level, true)`
    ///   (`Wolf.java:300-302`) arms the same 400..780-tick timer.
    ///
    /// `DATA_ANGER_END_TIME` (index 22) mirrors the timer to viewers.
    fn set_wolf_anger(&mut self, id: i32, attacker: i32, now: Instant) {
        let universal = self.members.contains_key(&attacker)
            && self.rules.bool(crate::gamerules::Rule::UniversalAnger);
        let game_time = self.current_game_time(now);
        if let Some(mob) = self.mobs.entities.get_mut(&id) {
            if universal {
                mob.anger_target = None;
                mob.anger_players_until = Some(now + Duration::from_secs(30));
            } else {
                // `updatePersistentAnger` keeps the wolf angry at the
                // persistent target only: the universal window ends.
                mob.anger_players_until = None;
                mob.anger_target = Some((attacker, now + Duration::from_secs(60)));
            }
            let viewers = mob.viewers.clone();
            self.broadcast_mob(&viewers, vec![wolf_anger_end(id, game_time + 600)]);
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// The evoker's spell target: the nearest valid target within
    /// FOLLOW_RANGE (12.0) — a player (from the collected targets) or an
    /// attackable mob (`NearestAttackableTargetGoal` villager/iron golem,
    /// Evoker.java:70-74). `None` when nothing is in range (the wololo
    /// gate).
    fn evoker_spell_target(
        &self,
        mob: &Mob,
        targets: &[(i32, [f64; 3], i32)],
    ) -> Option<(i32, [f64; 3])> {
        let mut best: Option<(f64, i32, [f64; 3])> = None;
        let mut consider = |d2: f64, id: i32, p: [f64; 3]| {
            if d2 <= 144.0 && best.is_none_or(|(b, _, _)| d2 < b) {
                best = Some((d2, id, p));
            }
        };
        for &(pid, tp, _) in targets {
            let d2 = (tp[0] - mob.position[0]).powi(2)
                + (tp[1] - mob.position[1]).powi(2)
                + (tp[2] - mob.position[2]).powi(2);
            consider(d2, pid, tp);
        }
        for (mid, m) in &self.mobs.entities {
            let attackable = m.kind == MobKind::IronGolem
                || matches!(m.kind, MobKind::Spec(s) if s.id == "villager");
            if !attackable || !m.is_alive() {
                continue;
            }
            let d2 = (m.position[0] - mob.position[0]).powi(2)
                + (m.position[1] - mob.position[1]).powi(2)
                + (m.position[2] - mob.position[2]).powi(2);
            consider(d2, *mid, m.position);
        }
        best.map(|(_, id, p)| (id, p))
    }

    /// A blue sheep within `bbox.inflate(16, 4, 16)` (wololo canUse :340):
    /// coat color 11 (blue), unshorn. The scene carries exactly one.
    fn evoker_blue_sheep(&self, mob: &Mob) -> Option<i32> {
        self.mobs.entities.iter().find_map(|(id, m)| {
            (m.kind == MobKind::Sheep
                && m.coat.as_ref().is_some_and(|c| c.color == 11 && !c.shorn)
                && (m.position[0] - mob.position[0]).abs() <= 16.0
                && (m.position[1] - mob.position[1]).abs() <= 4.0
                && (m.position[2] - mob.position[2]).abs() <= 16.0)
                .then_some(*id)
        })
    }

    /// Start a spell cast: broadcast the byte (index 17) + prepare sound
    /// at T_s and set the cast state (the parity-gated warmup law fires
    /// the cast at `fire_age`, the byte clears at `ct`).
    #[allow(clippy::too_many_arguments)]
    fn start_evoker_spell(
        &mut self,
        id: i32,
        mob: &mut Mob,
        spell_id: i8,
        ct: u32,
        fire_age: u32,
        goal: usize,
        sound: &str,
        sheep: Option<i32>,
    ) {
        let viewers = mob.viewers.clone();
        let pos = mob.position;
        self.broadcast_mob(
            &viewers,
            vec![byte_meta(id, 17, spell_id), pvp::sound(sound, pos, 0)],
        );
        // The re-cast gate arms at START: `nextAttackTickCount = T_s +
        // interval` (Evoker.java:235-237 / :181-183 / :384-386).
        let interval = [340u32, 100, 140][goal];
        mob.spell_cd[goal] = mob.ticks + interval;
        mob.spell = Some(SpellCast {
            id: spell_id,
            age: 0,
            fire_age,
            ct,
            goal,
            wololo_sheep: sheep,
        });
    }

    /// `EvokerAttackSpellGoal.performSpellCasting` (:240-268): the fang
    /// batch. CLOSE (`distanceToSqr < 9`): 5 fangs r=1.5 delay 0 + 8 fangs
    /// r=2.5 delay 3; LINE: 16 fangs reach 1.25·(i+1) delay i along the
    /// target bearing. Positions are not asserted (floor scan); the owner
    /// uuid rides the spawn for damage attribution.
    fn cast_evoker_fangs(&mut self, _id: i32, mob: &Mob, targets: &[(i32, [f64; 3], i32)]) {
        let Some((_, tp)) = self.evoker_spell_target(mob, targets) else {
            return;
        };
        let dx = tp[0] - mob.position[0];
        let dy = tp[1] - mob.position[1];
        let dz = tp[2] - mob.position[2];
        let d2 = dx * dx + dy * dy + dz * dz;
        let theta0 = f64::from((dz as f32).atan2(dx as f32));
        let owner = mob.uuid;
        let base = mob.position;
        let now = Instant::now();
        if d2 < 9.0 {
            for i in 0..5 {
                let a = theta0 + f64::from(i) * std::f64::consts::PI * 0.4;
                self.sim_spawn_fangs(
                    [base[0] + 1.5 * a.cos(), base[1], base[2] + 1.5 * a.sin()],
                    0,
                    owner,
                    now,
                );
            }
            for i in 0..8 {
                let a = theta0 + f64::from(i) * std::f64::consts::TAU / 8.0 + 1.2566371;
                self.sim_spawn_fangs(
                    [base[0] + 2.5 * a.cos(), base[1], base[2] + 2.5 * a.sin()],
                    3,
                    owner,
                    now,
                );
            }
        } else {
            for i in 0..16 {
                let reach = 1.25 * f64::from(i + 1);
                self.sim_spawn_fangs(
                    [
                        base[0] + reach * theta0.cos(),
                        base[1],
                        base[2] + reach * theta0.sin(),
                    ],
                    i,
                    owner,
                    now,
                );
            }
        }
    }

    /// `EvokerSummonSpellGoal.performSpellCasting` (:186-209): 3 vexes at
    /// `blockPosition().offset(-2+rand(5), 1, -2+rand(5))`. LIMIT: the
    /// owner/limited-life/charge contract (EV7) is deferred — the batch +
    /// AddEntity rows carry the summon serialization here; the offsets are
    /// a deterministic spread inside the spawn box.
    fn cast_evoker_vexes(&mut self, mob: &Mob) {
        let base = mob.position;
        let Some(vex) = MobKind::from_name("vex") else {
            return;
        };
        let now = Instant::now();
        for i in 0..3 {
            let ox = -2.0 + f64::from(i);
            let oz = -2.0 + f64::from((i + 1) % 5);
            self.sim_spawn_mob(
                vex,
                [base[0] + ox, base[1] + 1.0, base[2] + oz],
                None,
                None,
                now,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn mob_melee(
        &mut self,
        id: i32,
        attacker: i32,
        source: EntitySnapshot,
        damage: f32,
        damage_type: i32,
        kind: gameplay::AttackKind,
        extra_knockback: f32,
        // `#minecraft:smelts_loot` (fire_aspect) on the attacker's main
        // hand: forwarded to [`Self::hurt_mob`]'s `furnace_smelt` branch.
        smelt_loot: bool,
    ) -> bool {
        let now = Instant::now();
        // `Player.attack`: `oldLivingEntityHealth` for the damage indicator,
        // and `resolvePlayerResponsibleForDamage`'s 100-tick player memory
        // that gates `dropExperience` — `hurtServer`'s early gates
        // (`isDeadOrDying`, the hurt-cooldown window) precede the resolve,
        // so the memory is recorded only for a hit that will be processed.
        let health_before = self.mobs.entities.get(&id).map(|m| m.health);
        let will_process = self
            .mobs
            .entities
            .get(&id)
            .is_some_and(|m| m.accepts_damage(damage, now));
        if will_process && let Some(mob) = self.mobs.entities.get_mut(&id) {
            mob.last_hurt_by_player_at = Some(now);
        }
        let hurt = self.hurt_mob(id, damage, true, smelt_loot, now, None, |mob, fresh| {
            let mut velocity = mob.velocity;
            if fresh {
                velocity = gameplay::directed_knockback(
                    velocity,
                    [
                        mob.position[0] - source.position[0],
                        mob.position[2] - source.position[2],
                    ],
                    mob.on_ground,
                    f64::from(0.4_f32),
                );
            }
            // `causeExtraKnockback`: Knockback enchantment and sprint.
            if extra_knockback > 0. {
                velocity = gameplay::directed_knockback(
                    velocity,
                    gameplay::yaw_axes(source.rotation[0]),
                    mob.on_ground,
                    f64::from(extra_knockback),
                );
            }
            let mut effects = Vec::new();
            if fresh {
                effects.push(pvp::damage(id, attacker, damage_type));
            }
            if kind == gameplay::AttackKind::Critical {
                effects.push(pvp::critical(id));
            }
            (velocity, effects)
        });
        if hurt
            && self
                .mobs
                .entities
                .get(&id)
                .is_some_and(|m| m.kind == MobKind::IronGolem)
        {
            // `HurtByTargetGoal`: a punched iron golem turns on its
            // attacker (it ignores an unprovoked player otherwise).
            if let Some(mob) = self.mobs.entities.get_mut(&id) {
                mob.anger_target = Some((attacker, now + Duration::from_secs(60)));
            }
        }
        // `Wolf` is a `NeutralMob`: the anger split lives in
        // [`Self::set_wolf_anger`] (universal_anger rule + player memory).
        if hurt
            && self
                .mobs
                .entities
                .get(&id)
                .is_some_and(|m| m.kind == MobKind::Wolf)
        {
            self.set_wolf_anger(id, attacker, now);
        }
        // `Player.damageStatsAndHearts` (`Player.java:1038-1049`): the
        // health actually lost (`oldLivingEntityHealth - getHealth()`) —
        // a 10.5 crit on an 8-health sheep loses 8 — over 2.0 spawns
        // `damage_indicator` with count `(int)(lost * 0.5)` at
        // `entity.getY(0.5)` = pos + bbHeight/2, spread (0.1, 0, 0.1),
        // speed 0.2 (`ServerLevel.sendParticles` broadcast; SmolMC routes
        // it to the attacker's trackers, LIMIT: all chunk trackers).
        if let (Some(before), true) = (health_before, hurt) {
            let after = self.mobs.entities.get(&id).map_or(0.0, |m| m.health);
            let actual = before - after;
            if actual > 2.0
                && let Some(mob) = self.mobs.entities.get(&id)
            {
                let pos = [
                    mob.position[0],
                    mob.position[1] + mob.kind.dims().1 * 0.5,
                    mob.position[2],
                ];
                self.critical(
                    attacker,
                    gameplay::Delivery::packets(
                        None,
                        vec![pvp::particles(
                            14,
                            pos,
                            [0.1, 0., 0.1],
                            0.2,
                            (actual * 0.5) as i32,
                        )],
                    ),
                );
            }
        }
        hurt
    }

    /// `Entity.igniteForTicks` from Fire Aspect.
    pub(super) fn ignite_mob(&mut self, id: i32, ticks: i32, now: Instant) {
        if let Some(mob) = self.mobs.entities.get_mut(&id)
            && mob.death_at.is_none()
            && mob.fire_ticks < ticks
        {
            if mob.fire_ticks == 0 {
                mob.next_fire_damage = now + Duration::from_secs(1);
            }
            mob.fire_ticks = ticks;
        }
    }

    /// `ApplyMobEffect.apply` from Bane of Arthropods' `post_attack`
    /// (`EnchantmentHelper.doPostAttackEffects` after a direct landed hit):
    /// slowness amplifier 3 on the arthropod victim. Vanilla duration is
    /// `round(randomBetween(1.5, linear(1.5, 0.5)) * 20)` ticks — level I
    /// exactly 30, level L within [30, 30 + 10 (L − 1)]; SmolMC pins the
    /// deterministic upper bound `30 + 10 * (level − 1)` ticks (50 ms of
    /// virtual time each). The add goes out immediately
    /// (`ServerEntity.sendDirtyEntityData` on the dirty movement_speed);
    /// [`Self::sim_tick_mobs`] broadcasts the removal at expiry, exactly
    /// `duration` ticks later. A re-application replaces the expiry.
    pub(super) fn apply_bane_slowness(&mut self, id: i32, level: u8, now: Instant) {
        if level == 0 {
            return;
        }
        let Some(mob) = self.mobs.entities.get_mut(&id) else {
            return;
        };
        if !mob.kind.is_arthropod() || mob.death_at.is_some() {
            return;
        }
        let ticks = 30 + 10 * u64::from(level.saturating_sub(1));
        mob.bane_until = Some(now + Duration::from_millis(50 * ticks));
        let base = mob.kind.bane_speed_base().unwrap_or(0.1);
        let viewers = mob.viewers.clone();
        self.broadcast_mob(&viewers, vec![bane_attributes(id, base, true)]);
    }

    /// `armor`: the hit goes through `getDamageAfterArmorAbsorb` (melee).
    /// `/kill @e[type=<mob>]`: `Entity.kill` → `hurtServer(genericKill,
    /// Float.MAX_VALUE)` with no knockback. Returns how many died.
    pub(super) fn kill_mobs_of_kind(&mut self, kind: MobKind, now: Instant) -> usize {
        let ids: Vec<i32> = self
            .mobs
            .entities
            .iter()
            .filter(|(_, m)| m.kind == kind)
            .map(|(&id, _)| id)
            .collect();
        let mut killed = 0;
        for id in ids {
            if self.hurt_mob(id, f32::MAX, false, false, now, None, |_, _| {
                ([0.0; 3], Vec::new())
            }) {
                killed += 1;
            }
        }
        killed
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn hurt_mob(
        &mut self,
        id: i32,
        damage: f32,
        armor: bool,
        // `loot_table/entities/*.json` `furnace_smelt` second branch:
        // the direct attacker's main hand holds `#minecraft:smelts_loot`
        // (= fire_aspect), smelting the drop even when the victim is not
        // on fire at death (the kill happens before the ignite).
        smelt_loot: bool,
        now: Instant,
        attribution: Option<(i32, i32, i32)>,
        impact: impl FnOnce(&Mob, bool) -> ([f64; 3], Vec<Vec<u8>>),
    ) -> bool {
        if let Some(mob) = self.mobs.entities.get(&id)
            && mob.kind == MobKind::ArmorStand
        {
            // `ArmorStand.hurtServer` B2/B4: `generic_kill` (the `/kill`
            // type) and explosions break the stand without its item.
            // LIMIT: generic sources vanilla would reject (B7) also break.
            if let Some(mob) = self.mobs.entities.remove(&id) {
                self.break_stand(
                    id,
                    mob.position,
                    mob.viewers,
                    false,
                    false,
                    gameplay::ItemConfig::default(),
                );
            }
            return true;
        }
        if let Some(mob) = self.mobs.entities.get(&id)
            && mob.kind.is_hanging()
        {
            // Explosion/`/kill` reach a frame through `super.hurtServer`:
            // kill + the full `dropItem`. LIMIT: default item config.
            let (kind, position, viewers, content, fixed) = (
                mob.kind,
                mob.position,
                mob.viewers.clone(),
                mob.hang_item,
                mob.hang_fixed,
            );
            self.mobs.entities.remove(&id);
            self.break_hanging(
                id,
                kind,
                position,
                viewers,
                content,
                fixed,
                true,
                gameplay::ItemConfig::default(),
            );
            return true;
        }
        // `createWitherRose` reads the kill credit after the mutable
        // borrow starts, so snapshot the killer's kind here: the causing
        // entity of an attributed hit is the credit (`resolveMobResponsible
        // ForDamage`). LIMIT: an unexpired credit from an earlier hit is
        // not merged — the killing blow's causing entity decides.
        let killer_wither = attribution.is_some_and(|(_, causing, _)| {
            causing != 0
                && self
                    .mobs
                    .entities
                    .get(&causing)
                    .is_some_and(|k| k.kind == MobKind::WitherBoss)
        });
        // `Creeper.killedEntity` gate, snapshotted before the mutable
        // borrow (same pattern as `killer_wither`): the killing blow's
        // causing entity is a powered creeper that has not dropped its
        // skull yet. `LivingEntity.die` → `killedEntity` runs for every
        // victim of the blast — the exploding creeper is still in the
        // store (`Creeper.explodeCreeper` discards after `level.explode`).
        let charged_killer =
            attribution.is_some_and(|(_, causing, _)| {
                causing != 0
                    && self.mobs.entities.get(&causing).is_some_and(|k| {
                        k.kind == MobKind::Creeper && k.powered && !k.dropped_skulls
                    })
            });
        let Some(mob) = self.mobs.entities.get_mut(&id) else {
            return false;
        };
        if !mob.accepts_damage(damage, now) {
            return false;
        }
        let fresh = now >= mob.hurt_until;
        let actual_damage = if fresh {
            damage
        } else {
            damage - mob.last_damage
        };
        // `Entity.hurt`: the armor reduction is skipped for damage types
        // in `#minecraft:bypasses_armor` (`generic`, `magic`, ...). The
        // attribution tuple carries the type; the non-attributed callers
        // keep the plain `armor` gate. Body-slot armor (horse/nautilus
        // armor) contributes its registry armor/toughness on top of the
        // kind's natural armor.
        let bypass_armor = attribution.is_some_and(|(dtype, _, _)| {
            crate::damage::info(dtype).is_some_and(|i| i.is(crate::damage::TAG_BYPASSES_ARMOR))
        });
        let (body_armor, body_toughness) = mob
            .body
            .and_then(|b| b.info())
            .map_or((0.0f32, 0.0f32), |i| (i.armor, i.toughness));
        let natural_armor = mob.kind.armor() + body_armor;
        let actual_damage = if armor && !bypass_armor && natural_armor > 0. {
            crate::inventory::after_armor(actual_damage, natural_armor, body_toughness)
        } else {
            actual_damage
        };
        // `Witch.getDamageAfterMagicAbsorb`: a witch takes 15% of the
        // (post-armor) amount from `#witch_resistant_to` types (magic,
        // indirect_magic, sonic_boom, thorns).
        let mut actual_damage = if mob.kind == MobKind::Witch
            && attribution.is_some_and(|(dtype, _, _)| {
                crate::damage::info(dtype)
                    .is_some_and(|i| i.is(crate::damage::TAG_WITCH_RESISTANT_TO))
            }) {
            actual_damage * 0.15
        } else {
            actual_damage
        };
        // `Wolf.hurtServer` + wolf armor: a wolf wearing body armor takes
        // no damage from types outside `#minecraft:bypasses_wolf_armor`;
        // the armor absorbs the whole hit and is worn by `ceil(damage)`
        // durability (re-sent as SetEquipment slot 6).
        let mut wolf_wear: Option<Item> = None;
        if mob.kind == MobKind::Wolf
            && let Some(armor) = mob.body
            && !attribution.is_some_and(|(dtype, _, _)| {
                crate::damage::info(dtype)
                    .is_some_and(|i| i.is(crate::damage::TAG_BYPASSES_WOLF_ARMOR))
            })
        {
            actual_damage = 0.0;
            let worn = armor.damage().saturating_add(damage.ceil() as u16);
            if let Some(stack) = Item::new(armor.id(), armor.count(), worn) {
                wolf_wear = Some(stack);
                mob.body = Some(stack);
            }
        }
        let (velocity, mut packets) = impact(mob, fresh);
        if let Some((dtype, causing, direct)) = attribution {
            // `LivingEntity.hurtServer`: `resolveMobResponsibleForDamage`
            // records the causing entity as the kill credit (any living
            // source that is not `NO_ANGER`), and `broadcastDamageEvent`
            // goes out for the full (fresh) hit only — a difference-only
            // hit inside the window sends none.
            if causing != 0 {
                mob.last_hurt_by = Some(causing);
                // `resolvePlayerResponsibleForDamage`: a player cause
                // arms the 100-tick memory `dropExperience` reads.
                if self.members.contains_key(&causing) {
                    mob.last_hurt_by_player_at = Some(now);
                }
            }
            if fresh {
                packets.insert(
                    0,
                    pvp::damage_event(
                        id,
                        dtype,
                        (causing != 0).then_some(causing),
                        (direct != 0).then_some(direct),
                        None,
                    ),
                );
            }
        }
        if fresh {
            mob.hurt_until = now + Duration::from_millis(500);
            if packets.is_empty() {
                packets.push(pvp::hurt(id, 0.0));
            }
        }
        mob.last_damage = damage;
        let health_before = mob.health;
        mob.health = (mob.health - actual_damage).max(0.0);
        let health_changed = mob.health != health_before;
        // `Animal.actuallyHurt` (`Animal.java:94-97`): taking damage
        // cancels breeding love (`resetLove`).
        mob.in_love = 0;
        // `LivingEntity.actuallyHurt`'s `gameEvent(GameEvent.ENTITY_DAMAGE)`:
        // a mob has no absorption pool, so the applied damage is the final
        // one (a fully absorbed wolf-armor hit is 0 and emits none); a
        // non-zero hit vibrates at the mob's position.
        if actual_damage > 0. {
            self.vibration.emit(mob.position, now);
        }
        if mob.velocity != velocity {
            mob.velocity = velocity;
            mob.motion_sync.impact = true;
            mob.motion_sync.velocity = velocity;
            packets.push(pvp::velocity(id, velocity));
        }
        mob.panic_until = Some(now + Duration::from_secs(3));
        mob.wander_until = now;
        mob.repath_at = now;
        mob.path.clear();
        let pos = mob.position;
        let prefix = mob.kind.sound_prefix();
        let hostile = mob.kind.is_hostile();
        let viewers = mob.viewers.clone();
        // `Entity.handleUpdatePacket`: health metadata is sent only when
        // it changed — an absorbed hit (wolf armor) leaves it untouched.
        if health_changed {
            packets.push(pvp::metadata(id, mob.health));
        }
        if let Some(stack) = wolf_wear {
            packets.push(pvp::equipment_slot(id, 6, stack));
        }
        if mob.health <= 0.0 {
            mob.death_at = Some(now + Duration::from_secs(1));
            // `LivingEntity.die` → `Creeper.killedEntity` (before
            // `dropAllDeathLoot`): a powered creeper's blast drops the
            // victim's `charged_creeper` head. The victim's kind picks the
            // root.json alternative; each table is one item, no conditions
            // (zombie.json: one zombie_head). The flag itself is set only
            // when the head spawns — the vanilla consumer — one per creeper.
            let head = if charged_killer {
                Self::charged_creeper_head(mob.kind)
            } else {
                None
            };
            // `LivingEntity.dropAllDeathLoot`: the loot table only when
            // `shouldDropLoot` (`mob_drops`).
            let mut drops = Vec::new();
            if self.rules.bool(crate::gamerules::Rule::MobDrops) {
                // `loot_table/entities/{pig,cow,sheep}.json` `furnace_smelt`:
                // any_of(victim `is_on_fire`, direct_attacker main hand in
                // `#minecraft:smelts_loot` = fire_aspect). The killing blow
                // lands before the Fire Aspect ignite (`itemAttackInteraction`
                // runs after `hurtOrSimulate`), so a one-hit kill needs the
                // enchantment branch.
                drops = mob
                    .kind
                    .drops(mob.next_random(), mob.on_fire_flag || smelt_loot);
                if let Some(wool) = mob.coat.as_ref().and_then(husbandry::SheepCoat::wool) {
                    drops.push(wool);
                }
            }
            // `Entity.drop` toss draws (`ItemEntity.java:70-75`): one
            // `(U[-0.1,0.1), U[-0.1,0.1))` pair per stack, drawn here so
            // the `mob` borrow ends before the `self` item-spawn calls.
            let toss: Vec<(f64, f64)> = drops
                .iter()
                .map(|_| {
                    (
                        (f64::from(mob.next_random()) / u32::MAX as f64 - 0.5) * 0.2,
                        (f64::from(mob.next_random()) / u32::MAX as f64 - 0.5) * 0.2,
                    )
                })
                .collect();
            // `LivingEntity.dropExperience` (`LivingEntity.java:1663-1668`):
            // a player kill credit within the 100-tick
            // `lastHurtByPlayerMemoryTime` window + `mob_drops` +
            // `shouldDropExperience()` (adults; summoned animals are
            // adults) → `ExperienceOrb.award(level, position,
            // getExperienceReward)`. The animal family's base reward is
            // `1 + random.nextInt(3)` (`Animal.java:137`), which
            // `ExperienceOrb.getExperienceValue` keeps as one orb
            // (`< 3` → 1, `< 7` → 3 — one AddEntity either way).
            // LIMIT: the orb is a visible AddEntity at the victim —
            // value metadata, pickup, merging and the mending redirect
            // (`processMobExperience`) are the entities.rs orb lane.
            let orb_due = mob.kind.animal_experience()
                && self.rules.bool(crate::gamerules::Rule::MobDrops)
                && mob
                    .last_hurt_by_player_at
                    .is_some_and(|at| at.elapsed() < Duration::from_secs(5));
            // `LivingEntity.createWitherRose(getKillCredit())`: a
            // `WitherBoss` killer plants a wither rose at the victim's
            // block when `mob_griefing` allows it and the substrate
            // supports it (`WitherRoseBlock.mayPlaceOn`), else drops the
            // rose as an item entity at the victim.
            if killer_wither
                && let Some(ctx) = self.world_ctx()
                && let Some(rose) = Material::parse("minecraft:wither_rose", None)
            {
                let vpos = pos.map(|c| c.floor() as i32);
                if self.rules.bool(crate::gamerules::Rule::MobGriefing)
                    && ctx.terrain.block(vpos).air()
                    && rose_supports(ctx.terrain.block([vpos[0], vpos[1] - 1, vpos[2]]))
                {
                    packets.push(pvp::block_update(vpos, rose.state()));
                } else if let Some(res) = self.reserve_item(ctx.item_config) {
                    self.item_spawn(
                        super::items::explosion_loot(rose),
                        [
                            vpos[0] as f64 + 0.5,
                            vpos[1] as f64 + 0.5,
                            vpos[2] as f64 + 0.5,
                        ],
                        [0.0, 0.2, 0.0],
                        Duration::from_millis(250),
                        res,
                    );
                }
            }
            // `LivingEntity.dropExperience` (`LivingEntity.java:1663-1668`):
            // a player kill credit within the 100-tick
            // `lastHurtByPlayerMemoryTime` window + `mob_drops` +
            // `shouldDropExperience()` (adults; summoned animals are
            // adults) → `ExperienceOrb.award(level, position,
            // getExperienceReward)`. The animal family's base reward is
            // `1 + random.nextInt(3)` (`Animal.java:137`), which
            // `ExperienceOrb.getExperienceValue` keeps as one orb
            // (`< 3` → 1, `< 7` → 3 — one AddEntity either way).
            // LIMIT: the orb is a visible AddEntity at the victim —
            // value metadata, pickup, merging and the mending redirect
            // (`processMobExperience`) are the entities.rs orb lane.
            packets.push(pvp::death(id));
            self.broadcast_mob(&viewers, packets);
            self.sim_mob_sound(
                pos,
                &format!("minecraft:entity.{prefix}.death"),
                hostile,
                1.0,
            );
            if let Some(ctx) = self.world_ctx() {
                // `killedEntity`'s consumer: `victim.spawnAtLocation(level,
                // head)` — at the victim, like the other death drops; the
                // flag sets with the spawn (vanilla sets `droppedSkulls`
                // inside the consumer, so a failed reservation drops
                // nothing and keeps the head available).
                if let Some(head) = head
                    && self.rules.bool(crate::gamerules::Rule::MobDrops)
                    && let Some(res) = self.reserve_item(ctx.item_config)
                {
                    if let Some((_, causing, _)) = attribution
                        && let Some(killer) = self.mobs.entities.get_mut(&causing)
                    {
                        killer.dropped_skulls = true;
                    }
                    self.item_spawn(
                        head,
                        [pos[0], pos[1] + 0.5, pos[2]],
                        [0.0, 0.2, 0.0],
                        Duration::from_millis(250),
                        res,
                    );
                }
                for (stack, (rx, rz)) in drops.into_iter().zip(toss) {
                    if let Some(res) = self.reserve_item(ctx.item_config) {
                        // `LivingEntity.dropFromLootTable` 1695-1698 passes
                        // offset 0 and `Entity.drop` uses the `ItemEntity`
                        // 5-arg constructor (`ItemEntity.java:70-75`):
                        // motion `(U[-0.1,0.1), 0.2, U[-0.1,0.1))` and
                        // `setDefaultPickUpDelay()` = 10 ticks.
                        self.item_spawn(stack, pos, [rx, 0.2, rz], Duration::from_millis(500), res);
                    }
                }
            }
            if orb_due && let Some(orb) = alloc_mob_id() {
                self.broadcast_mob(
                    &viewers,
                    vec![pvp::spawn_entity(
                        orb,
                        ENTITY_EXPERIENCE_ORB,
                        [pos[0], pos[1] + 0.5, pos[2]],
                        [0.0, 0.2, 0.0],
                        0,
                        0,
                        0,
                    )],
                );
            }
        } else {
            self.broadcast_mob(&viewers, packets);
            if fresh {
                self.sim_mob_sound(
                    pos,
                    &format!("minecraft:entity.{prefix}.hurt"),
                    hostile,
                    1.0,
                );
            }
        }
        // `Wolf` + an attributed living cause (the `/damage … by` command
        // path, a hurting projectile, a sweep): the same anger split as
        // the melee path ([`Self::set_wolf_anger`]). `hurtServer`'s
        // `resolveMobResponsibleForDamage` ran for this hit.
        if let Some((_, causing, _)) = attribution
            && causing != 0
            && self
                .mobs
                .entities
                .get(&id)
                .is_some_and(|m| m.kind == MobKind::Wolf)
        {
            self.set_wolf_anger(id, causing, now);
        }
        true
    }

    /// `Player.hurtServer` → `ServerPlayer.removeEntitiesOnShoulder`,
    /// queued by [`crate::gameplay::State::hurt_phase`] and drained with
    /// the world tick: `timeEntitySatOnShoulder + 20 < gameTime` respawns
    /// the shoulder entity at the player (`respawnEntityOnShoulder` →
    /// `AddEntity`, `EntitySpawnReason.LOAD`, `setOwner`); inside the
    /// window the parrot stays on the shoulder.
    pub(super) fn sim_tick_shoulders(&mut self, now: Instant) {
        let ids: Vec<i32> = self.members.keys().copied().collect();
        for pid in ids {
            let Some(member) = self.members.get(&pid) else {
                continue;
            };
            let Some(shared) = member.game.clone() else {
                continue;
            };
            let owner_pos = member.pending.lock().unwrap().latest.state.position;
            let expired = {
                let mut game = shared.lock().unwrap();
                if !game.shoulder_drop_pending {
                    continue;
                }
                game.shoulder_drop_pending = false;
                game.shoulder
                    .is_some_and(|sh| sh.sat_tick + 20 < game.tick(now))
            };
            if !expired {
                // `removeEntitiesOnShoulder`'s guard fails: the parrot
                // keeps the shoulder (no `AddEntity`, no clear).
                continue;
            }
            let taken = {
                let mut game = shared.lock().unwrap();
                game.shoulder.take()
            };
            let Some(sh) = taken else {
                continue;
            };
            // The sitting entity left the world when it sat; the respawn is
            // a fresh `AddEntity` at the player's position.
            if let Some(new_id) = self.sim_spawn_mob(sh.kind, owner_pos, None, None, now)
                && let Some(m) = self.mobs.entities.get_mut(&new_id)
            {
                // `respawnEntityOnShoulder`: `tamed.setOwner(this)`.
                m.owner = Some(pid);
            }
        }
    }

    /// `/tp @e[type=<mob>,limit=1] <player>` (`TeleportCommand` →
    /// `Entity.teleportTo`): the entity moves to the destination and the
    /// chunk trackers resync — trackers that no longer see it receive
    /// `RemoveEntities`, new ones `AddEntity` (`sync_mob_viewers`).
    /// LIMIT: no passengers, look or dimension handling; the motion reset
    /// follows `TeleportTransition(..., Vec3.ZERO, ...)`.
    pub(super) fn sim_teleport_mob(&mut self, kind: MobKind, from: [f64; 3], dest: i32) -> bool {
        let d2 = |p: [f64; 3]| (0..3).map(|i| (p[i] - from[i]).powi(2)).sum::<f64>();
        let Some((&id, _)) = self
            .mobs
            .entities
            .iter()
            .filter(|(_, m)| m.kind == kind)
            .min_by(|(_, a), (_, b)| d2(a.position).total_cmp(&d2(b.position)))
        else {
            return false;
        };
        let Some(member) = self.members.get(&dest) else {
            return false;
        };
        let pos = member.pending.lock().unwrap().latest.state.position;
        let Some(mut mob) = self.mobs.entities.remove(&id) else {
            return false;
        };
        mob.position = pos;
        mob.velocity = [0.0; 3];
        mob.motion_sync.tracker = presence::MoveTracker::new(
            EntitySnapshot {
                position: pos,
                rotation: [0.0; 2],
                on_ground: false,
                crouching: false,
                sprinting: false,
            },
            0.0,
        );
        let mut viewers = std::mem::take(&mut mob.viewers);
        let spawn = mob.spawn_packets(id);
        self.sync_mob_viewers(id, pos, &mut viewers, &spawn, &[]);
        mob.viewers = viewers;
        self.mobs.entities.insert(id, mob);
        true
    }

    /// `Enderman.hurtServer` (:384-386) -> `repeatedlyTryToTeleport`
    /// (:310-319) -> `teleport()` (:252-262): a projectile hit on a
    /// non-passenger enderman teleports it to a random xz +/-32 (y
    /// unchanged here) and deals NO damage. LIMIT: `randomTeleport`'s
    /// safe-position search and the `ENDERMAN_DOES_NOT_TELEPORT_TO`
    /// block tag are unmodelled.
    pub(super) fn enderman_dodge_teleport(&mut self, id: i32) {
        let Some(mut mob) = self.mobs.entities.remove(&id) else {
            return;
        };
        let dx = (mob.random_fraction() - 0.5) * 64.0;
        let dz = (mob.random_fraction() - 0.5) * 64.0;
        let pos = [mob.position[0] + dx, mob.position[1], mob.position[2] + dz];
        mob.position = pos;
        mob.velocity = [0.0; 3];
        mob.motion_sync.tracker = presence::MoveTracker::new(
            EntitySnapshot {
                position: pos,
                rotation: [0.0; 2],
                on_ground: false,
                crouching: false,
                sprinting: false,
            },
            0.0,
        );
        let mut viewers = std::mem::take(&mut mob.viewers);
        let spawn = mob.spawn_packets(id);
        self.sync_mob_viewers(id, pos, &mut viewers, &spawn, &[]);
        mob.viewers = viewers;
        self.mobs.entities.insert(id, mob);
    }

    /// `AnimalMakeLove` steering + `Animal.spawnChildFromBreeding`:
    /// steers a paired adult toward its partner; when closer than 3.0
    /// (`AnimalMakeLove.tick` `closerThan(partner, 3.0)`) and the
    /// `60 + random(50)`-tick pair timer elapsed, spawns the baby at THIS
    /// parent's feet (`spawnChildFromBreeding` `snapTo(this.getX(), ...)`)
    /// and finalizes (`finalizeSpawnChildFromBreeding`: both parents
    /// `setAge(6000)` + `resetLove`, entity event 18 on this parent, and
    /// — under `mob_drops` — one `ExperienceOrb` of `random.nextInt(7) + 1`
    /// at this parent's position). LIMIT: vanilla stops the behavior once
    /// past its deadline; this keeps the pair and waits for range.
    fn sim_breed_step(
        &mut self,
        id: i32,
        mob: &mut Mob,
        pos_by_id: &HashMap<i32, [f64; 3]>,
        now: Instant,
    ) -> Option<[f64; 2]> {
        let partner = mob.breed_partner?;
        if mob.in_love == 0 || mob.baby || mob.breed_cd > 0 {
            mob.breed_partner = None;
            return None;
        }
        let Some(ppos) = pos_by_id.get(&partner).copied() else {
            mob.breed_partner = None;
            return None;
        };
        let ok = self.mobs.entities.get(&partner).is_some_and(|p| {
            p.in_love > 0 && !p.baby && p.breed_cd == 0 && p.panic_until.is_none_or(|u| now >= u)
        });
        if !ok {
            mob.breed_partner = None;
            return None;
        }
        let d = [ppos[0] - mob.position[0], ppos[2] - mob.position[2]];
        let dist = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if dist >= 8.0 {
            // `BreedGoal.PARTNER_TARGETING` range 8.0 (`BreedGoal.java:14`).
            mob.breed_partner = None;
            return None;
        }
        if mob.breed_wait > 0 {
            mob.breed_wait -= 1;
        }
        if dist < 3.0 && mob.breed_wait == 0 {
            let baby_id = self.sim_spawn_mob(mob.kind, mob.position, None, None, now)?;
            if let Some(baby) = self.mobs.entities.get_mut(&baby_id) {
                baby.baby = true;
                let viewers = baby.viewers.clone();
                self.broadcast_mob(&viewers, vec![baby_meta(baby_id, true)]);
            }
            if let Some(p) = self.mobs.entities.get_mut(&partner) {
                p.breed_cd = 6000;
                p.in_love = 0;
                p.breed_partner = None;
                p.breed_wait = 0;
            }
            mob.breed_cd = 6000;
            mob.in_love = 0;
            mob.breed_partner = None;
            mob.breed_wait = 0;
            let viewers = mob.viewers.clone();
            self.broadcast_mob(&viewers, vec![pvp::entity_event(id, 18)]);
            if self.rules.bool(crate::gamerules::Rule::MobDrops) {
                let value = i32::from(mob.next_u8() % 7) + 1;
                self.sim_spawn_experience_orb(mob.position, value, 1, 0, false, None);
            }
            return None;
        }
        let len = dist.max(1.0e-6);
        Some([d[0] / len, d[1] / len])
    }

    pub(super) fn sim_tick_mobs(&mut self, ctx: &WorldCtx, now: Instant) {
        if self.members.is_empty() || self.mobs.entities.is_empty() {
            return;
        }
        let daytime = !(12542..23460).contains(&self.current_day_time(now).rem_euclid(24000));
        let raining = self.env_raining();
        let arrow_uncertainty = f64::from(14 - 4 * i32::from(self.rules.difficulty()));
        let ids: Vec<i32> = self.mobs.entities.keys().copied().collect();

        // Collect living survival/non-invisible player targets once per tick
        let targets: Vec<(i32, [f64; 3], i32)> = self
            .members
            .iter()
            .filter_map(|(&pid, member)| {
                let pose = member.pending.lock().unwrap().latest;
                if !pose.ready {
                    return None;
                }
                let game = member.game.as_ref()?.lock().unwrap();
                if game.dead || game.mode != 0 || game.effects.is_invisible() {
                    return None;
                }
                Some((pid, pose.state.position, game.damage_types.mob_attack))
            })
            .collect();

        let peaceful = self.rules.difficulty() == 0;
        // `Mob.checkDespawn` (`Mob.java:761` `getNearestPlayer`): every
        // ready, non-invisible player counts for the despawn distance —
        // creative included (the despawn rows run in creative). LIMIT:
        // the spectator exclusion is unmodelled.
        let all_players: Vec<[f64; 3]> = self
            .members
            .values()
            .filter_map(|member| {
                let pose = member.pending.lock().unwrap().latest;
                if !pose.ready {
                    return None;
                }
                let game = member.game.as_ref()?.lock().unwrap();
                (!game.dead && !game.effects.is_invisible()).then_some(pose.state.position)
            })
            .collect();
        // `AnimalMakeLove.findValidBreedPartner` (:56-73) /
        // `BreedGoal.findPartner`: adults in love of the same species,
        // neither panicking, within the 8-block partner range pair up.
        // LIMIT: the brain path picks the nearest visible partner; this
        // pairs greedily in id order.
        let pos_by_id: HashMap<i32, [f64; 3]> = self
            .mobs
            .entities
            .iter()
            .map(|(&id, m)| (id, m.position))
            .collect();
        let mut paired: HashSet<i32> = HashSet::new();
        let love: Vec<(i32, MobKind, [f64; 3])> = self
            .mobs
            .entities
            .iter()
            .filter_map(|(&id, m)| {
                (m.in_love > 0
                    && !m.baby
                    && m.breed_cd == 0
                    && !m.no_ai
                    && m.breed_partner.is_none()
                    && m.panic_until.is_none_or(|u| now >= u))
                .then_some((id, m.kind, m.position))
            })
            .collect();
        for (i, &(id_a, kind_a, pa)) in love.iter().enumerate() {
            if paired.contains(&id_a) {
                continue;
            }
            for &(id_b, kind_b, pb) in &love[i + 1..] {
                if paired.contains(&id_b) || kind_a != kind_b {
                    continue;
                }
                let dx = pb[0] - pa[0];
                let dz = pb[2] - pa[2];
                if dx * dx + dz * dz >= 64.0 {
                    continue;
                }
                paired.insert(id_a);
                paired.insert(id_b);
                let wait = 60 + ((self.mobs.entities[&id_a].rng >> 8) % 50) as u32;
                if let Some(a) = self.mobs.entities.get_mut(&id_a) {
                    a.breed_partner = Some(id_b);
                    a.breed_wait = wait;
                }
                if let Some(b) = self.mobs.entities.get_mut(&id_b) {
                    b.breed_partner = Some(id_a);
                    b.breed_wait = wait;
                }
                break;
            }
        }
        for id in ids {
            let Some(mut mob) = self.mobs.entities.remove(&id) else {
                continue;
            };
            // `Entity.commonTick`: `tickCount` increments once per tick
            // (the evoker spell cooldowns compare against it).
            mob.ticks += 1;
            // `Animal.tick` (`Animal.java` love countdown): `loveTime`
            // decrements once per entity tick while above zero.
            if mob.breed_cd > 0 {
                mob.breed_cd -= 1;
            }
            if (mob.baby || mob.breed_cd > 0) && mob.in_love > 0 {
                // `Animal.customServerAiStep`: `getAge() != 0` forces
                // `inLove = 0` (babies and the 6000-tick post-breed
                // cooldown both carry a non-zero age).
                mob.in_love = 0;
            }
            if mob.in_love > 0 {
                mob.in_love -= 1;
            }
            // `AgeableMob.customServerAiStep` (:201-219): the forced-feed
            // burst (HAPPY_VILLAGER while `forcedAgeTimer % 4 == 0`, timer
            // 40 emits at 40,36,...,4 = 10), the growth increment under
            // `canAgeUp` and the `makeAgeLockedParticle` dandelion window
            // (PAUSE/RESET at `% 2 == 0`, timer 40 emits 20). LIMIT: the
            // random spawn offsets are not observable in the count rows.
            if mob.forced_timer > 0 {
                if mob.forced_timer % 4 == 0 {
                    let viewers = mob.viewers.clone();
                    self.broadcast_mob(
                        &viewers,
                        vec![pvp::particles(
                            PARTICLE_HAPPY_VILLAGER,
                            mob.position,
                            [0.0; 3],
                            0.0,
                            1,
                        )],
                    );
                }
                mob.forced_timer -= 1;
            }
            let first_tick = mob.born;
            mob.born = false;
            if !first_tick && mob.baby && !mob.age_locked && mob.growth > 0 {
                mob.growth -= 1;
                if mob.growth == 0 {
                    mob.baby = false;
                    // `setAge` sign crossing flips DATA_BABY (:150-153).
                    let viewers = mob.viewers.clone();
                    self.broadcast_mob(&viewers, vec![baby_meta(id, false)]);
                }
            }
            if mob.lock_timer > 0 {
                if mob.lock_timer % 2 == 0 {
                    let kind = if mob.age_locked {
                        PARTICLE_PAUSE_MOB_GROWTH
                    } else {
                        PARTICLE_RESET_MOB_GROWTH
                    };
                    let viewers = mob.viewers.clone();
                    self.broadcast_mob(
                        &viewers,
                        vec![pvp::particles(
                            kind,
                            [mob.position[0], mob.position[1] + 1.3, mob.position[2]],
                            [0.0; 3],
                            0.0,
                            1,
                        )],
                    );
                }
                mob.lock_timer -= 1;
            }
            // `Mob.checkDespawn`: Peaceful discards mobs not allowed in it.
            if mob.death_at.is_some_and(|at| now >= at) || (peaceful && mob.kind.is_hostile()) {
                if mob.death_at.is_some() {
                    // `LivingEntity.tickDeath` (`LivingEntity.java:579-585`):
                    // `deathTime` reaching 20 broadcasts entity event 60
                    // (the poof) and `remove(KILLED)` in the same tick —
                    // both land exactly 20 ticks after the death event.
                    // LIMIT: a peaceful despawn sends no poof (that event
                    // is `tickDeath`-only).
                    self.broadcast_mob(&mob.viewers, vec![pvp::entity_event(id, 60)]);
                    // `AbstractCubeMob.remove` (:192-217): a dead cube mob
                    // with size > 1 splits into `getSplitCount()` =
                    // `2 + random(3)` half-size children (`setUpSplitCube`
                    // restores full `size²` health). LIMIT: the child xz
                    // offsets and random yaw stay at the parent position.
                    if mob.kind.is_cube() && mob.cube_size > 1 {
                        let half = mob.cube_size / 2;
                        let count = 2 + u32::from(mob.next_u8() % 3);
                        for _ in 0..count {
                            if let Some(cid) =
                                self.sim_spawn_mob(mob.kind, mob.position, None, None, now)
                            {
                                let sync = self.mobs.entities.get_mut(&cid).map(|child| {
                                    child.cube_size = half;
                                    child.health = (half * half) as f32;
                                    (child.health, child.viewers.clone())
                                });
                                if let Some((health, cviewers)) = sync {
                                    self.broadcast_mob(
                                        &cviewers,
                                        vec![pvp::metadata(cid, health), cube_size_meta(cid, half)],
                                    );
                                }
                            }
                        }
                    }
                }
                self.mob_despawn(id, mob.viewers);
                continue;
            }
            // `Mob.checkDespawn` (`Mob.java:754-768`): a non-persistent
            // hostile beyond the MONSTER instant-despawn distance (128,
            // `MobCategory`) is discarded at once — the nearest player
            // being further than 128² away. LIMIT: the 600-tick random
            // despawn, name-tag/leash/tamed persistence and the
            // `removeWhenFarAway` Animal-family override are unmodelled;
            // only hostiles carry the MONSTER category here.
            if mob.kind.is_hostile()
                && !mob.named
                && !all_players.is_empty()
                && all_players.iter().all(|p| {
                    mob.position
                        .iter()
                        .zip(*p)
                        .map(|(a, b)| (a - b).powi(2))
                        .sum::<f64>()
                        > 16384.0
                })
            {
                self.mob_despawn(id, mob.viewers);
                continue;
            }
            // Bane slowness expiry: `MobEffectInstance.isFinished` at the
            // mob tick ends the effect; the cleaned movement_speed is the
            // next `sendDirtyEntityData` sync — exactly `duration` ticks
            // after the add broadcast.
            if let Some(until) = mob.bane_until
                && now >= until
            {
                mob.bane_until = None;
                let viewers = mob.viewers.clone();
                let base = mob.kind.bane_speed_base().unwrap_or(0.1);
                self.broadcast_mob(&viewers, vec![bane_attributes(id, base, false)]);
            }
            // `Entity.baseTick` -> `checkBelowWorld`: below minY - 64 the
            // mob takes `out_of_world` 4.0 (the hurt window spaces the
            // hits; the type carries no knockback). Vanilla despawns on
            // player distance, which the port does not model — no y-based
            // despawn.
            if mob.position[1] < f64::from(ctx.terrain.base.bounds.min[1]) - 64.0 {
                // The loop holds the mob out of the map; put it back before
                // `hurt_mob` (same pattern as the dry_out damage below).
                self.mobs.entities.insert(id, mob);
                let dtype = crate::damage::id("minecraft:out_of_world").unwrap_or(0);
                self.hurt_mob(
                    id,
                    4.0,
                    false,
                    false,
                    now,
                    Some((dtype, 0, 0)),
                    |m, _fresh| (m.velocity, Vec::new()),
                );
                continue;
            }

            if mob.kind == MobKind::Parrot {
                // `ShoulderRidingEntity.tick`: `++rideCooldownCounter` runs
                // every entity tick, before `super.tick`'s goal pass.
                mob.ride_cooldown = mob.ride_cooldown.saturating_add(1);
                // `LandOnOwnersShoulderGoal`: `canUse` — the owner is a
                // player, not ordered to sit, and `canSitOnShoulder()`
                // (`rideCooldownCounter > RIDE_COOLDOWN` = 100); `tick` —
                // the two bounding boxes intersect →
                // `ShoulderRidingEntity.setEntityOnShoulder` → `discard`
                // (`RemoveEntities`). `ServerPlayer.setEntityOnShoulder`
                // stores the tag on a free side and sets
                // `timeEntitySatOnShoulder = gameTime`.
                // LIMIT: the owner-side `canUse` conditions SmolMC never
                // varies here (spectator, flying, in-water, powder snow,
                // `isOrderedToSit`) and the goal's leash/sitting-pose
                // guards are not modelled; the box intersection is the
                // observable the shoulder rows assert.
                if !mob.no_ai
                    && mob.ride_cooldown > 100
                    && let Some(pid) = mob.owner
                {
                    let mut landed = false;
                    if let Some(member) = self.members.get(&pid) {
                        let owner_pos = member.pending.lock().unwrap().latest.state.position;
                        if mob.aabb().intersects(Aabb::player(owner_pos, false))
                            && let Some(shared) = member.game.clone()
                        {
                            let mut game = shared.lock().unwrap();
                            if !game.dead && game.shoulder.is_none() {
                                game.shoulder = Some(gameplay::Shoulder {
                                    mob: id,
                                    kind: mob.kind,
                                    sat_tick: game.tick(now),
                                });
                                landed = true;
                            }
                        }
                    }
                    if landed {
                        // `ShoulderRidingEntity.setEntityOnShoulder`:
                        // `player.setEntityOnShoulder(nbt)` then
                        // `this.discard()` → `RemoveEntities` to the
                        // trackers.
                        let viewers = std::mem::take(&mut mob.viewers);
                        self.mob_despawn(id, viewers);
                        continue;
                    }
                }
            }

            if mob.kind == MobKind::ArmorStand {
                // `ArmorStand` has no AI: only the fire sequence ticks.
                let alive = self.tick_armor_stand(id, &mut mob, ctx);
                if alive {
                    self.mobs.entities.insert(id, mob);
                }
                continue;
            }

            if mob.kind.is_hanging() {
                // `BlockAttachedEntity`: no tick logic (no fire, no AI).
                self.mobs.entities.insert(id, mob);
                continue;
            }

            if mob.kind.is_vehicle() {
                // `VehicleEntity`: only the hurt/damage decay ticks (the
                // hit values went out before the decay — `ChunkMap`
                // `sendChanges` runs before the entity list). LIMIT: no
                // water/float physics, no rail coast (Stage B riding).
                let alive = self.tick_vehicle(id, &mut mob);
                if alive {
                    self.mobs.entities.insert(id, mob);
                }
                continue;
            }

            if mob.kind == MobKind::SulfurCube
                && mob.death_at.is_none()
                && mob
                    .body
                    .is_some_and(|b| b.info().is_some_and(|i| i.name == "minecraft:magma_block"))
            {
                // `Player.aiStep` touches every entity in its pickup area
                // each tick: `SulfurCube.playerTouch` → `playerPush` (a
                // pusher within 1.3 blocks horizontally and overlapping
                // vertically) → the hot archetype's `contact_damage`:
                // `sulfur_cube_hot` 1.0 with the cube as the source
                // (`attribute_to_source: false`, but a Player victim keeps
                // the cube). LIMIT: the `doPush` entity-entity path is not
                // modelled (no push collisions).
                let (_, height) = mob.kind.dims();
                for &(pid, tp, _) in &targets {
                    let dx = tp[0] - mob.position[0];
                    let dz = tp[2] - mob.position[2];
                    if (dx * dx + dz * dz).sqrt() < 1.3
                        && tp[1] <= mob.position[1] + height
                        && tp[1] + 1.8 > mob.position[1]
                    {
                        self.apply_damage_from(
                            pid,
                            self.rules.scale_damage(1.0),
                            gameplay::HitSource {
                                damage_type: crate::damage::id("minecraft:sulfur_cube_hot")
                                    .unwrap_or(-1),
                                causing: id,
                                direct: id,
                                by_player: false,
                                living: true,
                            },
                            true,
                        );
                    }
                }
            }

            // `Bee.customServerAiStep`: after a sting `timeSinceSting`
            // counts up; every 5th tick a `nextInt(clamp(1200 - t, 1,
            // 1200))` roll kills the bee with `generic` = its health (at
            // t = 1200 the bound is 1, so death is guaranteed within
            // 1200 ticks). The death animation (entity event 3) rides the
            // impact packets.
            if mob.kind == MobKind::Bee
                && mob.death_at.is_none()
                && let Some(t) = mob.stung_time
            {
                let t = t + 1;
                if t % 5 == 0
                    && super::entities::random_below((1200 - t).clamp(1, 1200) as u32) == 0
                {
                    let health = mob.health;
                    self.mobs.entities.insert(id, mob);
                    self.hurt_mob(id, health, false, false, now, None, |m, _fresh| {
                        (m.velocity, vec![pvp::entity_event(id, 3)])
                    });
                    continue;
                }
                mob.stung_time = Some(t);
            }

            let (half_width, height) = mob.kind.dims();
            let [water, lava] =
                gameplay::fluid_depths(&ctx.terrain, mob.position, half_width, height);
            let in_water = water > 0.0;
            let in_lava = lava > 0.0;

            // `Entity.isInRain`: rain clears fire and prevents sunburn
            // (`Mob.isSunBurnTick`).
            let in_rain =
                raining && super::environment::entity_in_rain(&ctx.terrain, mob.position, height);
            // `Zombie.tick` (:215-221) -> `ConversionTracker.tick`
            // (:44-68): while the eye is in water the affliction time
            // counts up to 600, then DATA_DROWNED_CONVERSION_ID (index
            // 18) flips true and the conversion time counts down 300;
            // at < 0 `convertTo(DROWNED)` discards the zombie and spawns
            // the drowned. Out of water both counters reset (-1/false).
            // LIMIT: the LevelEvent CONVERSION_IN_WATER, the NBT
            // carry-over and the `isNoAi` save-state path are unmodelled.
            if mob.kind == MobKind::Zombie && mob.death_at.is_none() && !mob.no_ai {
                if in_water {
                    if mob.drowned_converting {
                        mob.conversion_time -= 1;
                        if mob.conversion_time < 0 {
                            let pos = mob.position;
                            let viewers = mob.viewers.clone();
                            self.mobs.entities.insert(id, mob);
                            self.sim_despawn(id, viewers);
                            self.sim_spawn_mob(MobKind::Drowned, pos, None, None, now);
                            continue;
                        }
                    } else {
                        mob.in_water_ticks += 1;
                        if mob.in_water_ticks >= 600 {
                            mob.drowned_converting = true;
                            mob.conversion_time = 300;
                            let viewers = mob.viewers.clone();
                            self.mobs.entities.insert(id, mob);
                            self.broadcast_mob(&viewers, vec![drowned_converting_meta(id, true)]);
                            continue;
                        }
                    }
                } else if mob.drowned_converting || mob.in_water_ticks != 0 {
                    mob.in_water_ticks = -1;
                    let was_converting = mob.drowned_converting;
                    mob.drowned_converting = false;
                    let viewers = mob.viewers.clone();
                    self.mobs.entities.insert(id, mob);
                    if was_converting {
                        self.broadcast_mob(&viewers, vec![drowned_converting_meta(id, false)]);
                    }
                    continue;
                }
            }
            // `Axolotl.handleAirSupply` / `Dolphin.tick`: out of water the
            // air supply / moistness drains one per tick; at the threshold
            // (`air <= -20` resets to 0, `moistness <= 0`) the mob takes
            // `dry_out` (2.0 axolotl / 1.0 dolphin) with no cause/direct.
            // The `hurt_mob` damage window (500 ms) spaces the axolotl hits
            // 20 ticks apart and the dolphin's every 10. LIMIT: no
            // water/rain recovery (the arena is dry).
            if !in_water && !in_rain && mob.death_at.is_none() {
                let dry_damage = match mob.kind {
                    MobKind::Axolotl => mob.air.as_mut().and_then(|air| {
                        *air -= 1;
                        if *air <= -20 {
                            *air = 0;
                            Some(2.0f32)
                        } else {
                            None
                        }
                    }),
                    MobKind::Dolphin => mob.moistness.as_mut().and_then(|m| {
                        *m -= 1;
                        if *m <= 0 { Some(1.0f32) } else { None }
                    }),
                    _ => None,
                };
                if let Some(damage) = dry_damage {
                    // The loop holds the mob out of the map; put it back
                    // before `hurt_mob` (same pattern as the bee death
                    // roll) and skip the rest of this tick.
                    self.mobs.entities.insert(id, mob);
                    let dtype = crate::damage::id("minecraft:dry_out").unwrap_or(0);
                    self.hurt_mob(
                        id,
                        damage,
                        false,
                        false,
                        now,
                        Some((dtype, 0, 0)),
                        |m, _fresh| (m.velocity, Vec::new()),
                    );
                    continue;
                }
            }

            // `SonicBoom`: at the scheduled boom time the warden hurts its
            // attack target with `sonic_boom` 10.0 (scaling always,
            // bypasses armor) — the push rides `apply_damage`'s velocity
            // path (chest-to-eye unit vector, 2.5 horizontal / 0.5
            // vertical, × (1 - knockback resistance)). The next boom is
            // 134 ticks out: 60 duration + 40 cooldown + 34 charge.
            if mob.kind == MobKind::Warden
                && mob.death_at.is_none()
                && mob.sonic_boom_at.is_some_and(|at| now >= at)
                && let Some((pid, _)) = mob.anger_target
            {
                let at = mob.sonic_boom_at.expect("boom gate");
                mob.sonic_boom_at = Some(at + Duration::from_millis(134 * 50));
                self.mobs.entities.insert(id, mob);
                self.apply_damage_from(
                    pid,
                    self.rules.scale_damage(10.0),
                    gameplay::HitSource {
                        damage_type: crate::damage::id("minecraft:sonic_boom").unwrap_or(0),
                        causing: id,
                        direct: id,
                        by_player: false,
                        living: true,
                    },
                    true,
                );
                continue;
            }
            let sun = mob.death_at.is_none()
                && daytime
                && mob.kind.burns_in_daylight()
                && !in_water
                && !in_rain
                && mob.random_fraction() < 0.04
                && exposed_to_sky(&ctx.terrain, mob.position);
            // `Mob.burnUndead` (:540-554): on a sun-burn tick the head
            // slot (`sunProtectionSlot` = HEAD) decides — a non-empty
            // damageable helmet takes `hurtAndBreak(random.nextInt(2))`
            // and the mob does NOT ignite; an empty slot ignites
            // (`igniteForSeconds(8)`); a non-damageable helmet does
            // neither.
            let mut sun = sun;
            if sun && mob.head.is_some_and(|h| h.count() > 0) {
                sun = false;
                let mut helmet = mob.head.unwrap();
                if helmet.max_damage() > 0 {
                    let amount = (mob.random_fraction() * 2.0) as u16;
                    if amount > 0 {
                        let broken = helmet.wear(amount);
                        let next = if broken { None } else { Some(helmet) };
                        let viewers = mob.viewers.clone();
                        self.mobs.entities.insert(id, mob);
                        let item = next.unwrap_or(Item::Empty);
                        self.broadcast_mob(&viewers, vec![pvp::equipment_slot(id, 5, item)]);
                        mob = self.mobs.entities.remove(&id).unwrap();
                        mob.head = next;
                    }
                }
            }
            let burning_before = mob.fire_ticks > 0;
            let fire_damage =
                mob.tick_fire(now, sun, in_water || in_rain, in_lava, &self.metrics.forks);
            let burning = mob.fire_ticks > 0;
            // `Entity.baseTick` sets the shared flag from
            // `remainingFireTicks` BEFORE `aiStep`'s EXTINGUISH: a mob
            // that ignites and is extinguished the same tick still
            // syncs the ON value first (the OFF follows).
            let flag_on = burning || burning_before;
            if flag_on != mob.on_fire_flag {
                mob.on_fire_flag = flag_on;
                self.broadcast_mob(
                    &mob.viewers,
                    vec![pvp::entity_shared_flags(
                        id,
                        if flag_on { 0x01 } else { 0x00 },
                    )],
                );
            }
            if burning != mob.on_fire_flag {
                mob.on_fire_flag = burning;
                self.broadcast_mob(
                    &mob.viewers,
                    vec![pvp::entity_shared_flags(
                        id,
                        if burning { 0x01 } else { 0x00 },
                    )],
                );
            }
            if let Some(damage) = fire_damage.filter(|&damage| mob.accepts_damage(damage, now)) {
                self.mobs.entities.insert(id, mob);
                // `hurtServer` → `broadcastDamageEvent` (`on_fire` / `lava`).
                let damage_type =
                    crate::damage::id(if in_lava { "lava" } else { "on_fire" }).unwrap_or(0);
                self.hurt_mob(id, damage, false, false, now, None, |mob, fresh| {
                    let event = if fresh {
                        vec![pvp::damage(id, 0, damage_type)]
                    } else {
                        Vec::new()
                    };
                    (mob.velocity, event)
                });
                mob = self.mobs.entities.remove(&id).unwrap();
            }

            // `InsideBlockEffectType.FREEZE` + `LivingEntity.aiStep`: powder
            // snow raises the frozen counter +1/tick (capped at
            // `getTicksRequiredToFreeze` = 140) while the mob can freeze,
            // outside it decays -2/tick, and a 1.0 freeze hit lands at
            // every 40th tick once fully frozen — ×5 for
            // `#freeze_hurts_extra_types` (strider, blaze). LIMIT: the feet
            // cell only (no partial snow-depth shape).
            mob.hazard_tick += 1;
            let feet = [
                mob.position[0].floor() as i32,
                mob.position[1].floor() as i32,
                mob.position[2].floor() as i32,
            ];
            let in_snow = ctx.terrain.block(feet).block().name == "minecraft:powder_snow";
            let frozen_before = mob.ticks_frozen;
            if in_snow && mob.kind.can_freeze() {
                mob.ticks_frozen = (mob.ticks_frozen + 1).min(140);
            } else {
                mob.ticks_frozen = mob.ticks_frozen.saturating_sub(2);
            }
            // `DATA_TICKS_FROZEN_ID` (index 7, INT) syncs every change.
            let frozen_now = mob.ticks_frozen;
            if frozen_before != frozen_now {
                let viewers = mob.viewers.clone();
                self.mobs.entities.insert(id, mob);
                self.broadcast_mob(&viewers, vec![int_meta(id, 7, i32::from(frozen_now))]);
                mob = self.mobs.entities.remove(&id).unwrap();
            }
            if in_snow
                && mob.kind.can_freeze()
                && mob.ticks_frozen >= 140
                && mob.hazard_tick % 40 == 0
            {
                let damage = if mob.kind.freeze_extra() { 5.0 } else { 1.0 };
                let freeze_type = crate::damage::id("freeze").unwrap_or(0);
                self.mobs.entities.insert(id, mob);
                self.hurt_mob(id, damage, false, false, now, None, |mob, fresh| {
                    let event = if fresh {
                        vec![pvp::damage(id, 0, freeze_type)]
                    } else {
                        Vec::new()
                    };
                    (mob.velocity, event)
                });
                mob = self.mobs.entities.remove(&id).unwrap();
            }

            // `LivingEntity.baseTick` (:429-448): suffocation + air
            // supply. The eye in a suffocating block (`isInWall`, false
            // under `noPhysics`) deals `inWall` 1.0 — the 500 ms hurt
            // window spaces it to 10 ticks. While the eye is in water the
            // air supply (entity data 1) drains 1/tick; at <= -20 it
            // resets to 0 with EntityEvent 67 and `drown` 2.0. LIMIT:
            // bubble columns and `canBreatheUnderwater` unmodelled.
            let eye_cell = [
                mob.position[0].floor() as i32,
                (mob.position[1] + mob.kind.dims().1).floor() as i32,
                mob.position[2].floor() as i32,
            ];
            let suffocating = !mob.no_gravity && ctx.terrain.block(eye_cell).suffocating();
            if ctx.terrain.block(eye_cell).is_water() && mob.air.is_some() {
                let (air_val, drowning) = {
                    let air = mob.air.as_mut().expect("air checked");
                    *air -= 1;
                    let drowning = *air <= -20;
                    if drowning {
                        *air = 0;
                    }
                    (*air, drowning)
                };
                let viewers = mob.viewers.clone();
                self.mobs.entities.insert(id, mob);
                let mut packets = vec![int_meta(id, 1, air_val)];
                if drowning {
                    packets.push(pvp::entity_event(id, 67));
                }
                self.broadcast_mob(&viewers, packets);
                if drowning {
                    let dtype = crate::damage::id("minecraft:drown").unwrap_or(0);
                    self.hurt_mob(id, 2.0, false, false, now, Some((dtype, 0, 0)), |_, _| {
                        ([0.0; 3], Vec::new())
                    });
                }
                mob = self.mobs.entities.remove(&id).unwrap();
            } else if suffocating {
                let itype = crate::damage::id("minecraft:in_wall").unwrap_or(0);
                self.mobs.entities.insert(id, mob);
                self.hurt_mob(id, 1.0, false, false, now, Some((itype, 0, 0)), |_, _| {
                    ([0.0; 3], Vec::new())
                });
                mob = self.mobs.entities.remove(&id).unwrap();
            }

            // `LivingEntity.pushEntities` (:3428-3455): cramming. With
            // `max_entity_cramming > 0` and more pushable neighbours than
            // `max − 1`, each mob rolls `nextInt(4) == 0`; when the
            // non-passenger pushable count still exceeds `max − 1` the mob
            // takes `cramming` 6.0 (`hurtServer` on `this`). LIMIT: the
            // AABB sweep is approximated by a distance window; the port
            // models no mob-on-mob passengers, so every pushable counts.
            let max_cramming = self.rules.get(crate::gamerules::Rule::MaxEntityCramming);
            if max_cramming > 0 {
                let p = mob.position;
                let others: Vec<i32> = self
                    .mobs
                    .entities
                    .keys()
                    .copied()
                    .filter(|other| *other != id)
                    .collect();
                let pushable = others
                    .iter()
                    .filter(|&&other| {
                        self.mobs.entities.get(&other).is_some_and(|o| {
                            (o.position[0] - p[0]).abs() < 0.9
                                && (o.position[2] - p[2]).abs() < 0.9
                                && (o.position[1] - p[1]).abs() < 1.4
                        })
                    })
                    .count();
                if pushable > (max_cramming - 1) as usize && mob.random_fraction() < 0.25 {
                    let ctype = crate::damage::id("minecraft:cramming").unwrap_or(0);
                    self.mobs.entities.insert(id, mob);
                    self.hurt_mob(id, 6.0, false, false, now, Some((ctype, 0, 0)), |_, _| {
                        ([0.0; 3], Vec::new())
                    });
                    mob = self.mobs.entities.remove(&id).unwrap();
                }
            }

            // `SpellcasterIllager` spell casting (`Evoker.java`): the byte
            // timeline laws (support derivation, LOCKED round-6/7) — byte =
            // spell id AT T_s (data index 17); the cast fires at
            // T_s + 2·(ceil(w/2)−1) (fangs/summon w=20 → +18; wololo w=40
            // → +38); byte → 0 at T_s + CT; the same goal re-arms at
            // T_s + interval (summon 340, fangs 100, wololo 140). Goals
            // serialize through one spell slot (prio: summon 4 > fangs 5 >
            // wololo 6). LIMIT: the pre-cast stroll pattern flip is
            // tolerated by the scene helpers.
            if mob.kind == MobKind::Evoker {
                let mut ended = false;
                if let Some(mut spell) = mob.spell.take() {
                    spell.age += 1;
                    let age = spell.age;
                    if age == spell.fire_age {
                        match spell.id {
                            2 => self.cast_evoker_fangs(id, &mob, &targets),
                            1 => self.cast_evoker_vexes(&mob),
                            3 => {
                                if let Some(sheep) = spell.wololo_sheep {
                                    let mut flip = None;
                                    if let Some(s) = self.mobs.entities.get_mut(&sheep)
                                        && let Some(coat) = s.coat.as_mut()
                                    {
                                        coat.color = 14;
                                        flip = Some((s.viewers.clone(), coat.packet(sheep)));
                                    }
                                    if let Some((viewers, pkt)) = flip {
                                        self.broadcast_mob(&viewers, vec![pkt]);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    if age == spell.ct {
                        // The cooldown was armed at START (T_s + interval,
                        // Evoker.java:235-237); the spell is cleared here and
                        // the NONE byte is emitted below ONLY if no new cast
                        // starts this tick (vanilla batches the cleanup + the
                        // next USE-goal start into one sync).
                        ended = true;
                    } else {
                        mob.spell = Some(spell);
                    }
                }
                // Goal selection runs whenever the evoker is not casting —
                // INCLUDING the tick a spell ended, so a re-arm starts in the
                // same tick (no observable byte-0 between back-to-back casts).
                if mob.spell.is_none() {
                    let target = self.evoker_spell_target(&mob, &targets);
                    let vexes = self
                        .mobs
                        .entities
                        .values()
                        .filter(|m| {
                            matches!(m.kind, MobKind::Spec(s) if s.id == "vex")
                                && (m.position[0] - mob.position[0]).abs() <= 16.5
                                && (m.position[1] - mob.position[1]).abs() <= 16.5
                                && (m.position[2] - mob.position[2]).abs() <= 16.5
                        })
                        .count();
                    let roll = (mob.random_fraction() * 8.0) as u32 + 1;
                    let mut started = false;
                    if mob.ticks >= mob.spell_cd[0] && target.is_some() && roll > vexes as u32 {
                        self.start_evoker_spell(
                            id,
                            &mut mob,
                            1,
                            100,
                            18,
                            0,
                            "entity.evoker.prepare_summon",
                            None,
                        );
                        started = true;
                    } else if mob.ticks >= mob.spell_cd[1] && target.is_some() {
                        self.start_evoker_spell(
                            id,
                            &mut mob,
                            2,
                            40,
                            18,
                            1,
                            "entity.evoker.prepare_attack",
                            None,
                        );
                        started = true;
                    } else if mob.ticks >= mob.spell_cd[2]
                        && target.is_none()
                        && self.rules.bool(crate::gamerules::Rule::MobGriefing)
                    {
                        let sheep = self.evoker_blue_sheep(&mob);
                        if sheep.is_some() {
                            self.start_evoker_spell(
                                id,
                                &mut mob,
                                3,
                                60,
                                38,
                                2,
                                "entity.evoker.prepare_wololo",
                                sheep,
                            );
                            started = true;
                        }
                    }
                    if ended && !started {
                        let viewers = mob.viewers.clone();
                        self.broadcast_mob(&viewers, vec![byte_meta(id, 17, 0)]);
                    }
                }
            }

            // `LivingEntity.aiStep` water sensitivity (`Blaze.java:106`,
            // `Strider.java:405`): a sensitive mob that `isInWaterOrRain`
            // (`Entity.java:1727`) takes `drown` 1.0 every entity tick via
            // `hurtServer` (`LivingEntity.java:3357-3361`) — AI-state-independent
            // (NoAI included), server-only. The empty `bypasses_cooldown` tag
            // leaves the hurt cooldown (`LivingEntity.hurtServer :1293-1306`)
            // to space equal hits to the 500 ms (10-tick) `hurt_mob` window;
            // `broadcastDamageEvent` (`:1317`) emits the `drown` DamageEvent on
            // the fresh hit only. Fire immunity does not gate it (`drown` is
            // not `IS_FIRE`), so a blaze still drowns.
            let drown_damage = if mob.kind.is_sensitive_to_water() && (in_water || in_rain) {
                Some(1.0f32)
            } else {
                None
            };
            if let Some(damage) = drown_damage.filter(|&d| mob.accepts_damage(d, now)) {
                self.mobs.entities.insert(id, mob);
                let damage_type = crate::damage::id("drown").unwrap_or(0);
                self.hurt_mob(id, damage, false, false, now, None, |mob, fresh| {
                    let event = if fresh {
                        vec![pvp::damage(id, 0, damage_type)]
                    } else {
                        Vec::new()
                    };
                    (mob.velocity, event)
                });
                mob = self.mobs.entities.remove(&id).unwrap();
            }

            // `OwnerHurtByTargetGoal` (`OwnerHurtByTargetGoal.java:26-46`):
            // a tame, not-sitting wolf targets `owner.getLastHurtByMob()`
            // while the owner's last damage source is within 100 ticks
            // (`getLastDamageSource(100)`) and not in
            // `#minecraft:no_wolf_retaliation` (`sulfur_cube_hot`); a
            // `#minecraft:no_anger` type (`mob_attack_no_aggro`) never set
            // `lastHurtByMob` in the first place
            // (`resolveMobResponsibleForDamage`). The goal's timestamp
            // memory (`ts != this.timestamp`, updated in `start`) re-targets
            // once per owner hit; `canAttack` rejects a dead target.
            // LIMIT: the sit command, `wantsToAttack` and team/owner
            // alliances are not modelled.
            if mob.kind == MobKind::Wolf
                && let Some(owner_id) = mob.owner
                && let Some(owner_game) = self.members.get(&owner_id).and_then(|m| m.game.clone())
            {
                let (retaliation, seen) = {
                    let og = owner_game.lock().unwrap();
                    let tick = og.tick(now);
                    let hit = og.last_hurt_by_mob.filter(|(hurt_by, hurt_tick)| {
                        *hurt_by != id
                            && tick.saturating_sub(*hurt_tick) <= 100
                            && *hurt_tick != mob.owner_hurt_seen
                            && self
                                .mobs
                                .entities
                                .get(hurt_by)
                                .is_some_and(|m| m.is_alive())
                            && og
                                .combat
                                .entries()
                                .iter()
                                .rev()
                                .find(|e| e.causing == *hurt_by)
                                .is_some_and(|e| {
                                    !crate::damage::info(e.damage_type).is_some_and(|i| {
                                        i.is(crate::damage::TAG_NO_ANGER)
                                            || i.is(crate::damage::TAG_NO_WOLF_RETALIATION)
                                    })
                                })
                    });
                    match hit {
                        Some((hurt_by, hurt_tick)) => (Some(hurt_by), hurt_tick),
                        None => (None, 0),
                    }
                };
                if let Some(target) = retaliation {
                    self.mobs.entities.insert(id, mob);
                    if let Some(m) = self.mobs.entities.get_mut(&id) {
                        m.anger_target = Some((target, now + Duration::from_secs(60)));
                        // `start`: the goal remembers the owner timestamp.
                        m.owner_hurt_seen = seen;
                    }
                    mob = self.mobs.entities.remove(&id).unwrap();
                }
            }

            // `OwnerHurtTargetGoal` (`OwnerHurtTargetGoal.java:20-38`): a
            // tame, NOT-sitting wolf targets `owner.getLastHurtMob()` once
            // per owner hit (`ts != this.timestamp`, the goal's memory).
            // LIMIT: `canAttack` team/owner alliances and the
            // `wantsToAttack` override unmodelled.
            if mob.kind == MobKind::Wolf
                && mob.tamed
                && !mob.sitting
                && let Some(owner_id) = mob.owner
            {
                let owner_hit = self
                    .members
                    .get(&owner_id)
                    .and_then(|m| m.game.clone())
                    .and_then(|g| {
                        let og = g.lock().unwrap();
                        let tick = og.tick(now);
                        let (victim, vt) = og.last_hurt_mob?;
                        (victim != id
                            && tick.saturating_sub(vt) <= 100
                            && vt != mob.owner_hurt_target_seen
                            && self
                                .mobs
                                .entities
                                .get(&victim)
                                .is_some_and(|m| m.is_alive()))
                        .then_some((victim, vt))
                    });
                if let Some((victim, vt)) = owner_hit {
                    self.mobs.entities.insert(id, mob);
                    if let Some(m) = self.mobs.entities.get_mut(&id) {
                        m.anger_target = Some((victim, now + Duration::from_secs(60)));
                        m.owner_hurt_target_seen = vt;
                    }
                    mob = self.mobs.entities.remove(&id).unwrap();
                }
            }

            // AI goal decision
            let mut desired_xz = [0.0, 0.0];
            let mut melee_hit: Option<(i32, f32, i32)> = None;
            let mut shoot_arrow: Option<([f64; 3], [f64; 3])> = None;
            // `Drowned` throws a trident (not an arrow) — picks the
            // projectile kind and sound at the spawn site.
            let mut throw_trident = false;
            let mut explode_pos: Option<([f64; 3], f32)> = None;
            let mut acting = Vec::new();

            let mut navigation_goal = None;
            let grazing = mob.tick_grazing(id, ctx, now);
            if !grazing.is_empty() {
                self.broadcast_mob(&mob.viewers, grazing);
            }
            let was_drawing = mob
                .bow
                .as_ref()
                .is_some_and(|bow| bow.drawing_since.is_some());
            let able_to_move = mob.death_at.is_none()
                && !mob.no_ai
                && !mob.motion_sync.impact
                && !mob
                    .coat
                    .as_ref()
                    .is_some_and(husbandry::SheepCoat::is_grazing);
            let mut swelling =
                mob.ignited || (mob.swelling && !able_to_move && mob.death_at.is_none());
            let mut aggressive = mob.aggressive && !able_to_move && mob.death_at.is_none();
            // `OwnerHurtByTargetGoal` / `HurtByTargetGoal`: a tamed wolf
            // is neutral until provoked, then engages the anger target
            // while the anger lasts. It is not `is_hostile`, so gate it
            // on the anger target.
            let wolf_angry = mob.kind == MobKind::Wolf
                && !mob.sitting
                && mob.anger_target.is_some_and(|(_, until)| now < until);
            // `NeutralMob.isAngryAtAllPlayers`: `universal_anger` on +
            // a player attacker left no persistent target
            // (`ResetUniversalAngerTargetGoal.start`) — the wolf's
            // `NearestAttackableTargetGoal<Player>` (`isAngryAt`) hates
            // every valid player while the 600-tick timer runs.
            let wolf_universal = mob.kind == MobKind::Wolf
                && mob.anger_target.is_none()
                && mob.anger_players_until.is_some_and(|u| now < u);
            // `NeutralMob`: a summoned bee with `AngerTime`/`angry_at` is
            // angry at that entity and targets it.
            let bee_angry =
                mob.kind == MobKind::Bee && mob.anger_target.is_some_and(|(_, until)| now < until);
            // `SpiderTargetGoal.canUse` (`Spider.java:213-225`):
            // `getLightLevelDependentMagicValue() >= 0.5F` disables
            // targeting — a spider under open sky at day stays neutral.
            // LIMIT: the true magic value is raw brightness at the block
            // position /15; daytime+sky exposure is the port's proxy.
            let spider_dark = mob.kind != MobKind::Spider
                || !(daytime && exposed_to_sky(&ctx.terrain, mob.position));
            if able_to_move
                && spider_dark
                && (mob.kind.is_hostile()
                    || wolf_angry
                    || wolf_universal
                    || bee_angry
                    // `RamTarget`: a goat rams the nearest living entity
                    // unconditionally — not `is_hostile` (the peaceful
                    // despawn/summon/sleep gates must not include it).
                    || mob.kind == MobKind::Goat)
            {
                let nearest = if bee_angry || (mob.kind == MobKind::Wolf && !wolf_universal) {
                    // The persistent anger target is the only candidate
                    // (an angry bee never mob-aggroes): a player target,
                    // or — `OwnerHurtByTargetGoal` — the mob that hurt the
                    // owner.
                    let (aid, _) = mob.anger_target.expect("anger gate");
                    if let Some(&(pid, tp, dt)) = targets.iter().find(|&&(p, _, _)| p == aid) {
                        let d2 = (tp[0] - mob.position[0]).powi(2)
                            + (tp[1] - mob.position[1]).powi(2)
                            + (tp[2] - mob.position[2]).powi(2);
                        Some((d2, pid, tp, dt))
                    } else if mob.kind == MobKind::Wolf
                        && self.mobs.entities.get(&aid).is_some_and(|m| m.is_alive())
                    {
                        let tp = self.mobs.entities[&aid].position;
                        let dt = crate::damage::id("minecraft:mob_attack").unwrap_or(0);
                        let d2 = (tp[0] - mob.position[0]).powi(2)
                            + (tp[1] - mob.position[1]).powi(2)
                            + (tp[2] - mob.position[2]).powi(2);
                        Some((d2, aid, tp, dt))
                    } else {
                        None
                    }
                } else if wolf_universal {
                    // `isAngryAtAllPlayers`: every valid player, nearest
                    // first (the `targets` scan already excludes dead,
                    // non-survival and invisible players).
                    targets
                        .iter()
                        .map(|&(pid, tp, dt)| {
                            let d2 = (tp[0] - mob.position[0]).powi(2)
                                + (tp[1] - mob.position[1]).powi(2)
                                + (tp[2] - mob.position[2]).powi(2);
                            (d2, pid, tp, dt)
                        })
                        .filter(|&(d2, _, _, _)| d2 <= 256.0)
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                } else {
                    targets
                        .iter()
                        .map(|&(pid, tp, dt)| {
                            let d2 = (tp[0] - mob.position[0]).powi(2)
                                + (tp[1] - mob.position[1]).powi(2)
                                + (tp[2] - mob.position[2]).powi(2);
                            (d2, pid, tp, dt)
                        })
                        .filter(|&(d2, _, _, _)| d2 <= 256.0)
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                };

                if let Some((d2, pid, tp, dtype)) = nearest {
                    let dist = d2.sqrt().max(0.01);
                    let dx = (tp[0] - mob.position[0]) / dist;
                    let dz = (tp[2] - mob.position[2]) / dist;
                    mob.yaw = (-dx).atan2(dz).to_degrees() as f32;
                    let dy = (tp[1] + 1.0) - (mob.position[1] + 1.2);
                    mob.pitch = (-dy).atan2(dist).to_degrees() as f32;

                    let eye = [
                        mob.position[0],
                        mob.position[1] + mob.kind.dims().1 * 0.85,
                        mob.position[2],
                    ];
                    let target_eye = [tp[0], tp[1] + 1.4, tp[2]];
                    let can_see = visible_line(&ctx.terrain, eye, target_eye);
                    match mob.kind {
                        // `MeleeAttackGoal` — the wither skeleton melee is
                        // the zombie pattern plus the on-hit `WITHER`
                        // effect applied where the hit lands.
                        MobKind::Zombie
                        | MobKind::Husk
                        | MobKind::Vindicator
                        | MobKind::IronGolem
                        | MobKind::WitherSkeleton
                        | MobKind::Wolf
                        // `MeleeAttackGoal` with `ATTACK_DAMAGE` 2.0
                        // (`Spider.createAttributes`: 868) — the spider
                        // melee is the zombie pattern.
                        | MobKind::Spider => {
                            let since = *mob.chasing_since.get_or_insert(now);
                            if dist > 1.2 || !can_see {
                                navigation_goal = Some((tp, 0.13));
                            }
                            // `HurtByTargetGoal`: an iron golem is neutral
                            // until hurt — it only engages the entity that
                            // punched it (and only that one).
                            let angry = mob.kind != MobKind::IronGolem
                                || mob
                                    .anger_target
                                    .is_some_and(|(aid, until)| now < until && aid == pid);
                            if angry && can_see && dist <= 1.7 && now >= mob.attack_cd_until {
                                mob.attack_cd_until = now + Duration::from_millis(1000);
                                // `IronGolem.doHurtTarget` replaces the
                                // damage: `ATTACK_DAMAGE / 2 +
                                // nextInt(ATTACK_DAMAGE)` (attribute 15),
                                // bypassing item modifiers. Other melee
                                // kinds: `Mob.doHurtTarget` — ATTACK_DAMAGE
                                // base plus the held item's main-hand
                                // modifier (the catalog `attack` carries
                                // the player base 1), then
                                // `EnchantmentHelper.modifyDamage` (the
                                // player victim is neither undead nor
                                // arthropod).
                                let mut dmg = if mob.kind == MobKind::IronGolem {
                                    7.5 + super::entities::random_below(15) as f32
                                } else {
                                    mob.kind.attack_damage()
                                        + mob.equipment.map_or(0.0, |e| {
                                            e.info().map_or(0.0, |i| i.attack - 1.0)
                                        })
                                };
                                if mob.kind != MobKind::IronGolem
                                    && let Some(eq) = mob.equipment
                                {
                                    dmg = crate::enchant::modify_damage(
                                        eq,
                                        crate::enchant::Victim::default(),
                                        dmg,
                                    );
                                }
                                melee_hit = Some((pid, dmg, dtype));
                            }
                            aggressive = now >= since + Duration::from_millis(250)
                                && mob.attack_cd_until.saturating_duration_since(now)
                                    < Duration::from_millis(500);
                        }
                        // `GuardianAttackGoal` — the beam: a target further
                        // than 3 blocks away (`GuardianAttackSelector` /
                        // `canContinueToUse`) with line of sight. `attackTime`
                        // starts at −10 (`start`); entity event 21 goes out
                        // at 0 and at `getAttackDuration()` (80; the elder
                        // 60) the magic part and `doHurtTarget` land in the
                        // same tick — the magic hit opens the hurt window, so
                        // the melee lands as the difference with no second
                        // DamageEvent and the total is the scaled melee.
                        MobKind::Guardian | MobKind::ElderGuardian => {
                            let elder = mob.kind == MobKind::ElderGuardian;
                            let duration = if elder { 60 } else { 80 };
                            // `canContinueToUse`: `isElderGuardian() ||
                            // distanceToSqr > 9` — the elder keeps beaming
                            // at any range; only the guardian drops the
                            // goal within 3 blocks. `tick` clears the target
                            // without line of sight.
                            if (!elder && d2 <= 9.0) || !can_see {
                                // `stop()` / `setTarget(null)`: the goal
                                // drops and `attackTime` resets.
                                mob.beam_ticks = None;
                            } else {
                                let t = mob.beam_ticks.unwrap_or(-10) + 1;
                                if t == 0 {
                                    self.broadcast_mob(
                                        &mob.viewers,
                                        vec![pvp::entity_event(id, 21)],
                                    );
                                    mob.beam_ticks = Some(t);
                                } else if t >= duration {
                                    let mut magic = 1.0f32;
                                    if self.rules.difficulty() == 3 {
                                        magic += 2.0;
                                    }
                                    if elder {
                                        magic += 2.0;
                                    }
                                    // The magic part first: its DamageEvent
                                    // (`indirect_magic`, guardian/guardian)
                                    // opens the 10-tick window the melee
                                    // part lands inside.
                                    self.apply_beam_magic_hit(id, pid, magic, now);
                                    melee_hit = Some((pid, mob.kind.attack_damage(), dtype));
                                    // `setTarget(null)`: the goal stops and
                                    // `attackTime` resets (the nearest-target
                                    // scan re-selects on a later tick).
                                    mob.beam_ticks = None;
                                } else {
                                    mob.beam_ticks = Some(t);
                                }
                            }
                        }
                        // `SkeletonRangedAttackGoal` (`Skeleton.java`):
                        // the registry `Skeleton` plus the `Bogged`/`Stray`
                        // spec archers (both extend `Skeleton`).
                        MobKind::Skeleton | MobKind::Stray | MobKind::Spec(_)
                            if mob.kind.is_bow_archer() =>
                        {
                            aggressive = true;
                            let mut bow = mob.bow.take().expect("skeleton bow goal");
                            bow.visible_ticks = if can_see {
                                (bow.visible_ticks.max(0) + 1).min(20)
                            } else {
                                (bow.visible_ticks.min(0) - 1).max(-61)
                            };
                            if dist <= 15.0 && bow.visible_ticks >= 20 {
                                bow.strafe_ticks += 1;
                                if bow.strafe_ticks >= 20 {
                                    bow.right ^= mob.random_fraction() < 0.3;
                                    bow.retreat ^= mob.random_fraction() < 0.3;
                                    bow.strafe_ticks = 0;
                                }
                                if d2 < 225.0 * 0.25 {
                                    bow.retreat = true;
                                } else if d2 > 225.0 * 0.75 {
                                    bow.retreat = false;
                                }
                                let forward = if bow.retreat { -0.05 } else { 0.05 };
                                let side = if bow.right { 0.05 } else { -0.05 };
                                desired_xz = [dx * forward - dz * side, dz * forward + dx * side];
                            } else {
                                bow.strafe_ticks = 0;
                                navigation_goal = Some((tp, 0.12));
                            }
                            if let Some(since) = bow.drawing_since {
                                if bow.visible_ticks < -60 {
                                    bow.drawing_since = None;
                                } else if can_see && now >= since + Duration::from_secs(1) {
                                    bow.drawing_since = None;
                                    mob.attack_cd_until = now + mob.post_shot_cooldown;
                                    shoot_arrow = Some(mob.skeleton_arrow(tp, arrow_uncertainty));
                                }
                            } else if now >= mob.attack_cd_until && bow.visible_ticks >= -60 {
                                bow.drawing_since = Some(now);
                            }
                            mob.bow = Some(bow);
                        }
                        MobKind::Creeper => {
                            // `Creeper.tick` (:133-135): `isIgnited` forces
                            // `setSwellDir(1)` every tick; proximity only
                            // gates the non-ignited start.
                            swelling = mob.ignited
                                || (can_see
                                    && dist <= if mob.swelling { 7.0 } else { 3.0 });
                            if swelling {
                                mob.path.clear();
                                mob.repath_at = now;
                            } else {
                                navigation_goal = Some((tp, 0.12));
                            }
                        }
                        MobKind::Drowned => {
                            // `DrownedTridentAttackGoal` (a `RangedAttackGoal`,
                            // interval 40, radius 10): a drowned holding a
                            // trident throws it at a player it can see within
                            // 10 blocks. `Drowned.performRangedAttack` aims
                            // exactly like the skeleton (`Projectile.shoot`
                            // with the `+ dist * 0.2` lift at speed 1.6).
                            let has_trident = mob.equipment.is_some_and(|e| {
                                e.info().is_some_and(|i| i.name.contains("trident"))
                            });
                            let engaged = has_trident && can_see && dist <= 10.0;
                            if engaged {
                                aggressive = true;
                                if now >= mob.attack_cd_until {
                                    mob.attack_cd_until = now + Duration::from_millis(2000);
                                    throw_trident = true;
                                    shoot_arrow = Some(mob.skeleton_arrow(tp, arrow_uncertainty));
                                }
                            } else if dist > 1.2 || !can_see {
                                navigation_goal = Some((tp, 0.13));
                            }
                        }
                        // `RamTarget.tick` — the goat ram is a plain melee:
                        // `hurtServer(noAggroMobAttack(goat), ATTACK_DAMAGE)`
                        // (2.0, `Goat.createAttributes`); the damage type is
                        // `mob_attack_no_aggro`, not `mob_attack`. A summoned
                        // goat has no `RAM_COOLDOWN_TICKS` memory, so it
                        // rams at once (LIMIT: no charge animation).
                        MobKind::Goat => {
                            if dist > 1.2 || !can_see {
                                navigation_goal = Some((tp, 0.13));
                            }
                            if can_see && dist <= 1.7 && now >= mob.attack_cd_until {
                                mob.attack_cd_until = now + Duration::from_millis(1000);
                                melee_hit = Some((
                                    pid,
                                    mob.kind.attack_damage(),
                                    crate::damage::id("minecraft:mob_attack_no_aggro").unwrap_or(0),
                                ));
                            }
                        }
                        // `Bee.doHurtTarget` — the sting: ATTACK_DAMAGE 2
                        // as `sting` (cause = direct = the bee). The landed
                        // tail (stinger count, poison, HAS_STUNG, sound,
                        // `stopBeingAngry`) lands at the melee application
                        // site below.
                        MobKind::Bee => {
                            if dist > 1.2 || !can_see {
                                navigation_goal = Some((tp, 0.13));
                            }
                            if bee_angry && can_see && dist <= 1.7 && now >= mob.attack_cd_until {
                                mob.attack_cd_until = now + Duration::from_millis(1000);
                                melee_hit = Some((
                                    pid,
                                    mob.kind.attack_damage(),
                                    crate::damage::id("minecraft:sting").unwrap_or(0),
                                ));
                            }
                        }
                        _ => {}
                    }
                } else {
                    mob.chasing_since = None;
                    if let Some(bow) = &mut mob.bow {
                        *bow = BowGoal::default();
                    }
                    step_wander(&mut mob, now);
                    desired_xz = mob.wander_dir;
                }
            } else if able_to_move {
                // `AnimalMakeLove.tick` / `BreedGoal.tick`: a love pair
                // walks to each other (`speedModifier` 1.0) instead of
                // wandering; the spawn/finalize happens inside.
                match self.sim_breed_step(id, &mut mob, &pos_by_id, now) {
                    Some(dir) => desired_xz = dir,
                    None => {
                        step_wander(&mut mob, now);
                        let speed = if mob.panic_until.is_some_and(|u| now < u) {
                            2.2
                        } else {
                            1.0
                        };
                        desired_xz = [mob.wander_dir[0] * speed, mob.wander_dir[1] * speed];
                    }
                }
            }

            if mob.aggressive != aggressive {
                mob.aggressive = aggressive;
                acting.push(pvp::mob_aggressive(id, aggressive));
            }
            if mob.swelling != swelling {
                mob.swelling = swelling;
                acting.push(pvp::creeper_meta(
                    id,
                    if swelling { 1 } else { -1 },
                    mob.powered,
                    mob.ignited,
                ));
            }
            if swelling {
                if mob.swell_ticks == 0 {
                    self.sim_mob_sound(mob.position, "minecraft:entity.creeper.primed", true, 0.5);
                }
                mob.swell_ticks += 1;
                if mob.swell_ticks >= mob.max_swell {
                    // `Creeper.explodeCreeper`: `level.explode(this, x, y, z,
                    // explosionRadius · (powered ? 2 : 1), MOB)` at the feet.
                    explode_pos = Some((
                        mob.position,
                        mob.blast_radius * if mob.powered { 2.0 } else { 1.0 },
                    ));
                }
            } else {
                mob.swell_ticks = (mob.swell_ticks - 1).max(0);
            }
            if let Some((ep, radius)) = explode_pos {
                // `Creeper.explodeCreeper` runs `level.explode(this, ...)`
                // BEFORE `this.discard()`: while the blast processes, the
                // creeper is still a resolvable entity — victim deaths read
                // it (the `DamageSource` holds the object reference; the
                // death message names it via the store, and
                // `Creeper.killedEntity` gates on its power). Re-insert for
                // the blast, remove after (the discard). LIMIT: the
                // RemoveEntities packet keeps its pre-blast position.
                let viewers = mob.viewers.clone();
                self.mobs.entities.insert(id, mob);
                self.mob_despawn(id, viewers);
                let griefing = self.rules.bool(crate::gamerules::Rule::MobGriefing);
                // `Creeper.explodeCreeper` → `level.explode(this, ...)`:
                // the blast attributes to the creeper itself
                // (`Explosion.getIndirectSourceEntity`).
                self.sim_explode_radius(ep, radius, griefing, ctx, now, None, Some((id, id)));
                self.mobs.entities.remove(&id);
                continue;
            }
            let drawing = mob
                .bow
                .as_ref()
                .is_some_and(|bow| bow.drawing_since.is_some());
            if drawing != was_drawing {
                acting.push(pvp::living_flags(id, u8::from(drawing)));
            }

            let mut jump = false;
            if let Some((goal, speed)) = navigation_goal {
                if now >= mob.repath_at && (mob.on_ground || in_water) {
                    mob.path = path_to(&ctx.terrain, mob.kind, mob.position, goal);
                    mob.repath_at = now + Duration::from_millis(400);
                }
                while let Some(&node) = mob.path.front() {
                    let point = node_center(node);
                    let dx = point[0] - mob.position[0];
                    let dz = point[2] - mob.position[2];
                    let distance = dx.hypot(dz);
                    if distance < 0.17 && (point[1] - mob.position[1]).abs() < 0.2 {
                        mob.path.pop_front();
                        continue;
                    }
                    if distance > 0.0001 {
                        desired_xz = [dx * speed / distance, dz * speed / distance];
                        jump = mob.on_ground
                            && mob.velocity[1] <= 0.0
                            && point[1] > mob.position[1] + 0.5;
                    }
                    break;
                }
                // Finish the chase at the player's position instead of the center of their block.
                if mob.path.is_empty() && (goal[1] - mob.position[1]).abs() < 0.3 {
                    let dx = goal[0] - mob.position[0];
                    let dz = goal[2] - mob.position[2];
                    let distance = dx.hypot(dz);
                    if (0.01..=1.5).contains(&distance)
                        && safe_foothold(
                            &ctx.terrain,
                            mob.kind,
                            [goal[0], mob.position[1], goal[2]],
                        )
                        && resolve_box(mob.aabb(), [dx, 0.0, dz], false, |p| ctx.terrain.block(p))
                            .is_some_and(|result| !result.collided)
                    {
                        desired_xz = [dx * speed / distance, dz * speed / distance];
                    }
                }
                if mob.kind == MobKind::Zombie && desired_xz != [0.0; 2] {
                    mob.yaw = (-desired_xz[0]).atan2(desired_xz[1]).to_degrees() as f32;
                }
            } else if able_to_move && mob.on_ground && desired_xz != [0.0; 2] {
                let mut ahead = mob.position;
                let speed = desired_xz[0].hypot(desired_xz[1]);
                ahead[0] += desired_xz[0] / speed * 0.63;
                ahead[2] += desired_xz[1] / speed * 0.63;
                if !safe_foothold(&ctx.terrain, mob.kind, ahead) {
                    desired_xz = [0.0; 2];
                    mob.wander_until = now + Duration::from_millis(200);
                }
            }

            // `Entity.setNoGravity` sets `noPhysics`: the physics tick
            // (gravity + motion integration) does not run. `NoAI` skips
            // `aiStep` entirely, so `travelInAir`/`travelInWater` never
            // run either — a NoAI mob holds its motion and never moves
            // (`edge_phys_motion`: "NoAI mobs never move").
            if !mob.no_gravity && !mob.no_ai {
                step_mob_motion(
                    &mut mob,
                    &ctx.terrain,
                    desired_xz,
                    jump,
                    able_to_move,
                    [water, lava],
                );
            }

            // Spawn after the update: a new viewer starts at the delta base
            // the other viewers' packets just moved to.
            let mut update = mob.movement_packets(id, now);
            let spawn = mob.spawn_packets(id);
            update.append(&mut acting);
            // A client entering range during the brief death animation has no live mob to spawn.
            if mob.death_at.is_some() {
                if !update.is_empty() {
                    self.broadcast_mob(&mob.viewers, update);
                }
                self.mobs.entities.insert(id, mob);
                continue;
            }
            self.sync_mob_viewers(id, mob.position, &mut mob.viewers, &spawn, &update);
            let shoot_pitch =
                shoot_arrow.map(|_| (1.0 / (mob.random_fraction() * 0.4 + 0.8)) as f32);
            let mob_position = mob.position;
            let mob_kind = mob.kind;
            self.mobs.entities.insert(id, mob);

            // `mob_attack` scales `when_caused_by_living_non_player`.
            if let Some((pid, dmg, dtype)) = melee_hit
                .map(|(p, d, t)| (p, self.rules.scale_damage(d), t))
                .filter(|h| h.1 > 0.0)
            {
                // `MeleeAttackGoal.checkAndPerformAttack` swings before
                // `doHurtTarget`; the animation goes to tracking players and
                // excludes the swinging mob itself.
                let viewers = self.mobs.entities[&id].viewers.clone();
                let mut swing_pkts = vec![pvp::swing(id, 0)];
                if self
                    .mobs
                    .entities
                    .get(&id)
                    .is_some_and(|m| m.kind == MobKind::IronGolem)
                {
                    // `IronGolem.doHurtTarget`: `broadcastEntityEvent(4)`
                    // in the hit tick (the animation + attack sound).
                    swing_pkts.push(pvp::entity_event(id, 4));
                }
                self.broadcast_mob(&viewers, swing_pkts);
                if !self.members.contains_key(&pid) {
                    // `Mob.doHurtTarget` on a mob victim
                    // (`OwnerHurtByTargetGoal` retaliation): the attacker
                    // is direct and causing alike; `hurtServer` →
                    // `broadcastDamageEvent` on the victim carries the
                    // `mob_attack` event. LIMIT: no knockback integration
                    // and no equipment post-attack effects on mob victims.
                    self.hurt_mob(
                        pid,
                        dmg,
                        true,
                        false,
                        now,
                        Some((dtype, id, id)),
                        |m, _fresh| (m.velocity, Vec::new()),
                    );
                // Player victim: `apply_damage` sends the
                // `dealDefaultKnockback` + `causeExtraKnockback` +
                // travel-step velocity itself.
                } else if self.apply_damage_from(
                    pid,
                    dmg,
                    gameplay::HitSource {
                        damage_type: dtype,
                        causing: id,
                        direct: id,
                        by_player: false,
                        living: true,
                    },
                    true,
                ) {
                    // `ItemStack.postHurtEnemy`: Fire Aspect ignites the
                    // victim of a landed hit (a blocked hit returns false
                    // and applies no post-attack effects).
                    if let Some(eq) = self.mobs.entities.get(&id).and_then(|m| m.equipment) {
                        let ticks = crate::enchant::fire_aspect_ticks(eq);
                        if ticks > 0 {
                            self.ignite_player(pid, ticks);
                        }
                    }
                    // `WitherSkeleton.doHurtTarget`: a landed melee hit also
                    // applies `WITHER` (amp 0, 200 ticks) to the victim; a
                    // rejected hit returns before the effect.
                    if self
                        .mobs
                        .entities
                        .get(&id)
                        .is_some_and(|m| m.kind == MobKind::WitherSkeleton)
                    {
                        self.apply_wither_effect(pid, now);
                    }
                    // `Husk.doHurtTarget`: an empty main hand applies
                    // `HUNGER` for `140 * (int) effectiveDifficulty` ticks.
                    // LIMIT: fresh-world effective difficulty (`id * 0.75`;
                    // the test world is < 72000 game time, so the global and
                    // local scales are zero — the test's own precondition).
                    if self.mobs.entities.get(&id).is_some_and(|m| {
                        m.kind == MobKind::Husk && m.equipment.is_none_or(|e| e.info().is_none())
                    }) {
                        let eff = (self.rules.difficulty() as f32 * 0.75) as i32;
                        self.apply_hunger_effect(pid, 140 * eff, now);
                    }
                    // `Bee.doHurtTarget` tail: a landed sting syncs the
                    // victim's stinger count (`LivingEntity`
                    // `DATA_STINGER_COUNT` 13), poisons per difficulty
                    // (10 s NORMAL / 18 s HARD, amp 0 — EASY none), sets
                    // the bee's `HAS_STUNG` flag (Bee data index 18,
                    // bit 4), plays the sting sound and clears the anger
                    // (`stopBeingAngry`); the death clock starts.
                    if self
                        .mobs
                        .entities
                        .get(&id)
                        .is_some_and(|m| m.kind == MobKind::Bee)
                    {
                        self.critical(
                            pid,
                            gameplay::Delivery::packets(
                                None,
                                vec![pvp::entity_data_int(pid, 13, 1)],
                            ),
                        );
                        let dur = match self.rules.difficulty() {
                            2 => 200,
                            3 => 360,
                            _ => 0,
                        };
                        if dur > 0 {
                            self.apply_potion_effect(
                                pid,
                                crate::effects::EffectKind::Poison,
                                0,
                                dur,
                                now,
                            );
                        }
                        if let Some((viewers, pos)) = self.mobs.entities.get_mut(&id).map(|m| {
                            m.stung_time = Some(0);
                            m.anger_target = None;
                            (m.viewers.clone(), m.position)
                        }) {
                            self.broadcast_mob(&viewers, vec![pvp::entity_data_byte(id, 18, 4)]);
                            self.sim_mob_sound(pos, "minecraft:entity.bee.sting", false, 1.0);
                        }
                    }
                }
            }
            if let Some(((eye, vel), pitch)) = shoot_arrow.zip(shoot_pitch)
                && self
                    .sim_spawn_arrow(
                        id,
                        eye,
                        vel,
                        2.0,
                        false,
                        throw_trident,
                        0,
                        0,
                        // `Bogged`/`Stray` status arrows at full
                        // duration; every other archer fires plain.
                        mob_kind
                            .status_arrow()
                            .map_or(super::entities::ArrowPayload::None, |(k, a, d)| {
                                super::entities::ArrowPayload::MobEffect(k, a, d)
                            }),
                        now,
                    )
                    .is_some()
            {
                self.sim_mob_sound(
                    mob_position,
                    if throw_trident {
                        "minecraft:entity.drowned.shoot"
                    } else {
                        "minecraft:entity.skeleton.shoot"
                    },
                    true,
                    pitch,
                );
            }
        }
    }
}

fn step_mob_motion(
    mob: &mut Mob,
    terrain: &TerrainSnapshot,
    desired_xz: [f64; 2],
    jump: bool,
    able_to_move: bool,
    [water, lava]: [f64; 2],
) {
    let grounded = mob.on_ground;
    let drag = if water > 0.0 {
        f64::from(0.8_f32)
    } else if lava > 0.0 {
        0.5
    } else if grounded {
        f64::from(0.6_f32 * 0.91_f32)
    } else {
        f64::from(0.91_f32)
    };
    // The input acceleration and damage impulse share one velocity vector.
    let vertical = if jump {
        f64::from(0.42_f32)
    } else {
        mob.velocity[1]
    };
    let vertical = if grounded && vertical.abs() < 0.003 {
        -0.08
    } else {
        vertical
    };
    let motion = [
        mob.velocity[0] + desired_xz[0] * (1.0 - drag),
        vertical,
        mob.velocity[2] + desired_xz[1] * (1.0 - drag),
    ];
    if let Some(resolved) = resolve_box(mob.aabb(), motion, grounded && able_to_move, |p| {
        terrain.block(p)
    }) {
        mob.velocity = motion;
        for (axis, requested) in motion.into_iter().enumerate() {
            mob.position[axis] += resolved.delta[axis];
            if (resolved.delta[axis] - requested).abs() > 1e-6 {
                mob.velocity[axis] = 0.0;
            }
        }
        mob.on_ground = resolved.grounded;
    }
    mob.velocity[1] = if water > 0.0 {
        // FloatGoal gets an upward impulse only while swimming.
        (mob.velocity[1] + 0.04) * f64::from(0.8_f32)
    } else if lava > 0.0 {
        mob.velocity[1] * 0.5 - 0.02
    } else {
        (mob.velocity[1] - 0.08) * f64::from(0.98_f32)
    };
    for axis in [0, 2] {
        mob.velocity[axis] *= drag;
        if mob.velocity[axis].abs() < 0.003 {
            mob.velocity[axis] = 0.0;
        }
    }
}

fn mob_box(kind: MobKind, p: [f64; 3]) -> Aabb {
    let (half_width, height) = kind.dims();
    Aabb {
        min: [p[0] - half_width, p[1], p[2] - half_width],
        max: [p[0] + half_width, p[1] + height, p[2] + half_width],
    }
}

pub(super) fn exposed_to_sky(terrain: &TerrainSnapshot, position: [f64; 3]) -> bool {
    let [x, y, z] = position.map(|axis| axis.floor() as i32);
    let eyes = (position[1] + 1.74).floor() as i32;
    (y.max(eyes)..=terrain.base.bounds.max[1])
        .all(|height| terrain.block([x, height, z]).info().opacity == 0)
}

fn clear_box(terrain: &TerrainSnapshot, body: Aabb) -> bool {
    for y in ((body.min[1] - 0.5).floor() as i32)..=(body.max[1].floor() as i32) {
        for x in (body.min[0].floor() as i32)..=(body.max[0].floor() as i32) {
            for z in (body.min[2].floor() as i32)..=(body.max[2].floor() as i32) {
                let cell = [f64::from(x), f64::from(y), f64::from(z)];
                if terrain.block([x, y, z]).info().boxes.iter().any(|shape| {
                    body.intersects(Aabb {
                        min: std::array::from_fn(|i| cell[i] + shape[i]),
                        max: std::array::from_fn(|i| cell[i] + shape[i + 3]),
                    })
                }) {
                    return false;
                }
            }
        }
    }
    true
}

fn safe_foothold(terrain: &TerrainSnapshot, kind: MobKind, point: [f64; 3]) -> bool {
    let node = point.map(|v| v.floor() as i32);
    let feet = terrain.block(node);
    if !terrain.base.bounds.contains(node) || feet.is_lava() || feet.is_fire() {
        return false;
    }
    let body = mob_box(kind, point);
    clear_box(terrain, body)
        && resolve_box(body, [0.0, -0.15, 0.0], false, |p| terrain.block(p))
            .is_some_and(|r| r.grounded)
}

fn node_center(cell: [i32; 3]) -> [f64; 3] {
    [
        f64::from(cell[0]) + 0.5,
        f64::from(cell[1]),
        f64::from(cell[2]) + 0.5,
    ]
}

fn path_to(
    terrain: &TerrainSnapshot,
    kind: MobKind,
    start: [f64; 3],
    goal: [f64; 3],
) -> VecDeque<[i32; 3]> {
    let start = [
        start[0].floor() as i32,
        start[1].round() as i32,
        start[2].floor() as i32,
    ];
    let goal = goal.map(|v| v.floor() as i32);
    let distance = |cell: [i32; 3]| {
        let [dx, dy, dz] = std::array::from_fn(|axis| (goal[axis] - cell[axis]).abs());
        10 * dx.max(dz) + 4 * dx.min(dz) + 10 * dy
    };
    let mut frontier = BinaryHeap::from([Reverse((distance(start), 0_i32, start))]);
    let mut visited = HashMap::from([(start, (0_i32, start))]);
    let mut nearest = start;
    for _ in 0..96 {
        let Some(Reverse((_, cost, cell))) = frontier.pop() else {
            break;
        };
        if cost != visited[&cell].0 {
            continue;
        }
        if distance(cell) < distance(nearest) {
            nearest = cell;
        }
        if cell == goal {
            break;
        }
        for [dx, dz] in [
            [1, 0],
            [-1, 0],
            [0, 1],
            [0, -1],
            [1, 1],
            [-1, 1],
            [1, -1],
            [-1, -1],
        ] {
            let diagonal = dx != 0 && dz != 0;
            for dy in [0_i32, 1, -1] {
                let next = [cell[0] + dx, cell[1] + dy, cell[2] + dz];
                let cost = cost + if diagonal { 14 } else { 10 } + 10 * dy.abs();
                if (diagonal
                    && (dy != 0
                        || !safe_foothold(terrain, kind, node_center([next[0], cell[1], cell[2]]))
                        || !safe_foothold(terrain, kind, node_center([cell[0], cell[1], next[2]]))))
                    || visited.get(&next).is_some_and(|&(old, _)| old <= cost)
                    || !safe_foothold(terrain, kind, node_center(next))
                {
                    continue;
                }
                let mut high = node_center(cell);
                high[1] += f64::from(dy.max(0));
                let body = mob_box(kind, high);
                if !clear_box(terrain, body)
                    || !resolve_box(body, [f64::from(dx), 0.0, f64::from(dz)], false, |p| {
                        terrain.block(p)
                    })
                    .is_some_and(|r| !r.collided)
                {
                    continue;
                }
                visited.insert(next, (cost, cell));
                frontier.push(Reverse((cost + distance(next), cost, next)));
                break;
            }
        }
    }
    let mut path = VecDeque::new();
    while nearest != start {
        path.push_front(nearest);
        nearest = visited[&nearest].1;
    }
    path
}

fn visible_line(terrain: &TerrainSnapshot, from: [f64; 3], to: [f64; 3]) -> bool {
    let steps = ((0..3)
        .map(|i| (to[i] - from[i]).powi(2))
        .sum::<f64>()
        .sqrt()
        * 12.0)
        .ceil() as u32;
    (1..steps).all(|step| {
        let t = f64::from(step) / f64::from(steps);
        let p: [f64; 3] = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t);
        let cell = p.map(|v| v.floor() as i32);
        let inside = std::array::from_fn::<_, 3, _>(|i| p[i] - f64::from(cell[i]));
        !terrain
            .block(cell)
            .info()
            .boxes
            .iter()
            .any(|shape| (0..3).all(|i| (shape[i]..shape[i + 3]).contains(&inside[i])))
    })
}

fn step_wander(mob: &mut Mob, now: Instant) {
    if now >= mob.wander_until {
        let secs = 2 + (mob.next_u8() % 3) as u64;
        mob.wander_until = now + Duration::from_secs(secs);
        let choice = mob.next_u8() % 3;
        if choice == 0 {
            mob.wander_dir = [0.0, 0.0];
        } else {
            let angle = f64::from(mob.next_u8()) * (std::f64::consts::TAU / 256.0);
            mob.wander_dir = [angle.cos() * 0.08, angle.sin() * 0.08];
            mob.yaw = (-mob.wander_dir[0]).atan2(mob.wander_dir[1]).to_degrees() as f32;
        }
    }
}

/// `WitherRoseBlock.mayPlaceOn`: `#supports_wither_rose` =
/// `#supports_vegetation` (= `#substrate_overworld` ∪ `farmland`) plus
/// netherrack/soul_sand/soul_soil (`VegetationBlock.canSurvive` reads
/// `mayPlaceOn` on the block below).
fn rose_supports(m: Material) -> bool {
    matches!(
        m.info().name,
        "minecraft:dirt"
            | "minecraft:coarse_dirt"
            | "minecraft:rooted_dirt"
            | "minecraft:mud"
            | "minecraft:muddy_mangrove_roots"
            | "minecraft:moss_block"
            | "minecraft:pale_moss_block"
            | "minecraft:grass_block"
            | "minecraft:podzol"
            | "minecraft:mycelium"
            | "minecraft:farmland"
            | "minecraft:netherrack"
            | "minecraft:soul_sand"
            | "minecraft:soul_soil"
    )
}

#[cfg(test)]
#[tokio::test]
async fn navigation_routes_around_a_closed_door() {
    use smolmc_world::Material;
    let edits = (-1..=1)
        .flat_map(|z| {
            (64..=65).map(move |y| {
                let state = if z == 0 {
                    Material::oak_door(3, y == 64, false, false)
                } else {
                    Material::Stone
                };
                ([8, y, 8 + z], state)
            })
        })
        .collect();
    let terrain = crate::m1d_probe::terrain_with_edits(edits).await;
    let start = [6.5, 64.0, 8.5];
    let goal = [10.5, 64.0, 8.5];
    assert!(!visible_line(&terrain, [6.5, 65.2, 8.5], [10.5, 65.2, 8.5]));
    let path = path_to(&terrain, MobKind::Zombie, start, goal);
    assert_eq!(path.back(), Some(&[10, 64, 8]));
    assert!(
        path.iter()
            .any(|&[x, y, z]| x == 8 && y == 64 && (z <= 6 || z >= 10))
    );
    assert!(!path.contains(&[8, 64, 8]));
}

#[cfg(test)]
#[tokio::test]
async fn zombie_chase_is_diagonal_on_open_ground() {
    let terrain = crate::m1d_probe::terrain_with_edits(Vec::new()).await;
    let path = path_to(
        &terrain,
        MobKind::Zombie,
        [6.5, 64.0, 6.5],
        [9.5, 64.0, 9.5],
    );
    assert_eq!(path, [[7, 64, 7], [8, 64, 8], [9, 64, 9]]);
}

#[cfg(test)]
#[tokio::test]
async fn grounded_hit_uses_ground_drag_and_sends_the_first_displacement_promptly() {
    let terrain = crate::m1d_probe::terrain_with_edits(Vec::new()).await;
    let now = Instant::now();
    let mut index = InstanceDir::new(Arc::default());
    let id = index
        .sim_spawn_mob(MobKind::Cow, [8.5, 64.0, 8.5], None, None, now)
        .unwrap();
    {
        let mob = index.mobs.entities.get_mut(&id).unwrap();
        mob.on_ground = true;
        mob.motion_sync.pose.on_ground = true;
        mob.velocity[1] = -0.08 * f64::from(0.98_f32);
    }
    let source = EntitySnapshot {
        position: [7.5, 64.0, 8.5],
        rotation: [-90.0, 0.0],
        on_ground: true,
        crouching: false,
        sprinting: false,
    };
    assert!(index.mob_melee(
        id,
        1,
        source,
        2.0,
        0,
        gameplay::AttackKind::Strong,
        0.,
        false
    ));
    let mob = index.mobs.entities.get_mut(&id).unwrap();
    assert!(mob.motion_sync.impact);
    assert!((mob.velocity[1] - 0.3608).abs() < 1e-7);
    step_mob_motion(mob, &terrain, [0.0; 2], false, false, [0.0; 2]);
    assert!((mob.position[0] - 8.9).abs() < 1e-7);
    assert!((mob.velocity[0] - 0.2184).abs() < 1e-7);
    let packets = mob.movement_packets(id, now + Duration::from_millis(50));
    // A movement packet: `MoveEntity` Pos/PosRot delta or `EntityPositionSync`.
    assert!(
        packets
            .iter()
            .any(|packet| matches!(packet.first(), Some(&(0x23 | 0x36 | 0x37))))
    );
    assert!(
        mob.movement_packets(id, now + Duration::from_millis(100))
            .is_empty()
    );
}

#[cfg(test)]
#[test]
fn stronger_mob_hit_during_the_cooldown_only_deals_the_difference() {
    let now = Instant::now();
    let mut index = InstanceDir::new(Arc::default());
    let id = index
        .sim_spawn_mob(MobKind::Cow, [8.5, 64.0, 8.5], None, None, now)
        .unwrap();
    let impulse = [0.4, 0.0, 0.0];
    assert!(index.mob_hurt(id, 2.0, impulse, now));
    let second = now + Duration::from_millis(50);
    assert!(!index.mob_hurt(id, 2.0, impulse, second));
    assert!(index.mob_hurt(id, 3.0, impulse, second));
    assert_eq!(index.mobs.entities[&id].health, 7.0);
    assert_eq!(index.mobs.entities[&id].velocity, impulse);
    assert!(index.mob_hurt(id, 3.0, impulse, now + Duration::from_millis(500)));
    assert_eq!(index.mobs.entities[&id].health, 4.0);
}

/// EXT-6d site witnesses (F10 fire/lava): the fork consult inside
/// `Mob::tick_fire` — replacement application, inactive byte-identity,
/// Decline fallback, capability skip, payload-validation fallback,
/// first-wins promotion, zero-resource identity, the fire-immune guard
/// ordering and the foreign-variant boundary — driven synchronously
/// through the real mob pass (no async waits; the lava fixture reuses
/// the `ext6b_site_tests::AirSite` terrain-edit precedent).
///
/// VANILLA (analogue): `Entity.baseTick` (`unz/net/minecraft/world/entity/
/// Entity.java:582-592`) — while `remainingFireTicks > 0` and not
/// fire-immune, `% 20 == 0 && !isInLava()` deals `hurtServer(onFire,
/// 1.0F)` BEFORE the per-tick decrement (`:590`); `Entity.lavaHurt`
/// (`Entity.java:666-673`) deals `hurtServer(lava, 4.0F)` in lava;
/// `Entity.lavaIgnite` (`:660-664`) + `igniteForSeconds(15)` (`:685-687`)
/// set 300 fire ticks with max semantics (`igniteForTicks` `:689-695`);
/// `Mob.burnUndead` (`Mob.java:540-554`) ignites sun-burners for 8 s
/// (160 ticks). The 0.0-damage identity maps to the vanilla `None`
/// through the caller's `accepts_damage` `> 0.0` gate (the
/// `LivingEntity.hurtServer` damage-cooldown analogue,
/// `LivingEntity.java:1292-1306`). The fork seam REPLACES the damage
/// decision only behind [`crate::extensions::CAP_FORK_F10`]; the
/// inactive path is pinned by the parity tests, which stay green with
/// no registration (`entities/lifecycle_deep.rs`
/// `cow_summoned_with_fire_nbt_burns_for_8_ticks_of_damage` — Fire:160
/// → 8 on_fire hits of 1.0, health 10 → 2; `entities/mobs_deep.rs`
/// `phantom_burns_in_daylight`; `entities/ent_stock_witness3.rs`
/// `stock_cow_summoned_with_fire_nbt_burns_for_8_ticks_of_damage`).
#[cfg(test)]
mod ext6d_site_tests {
    use super::*;
    use crate::extensions::{
        CAP_FORK_F10, CAP_FORK_F13, ExtensionManifest, FireDamageUpdate, FireInput,
        ForkAuditOutcome, ForkDecision, ForkPayload, ForkProvider,
    };
    use smolmc_world::{BuiltinPreset, WorldProfile, collision::TerrainSnapshot, generate_world};
    use std::sync::Mutex as StdMutex;
    use std::sync::atomic::AtomicU64;

    /// Configurable F10 probe: records every consult's fire snapshot and
    /// returns the configured decision (Replace(FireDamage) / Decline /
    /// a foreign-variant payload for the site-boundary witness).
    struct FireProbe {
        manifest: ExtensionManifest,
        calls: AtomicU64,
        damage: StdMutex<f32>,
        decline: AtomicU64,
        wrong_variant: AtomicU64,
        last_fire: StdMutex<Option<FireInput>>,
    }
    impl FireProbe {
        fn new(name: &str, capabilities: u32) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities,
                },
                calls: AtomicU64::new(0),
                damage: StdMutex::new(0.0),
                decline: AtomicU64::new(0),
                wrong_variant: AtomicU64::new(0),
                last_fire: StdMutex::new(None),
            })
        }
        fn set_damage(&self, damage: f32) {
            *self.damage.lock().unwrap() = damage;
        }
        fn set_decline(&self) {
            self.decline.store(1, std::sync::atomic::Ordering::Relaxed);
        }
        fn set_wrong_variant(&self) {
            self.wrong_variant
                .store(1, std::sync::atomic::Ordering::Relaxed);
        }
        fn calls(&self) -> u64 {
            self.calls.load(std::sync::atomic::Ordering::Relaxed)
        }
        fn last_fire(&self) -> Option<FireInput> {
            *self.last_fire.lock().unwrap()
        }
    }
    impl ForkProvider for FireProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn fork(&self, ctx: &ForkContext<'_>) -> ForkDecision<'_> {
            self.calls
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            *self.last_fire.lock().unwrap() = Some(*ctx.fire);
            if self.decline.load(std::sync::atomic::Ordering::Relaxed) != 0 {
                return ForkDecision::Decline {
                    reason: "ext6d probe decline",
                };
            }
            if self
                .wrong_variant
                .load(std::sync::atomic::Ordering::Relaxed)
                != 0
            {
                return ForkDecision::Replace(ForkPayload::OrbUpdates {
                    updates: Vec::new(),
                });
            }
            ForkDecision::Replace(ForkPayload::FireDamage(FireDamageUpdate {
                damage: *self.damage.lock().unwrap(),
            }))
        }
    }

    /// The synchronous F10 pass fixture: one flat world, one joined
    /// member and the `Arc<Metrics>` whose fork registry the site
    /// consults. Mirrors the `ext6a_site_tests::Site` /
    /// `ext6b_site_tests::AirSite` construction precedent. `lava_at`
    /// places one lava source (the cow's feet cell) for the lava rows.
    struct FireSite {
        index: InstanceDir,
        metrics: Arc<Metrics>,
        _inbox: crate::replication::Inbox,
    }
    impl FireSite {
        async fn new(lava_at: Option<[i32; 3]>) -> Self {
            let (base, _) = generate_world(BuiltinPreset::Flat, 0).unwrap();
            let now = Instant::now();
            let spawn = [8.5, 64.0, 8.5];
            let service = crate::Service::with_terrain_instances(
                1,
                WorldProfile::builder(),
                base.clone(),
                spawn,
            )
            .unwrap();
            let handle = service.default_world().unwrap();
            if let Some(pos) = lava_at {
                service
                    .worlds
                    .edit_terrain(handle, vec![(pos, Material::lava(0))])
                    .await
                    .unwrap();
            }
            let membership = service.worlds.attach(1, handle).unwrap();
            let mut state = gameplay::State::new(now, spawn);
            state.terrain = Some(TerrainSnapshot {
                base,
                overlay: membership.terrain.borrow().clone(),
            });
            state.blocks = Some(gameplay::BlockOwner {
                terrain: membership.terrain.clone(),
                worlds: service.worlds.clone(),
                handle,
            });
            let game: gameplay::Shared = Arc::new(SlotMutex::new(state));
            let metrics = Arc::new(Metrics::default());
            let mut index = InstanceDir::new(Arc::clone(&metrics));
            let mut view = smolmc_world::ChunkView::default();
            while let Some(chunk) = view.next_missing() {
                assert!(view.insert(chunk));
            }
            let pose = EntitySnapshot {
                position: [9.5, 64., 8.5],
                rotation: [0.; 2],
                on_ground: true,
                crouching: false,
                sprinting: false,
            };
            let ingress = pending(Replica {
                state: pose,
                view,
                ready: true,
                version: 0,
                at: now,
            });
            let inbox = index
                .join_with_game(
                    1,
                    1,
                    Arc::new(Profile {
                        uuid: [1; 16],
                        name: "FireSite".into(),
                        properties: Vec::new(),
                    }),
                    ingress,
                    Some(game),
                )
                .unwrap();
            Self {
                index,
                metrics,
                _inbox: inbox,
            }
        }
        fn spawn_cow(&mut self) -> i32 {
            self.index
                .sim_spawn_mob(MobKind::Cow, [2.5, 64.0, 0.5], None, None, Instant::now())
                .unwrap()
        }
        fn spawn_blaze_no_ai(&mut self) -> i32 {
            let id = self
                .index
                .sim_spawn_mob(MobKind::Blaze, [4.5, 64.0, 0.5], None, None, Instant::now())
                .unwrap();
            self.index.mobs.entities.get_mut(&id).unwrap().no_ai = true;
            id
        }
        fn set_fire(&mut self, id: i32, ticks: i32) {
            self.index.mobs.entities.get_mut(&id).unwrap().fire_ticks = ticks;
        }
        fn fire_ticks(&self, id: i32) -> i32 {
            self.index.mobs.entities[&id].fire_ticks
        }
        fn health(&self, id: i32) -> f32 {
            self.index.mobs.entities[&id].health
        }
        /// One mob-pass tick at an explicit `now` (the witnesses advance
        /// it by ≥ 600 ms between damaging passes so every hit is
        /// first-hit-fresh — the 500 ms `hurt_until` window
        /// (`mobs.rs` `hurt_mob`) must not difference-clip them).
        fn tick_at(&mut self, now: Instant) {
            let ctx = self.index.world_ctx().unwrap();
            self.index.sim_tick_mobs(&ctx, now);
        }
        fn diagnostics(&self) -> crate::extensions::ForkDiagnostics {
            self.metrics.forks.diagnostics()
        }
        fn register(&self, probe: &Arc<FireProbe>) -> crate::extensions::ExtensionId {
            self.metrics
                .forks
                .register(
                    ExtensionManifest {
                        name: probe.manifest.name.clone(),
                        version: "1".into(),
                        capabilities: probe.manifest.capabilities,
                    },
                    Arc::clone(probe) as Arc<dyn ForkProvider>,
                )
                .unwrap()
        }
    }

    /// W1 — burn replacement applied with counter/audit exactness. The
    /// cow enters the pass with `Fire:160` (the parity suite's summon
    /// value); the payload's 3.5 lands exactly (vanilla would deal 1.0),
    /// the engine-owned decrement still ran (160 → 159), and the
    /// consult snapshot carried the post-decrement fire state.
    /// DETECTS: replacement silently skipped, vanilla 1.0 leaking into
    /// the replaced path, wrong counter/audit attribution.
    #[tokio::test]
    async fn ext6d_w1_fire_replacement_applied_with_counter_and_audit_exactness() {
        let mut site = FireSite::new(None).await;
        let cow = site.spawn_cow();
        site.set_fire(cow, 160);
        let probe = FireProbe::new("w1", CAP_FORK_F10);
        probe.set_damage(3.5);
        site.register(&probe);
        let now = Instant::now();
        site.tick_at(now);
        assert_eq!(
            site.health(cow),
            6.5,
            "the payload damage landed exactly (vanilla 1.0 would leave 9.0)"
        );
        assert_eq!(
            site.fire_ticks(cow),
            159,
            "the engine-owned decrement ran under the replacement"
        );
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.counters.consulted, 1);
        assert_eq!(diagnostics.counters.replaced, 1);
        assert_eq!(diagnostics.counters.declined, 0);
        assert_eq!(diagnostics.audit.len(), 1);
        assert_eq!(diagnostics.audit[0].sequence, 1);
        assert_eq!(diagnostics.audit[0].provider, 1);
        assert_eq!(diagnostics.audit[0].fork, 10);
        assert_eq!(
            diagnostics.audit[0].outcome,
            ForkAuditOutcome::Replaced { entries: 1 }
        );
        assert_eq!(diagnostics.audit[0].detail, "");
        assert_eq!(probe.calls(), 1);
        assert_eq!(
            probe.last_fire(),
            Some(FireInput {
                fire_ticks: 159,
                lava: false,
                burn_hit: true,
            }),
            "the snapshot is the post-decrement fire state with the %20 hit"
        );
    }

    /// W1b — lava replacement applied: the cow in lava ignites to 300
    /// (engine-owned), the payload's 2.5 replaces the vanilla 4.0
    /// `lavaHurt` decision, and the snapshot carried the lava trigger
    /// with the suppressed burn hit (in-lava `%20` gate).
    /// DETECTS: lava 4.0 leaking into the replaced path, wrong snapshot
    /// trigger bits.
    #[tokio::test]
    async fn ext6d_w1b_lava_replacement_applied() {
        let mut site = FireSite::new(Some([2, 64, 0])).await;
        let cow = site.spawn_cow();
        let probe = FireProbe::new("w1b", CAP_FORK_F10);
        probe.set_damage(2.5);
        site.register(&probe);
        let now = Instant::now();
        site.tick_at(now);
        assert_eq!(
            site.health(cow),
            7.5,
            "the payload lava damage landed exactly (vanilla 4.0 would leave 6.0)"
        );
        assert_eq!(
            site.fire_ticks(cow),
            299,
            "the engine-owned lava ignition (300) + decrement ran"
        );
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.counters.consulted, 1);
        assert_eq!(diagnostics.counters.replaced, 1);
        assert_eq!(diagnostics.audit[0].fork, 10);
        assert_eq!(
            diagnostics.audit[0].outcome,
            ForkAuditOutcome::Replaced { entries: 1 }
        );
        assert_eq!(
            probe.last_fire(),
            Some(FireInput {
                fire_ticks: 299,
                lava: true,
                burn_hit: false,
            }),
            "the lava trigger replaces the burn cadence in the snapshot"
        );
    }

    /// W2 — inactive byte-identity: with NO registration the pass is the
    /// vanilla computation — the exact `Entity.baseTick` cadence (1.0 at
    /// `remaining % 20 == 0`, per-tick decrement), the exact 4.0 lava
    /// `lavaHurt`, the non-damage tick (no hurt at `% 20 != 0`), and the
    /// registry stays at the disabled identity (all-zero counters).
    /// The parity oracle is `entities/lifecycle_deep.rs`
    /// `cow_summoned_with_fire_nbt_burns_for_8_ticks_of_damage` (the
    /// 8-hit Fire:160 cadence), green unregistered.
    /// DETECTS: fork code running while inactive, wrong cadence/amount.
    #[tokio::test]
    async fn ext6d_w2_inactive_registry_runs_the_vanilla_computation() {
        let mut site = FireSite::new(None).await;
        let cow = site.spawn_cow();
        site.set_fire(cow, 160);
        let mut now = Instant::now();
        // 40 virtual ticks at the 50 ms parity cadence: hits at
        // remaining 160 and 140 (the 20-tick cadence), 2 × 1.0.
        for _ in 0..40 {
            site.tick_at(now);
            now += Duration::from_millis(50);
        }
        assert_eq!(
            site.health(cow),
            8.0,
            "vanilla: 2 burn hits of 1.0 over 40 ticks (10 HP cow)"
        );
        assert_eq!(site.fire_ticks(cow), 120, "per-tick decrement 160 → 120");
        // Negative row with positive trigger: a non-cadence tick deals
        // nothing but the fire state provably exists (the decrement ran).
        let other = site.spawn_cow();
        site.set_fire(other, 159);
        site.tick_at(now);
        assert_eq!(site.health(other), 10.0, "no damage at % 20 != 0");
        assert_eq!(site.fire_ticks(other), 158, "the fire path ran");
        // Lava row: the vanilla 4.0 `lavaHurt` (a second site so the
        // lava cell does not disturb the cadence rows).
        let mut lava_site = FireSite::new(Some([2, 64, 0])).await;
        let lava_cow = lava_site.spawn_cow();
        lava_site.tick_at(Instant::now());
        assert_eq!(
            lava_site.health(lava_cow),
            6.0,
            "vanilla lava hurts 4.0 (Entity.lavaHurt)"
        );
        assert_eq!(lava_site.fire_ticks(lava_cow), 299);
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.providers, 0);
        assert_eq!(diagnostics.counters, Default::default());
        assert!(diagnostics.audit.is_empty());
        assert!(diagnostics.lifecycle.is_empty());
    }

    /// W3 — Decline fallback: a registered provider that Declines runs
    /// the vanilla computation (exact 1.0, health 9.0 — the 99.0 payload
    /// never lands) while the counters/audit record the decline.
    /// DETECTS: a Decline that secretly replaces, missing audit.
    #[tokio::test]
    async fn ext6d_w3_decline_falls_back_to_vanilla() {
        let mut site = FireSite::new(None).await;
        let cow = site.spawn_cow();
        site.set_fire(cow, 160);
        let probe = FireProbe::new("w3", CAP_FORK_F10);
        probe.set_damage(99.0);
        probe.set_decline();
        site.register(&probe);
        site.tick_at(Instant::now());
        assert_eq!(site.health(cow), 9.0, "the Decline payload never landed");
        assert_eq!(probe.calls(), 1);
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.counters.consulted, 1);
        assert_eq!(diagnostics.counters.declined, 1);
        assert_eq!(diagnostics.counters.replaced, 0);
        assert_eq!(diagnostics.audit.len(), 1);
        assert_eq!(diagnostics.audit[0].outcome, ForkAuditOutcome::Declined);
        assert_eq!(diagnostics.audit[0].detail, "ext6d probe decline");
        assert_eq!(diagnostics.audit[0].fork, 10);
    }

    /// W4 — capability skip at the site: a registrant WITHOUT
    /// [`CAP_FORK_F10`] never runs; the skip is audited + counted and
    /// the vanilla computation runs. Positive trigger: a granted
    /// registrant consulted afterwards really replaces.
    /// DETECTS: the cap bit ignored at the boundary.
    #[tokio::test]
    async fn ext6d_w4_capability_skip_at_the_site() {
        let mut site = FireSite::new(None).await;
        let cow = site.spawn_cow();
        site.set_fire(cow, 160);
        let skip = FireProbe::new("w4skip", CAP_FORK_F13);
        skip.set_damage(99.0);
        site.register(&skip);
        site.tick_at(Instant::now());
        assert_eq!(skip.calls(), 0, "the ungranted provider never runs");
        assert_eq!(site.health(cow), 9.0, "vanilla ran");
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.counters.capability_skipped, 1);
        assert_eq!(diagnostics.counters.consulted, 0);
        assert_eq!(diagnostics.audit.len(), 1);
        assert_eq!(
            diagnostics.audit[0].outcome,
            ForkAuditOutcome::CapabilitySkipped
        );
        assert_eq!(diagnostics.audit[0].fork, 10);
        // Positive trigger: the granted registrant replaces next pass.
        let live = FireProbe::new("w4live", CAP_FORK_F10);
        live.set_damage(2.0);
        site.register(&live);
        site.set_fire(cow, 160);
        site.tick_at(Instant::now() + Duration::from_millis(600));
        assert_eq!(live.calls(), 1);
        assert_eq!(
            site.health(cow),
            7.0,
            "the granted phase replaced (1.0 vanilla drop + 2.0 payload)"
        );
        assert_eq!(
            skip.calls(),
            0,
            "the skip stays silent once a grantee exists"
        );
    }

    /// W5 — first-wins + unregister promotion: the first F10 registrant
    /// serves; the shadowed second never runs and is not re-audited per
    /// consult; after unregistering the first, the second becomes
    /// effective on the next pass; full revocation returns the site to
    /// the vanilla computation. Negative with positive trigger: an
    /// unknown id errors with no new lifecycle event.
    /// DETECTS: first-wins inversion, promotion loss, lifecycle gap.
    #[tokio::test]
    async fn ext6d_w5_first_wins_and_unregister_promotion() {
        let mut site = FireSite::new(None).await;
        let cow = site.spawn_cow();
        site.set_fire(cow, 160);
        let first = FireProbe::new("first", CAP_FORK_F10);
        first.set_damage(2.0);
        let second = FireProbe::new("second", CAP_FORK_F10);
        second.set_damage(3.0);
        let id1 = site.register(&first);
        let id2 = site.register(&second);
        let t0 = Instant::now();
        site.tick_at(t0);
        assert_eq!(site.health(cow), 8.0, "the first registrant served (2.0)");
        assert_eq!(first.calls(), 1);
        assert_eq!(second.calls(), 0, "the shadowed claimant never runs");
        assert_eq!(site.diagnostics().counters.conflicts, 1);
        let audit = site.diagnostics().audit;
        assert_eq!(audit.len(), 2);
        assert_eq!(audit[0].outcome, ForkAuditOutcome::Conflict);
        assert_eq!(audit[0].fork, 10);
        assert_eq!(audit[1].outcome, ForkAuditOutcome::Replaced { entries: 1 });
        // Promotion: unregister the first; the second serves next pass.
        site.metrics.forks.unregister(id1).unwrap();
        assert_eq!(
            site.metrics
                .forks
                .unregister(crate::extensions::ExtensionId(u64::MAX)),
            Err(crate::extensions::ExtensionError::UnknownExtension)
        );
        site.set_fire(cow, 160);
        site.tick_at(t0 + Duration::from_millis(600));
        assert_eq!(site.health(cow), 5.0, "the promoted claimant served (3.0)");
        assert_eq!(second.calls(), 1, "the promoted claimant now serves");
        // Full revocation: vanilla 1.0 resumes.
        site.metrics.forks.unregister(id2).unwrap();
        site.set_fire(cow, 160);
        site.tick_at(t0 + Duration::from_millis(1200));
        assert_eq!(site.health(cow), 4.0, "vanilla ran after full revocation");
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.providers, 0);
        assert_eq!(diagnostics.counters.replaced, 2);
        assert_eq!(
            diagnostics.counters.consulted, 2,
            "the empty-registry pass after full revocation consults nothing"
        );
        assert_eq!(
            diagnostics.lifecycle,
            vec![
                crate::extensions::LifecycleEvent {
                    seq: 1,
                    action: crate::extensions::LifecycleAction::Registered,
                    id: id1.0,
                    name: "first".into(),
                },
                crate::extensions::LifecycleEvent {
                    seq: 2,
                    action: crate::extensions::LifecycleAction::Registered,
                    id: id2.0,
                    name: "second".into(),
                },
                crate::extensions::LifecycleEvent {
                    seq: 3,
                    action: crate::extensions::LifecycleAction::Revoked,
                    id: id1.0,
                    name: "first".into(),
                },
                crate::extensions::LifecycleEvent {
                    seq: 4,
                    action: crate::extensions::LifecycleAction::Revoked,
                    id: id2.0,
                    name: "second".into(),
                },
            ]
        );
    }

    /// W6 — payload validation fails closed at the site: NaN and
    /// negative damage are declined at the boundary and the cow runs the
    /// vanilla computation (exact 1.0); a valid payload then replaces.
    /// DETECTS: validation arm dropped, bound inverted.
    #[tokio::test]
    async fn ext6d_w6_invalid_payload_falls_back_to_vanilla() {
        let mut site = FireSite::new(None).await;
        let cow = site.spawn_cow();
        site.set_fire(cow, 160);
        let probe = FireProbe::new("w6", CAP_FORK_F10);
        site.register(&probe);
        let t0 = Instant::now();
        // NaN → declined at the boundary; vanilla 1.0 lands.
        probe.set_damage(f32::NAN);
        site.tick_at(t0);
        assert_eq!(site.health(cow), 9.0, "NaN declined → vanilla ran");
        // Negative → declined; vanilla 1.0 lands again (fresh pass).
        site.set_fire(cow, 160);
        probe.set_damage(-1.0);
        site.tick_at(t0 + Duration::from_millis(600));
        assert_eq!(site.health(cow), 8.0, "negative declined → vanilla ran");
        // Valid → replaces (the positive trigger after the negatives).
        site.set_fire(cow, 160);
        probe.set_damage(2.5);
        site.tick_at(t0 + Duration::from_millis(1200));
        assert_eq!(site.health(cow), 5.5, "the valid payload replaced");
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.counters.declined, 2);
        assert_eq!(diagnostics.counters.replaced, 1);
        assert_eq!(diagnostics.counters.consulted, 3);
        assert!(
            diagnostics
                .audit
                .iter()
                .filter(|e| e.outcome == ForkAuditOutcome::Declined)
                .all(|e| e.detail == "payload oversized or non-finite" && e.fork == 10)
        );
    }

    /// W7 — zero-resource + disabled identity: the empty registry is the
    /// disabled identity (vanilla + all-zero counters); a 0.0-damage
    /// replacement runs no hurt (the `accepts_damage` gate) while the
    /// registry still counts + audits it; churn back to zero providers
    /// returns the site to vanilla. The facade half (owned_tasks/timers
    /// stay 0 with providers registered) is pinned fork-agnostically in
    /// `worlds.rs::ext6a_tests` (the registry is one for all forks).
    /// DETECTS: counter movement on the empty path, 0.0 leaking hurt.
    #[tokio::test]
    async fn ext6d_w7_zero_resource_identity() {
        let mut site = FireSite::new(None).await;
        let cow = site.spawn_cow();
        site.set_fire(cow, 160);
        // Empty registry: vanilla + zero counters.
        site.tick_at(Instant::now());
        assert_eq!(site.health(cow), 9.0, "vanilla ran unregistered");
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.providers, 0);
        assert_eq!(diagnostics.counters, Default::default());
        assert!(diagnostics.audit.is_empty());
        // 0.0 replacement: no hurt this tick, engine state still moved.
        let probe = FireProbe::new("w7", CAP_FORK_F10);
        probe.set_damage(0.0);
        let id = site.register(&probe);
        site.set_fire(cow, 160);
        site.tick_at(Instant::now() + Duration::from_millis(600));
        assert_eq!(
            site.health(cow),
            9.0,
            "0.0 means no damage (the accepts_damage gate)"
        );
        assert_eq!(site.fire_ticks(cow), 159);
        assert_eq!(probe.calls(), 1);
        assert_eq!(site.diagnostics().counters.replaced, 1);
        // Churn back: unregister → vanilla resumes, providers 0.
        site.metrics.forks.unregister(id).unwrap();
        site.set_fire(cow, 160);
        site.tick_at(Instant::now() + Duration::from_millis(1200));
        assert_eq!(site.health(cow), 8.0, "vanilla resumed after revocation");
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.providers, 0);
        assert_eq!(diagnostics.counters.consulted, 1);
    }

    /// W8 — the fire-immune guard PRECEDES the consult: a blaze with
    /// `Fire:160` is cleared by the guard without any consult or damage,
    /// while a co-spawned cow consults (positive trigger that the site
    /// itself is live). DETECTS: consult moved before the guard.
    #[tokio::test]
    async fn ext6d_w8_fire_immune_guard_precedes_the_consult() {
        let mut site = FireSite::new(None).await;
        let blaze = site.spawn_blaze_no_ai();
        site.set_fire(blaze, 160);
        let cow = site.spawn_cow();
        site.set_fire(cow, 160);
        let probe = FireProbe::new("w8", CAP_FORK_F10);
        probe.set_damage(0.5);
        site.register(&probe);
        site.tick_at(Instant::now());
        assert_eq!(
            site.fire_ticks(blaze),
            0,
            "the guard cleared the fire-immune blaze"
        );
        assert_eq!(site.health(blaze), 20.0, "the blaze took no damage");
        assert_eq!(probe.calls(), 1, "only the cow consulted");
        assert_eq!(site.health(cow), 9.5, "the cow took the 0.5 payload");
        assert_eq!(
            probe.last_fire(),
            Some(FireInput {
                fire_ticks: 159,
                lava: false,
                burn_hit: true,
            }),
            "the snapshot is the cow's, never the blaze's"
        );
    }

    /// W9 — a foreign payload variant on the F10 consult deterministically
    /// runs the vanilla computation while the registry still validates +
    /// counts the returned payload at the boundary (the ext6b_w8 /
    /// ext6c deviation ③ semantics). DETECTS: the site match arm
    /// misrouting the foreign variant.
    #[tokio::test]
    async fn ext6d_w9_foreign_payload_variant_runs_vanilla() {
        let mut site = FireSite::new(None).await;
        let cow = site.spawn_cow();
        site.set_fire(cow, 160);
        let probe = FireProbe::new("w9", CAP_FORK_F10);
        probe.set_damage(99.0);
        probe.set_wrong_variant();
        site.register(&probe);
        site.tick_at(Instant::now());
        assert_eq!(
            site.health(cow),
            9.0,
            "the foreign OrbUpdates payload ran vanilla (1.0)"
        );
        assert_eq!(probe.calls(), 1);
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.counters.consulted, 1);
        assert_eq!(
            diagnostics.counters.replaced, 1,
            "the registry counted the validated foreign payload"
        );
        assert_eq!(diagnostics.audit[0].fork, 10);
        assert_eq!(
            diagnostics.audit[0].outcome,
            ForkAuditOutcome::Replaced { entries: 0 }
        );
    }
}
