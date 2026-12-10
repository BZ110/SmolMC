//! Shared support for the `entities::edge_breed_*` slice: breeding, taming,
//! growth, transformations and the related interactions (Awaiting validation).
//!
//! Every expectation lives in the scenario modules and is derived from
//! `unz/net/minecraft/**` and `unz/data/minecraft/**` only. This module drives
//! the client, runs bounded setup, reads packets and holds the metadata-index
//! constants with their source citations.
//!
//! # Metadata index layout (declaration order of `defineId`)
//!
//! The wire index of a synched accessor is its `SynchedEntityData.defineId`
//! declaration order, not the `define()` call order in `defineSynchedData`
//! (confirmed by `LivingEntity`: `DATA_HEALTH_ID` is the second declaration
//! (LivingEntity.java:185) and travels as index 9 on the wire, while its
//! `define()` call is sixth (LivingEntity.java:331)). Superclass accessors
//! are declared and initialized first:
//!
//! - `Entity` 0-7: shared flags 0, air 1, custom name 2, name visible 3,
//!   silent 4, no gravity 5, pose 6, ticks frozen 7 (Entity.java:257-271).
//! - `LivingEntity` 8-14: flags 8, health 9, effect particles 10, ambience
//!   11, arrow count 12, stinger count 13, sleeping pos 14
//!   (LivingEntity.java:184-190).
//! - `Mob` 15: mob flags (Mob.java:103).
//! - `AgeableMob` 16-17: `DATA_BABY_ID` 16, `AGE_LOCKED` 17
//!   (AgeableMob.java:30-31). `Sheep.DATA_WOOL_ID` = 18, `Creeper` swell dir
//!   16 / powered 17 / ignited 18 (Creeper.java:48-50), `Zombie` baby 16 /
//!   special 17 / drowned conversion 18 (Zombie.java:84).
//! - `TamableAnimal` 18-19: `DATA_FLAGS_ID` (bit 0x01 sitting, 0x04 tame),
//!   `DATA_OWNERUUID_ID` (TamableAnimal.java:42-43). `Wolf`: interested 20,
//!   collar color 21, anger end 22, variant 23, sound variant 24
//!   (Wolf.java:96-100). `Cat`: variant 20, lying 21, relax 22, collar 23
//!   (Cat.java:84-87). `Ocelot.DATA_TRUSTING` = 18 (Ocelot.java:65).
//!   `ZombieVillager`: converting 19, villager data 20, finalized 21
//!   (ZombieVillager.java:65-67).
//!
//! # Sound sources (SoundSource.java:5 declaration order)
//!
//! MASTER 0, MUSIC 1, RECORDS 2, WEATHER 3, BLOCKS 4, HOSTILE 5, NEUTRAL 6,
//! PLAYERS 7, AMBIENT 8, VOICE 9, UI 10.
//!
//! # Server-side particle visibility (trap)
//!
//! `Level.addParticle(ParticleOptions, x, y, z, xd, yd, zd)` is EMPTY and
//! `ServerLevel` does not override it (Level.java:407, grep of
//! ServerLevel.java: 0 hits). The love HEART particles of `Animal.aiStep`
//! (Animal.java:85) and the taming HEART/SMOKE particles of
//! `TamableAnimal.spawnTamingParticles` (TamableAnimal.java:104) therefore
//! never reach the client as packets; only `ServerLevel.sendParticles`
//! (used by `AgeableMob.aiStep`/`makeAgeLockedParticle`) produces
//! `ClientboundLevelParticlesPacket`. Love/taming observability is the
//! `EntityEvent` packet, not particles.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

pub(super) use super::edge_drops_support::*;

// ---------------------------------------------------------------------------
// Metadata indices (see the module doc for the declaration-order derivation)
// ---------------------------------------------------------------------------

