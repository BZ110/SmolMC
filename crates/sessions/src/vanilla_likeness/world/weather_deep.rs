//! Deep vanilla 26.3 parity tests for the weather cycle, precipitation effects,
//! lightning strikes, and daylight/rain undead sunburn.
//!
//! Status: **Awaiting validation**.

use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;
use std::collections::HashMap;

const GAME_EVENT_START_RAINING: u8 = 1;
const GAME_EVENT_STOP_RAINING: u8 = 2;
const GAME_EVENT_RAIN_LEVEL_CHANGE: u8 = 7;
const GAME_EVENT_THUNDER_LEVEL_CHANGE: u8 = 8;

/// `Entity.DATA_SHARED_FLAGS_ID = 0`, `FLAG_ONFIRE = 0` (`world/entity/Entity.java:257-258`).
fn is_on_fire(meta: &HashMap<u8, MetaValue>) -> bool {
    matches!(meta.get(&0), Some(MetaValue::Byte(b)) if (*b & 1) != 0)
}

fn send_move(c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
}

/// Extracts `(tick, param)` samples for a `ClientboundGameEventPacket` type,
/// collapsing duplicate broadcasts emitted within the same virtual tick (such as
/// `ServerLevel.advanceWeatherCycle` lines 806 + 820 when crossing `rainLevel > 0.2`).
fn level_samples_per_tick(ev: &[Event], event_id: u8) -> Vec<(u64, f32)> {
    let mut out: Vec<(u64, f32)> = Vec::new();
    for e in ev {
        if let Cb::GameEvent { event, param } = e.pkt
            && event == event_id
        {
            if let Some(last) = out.last_mut()
                && last.0 == e.tick
            {
                last.1 = param;
            } else {
                out.push((e.tick, param));
            }
        }
    }
    out
}

fn is_fire_state(state: i32) -> bool {
    vanilla::describe_state(state).starts_with("fire")
}

// ===========================================================================
// Weather commands & rain/thunder ramp math
// ===========================================================================

