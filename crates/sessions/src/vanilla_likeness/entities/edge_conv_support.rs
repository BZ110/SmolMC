//! Shared support for the `entities::edge_conv_*` slice: the
//! `ConversionType.convertCommon` COPY-RULES observed through post-conversion
//! entity sync (scout row D5). Status: Awaiting validation.
//!
//! The conversion EVENTS and the zombie-villager cure already live in
//! `edge_breed_transform.rs`; this slice does NOT re-test that conversions
//! happen — it tests WHAT `ConversionType.convert` / `convertCommon`
//! (`unz/net/minecraft/world/entity/ConversionType.java`) copies from the
//! `from` mob onto the `to` mob, using the stock `/summon` NBT pre-state
//! (`Entity.load` `unz/.../world/entity/Entity.java:2325-2400`,
//! `LivingEntity.readAdditionalSaveData` `unz/.../world/entity/LivingEntity.java:820-860`)
//! and the conversion triggers (lightning `Pig/Villager.thunderHit`, the
//! zombie drowning tracker, cube-mob death splitting, shearing, `/ride`).
//!
//! SmolMC masks (why the witnesses are stock-first): `/summon` admits only
//! the six `replication/mobs.rs` `MobKind`s and drops the NBT argument
//! (`commands/handlers.rs` `summoned`/`summon`), its lightning sim hits only
//! players (`replication/entities.rs` `sim_tick_lightning` LIMITS: "no ... mob
//! conversions"), and `@e[type=<mob>]` selectors fail (ENT-edge_sync-02). The
//! SmolMC-side duals therefore fail at their first precondition and are
//! recorded as defect reports, never weakened.
//!
//! Wire observability (all indices are the `SynchedEntityData.defineId`
//! declaration order documented in `edge_breed_support`):
//! - `Entity` 0 shared flags (bit 0 on fire — `Entity.java:257,626-628`),
//!   2 custom name (`OPTIONAL_COMPONENT` — `Entity.java:266,3645-3647`),
//!   3 custom name visible (`Entity.java:267,3659-3664`), 4 silent
//!   (`Entity.java:268,1622-1624`), 5 no gravity (`Entity.java:269,1630-1632`).
//! - `Mob` 15 mob flags: bit 0 NO_AI, bit 1 LEFTHANDED (`Mob.java:103-105,
//!   1422-1433`).
//! - `Zombie` 16 baby (`Zombie.java:82,174-199`); `AgeableMob` 16 baby
//!   (`AgeableMob.java:30,145-153,265-274`).
//! - `LivingEntity` 9 health, 10 effect particles (`LivingEntity.java:185-186,
//!   936-941`).
//! - Equipment: `ClientboundSetEquipmentPacket` at pairing
//!   (`server/level/ServerEntity.java:355-370` non-empty slots) and on change
//!   (`LivingEntity.detectEquipmentUpdates` `LivingEntity.java:2943,3093-3193`).
//! - Passengers: `ClientboundSetPassengersPacket` id 0x6d
//!   (`generated/ids.rs` `play_cb::SET_PASSENGERS`), sent at pairing
//!   (`ServerEntity.java:372-379`) and on every passenger-list change
//!   (`ServerEntity.sendChanges` `ServerEntity.java:100-106`).
//! - Team membership: `ClientboundSetPlayerTeamPacket` id 0x6f
//!   (`play_cb::SET_PLAYER_TEAM`), broadcast by `ServerScoreboard.
//!   addPlayerToTeam/removePlayerFromTeam` (`server/ServerScoreboard.java:120-138`).
//! - Leash: `ClientboundSetEntityLinkPacket` id 0x66 (`play_cb::
//!   SET_ENTITY_LINK`), sent by `Leashable.setLeashedTo`
//!   (`world/entity/Leashable.java:337-344`) and at pairing
//!   (`ServerEntity.java:381-387`).
//!
//! NOT wire-observable (plain fields, no `SynchedEntityData` accessor — see
//! the area doc's not-covered table): absorption amount
//! (`LivingEntity.java:262,3638-3644`), Brain ANGRY_AT (`ConversionType.java:
//! 135-140`), canPickUpLoot (`:142-144`), persistenceRequired (`:148-150`),
//! permanentlyInvulnerable (`Entity.java:2345`), invulnerableTime (`:155`),
//! portalCooldown (`:157`), entityTags (`:159-162`; `Entity.java:257-271`
//! lists every synced `Entity` accessor — tags are not among them),
//! CUSTOM_DATA (`:163-169`; saved `Entity.java:2293-2294`, never synced),
//! zombie canBreakDoors (`Zombie.java:97,151-165`), fallDistance/shared flag 7
//! (`ConversionType.java:63-64`; flag 7 is cleared every tick by
//! `LivingEntity.updateFallFlying` `LivingEntity.java:3378-3384`),
//! lastHurtByPlayerMemoryTime/hurtTime/yBodyRot/onGround (`:65-68`).
use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::vanilla;