pub(super) const IDX_HEALTH: u8 = 9;
/// `LivingEntity.DATA_EFFECT_PARTICLES` (index 10): in 26.3 the visible
/// effect list of a mob reaches tracking clients ONLY through this entity
/// data (`updateSynchronizedMobEffectParticles`, LivingEntity.java
/// 936-941) — `ClientboundUpdate/RemoveMobEffectPacket` are player/passenger
/// only (LivingEntity.java 1128-1139, 1166-1177).
pub(super) const IDX_EFFECT_PARTICLES: u8 = 10;
pub(super) const IDX_BABY: u8 = 16;
pub(super) const IDX_AGE_LOCKED: u8 = 17;
pub(super) const IDX_WOOL: u8 = 18;
pub(super) const IDX_TAMED_FLAGS: u8 = 18;
pub(super) const IDX_OWNER: u8 = 19;
pub(super) const IDX_WOLF_COLLAR: u8 = 21;
pub(super) const IDX_CREEPER_POWERED: u8 = 17;
pub(super) const IDX_CREEPER_IGNITED: u8 = 18;
pub(super) const IDX_ZOMBIE_DROWNED_CONVERTING: u8 = 18;
pub(super) const IDX_ZV_CONVERTING: u8 = 19;
pub(super) const IDX_OCELOT_TRUSTING: u8 = 18;

/// `DyeColor` ids (DyeColor.java:33).
pub(super) const DYE_RED: i32 = 14;
pub(super) const DYE_BLUE: i32 = 11;

/// `SoundSource` ordinals (SoundSource.java:5).
pub(super) const SRC_HOSTILE: i32 = 5;
pub(super) const SRC_NEUTRAL: i32 = 6;
pub(super) const SRC_PLAYERS: i32 = 7;

// ---------------------------------------------------------------------------
// Readers
// ---------------------------------------------------------------------------

/// The client's current view of one metadata value of `id`.
pub(super) fn meta(c: &Client, id: i32, idx: u8) -> Option<MetaValue> {
    c.st().entities.get(&id)?.meta.get(&idx).cloned()
}

pub(super) fn meta_bool(c: &Client, id: i32, idx: u8) -> Option<bool> {
    match meta(c, id, idx) {
        Some(MetaValue::Bool(b)) => Some(b),
        _ => None,
    }
}

pub(super) fn meta_byte(c: &Client, id: i32, idx: u8) -> Option<i8> {
    match meta(c, id, idx) {
        Some(MetaValue::Byte(b)) => Some(b),
        _ => None,
    }
}

pub(super) fn meta_int(c: &Client, id: i32, idx: u8) -> Option<i32> {
    match meta(c, id, idx) {
        Some(MetaValue::Int(n)) => Some(n),
        _ => None,
    }
}

pub(super) fn meta_float(c: &Client, id: i32, idx: u8) -> Option<f32> {
    match meta(c, id, idx) {
        Some(MetaValue::Float(f)) => Some(f),
        _ => None,
    }
}

/// EntityEvent codes sent for `id`, in arrival order.
pub(super) fn event_codes(ev: &[Event], id: i32) -> Vec<i8> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityEvent { id: i, event } if i == id => Some(event),
            _ => None,
        })
        .collect()
}

pub(super) fn has_event(ev: &[Event], id: i32, code: i8) -> bool {
    ev.iter()
        .any(|e| matches!(&e.pkt, Cb::EntityEvent { id: i, event } if *i == id && *event == code))
}

/// `ClientboundLevelParticlesPacket` count of one particle type.
pub(super) fn count_particles(ev: &[Event], name: &str) -> usize {
    ev.iter()
        .filter(|e| matches!(&e.pkt, Cb::Particles { particle, .. } if particle.name() == name))
        .count()
}

/// Position sounds (`Cb::Sound` / `Cb::SoundEntity`) with the given registry
/// name. Protocol 777 may carry the sound id inline as a string instead of a
/// registry id, so both encodings match (the `ai_deep::has_sound` pattern).
pub(super) fn sounds_named(ev: &[Event], name: &str) -> Vec<(u64, Cb)> {
    let want = crate::vanilla_likeness::vanilla::sound(name);
    let full = format!("minecraft:{name}");
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound { sound, inline, .. } | Cb::SoundEntity { sound, inline, .. }
                if *sound == want || inline.as_deref() == Some(full.as_str()) =>
            {
                Some((e.tick, e.pkt.clone()))
            }
            _ => None,
        })
        .collect()
}