/// VANILLA: `server/commands/WeatherCommand.java:47-53`,
/// `server/level/ServerLevel.java:795-822`, `world/level/Level.java:750-752`,
/// `network/protocol/game/ClientboundGameEventPacket.java:14, 20`:
/// `/weather rain` sets `weatherData.setRaining(true)`; each tick `advanceWeatherCycle`
/// increments `rainLevel` by `+0.01F` (clamped to `[0.0, 1.0]`), broadcasting
/// `RAIN_LEVEL_CHANGE` (`7`) while `rainLevel != oRainLevel`, and broadcasts
/// `START_RAINING` (`1`) when `isRaining()` (`rainLevel > 0.2`) flips from false to true.
/// EXPECT: over 105 ticks after `/weather rain`, `START_RAINING (1)` is emitted once
///   `rainLevel` crosses `0.2`, `RAIN_LEVEL_CHANGE (7)` ramps by `+0.01/tick` over 100
///   ticks to `1.0`, and stops changing once clamped at `1.0`.
/// DETECTS: instant 0->1 jump instead of 0.01/tick ramp, wrong `START_RAINING` ID,
///   or clamping outside `[0.0, 1.0]`.
#[tokio::test(start_paused = true)]
async fn weather_rain_ramps_rain_level_by_0_01_per_tick_and_emits_start_raining() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("RainOp").await;
    s.grant_operator(&op).await;

    let mark = op.mark();
    s.command_feedback(&op, "weather rain", "commands.weather.set.rain", 5)
        .await;
    s.tick(105).await;

    let ev = op.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(
            e.pkt,
            Cb::GameEvent {
                event: GAME_EVENT_START_RAINING,
                ..
            }
        )),
        "expected GameEvent START_RAINING(1):\n{}",
        fmt_events(&ev)
    );
    let samples = level_samples_per_tick(&ev, GAME_EVENT_RAIN_LEVEL_CHANGE);
    assert!(
        samples.len() >= 99,
        "expected ~100 per-tick RAIN_LEVEL_CHANGE(7) ramp packets, got {}",
        samples.len()
    );
    for w in samples.windows(2) {
        let dt = (w[1].0 - w[0].0) as f32;
        let expected_step = 0.01 * dt;
        let actual_step = w[1].1 - w[0].1;
        assert!(
            (actual_step - expected_step).abs() < 1e-3,
            "rainLevel must ramp by +0.01/tick: {:?} -> {:?} (delta={actual_step}, want={expected_step})",
            w[0],
            w[1]
        );
    }
    let final_rain = samples.last().unwrap().1;
    assert!(
        (final_rain - 1.0).abs() < 1e-4,
        "rainLevel must clamp at 1.0 after 100 ticks, got {final_rain}"
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/WeatherCommand.java:39-45`,
/// `server/level/ServerLevel.java:795-822`, `world/level/Level.java:750-752`,
/// `network/protocol/game/ClientboundGameEventPacket.java:15, 20`:
/// `/weather clear` sets `weatherData.setRaining(false)`; `advanceWeatherCycle`
/// decrements `rainLevel` by `-0.01F/tick` toward `0.0F`, emitting `RAIN_LEVEL_CHANGE (7)`
/// each tick and `STOP_RAINING (2)` when `rainLevel` drops to `<= 0.2`.
/// EXPECT: from full rain (`1.0`), `/weather clear` ramps `rainLevel` down by `-0.01/tick`
///   to `0.0` over 100 ticks and broadcasts `STOP_RAINING (2)`.
/// DETECTS: instant clear snap, wrong `STOP_RAINING` event ID, or negative `rainLevel`.
#[tokio::test(start_paused = true)]
async fn weather_clear_ramps_rain_level_down_by_0_01_per_tick_and_emits_stop_raining() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("ClearOp").await;
    s.grant_operator(&op).await;

    s.command_feedback(&op, "weather rain", "commands.weather.set.rain", 5)
        .await;
    s.tick(105).await;

    let mark = op.mark();
    s.command_feedback(&op, "weather clear", "commands.weather.set.clear", 5)
        .await;
    s.tick(105).await;

    let ev = op.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(
            e.pkt,
            Cb::GameEvent {
                event: GAME_EVENT_STOP_RAINING,
                ..
            }
        )),
        "expected GameEvent STOP_RAINING(2) on /weather clear:\n{}",
        fmt_events(&ev)
    );
    let samples = level_samples_per_tick(&ev, GAME_EVENT_RAIN_LEVEL_CHANGE);
    assert!(
        samples.len() >= 99,
        "expected ~100 per-tick RAIN_LEVEL_CHANGE(7) ramp-down packets, got {}",
        samples.len()
    );
    for w in samples.windows(2) {
        let dt = (w[1].0 - w[0].0) as f32;
        let expected_step = -0.01 * dt;
        let actual_step = w[1].1 - w[0].1;
        assert!(
            (actual_step - expected_step).abs() < 1e-3,
            "rainLevel must ramp down by -0.01/tick: {:?} -> {:?} (delta={actual_step}, want={expected_step})",
            w[0],
            w[1]
        );
    }
    let final_rain = samples.last().unwrap().1;
    assert!(
        final_rain.abs() < 1e-4,
        "rainLevel must clamp at 0.0 after 100 clear ticks, got {final_rain}"
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/WeatherCommand.java:55-61`,
/// `server/level/ServerLevel.java:787-812`,
/// `network/protocol/game/ClientboundGameEventPacket.java:14, 20-21`:
/// `/weather thunder` sets both `raining=true` and `thundering=true`. Each tick
/// `thunderLevel` and `rainLevel` both rise by `+0.01F` up to `1.0F`, broadcasting
/// `RAIN_LEVEL_CHANGE (7)` and `THUNDER_LEVEL_CHANGE (8)` and `START_RAINING (1)`.
/// EXPECT: over 105 ticks after `/weather thunder`, `THUNDER_LEVEL_CHANGE (8)` ramps at
///   `+0.01/tick` to `1.0`, `RAIN_LEVEL_CHANGE (7)` ramps to `1.0`, and `START_RAINING (1)` fires.
/// DETECTS: missing `THUNDER_LEVEL_CHANGE (8)` ramp or `/weather thunder` failing to start rain.
#[tokio::test(start_paused = true)]
async fn weather_thunder_ramps_rain_and_thunder_levels_by_0_01_per_tick() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("ThunderOp").await;
    s.grant_operator(&op).await;

    let mark = op.mark();
    s.command_feedback(&op, "weather thunder", "commands.weather.set.thunder", 5)
        .await;
    s.tick(105).await;

    let ev = op.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(
            e.pkt,
            Cb::GameEvent {
                event: GAME_EVENT_START_RAINING,
                ..
            }
        )),
        "expected START_RAINING(1) during /weather thunder"
    );
    let thunder = level_samples_per_tick(&ev, GAME_EVENT_THUNDER_LEVEL_CHANGE);
    assert!(
        thunder.len() >= 99,
        "expected ~100 per-tick THUNDER_LEVEL_CHANGE(8) ramp packets, got {}",
        thunder.len()
    );
    for w in thunder.windows(2) {
        let dt = (w[1].0 - w[0].0) as f32;
        let expected_step = 0.01 * dt;
        let actual_step = w[1].1 - w[0].1;
        assert!(
            (actual_step - expected_step).abs() < 1e-3,
            "thunderLevel must ramp by +0.01/tick: {:?} -> {:?} (delta={actual_step}, want={expected_step})",
            w[0],
            w[1]
        );
    }
    assert!(
        (thunder.last().unwrap().1 - 1.0).abs() < 1e-4,
        "thunderLevel must reach 1.0, got {}",
        thunder.last().unwrap().1
    );
    let rain = level_samples_per_tick(&ev, GAME_EVENT_RAIN_LEVEL_CHANGE);
    assert!(
        rain.last().is_some_and(|(_, v)| (*v - 1.0).abs() < 1e-4),
        "rainLevel must also reach 1.0 during thunder"
    );
    op.assert_healthy();
}

