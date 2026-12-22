//! Survival mechanics parity: hunger, exhaustion, natural regeneration,
//! starvation, eating, fall damage, drowning, fire/lava and status effects.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`)
//! - `world/food/FoodData.java`, `world/food/FoodConstants.java`,
//!   `world/food/Foods.java`, `world/food/FoodProperties.java`
//! - `world/item/component/Consumable.java`, `.../Consumables.java`,
//!   `world/item/Items.java`, `world/entity/LivingEntity.java` (item use,
//!   `baseTick` air/drowning, `tickEffects`, `hurtServer`, fall damage)
//! - `world/entity/Entity.java` (`baseTick` fire, `checkFallDamage`,
//!   `lavaHurt`, `lavaIgnite`), `world/entity/player/Player.java`,
//!   `server/level/ServerPlayer.java` (`doTick` sync, `checkMovementStatistics`,
//!   `jumpFromGround`, `completeUsingItem`, effect packets)
//! - `server/network/ServerGamePacketListenerImpl.java`
//!   (`handleMovePlayer` → `handlePlayerPositionChange`)
//! - `world/effect/*.java`, `data/minecraft/damage_type/*.json`,
//!   `data/minecraft/tags/damage_type/*.json`
//!
//! CONFIGURATION: dedicated-server default difficulty EASY
//! (`DedicatedServerProperties`), game rule `natural_health_regeneration`
//! default true (`GameRules.NATURAL_HEALTH_REGENERATION`).
//!
//! TRIGGERING POLICY: fixtures only set preconditions (health/food/
//! saturation/exhaustion, inventory, blocks, effects). Wherever a mechanic
//! can be started by a real client action (jump, move, fall, eat, attack,
//! dig) the test does so, because a vanilla server evaluates `FoodData.tick`
//! every tick while SmolMC reacts to events; see the area document.
//!
//! STATUS: every test is newly authored and awaiting independent validation.
#![allow(clippy::float_cmp)]
mod air;
mod beds;
mod beds_gaps_effects;
mod eating;
mod effects;
mod effects_matrix;
mod exhaustion;
mod fall;
mod fire;
mod food;
mod foods_catalog;
mod hunger_gaps_effects;
mod hunger_gaps_modes;
pub mod model;
mod potions_catalog;

use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Starts a survival server with the control surface enabled.
///
/// `Server::fixture_effect`, `fixture_game_mode` and `fixture_time` go
/// through `Service` control APIs that return `ControlError::Disabled`
/// unless `Service::enable_control` ran before the first player joined (the
/// Java bridge startup does this). The shared harness does not call it, so
/// this area does (recorded under "Harness issues"). `enable_control` is
/// idempotent once no player is connected.
pub async fn start() -> Server {
    let s = Server::start(Spec::survival()).await;
    s.service
        .enable_control()
        .expect("enable_control before any player joins");
    s
}
/// Server plus one joined player ("Alice") standing at the flat-world
/// spawn, after two settling ticks.
pub async fn setup() -> (Server, Client) {
    let s = start().await;
    let a = s.join("Alice").await;
    s.tick(2).await;
    (s, a)
}
/// Server plus Alice and an observer Bob (both at spawn, well inside the
/// 16-block sound radius of `PlayerList.broadcast`).
pub async fn setup_two() -> (Server, Client, Client) {
    let s = start().await;
    let a = s.join("Alice").await;
    let b = s.join("Bob").await;
    s.tick(2).await;
    (s, a, b)
}

/// One client tick of movement: `ServerboundMovePlayerPacket.Pos` followed by
/// `ServerboundClientTickEndPacket`. Vanilla disconnects a client that sends
/// a second position packet before `handleClientTickEnd` resets
/// `receivedPositionThisTick` (`ServerGamePacketListenerImpl.handleMovePlayer`),
/// so every movement step ends the client tick.
pub fn send_move(c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
}
/// `send_move` then one server tick.
pub async fn step(s: &Server, c: &Client, pos: [f64; 3], on_ground: bool) {
    send_move(c, pos, on_ground);
    s.tick(1).await;
}

/// Vanilla fall-distance accumulation for a sequence of client Y positions,
/// ported from `Entity.checkFallDamage` (`fallDistance -= (double)(float) ya`
/// for `ya < 0` outside water) and `handlePlayerPositionChange`
/// (`if (movedUpwards) player.resetFallDistance()`).
pub fn fall_distance(ys: &[f64]) -> f64 {
    let mut fd = 0.0f64;
    for w in ys.windows(2) {
        let ya = w[1] - w[0];
        if ya < 0.0 {
            fd -= f64::from(ya as f32);
        }
        if ya > 0.0 {
            fd = 0.0;
        }
    }
    fd
}
/// `LivingEntity.calculateFallDamage`:
/// `floor((fallDistance + 1.0E-6 - safe_fall_distance) * (double) modifier *
/// fall_damage_multiplier)`, negative results meaning no damage.
pub fn fall_damage(fd: f64, modifier: f32, safe: f64) -> i32 {
    (((fd + 1.0e-6 - safe) * f64::from(modifier) * 1.0).floor() as i32).max(0)
}