/// LevelEvent packets of one kind: (tick, pos).
pub(super) fn level_events(ev: &[Event], kind: i32) -> Vec<(u64, [i32; 3])> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::LevelEvent { kind: k, pos, .. } if *k == kind => Some((e.tick, *pos)),
            _ => None,
        })
        .collect()
}

/// The first event index (>= mark) whose packet satisfies `pred`.
pub(super) fn find_first(
    ev: &[Event],
    mark: usize,
    pred: impl Fn(&Cb) -> bool,
) -> Option<(usize, &Event)> {
    ev[mark..]
        .iter()
        .position(|e| pred(&e.pkt))
        .map(|i| (mark + i, &ev[mark + i]))
}

// ---------------------------------------------------------------------------
// Bounded drivers
// ---------------------------------------------------------------------------

/// Steps `n` ticks one at a time (exact per-tick stamps on both backends).
pub(super) async fn steps(b: &Backend, n: u64) {
    b.tick(n).await;
}

/// Steps up to `max` ticks until `pred` holds for the events since `mark`;
/// returns the events. Panics with the last 40 events on timeout.
pub(super) async fn await_event(
    b: &Backend,
    c: &Client,
    mark: usize,
    max: u64,
    what: &str,
    pred: impl Fn(&[Event]) -> bool,
) -> Vec<Event> {
    b.quiet().await;
    for t in 0..=max {
        if pred(&c.events_since(mark)) {
            return c.events_since(mark);
        }
        if t < max {
            b.tick(1).await;
        }
    }
    let ev = c.events_since(mark);
    let decode_errors = c.st().decode_errors.clone();
    panic!(
        "`{what}` not observed within {max} ticks (stock={}):\n{}\ndecode errors: {decode_errors:?}",
        b.is_stock(),
        fmt_events(&ev[ev.len().saturating_sub(40)..])
    );
}

/// `assert_healthy` with one documented exception: the shared harness has no
/// codec for the `VILLAGER_DATA` entity-data serializer (packets.rs
/// "harness has no codec for entity data VILLAGER_DATA"), so ANY scenario
/// where villager data is explicitly set syncs an undecodable packet and the
/// full health check panics on infrastructure, not on vanilla behaviour:
///
/// - `zombie_kill_on_hard_converts_villager`: `convertVillagerToZombieVillager`
///   copies the villager's data onto the ZV (`Zombie.java:225-231` ->
///   `setVillagerData` -> dirty -> 0x65 sync).
/// - `golden_apple_weakness_cures_zombie_villager`: `finishConversion` copies
///   the ZV's (random) data onto the cured villager
///   (`ZombieVillager.java:241-242`).
///
/// The sync fires whenever the source data differs from the target's random
/// default (`SynchedEntityData.set` dirties on `notEqual` only;
/// `initializeZombieVillagerData` picks a random profession — ~15/16 of runs
/// differ from the NONE default). Every OTHER decode error still panics, and
/// the connection-closed check is unchanged.
pub(super) fn assert_healthy_no_villager_data(c: &Client) {
    let st = c.st();
    let real: Vec<&String> = st
        .decode_errors
        .iter()
        .filter(|e| !e.contains("VILLAGER_DATA"))
        .collect();
    assert!(
        real.is_empty(),
        "{}: packets failed vanilla decoding (VILLAGER_DATA harness gap \
         excluded — see edge_breed_support): {real:#?}",
        st.name
    );
    assert!(
        st.closed.is_none(),
        "{}: connection closed: {:?}",
        st.name,
        st.closed
    );
}