/// VANILLA: `server/players/PlayerList.java:718-722`:
/// `sendLevelInfo` sends `START_RAINING (1)`, `RAIN_LEVEL_CHANGE (7, rainLevel)`,
/// and `THUNDER_LEVEL_CHANGE (8, thunderLevel)` to any player joining a raining level.
/// EXPECT: a player joining after `/weather thunder` reaches `1.0` receives `START_RAINING (1)`,
///   `RAIN_LEVEL_CHANGE (7, ~1.0)`, and `THUNDER_LEVEL_CHANGE (8, ~1.0)` on join.
/// DETECTS: late-joining clients seeing clear skies during an active storm.
#[tokio::test(start_paused = true)]
async fn late_joining_player_receives_active_rain_and_thunder_state() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("StormHost").await;
    s.grant_operator(&op).await;

    s.command_feedback(&op, "weather thunder", "commands.weather.set.thunder", 5)
        .await;
    s.tick(105).await;

    let late = s.join("LateViewer").await;
    let ev = late.events_since(0);
    assert!(
        ev.iter().any(|e| matches!(
            e.pkt,
            Cb::GameEvent {
                event: GAME_EVENT_START_RAINING,
                ..
            }
        )),
        "late joiner must receive START_RAINING(1):\n{}",
        fmt_events(&ev)
    );
    assert!(
        ev.iter().any(|e| matches!(e.pkt, Cb::GameEvent { event: GAME_EVENT_RAIN_LEVEL_CHANGE, param } if (param - 1.0).abs() < 1e-3)),
        "late joiner must receive RAIN_LEVEL_CHANGE(7, 1.0):\n{}",
        fmt_events(&ev)
    );
    assert!(
        ev.iter().any(|e| matches!(e.pkt, Cb::GameEvent { event: GAME_EVENT_THUNDER_LEVEL_CHANGE, param } if (param - 1.0).abs() < 1e-3)),
        "late joiner must receive THUNDER_LEVEL_CHANGE(8, 1.0):\n{}",
        fmt_events(&ev)
    );
    op.assert_healthy();
    late.assert_healthy();
}

// ===========================================================================
// Precipitation effects on burning entities & fire blocks
// ===========================================================================