/// `ClientboundSetPlayerTeamPacket` (`unz/net/minecraft/network/protocol/
/// game/ClientboundSetPlayerTeamPacket.java`): write = `writeUtf(name)`,
/// `writeByte(method)`; methods 0/2 carry `Parameters` (not decoded here —
/// nothing in this slice asserts team creation), methods 0/3/4 carry the
/// player list (`PLAYER_LIST_STREAM_CODEC = STRING_UTF8.apply(list())`,
/// `:20`; `ByteBufCodecs.collection` `network/codec/ByteBufCodecs.java:459-467,
/// 481-490` = varint count then elements; `Rd::string` = varint length +
/// UTF8, `harness/codec.rs:124-131`). Member packets from
/// `ServerScoreboard`: `createPlayerPacket(team, player, ADD)` = method 3,
/// REMOVE = method 4, `players = List.of(player)` (`:47-49`).
/// Returns `(tick, name, method, players)`; `players` is `None` for methods
/// 1/2 (no list on the wire) and 0 (list follows the undecoded Parameters).
pub(super) fn team_packets(ev: &[Event]) -> Vec<(u64, String, i8, Option<Vec<String>>)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::SET_PLAYER_TEAM)
        .filter_map(|e| {
            let mut r = Rd::new(&e.raw);
            let name = r.string().ok()?;
            let method = r.i8().ok()?;
            let players = match method {
                3 | 4 => {
                    let n = r.varint().ok()?;
                    if n < 0 {
                        return None;
                    }
                    let mut list = Vec::with_capacity(n as usize);
                    for _ in 0..n {
                        list.push(r.string().ok()?);
                    }
                    Some(list)
                }
                _ => None,
            };
            Some((e.tick, name, method, players))
        })
        .collect()
}

/// `ClientboundSetEntityLinkPacket` (`unz/net/minecraft/network/protocol/
/// game/ClientboundSetEntityLinkPacket.java:16-25`): `writeInt(sourceId)`,
/// `writeInt(destId)`; `destId == 0` means unlink. Sent by
/// `Leashable.setLeashedTo` with `synch = true`
/// (`world/entity/Leashable.java:337-344`) and at pairing
/// (`server/level/ServerEntity.java:382-387`).
pub(super) fn entity_links(ev: &[Event]) -> Vec<(u64, i32, i32)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::SET_ENTITY_LINK)
        .filter_map(|e| {
            let mut r = Rd::new(&e.raw);
            let source = r.i32().ok()?;
            let dest = r.i32().ok()?;
            Some((e.tick, source, dest))
        })
        .collect()
}

/// `ClientboundSetPassengersPacket` (vehicle, passengers) in `ev`
/// (`network/protocol/game/ClientboundSetPassengersPacket.java:33-36`: varint
/// vehicle, varint-prefixed varint array; id 0x6d `generated/ids.rs`). Same
/// decoder as `combat/edge_targets_support.rs::passengers`.
pub(super) fn passengers(ev: &[Event]) -> Vec<(i32, Vec<i32>)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::SET_PASSENGERS)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let vehicle = r.varint().expect("SetPassengers vehicle");
            let n = r.varint().expect("SetPassengers count");
            let list = (0..n)
                .map(|_| r.varint().expect("SetPassengers passenger"))
                .collect();
            (vehicle, list)
        })
        .collect()
}

/// The FIRST `ClientboundSetEntityDataPacket` for `id` in `ev`:
/// `(tick, values)`. Used for pairing-snapshot-only values (e.g. the copied
/// on-fire shared-flag bit, which the target's first `Entity.tick`
/// re-clears because `remainingFireTicks` itself is not copied —
/// `Entity.java:603` + `ConversionType.java:153`).
pub(super) fn first_data(ev: &[Event], id: i32) -> Option<(u64, Vec<(u8, MetaValue)>)> {
    ev.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => Some((e.tick, values.clone())),
        _ => None,
    })
}

/// The uuid bytes of the `AddEntity` of `id` (`Cb::AddEntity.uuid`).
pub(super) fn add_entity_uuid(ev: &[Event], id: i32) -> Option<[u8; 16]> {
    ev.iter().find_map(|e| match &e.pkt {
        Cb::AddEntity { id: i, uuid, .. } if *i == id => Some(*uuid),
        _ => None,
    })
}

/// The expected synced effect particle of one non-ambient VISIBLE effect with
/// the default `MobEffect` particle factory: `ColorParticleOption` of
/// `ParticleTypes.ENTITY_EFFECT` and `ARGB.color(255, color)`.
/// Chain: `MobEffectInstance.getParticleOptions`
/// (`world/effect/MobEffectInstance.java:95-97`) ->
/// `MobEffect.createParticleOptions` -> the default factory
/// `ColorParticleOption.create(ParticleTypes.ENTITY_EFFECT, ARGB.color(alpha, color))`
/// with `alpha = isAmbient() ? AMBIENT_ALPHA : 255`
/// (`world/effect/MobEffect.java:56-65`); `/effect give` builds instances with
/// `ambient = false` (`server/commands/EffectCommands.java:84`:
/// `new MobEffectInstance(effectHolder, duration, amplifier, false, particles)`)
/// and the conversion copy constructor preserves `visible`/`ambient`
/// (`ConversionType.java:120` -> `MobEffectInstance.java:75-79,99-106`).
/// Sync: `updateSynchronizedMobEffectParticles` syncs the `getParticleOptions`
/// of every `isVisible` effect (`LivingEntity.java:936-941`). Wire: the
/// harness decodes `entity_effect` particles as 4 raw bytes
/// (`harness/packets.rs` `read_particle`); `ColorParticleOption.streamCodec`
/// is `ByteBufCodecs.INT` (`core/particles/ColorParticleOption.java:23-27`) =
/// the big-endian ARGB int.
///
/// `weakness` (the effect this slice uses): color `4738376` = `0x484D48`
/// (`world/effect/MobEffects.java:33`), so the wire bytes are
/// `[0xFF, 0x48, 0x4D, 0x48]`. True when `value` is exactly that one-particle
/// list.
pub(super) fn is_weakness_particles(value: &MetaValue) -> bool {
    match value {
        MetaValue::Particles(ps) => {
            ps.len() == 1
                && ps[0].kind == vanilla::particle("entity_effect")
                && ps[0].data == vec![0xFF, 0x48, 0x4D, 0x48]
        }
        _ => false,
    }
}