/// Long bounded wait in `chunk`-tick bulk steps (stock `tick step N` stamps
/// the whole batch at its end tick, so only presence — not exact ticks — is
/// checked per chunk). Returns the number of ticks stepped.
pub(super) async fn await_event_bulk(
    b: &Backend,
    c: &Client,
    mark: usize,
    max: u64,
    chunk: u64,
    what: &str,
    pred: impl Fn(&[Event]) -> bool,
) -> u64 {
    b.quiet().await;
    let mut done = 0u64;
    while done < max {
        let n = chunk.min(max - done);
        b.tick_bulk(n).await;
        done += n;
        if pred(&c.events_since(mark)) {
            return done;
        }
    }
    let ev = c.events_since(mark);
    panic!(
        "`{what}` not observed within {max} bulk ticks (stock={}):\n{}",
        b.is_stock(),
        fmt_events(&ev[ev.len().saturating_sub(40)..])
    );
}

/// Long bounded wait in `chunk`-tick bulk steps without a predicate
/// (stock `tick step N` stamps the whole batch at its end tick, so exact
/// per-tick stamps are not meaningful here; presence checks happen after).
pub(super) async fn bulk_steps(b: &Backend, n: u64, chunk: u64) {
    let mut done = 0u64;
    while done < n {
        let k = chunk.min(n - done);
        b.tick_bulk(k).await;
        done += k;
    }
}

/// One interaction packet at `id` (main hand) plus a settle.
pub(super) async fn poke(b: &Backend, c: &Client, id: i32) {
    c.send(crate::vanilla_likeness::harness::packets::out::interact(
        id,
        0,
        [0.0, 0.5, 0.0],
        false,
    ));
    b.quiet().await;
}

/// Sets the difficulty through the backend-appropriate path. SmolMC:
/// operator `/difficulty <name>` with a `ChangeDifficulty(id)` gate
/// (`Server::set_difficulty`); stock: console `difficulty <name>`
/// (`Stock::difficulty`).
pub(super) async fn set_difficulty(b: &Backend, c: &Client, name: &str, id: u8) {
    match b {
        Backend::SmolMc(s) => s.set_difficulty(c, name, id).await,
        Backend::Stock(s) => s.difficulty(name).await,
    }
}

/// Switches the player to creative (mobs never target an invulnerable
/// player — `Player.canBeSeenAsEnemy`, the loot_xp_matrix trap), through
/// SmolMC `fixture_game_mode` or the stock console `gamemode`.
pub(super) async fn set_creative(b: &Backend, c: &Client) {
    match b {
        Backend::SmolMc(s) => s.fixture_game_mode(c, 1).await,
        Backend::Stock(s) => {
            let name = c.st().name.clone();
            s.gamemode("creative", &name).await;
        }
    }
}

/// The synchronised registry id of a damage type entry (namespaced).
pub(super) fn damage_type_id(c: &Client, entry: &str) -> i32 {
    c.st()
        .registry_index("minecraft:damage_type", entry)
        .unwrap_or_else(|| panic!("synced minecraft:damage_type registry missing {entry}"))
}

/// `/effect give <selector> minecraft:<effect> <secs> <amp>` from the
/// operator. Vanilla reply key: `commands.effect.give.success.single`
/// (EffectCommands.java:33). On SmolMC an `@e` selector fails with
/// `argument.entity.notfound.entity` (recorded defect ENT-edge_sync-02),
/// which surfaces here as a setup panic naming the vanilla key.
pub(super) async fn effect_to(
    b: &Backend,
    c: &Client,
    selector: &str,
    effect: &str,
    secs: i32,
    amp: i32,
) {
    cmd(
        b,
        c,
        &format!("effect give {selector} minecraft:{effect} {secs} {amp}"),
        "commands.effect.give.success.single",
    )
    .await;
}

/// A 1x1 stone room centred on block (cx, cz), floor y 63 (flat world grass),
/// walls y 64-65: keeps one mob contained for long windows. NOTE: a player
/// OUTSIDE the room has no line of sight to the mob — SmolMC's mob-interact
/// gate requires one (`can_be_hit` -> `visible_line`,
/// `replication/mobs.rs:382-399`), vanilla does not. Use `pen2` (with the
/// player INSIDE) for every scenario whose interact is the mechanic under
/// test; `pen1` remains only for stock-only paths (the summon-masked tame
/// scenarios), where vanilla's distance-only gate applies.
pub(super) async fn pen1(b: &Backend, cx: i32, cz: i32) {
    for dx in -1..=1 {
        for dz in -1..=1 {
            for y in 64..=65 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                b.set_block([cx + dx, y, cz + dz], "stone", &[]).await;
            }
        }
    }
}