/// VANILLA: `world/entity/Entity.java:1047-1053, 1721-1725`,
/// `world/level/Level.java:754-770`:
/// during `applyEffectsFromBlocks`, if `this.isInRain()` (i.e. `level.isRainingAt(pos)`
/// with open sky above), the server calls `this.clearFire()`, clearing `FLAG_ONFIRE`
/// (shared flags bit 0).
/// EXPECT: a player ignited under a roof who steps out under open sky while raining
///   has `FLAG_ONFIRE` cleared within 6 ticks.
/// DETECTS: rain failing to extinguish burning players exposed to the sky.
#[tokio::test(start_paused = true)]
async fn rain_extinguishes_burning_player_exposed_to_sky() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("FireWalker").await;
    s.grant_operator(&op).await;

    // Start rain and wait until `isRaining()` (rainLevel > 0.2) is active.
    s.command_feedback(&op, "weather rain", "commands.weather.set.rain", 5)
        .await;
    s.tick(30).await;

    // Build a 3x3 stone roof at y=67 over (4..=6, 4..=6) with fire on netherrack at [5, 64, 5].
    for x in 4..=6 {
        for z in 4..=6 {
            s.fixture_block([x, 67, z], "stone", &[]).await;
        }
    }
    s.fixture_block([5, 63, 5], "netherrack", &[]).await;
    s.fixture_block([5, 64, 5], "fire", &[]).await;
    s.tick(1).await;

    // Step into fire under the roof until ignited.
    send_move(&op, [5.5, 64.0, 5.5], true);
    s.until(&op, 15, "player ignited by fire", |st| {
        is_on_fire(&st.self_meta)
    })
    .await;

    // Step out into the open rain at [1.5, 64.0, 1.5].
    send_move(&op, [3.5, 64.0, 3.5], true);
    s.tick(1).await;
    send_move(&op, [1.5, 64.0, 1.5], true);
    s.until(&op, 8, "rain extinguished player fire", |st| {
        !is_on_fire(&st.self_meta)
    })
    .await;
    op.assert_healthy();
}

/// VANILLA: `world/entity/Entity.java:1047-1049, 1721-1725`,
/// `world/level/Level.java:758-769` (`!canSeeSky(pos)` or `MOTION_BLOCKING height > pos.y`):
/// a burning player sheltered beneath a solid roof has `isInRain() == false`, so rain
/// does NOT extinguish their fire prematurely (fire from stepping in fire lasts 8s = 160 ticks).
/// EXPECT: player ignited under a 3x3 stone roof at `y=67` who steps to an adjacent
///   sheltered tile `[4.5, 64.0, 4.5]` remains `FLAG_ONFIRE` after 25 ticks of active rain.
/// DETECTS: rain extinguishing players globally without checking sky occlusion / roof cover.
#[tokio::test(start_paused = true)]
async fn covered_burning_player_under_roof_stays_on_fire_during_rain() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("RoofBurn").await;
    s.grant_operator(&op).await;

    s.command_feedback(&op, "weather rain", "commands.weather.set.rain", 5)
        .await;
    s.tick(30).await;

    for x in 4..=6 {
        for z in 4..=6 {
            s.fixture_block([x, 67, z], "stone", &[]).await;
        }
    }
    s.fixture_block([5, 63, 5], "netherrack", &[]).await;
    s.fixture_block([5, 64, 5], "fire", &[]).await;
    s.tick(1).await;

    send_move(&op, [5.5, 64.0, 5.5], true);
    s.until(&op, 15, "player ignited under roof", |st| {
        is_on_fire(&st.self_meta)
    })
    .await;

    // Move off the fire block while staying underneath the 3x3 roof.
    send_move(&op, [4.5, 64.0, 4.5], true);
    s.tick(25).await;
    assert!(
        is_on_fire(&op.st().self_meta),
        "burning player sheltered under stone roof must stay on fire during rain"
    );
    op.assert_healthy();
}