/// A fall performed with client packets: leave the ground without a jump
/// (first packet keeps Y, `onGround=false`, so `jumpFromGround` is not
/// triggered and no jump exhaustion is added), climb to `peak` in steps of at
/// most 4 blocks (below the 10-block "moved too quickly" limit), move
/// horizontally to `land` x/z at the peak, then descend in `step` increments.
/// Every descent packet has `onGround=false` except the last, which lands at
/// `land` with `land_on_ground`. Returns the virtual tick at which the
/// landing packet was sent (it is handled before server tick `n + 1`) and the
/// vanilla fall distance of the descent.
pub async fn fall(
    s: &Server,
    c: &Client,
    peak: f64,
    land: [f64; 3],
    step_size: f64,
    land_on_ground: bool,
) -> (u64, f64) {
    let p = c.position();
    self::step(s, c, p, false).await;
    let mut y = p[1];
    while y < peak {
        y = (y + 4.0).min(peak);
        self::step(s, c, [p[0], y, p[2]], false).await;
    }
    if (land[0], land[2]) != (p[0], p[2]) {
        self::step(s, c, [land[0], y, land[2]], false).await;
    }
    let mut ys = vec![y];
    loop {
        let ny = (y - step_size).max(land[1]);
        ys.push(ny);
        if ny <= land[1] {
            send_move(c, [land[0], land[1], land[2]], land_on_ground);
            let n = s.now();
            s.tick(1).await;
            return (n, fall_distance(&ys));
        }
        self::step(s, c, [land[0], ny, land[2]], false).await;
        y = ny;
    }
}

/// SetHealth packets as (tick, health, food, saturation).
pub fn healths(ev: &[Event]) -> Vec<(u64, f32, i32, f32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::Health {
                health,
                food,
                saturation,
            } => Some((e.tick, health, food, saturation)),
            _ => None,
        })
        .collect()
}
/// DamageEvent packets addressed to `entity` as (tick, damage_type name).
pub fn damage_events(c: &Client, ev: &[Event], entity: i32) -> Vec<(u64, String)> {
    let names = c
        .st()
        .registries
        .get("minecraft:damage_type")
        .cloned()
        .unwrap_or_default();
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id, source_type, ..
            } if id == entity => Some((
                e.tick,
                names
                    .get(source_type as usize)
                    .cloned()
                    .unwrap_or_else(|| format!("<index {source_type}>")),
            )),
            _ => None,
        })
        .collect()
}
/// Values of one SetEntityData index for `entity`, as (tick, value).
pub fn meta(ev: &[Event], entity: i32, index: u8) -> Vec<(u64, MetaValue)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == entity => values
                .iter()
                .find(|(k, _)| *k == index)
                .map(|(_, v)| (e.tick, v.clone())),
            _ => None,
        })
        .collect()
}
/// Sounds (named) received by a client as (tick, name, source, volume, pitch).
pub fn sounds(ev: &[Event]) -> Vec<(u64, String, i32, f32, f32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                sound,
                inline,
                source,
                volume,
                pitch,
                ..
            } => Some((
                e.tick,
                inline
                    .clone()
                    .unwrap_or_else(|| vanilla::sound_name(*sound).to_string()),
                *source,
                *volume,
                *pitch,
            )),
            Cb::SoundEntity {
                sound,
                inline,
                source,
                volume,
                pitch,
                ..
            } => Some((
                e.tick,
                inline
                    .clone()
                    .unwrap_or_else(|| vanilla::sound_name(*sound).to_string()),
                *source,
                *volume,
                *pitch,
            )),
            _ => None,
        })
        .collect()
}
/// `SoundSource` ordinals (`sounds/SoundSource.java`).
pub const NEUTRAL: i32 = 6;
pub const PLAYERS: i32 = 7;

/// Entity data indices from the `defineId` order of `Entity` (0 shared
/// flags, 1 air supply, ..., 7 ticks frozen), `LivingEntity` (8 living
/// flags, 9 health, 10 effect particles, 11 effect ambience, 12 arrows,
/// 13 stingers, 14 sleeping pos), `Avatar` (15 main hand, 16 model
/// customisation) and `Player` (17 absorption, 18 score, ...).
pub const META_SHARED_FLAGS: u8 = 0;
pub const META_AIR: u8 = 1;
pub const META_LIVING_FLAGS: u8 = 8;
pub const META_ABSORPTION: u8 = 17;

/// Diagnostic context for failure messages.
pub fn ctx(ev: &[Event]) -> String {
    let keep: Vec<Event> = ev
        .iter()
        .filter(|e| {
            !matches!(
                e.pkt,
                Cb::Chunk { .. }
                    | Cb::KeepAlive { .. }
                    | Cb::ChunkBatchStart
                    | Cb::ChunkBatchFinished { .. }
                    | Cb::SetTime { .. }
            )
        })
        .cloned()
        .collect();
    let n = keep.len();
    fmt_events(&keep[n.saturating_sub(60)..])
}