/// A 2x2 stone room with interior blocks (cx, cz), (cx+1, cz), (cx, cz+1),
/// (cx+1, cz+1); floor y 63 (flat-world grass), walls on the ring
/// cx-1..cx+2 / cz-1..cz+2 at y 64-65. The operator stands in one corner
/// and the mob(s) in the others: player and mob share the room, so SmolMC's
/// `visible_line` interact gate (which vanilla lacks) is satisfied while
/// vanilla's distance-only gate is satisfied too (corner-to-corner <= 2.83
/// < 3.0 reach).
pub(super) async fn pen2(b: &Backend, cx: i32, cz: i32) {
    for y in 64..=65 {
        for dz in -1..=2 {
            b.set_block([cx - 1, y, cz + dz], "stone", &[]).await;
            b.set_block([cx + 2, y, cz + dz], "stone", &[]).await;
        }
        for dx in 0..=1 {
            b.set_block([cx + dx, y, cz - 1], "stone", &[]).await;
            b.set_block([cx + dx, y, cz + 2], "stone", &[]).await;
        }
    }
}

/// `summon` with a bounded wait for the AddEntity. Under parallel test load
/// the spawn packet can trail the command reply by a tick or two (the
/// viewer-registration update runs on its own cadence — `replication/
/// entities.rs` candidate sweep), and the immediate scan of
/// `edge_drops_support::summon` would panic on a healthy server. The
/// returned tuple is identical; the AddEntity tick is the true anchor.
pub(super) async fn summon_wait(
    b: &Backend,
    c: &Client,
    kind: &str,
    pos: [f64; 3],
    nbt: &str,
) -> (u64, i32, [f64; 3], [f64; 3]) {
    let want = vanilla::entity_type(kind);
    let mark = c.mark();
    cmd(
        b,
        c,
        &format!(
            "summon minecraft:{kind} {} {} {} {nbt}",
            pos[0], pos[1], pos[2]
        ),
        "commands.summon.success",
    )
    .await;
    let ev = await_event(
        b,
        c,
        mark,
        10,
        &format!("the AddEntity of the summoned {kind}"),
        |ev| !added(ev, want).is_empty(),
    )
    .await;
    added(&ev, want)
        .into_iter()
        .next()
        .expect("the summon_wait predicate just saw it")
}

/// Feeds `bones` worth of interaction attempts to a wolf until
/// `TamableAnimal.DATA_FLAGS_ID` (index 18) bit 0x04 sets. `Wolf.tryToTame`
/// (Wolf.java:496-497) rolls `random.nextInt(3) == 0` per bone, so 40 bones
/// fail with probability (2/3)^40 < 1e-7 — a guaranteed invariant, not an
/// assumed outcome. Returns the number of bones consumed.
pub(super) async fn tame_wolf(b: &Backend, c: &Client, wolf: i32, max_bones: u32) -> u32 {
    // Clone first: `&c.st().name` would hold the ClientState MutexGuard
    // across the `inventory` await, and `cmd` -> `until` re-locks it
    // (`harness/mod.rs:696`) — a self-deadlock on a non-reentrant mutex.
    let name = c.st().name.clone();
    inventory(b, c, &name, &[(0, "bone", 64)]).await;
    for used in 1..=max_bones {
        poke(b, c, wolf).await;
        b.tick(2).await;
        let flags = meta_byte(c, wolf, IDX_TAMED_FLAGS).unwrap_or(0);
        if flags & 0x04 != 0 {
            return used;
        }
    }
    panic!(
        "wolf #{wolf} was not tamed within {max_bones} bones (vanilla: 1/3 per bone, \
         Wolf.java:497; failure probability (2/3)^{max_bones} < 1e-7)"
    );
}