/// VANILLA: `world/level/block/FireBlock.java:127-140, 211-213, 297-299`:
/// on each fire tick (`30..39` ticks), if `!infiniBurn && level.isRaining() && isNearRain(level, pos)`,
/// fire is extinguished with probability `0.2 + age * 0.03` (>= 20% per tick).
/// Under a roof covering `pos` and its 4 cardinal neighbors (`isNearRain == false`), rain never
/// triggers that extinguish branch.
/// EXPECT: placing 8 exposed fires on `oak_log` and 8 roofed fires on `oak_log` (under a
///   3-wide stone roof at `y=68`), after 220 ticks of rain at least one exposed fire is
///   extinguished while at least one roofed fire remains burning.
/// WHY: per-fire survival over ~6 exposed rain ticks is ~0.16 (`0.16^8 < 1e-6`); per-fire
///   survival on `oak_log` (`burnOdds=5/250`) under cover is `0.98^6 ≈ 0.89` (`0.11^8 < 1e-7`).
/// DETECTS: rain failing to extinguish exposed fire blocks, or rain extinguishing roofed fire blocks.
#[tokio::test(start_paused = true)]
async fn rain_extinguishes_exposed_fire_while_roofed_fire_survives() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("FireRainOp").await;
    s.grant_operator(&op).await;

    s.command_feedback(&op, "weather rain", "commands.weather.set.rain", 5)
        .await;
    s.tick(30).await;

    let mut exposed = Vec::new();
    let mut roofed = Vec::new();
    for i in 0..8 {
        let ex = 2 + i * 2;
        s.fixture_block([ex, 63, 2], "oak_log", &[]).await;
        s.fixture_block([ex, 64, 2], "fire", &[]).await;
        exposed.push([ex, 64, 2]);

        let rx = 2 + i * 2;
        for dx in -1..=1 {
            for dz in -1..=1 {
                s.fixture_block([rx + dx, 68, 10 + dz], "stone", &[]).await;
            }
        }
        s.fixture_block([rx, 63, 10], "oak_log", &[]).await;
        s.fixture_block([rx, 64, 10], "fire", &[]).await;
        roofed.push([rx, 64, 10]);
    }

    s.tick(220).await;

    let st = op.st();
    let exposed_extinguished = exposed
        .iter()
        .filter(|&&p| st.block(p).is_some_and(|b| !is_fire_state(b)))
        .count();
    let roofed_lit = roofed
        .iter()
        .filter(|&&p| st.block(p).is_some_and(is_fire_state))
        .count();
    drop(st);

    assert!(
        exposed_extinguished >= 1,
        "rain must extinguish exposed fire on oak_log (0/8 extinguished after 220 ticks)"
    );
    assert!(
        roofed_lit >= 1,
        "roofed fire (isNearRain=false) must not be extinguished by rain (0/8 lit after 220 ticks)"
    );
    op.assert_healthy();
}

/// VANILLA: `world/level/block/FireBlock.java:134-139`:
/// `boolean infiniBurn = belowState.is(level.dimensionType().infiniburn());`
/// `if (!infiniBurn && level.isRaining() && isNearRain(level, pos) && ...) removeBlock`:
/// fire burning on `netherrack` (`#minecraft:infiniburn_overworld`) is immune to rain.
/// EXPECT: exposed `fire` atop `netherrack` at `[3, 64, 3]` remains lit after 200 ticks of rain.
/// DETECTS: rain extinguishing fire on netherrack by omitting the `infiniburn` check.
#[tokio::test(start_paused = true)]
async fn rain_does_not_extinguish_infiniburn_fire_on_netherrack() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("NetherFireOp").await;
    s.grant_operator(&op).await;

    s.fixture_block([3, 63, 3], "netherrack", &[]).await;
    s.fixture_block([3, 64, 3], "fire", &[]).await;
    s.command_feedback(&op, "weather rain", "commands.weather.set.rain", 5)
        .await;
    s.tick(200).await;

    let state = op.st().block([3, 64, 3]).expect("block loaded");
    assert!(
        is_fire_state(state),
        "fire on netherrack must survive rain, got {}",
        vanilla::describe_state(state)
    );
    op.assert_healthy();
}

// ===========================================================================
// Lightning bolt strikes (LightningBolt.java & thunderHit overrides)
// ===========================================================================

/// VANILLA: `world/entity/LightningBolt.java:135-147`,
/// `world/entity/Entity.java:3116-3123` (`thunderHit`):
/// a summoned `lightning_bolt` strikes every alive entity inside
/// `AABB(x-3, y-3, z-3, x+3, y+9, z+3)`, igniting it for 8 seconds (`160` ticks)
/// and dealing `5.0F` `minecraft:lightning_bolt` damage.
/// EXPECT: summoning `lightning_bolt` at survival player `[4.5, 64.0, 4.5]` emits
///   `DamageEvent` with `minecraft:lightning_bolt`, drops player health by `5.0` (from 20.0
///   to 15.0 on the strike), and sets `FLAG_ONFIRE` on the player.
/// DETECTS: missing `lightning_bolt` entity/damage, wrong damage amount/type, or missing ignition.
#[tokio::test(start_paused = true)]
async fn lightning_bolt_deals_five_damage_and_ignites_nearby_player() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("StruckOp").await;
    s.grant_operator(&op).await;

    send_move(&op, [4.5, 64.0, 4.5], true);
    s.tick(2).await;

    let lightning_dmg = op
        .st()
        .registry_index("minecraft:damage_type", "minecraft:lightning_bolt")
        .expect("minecraft:lightning_bolt in damage_type registry");
    let eid = op.entity();
    let mark = op.mark();

    s.command_feedback(
        &op,
        "summon lightning_bolt 4.5 64.0 4.5",
        "commands.summon.success[",
        5,
    )
    .await;
    s.until(&op, 10, "lightning_bolt DamageEvent received", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == eid && source_type == lightning_dmg))
    })
    .await;

    let ev = op.events_since(mark);
    let first_hp = ev.iter().find_map(|e| match e.pkt {
        Cb::Health { health, .. } if health < 20.0 => Some(health),
        _ => None,
    });
    assert!(
        first_hp.is_some_and(|hp| (hp - 15.0).abs() < 1e-3),
        "first health drop after lightning strike must be 20.0 -> 15.0 (5.0 damage), got {first_hp:?}\n{}",
        fmt_events(&ev)
    );
    assert!(
        is_on_fire(&op.st().self_meta),
        "lightning_bolt strike must ignite struck player (FLAG_ONFIRE)"
    );
    op.assert_healthy();
}

/// VANILLA: `world/entity/monster/Creeper.java:49, 104, 209-212`:
/// `Creeper.thunderHit` sets `DATA_IS_POWERED` (SynchedEntityData index `17`, BOOLEAN) to `true`.
/// EXPECT: summoning `lightning_bolt` at a `creeper` updates its entity metadata `17` to `Bool(true)`.
/// DETECTS: missing creeper charging on lightning strike or wrong `DATA_IS_POWERED` metadata index.
#[tokio::test(start_paused = true)]
async fn lightning_bolt_charges_creeper_to_powered() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("ChargeOp").await;
    s.grant_operator(&op).await;
    s.fixture_game_mode(&op, 1).await;

    let cid = s.fixture_mob("creeper", [6.5, 64.0, 6.5]).await;
    s.until(&op, 10, "creeper paired", |st| {
        st.entities.contains_key(&cid)
    })
    .await;

    s.command_feedback(
        &op,
        "summon lightning_bolt 6.5 64.0 6.5",
        "commands.summon.success[",
        5,
    )
    .await;
    s.until(&op, 10, "creeper DATA_IS_POWERED(17)=true", |st| {
        st.entities.get(&cid).and_then(|e| e.meta.get(&17)) == Some(&MetaValue::Bool(true))
    })
    .await;
    op.assert_healthy();
}

/// VANILLA: `world/entity/animal/pig/Pig.java:223-236`:
/// on non-Peaceful difficulty (dedicated default EASY), `Pig.thunderHit` converts the pig
/// into `EntityTypes.ZOMBIFIED_PIGLIN` and removes the original pig entity.
/// EXPECT: summoning `lightning_bolt` at a `pig` removes the pig and spawns a `zombified_piglin`.
/// DETECTS: missing pig -> zombified_piglin lightning conversion.
#[tokio::test(start_paused = true)]
async fn lightning_bolt_converts_pig_to_zombified_piglin() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("PigBoltOp").await;
    s.grant_operator(&op).await;
    s.fixture_game_mode(&op, 1).await;

    let pid = s.fixture_mob("pig", [6.5, 64.0, 6.5]).await;
    let zpiglin_kind = vanilla::entity_type("zombified_piglin");
    s.until(&op, 10, "pig paired", |st| st.entities.contains_key(&pid))
        .await;

    s.command_feedback(
        &op,
        "summon lightning_bolt 6.5 64.0 6.5",
        "commands.summon.success[",
        5,
    )
    .await;
    s.until(&op, 12, "pig replaced by zombified_piglin", |st| {
        !st.entities.contains_key(&pid) && st.entities.values().any(|e| e.kind == zpiglin_kind)
    })
    .await;
    op.assert_healthy();
}

/// VANILLA: `world/entity/npc/villager/Villager.java:800-816`:
/// on non-Peaceful difficulty, `Villager.thunderHit` converts the villager into
/// `EntityTypes.WITCH` and removes the original villager entity.
/// EXPECT: summoning `lightning_bolt` at a `villager` removes the villager and spawns a `witch`.
/// DETECTS: missing villager -> witch lightning conversion.
#[tokio::test(start_paused = true)]
async fn lightning_bolt_converts_villager_to_witch() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("VilBoltOp").await;
    s.grant_operator(&op).await;
    s.fixture_game_mode(&op, 1).await;

    let villager_kind = vanilla::entity_type("villager");
    let witch_kind = vanilla::entity_type("witch");
    s.command_feedback(
        &op,
        "summon villager 6.5 64.0 6.5",
        "commands.summon.success[",
        5,
    )
    .await;
    s.until(&op, 10, "villager spawned", |st| {
        st.entities.values().any(|e| e.kind == villager_kind)
    })
    .await;
    let vid = op
        .st()
        .entities
        .iter()
        .find_map(|(&id, e)| (e.kind == villager_kind).then_some(id))
        .expect("villager id");

    s.command_feedback(
        &op,
        "summon lightning_bolt 6.5 64.0 6.5",
        "commands.summon.success[",
        5,
    )
    .await;
    s.until(&op, 12, "villager replaced by witch", |st| {
        !st.entities.contains_key(&vid) && st.entities.values().any(|e| e.kind == witch_kind)
    })
    .await;
    op.assert_healthy();
}

/// VANILLA: `world/entity/LightningBolt.java:72-81, 99, 157-161`
/// (`getStrikePosition() = BlockPos.containing(x, y - 1e-6, z)`),
/// `world/level/block/LightningRodBlock.java:30, 71-88` (`ACTIVATION_TICKS = 8`):
/// a lightning bolt whose strike position hits a `lightning_rod` sets `powered=true`,
/// emits `LevelEvent(3002, pos, facing.axis.ordinal())`, and schedules a block tick
/// 8 ticks later that resets `powered=false`.
/// EXPECT: placing `lightning_rod` at `[6, 64, 6]` and summoning `lightning_bolt` at
///   `6.5 65.0 6.5` turns the rod `powered=true` + emits `LevelEvent(3002)`, holds
///   `powered=true` during the 8-tick pulse, and returns to `powered=false` after 8 ticks.
/// DETECTS: missing lightning rod activation, missing `LevelEvent 3002`, or wrong 8-tick pulse duration.
#[tokio::test(start_paused = true)]
async fn lightning_bolt_energizes_lightning_rod_for_eight_ticks() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("RodOp").await;
    s.grant_operator(&op).await;

    let rod_unpowered = vanilla::state("lightning_rod", &[("powered", "false")]);
    let rod_powered = vanilla::state("lightning_rod", &[("powered", "true")]);
    s.command_feedback(
        &op,
        "setblock 6 64 6 lightning_rod",
        "commands.setblock.success[",
        5,
    )
    .await;
    s.until(&op, 8, "lightning_rod placed", |st| {
        st.block([6, 64, 6]) == Some(rod_unpowered)
    })
    .await;

    let mark = op.mark();
    s.command_feedback(
        &op,
        "summon lightning_bolt 6.5 65.0 6.5",
        "commands.summon.success[",
        5,
    )
    .await;
    s.until(&op, 6, "lightning_rod powered=true", |st| {
        st.block([6, 64, 6]) == Some(rod_powered)
    })
    .await;
    let powered_tick = s.now();

    let ev_on = op.events_since(mark);
    assert!(
        ev_on.iter().any(|e| matches!(
            e.pkt,
            Cb::LevelEvent {
                kind: 3002,
                pos: [6, 64, 6],
                ..
            }
        )),
        "lightning strike on rod must emit LevelEvent(3002, [6,64,6]):\n{}",
        fmt_events(&ev_on)
    );

    // Must remain powered before 8 ticks elapse, then turn off after 8 ticks.
    s.tick(4).await;
    assert_eq!(
        op.st().block([6, 64, 6]),
        Some(rod_powered),
        "lightning_rod must remain powered 4 ticks into 8-tick pulse"
    );
    s.until(&op, 8, "lightning_rod powered=false after 8 ticks", |st| {
        st.block([6, 64, 6]) == Some(rod_unpowered)
    })
    .await;
    let elapsed = s.now() - powered_tick;
    assert!(
        (7..=9).contains(&elapsed),
        "lightning_rod pulse must last 8 ticks, observed {elapsed} ticks"
    );
    op.assert_healthy();
}

// ===========================================================================
// Daylight skylight & rain suppression of undead sunburn
// ===========================================================================

/// VANILLA: `world/entity/Mob.java:508-510, 540-568` (`burnUndead`, `isSunBurnTick`),
/// `world/timeline/Timelines.java:79-80` (`MONSTERS_BURN` true from `23460` to `12542`):
/// in clear daytime (`time set noon` = `6000`), exposed `zombie` and `skeleton`
/// (`EntityTypeTags.BURN_IN_DAYLIGHT`) ignite for 8 seconds (`FLAG_ONFIRE = bit 0`).
/// EXPECT: at `noon` in clear weather under open sky, both a `zombie` and a `skeleton`
///   acquire `FLAG_ONFIRE` within 260 ticks.
/// WHY: at `br = 1.0`, per-tick burn probability is `(1.0 - 0.4) * 2 / 30 = 0.04`, so
///   not igniting in 260 ticks has probability `0.96^260 < 3e-5`.
/// DETECTS: missing undead daylight sunburn or broken daytime skylight calculation.
#[tokio::test(start_paused = true)]
async fn zombie_and_skeleton_burn_in_clear_daylight_under_open_sky() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("SunOp").await;
    s.grant_operator(&op).await;
    s.fixture_game_mode(&op, 1).await;

    s.command_feedback(&op, "time set noon", "commands.time.set.time_marker[", 5)
        .await;
    let zid = s.fixture_mob("zombie", [6.5, 64.0, 6.5]).await;
    let skid = s.fixture_mob("skeleton", [9.5, 64.0, 6.5]).await;
    s.until(&op, 10, "zombie and skeleton paired", |st| {
        st.entities.contains_key(&zid) && st.entities.contains_key(&skid)
    })
    .await;

    s.until(&op, 260, "zombie and skeleton ignited by daylight", |st| {
        st.entities.get(&zid).is_some_and(|e| is_on_fire(&e.meta))
            && st.entities.get(&skid).is_some_and(|e| is_on_fire(&e.meta))
    })
    .await;
    op.assert_healthy();
}

/// VANILLA: `world/entity/Mob.java:556-568` (`isSunBurnTick`),
/// `world/timeline/Timelines.java:79-80`:
/// `isSunBurnTick` requires `EnvironmentAttributes.MONSTERS_BURN` (false at `midnight` = `18000`)
/// AND `!this.isInWaterOrRain()` (false whenever exposed to active rain).
/// EXPECT:
///   1) at `midnight` in clear weather, exposed `zombie` and `skeleton` do NOT ignite over 120 ticks;
///   2) at `noon` during active rain (`rainLevel > 0.2`), exposed `zombie` and `skeleton`
///      do NOT ignite over 120 ticks.
/// DETECTS: undead burning at night (ignoring sky darken/timeline) or burning in daytime rain
///   (missing `!isInWaterOrRain()` check in `Mob.isSunBurnTick`).
#[tokio::test(start_paused = true)]
async fn nighttime_and_rain_suppress_zombie_and_skeleton_sunburn() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("ShadeOp").await;
    s.grant_operator(&op).await;
    s.fixture_game_mode(&op, 1).await;

    // Part 1: nighttime (midnight = 18000) suppresses sunburn.
    s.command_feedback(
        &op,
        "time set midnight",
        "commands.time.set.time_marker[",
        5,
    )
    .await;
    let z_night = s.fixture_mob("zombie", [6.5, 64.0, 6.5]).await;
    let sk_night = s.fixture_mob("skeleton", [9.5, 64.0, 6.5]).await;
    s.until(&op, 10, "night mobs paired", |st| {
        st.entities.contains_key(&z_night) && st.entities.contains_key(&sk_night)
    })
    .await;
    s.tick(120).await;
    {
        let st = op.st();
        assert!(
            !st.entities
                .get(&z_night)
                .is_some_and(|e| is_on_fire(&e.meta)),
            "zombie must NOT sunburn at midnight"
        );
        assert!(
            !st.entities
                .get(&sk_night)
                .is_some_and(|e| is_on_fire(&e.meta)),
            "skeleton must NOT sunburn at midnight"
        );
    }

    // Part 2: daytime (noon = 6000) WITH active rain suppresses sunburn.
    s.command_feedback(&op, "weather rain", "commands.weather.set.rain", 5)
        .await;
    s.tick(30).await;
    s.command_feedback(&op, "time set noon", "commands.time.set.time_marker[", 5)
        .await;
    s.tick(120).await;
    {
        let st = op.st();
        assert!(
            !st.entities
                .get(&z_night)
                .is_some_and(|e| is_on_fire(&e.meta)),
            "zombie must NOT sunburn at noon during rain"
        );
        assert!(
            !st.entities
                .get(&sk_night)
                .is_some_and(|e| is_on_fire(&e.meta)),
            "skeleton must NOT sunburn at noon during rain"
        );
    }
    op.assert_healthy();
}
