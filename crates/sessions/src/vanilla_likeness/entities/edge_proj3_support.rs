//! Shared fixtures/readers for the `edge_proj3` slice (PROJECTILE-ENTITY
//! RESIDUALS): arrow crit-flag reset, piercing multi-mob flight, tipped-arrow
//! ground expiry, wind-charge flight law + explode geometry, lightning-bolt
//! lifecycle/rod/copper/creeper, dragon-fireball cloud, shulker-bullet homing
//! and llama-spit gravity flight. All expected values come ONLY from
//! `unz/net/minecraft/**` and `unz/data/minecraft/**` (decompiled vanilla
//! 26.3); citations live in each test's doc block. Status: Awaiting
//! validation.
//!
//! The scenario files reuse the `edge_phys_support` dual-backend setup
//! (`dual!`, `summon`, `cmd`, `setblock`, `until_bulk`, `quiet`, `GROUND`)
//! through `edge_evt_support`'s re-export, and the `edge_proj_support`
//! readers (`damage_events`, `removed_tick`, `first_on_fire_tick`,
//! `has_explode`) directly. Paths below are relative to `unz/net/minecraft/`.
//!
//! Observation facts (traced in `unz/`, re-checked per test):
//! - Synched-data index layout (Entity.java:338-345 defines the eight base
//!   values 0..=7; LivingEntity.java:325-332 adds seven values 8..=14;
//!   Mob.java:308-310 adds MOB_FLAGS at 15 for mobs): for an ARROW
//!   (non-living) `ID_FLAGS = 8`, `PIERCE_LEVEL = 9`, `IN_GROUND = 10`
//!   (`AbstractArrow.java:67-69, 144-146`) and `ID_EFFECT_COLOR = 11`
//!   (`Arrow.java:25, 74`); the harness decodes raw wire indices
//!   (`harness/packets.rs` SET_ENTITY_DATA). For a CREEPER
//!   `DATA_SWELL_DIR = 16`, `DATA_IS_POWERED = 17`, `DATA_IS_IGNITED = 18`
//!   (`Creeper.java:48-50, 101-106`).
//! - `ServerLevel.tick` runs the chunk-source sendChanges phase BEFORE the
//!   entity tick list (committed Tier 2-4 derivation, `ServerLevel.java:387`
//!   before `:413`): an entity-data change made during world tick T's entity
//!   phase flushes during world tick T+1 — the IN_GROUND anchor E of an
//!   embedding hit is exactly T+1.
//! - `data get entity <sel> <path>` reads the entity SAVE NBT
//!   (`LivingEntity.java:760-772` stores `Health`), so stock witnesses can
//!   pin health without any wire-index assumption.
//! - `ClientboundExplodePacket` carries the explosion center as exact doubles
//!   (`harness/packets.rs` cb::EXPLODE decode), so an explode-position
//!   geometry is assertable exactly (clip faces here are axis planes).

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event};
use crate::vanilla_likeness::vanilla;

use super::edge_evt_support::quiet;

/// Observer position for every scenario in this slice: 10 blocks east of the
/// origin fixtures — inside the 4-16-chunk tracking ranges of every projectile
/// here, outside every fired lane and every lightning strike box.
pub(super) const OBS: [f64; 3] = [10.5, 64.0, 0.5];

/// One 1/4096 MoveEntity/LpVec3 quantisation step per observed value, with
/// margin — the `projectile_matrix`/`edge_proj_support` REC_TOL precedent
/// (`VecDeltaCodec` TRUNCATION_STEPS).
pub(super) const TOL: f64 = 2.0 / 4096.0;

/// Crossbow launch speed (CrossbowItem.java:45,83 `ARROW_POWER = 3.15F`) and
/// the triangular-spread bound per axis at uncertainty 1.0
/// (`Projectile.getMovementToShoot`: `0.0172275 * power` per axis, open
/// range) plus the LpVec3 scale-4 quantisation (<= 4/32766) — the
/// `pvp_crossbow::shot` derivation, re-used verbatim.
pub(super) const XBOW_SPEED: f64 = 3.15;

pub(super) fn xbow_vel_radius() -> f64 {
    XBOW_SPEED * 0.0172275 + 4.0 / 32766.0
}

/// Parses the numeric value out of a `data get entity ...` console reply
/// ("... has the following entity data: <value>"), tolerating the float
/// 'f'/'d' display suffix (the `edge_proj_stock::parse_data_float` pattern).
pub(super) fn parse_data_float(line: &str) -> f64 {
    let idx = line
        .rfind("data: ")
        .map(|i| i + "data: ".len())
        .unwrap_or_else(|| panic!("no 'data: ' marker in the console line: {line}"));
    let tok = line[idx..].trim();
    let t = tok.trim_end_matches(['f', 'd']);
    t.parse::<f64>()
        .unwrap_or_else(|e| panic!("unparsable data-get value '{tok}' in line '{line}': {e}"))
}

/// Joins a plain observer (survival, no gamemode changes), operator on SmolMC
/// (needed for `/summon`-style commands there; stock uses the console).
/// Returns the joined client WITHOUT moving or freezing it: the proven
/// order (pvp_layers::prepare / edge_phys watcher) is join-everyone ->
/// freeze -> position/fixtures, because stock `tick step` (inside
/// `move_player`) requires the frozen state and joining before the freeze
/// keeps the join sequence on its standard footing.
pub(super) async fn observer(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    if let Backend::SmolMc(s) = b {
        s.grant_operator(&c).await;
    }
    c
}

/// Positions the observer at `pos` (call AFTER `b.freeze()` on stock).
pub(super) async fn place_observer(b: &Backend, c: &Client, name: &str, pos: [f64; 3]) {
    b.move_player(c, name, pos, Some((-90.0, 0.0))).await;
}

/// The `(tick, [(index, value)])` list of every `SetEntityData` packet for
/// entity `id` in `events`, in arrival order.
pub(super) fn data_log(events: &[Event], id: i32) -> Vec<(u64, Vec<(u8, MetaValue)>)> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: eid, values } if *eid == id => Some((e.tick, values.clone())),
            _ => None,
        })
        .collect()
}

/// First tick at which entity `id`'s `SetEntityData` carries synched index
/// `index` whose BYTE value has bit `mask` set.
pub(super) fn flag_set_tick(
    log: &[(u64, Vec<(u8, MetaValue)>)],
    index: u8,
    mask: i8,
) -> Option<u64> {
    log.iter().find_map(|(t, values)| {
        values
            .iter()
            .any(|(k, v)| *k == index && matches!(v, MetaValue::Byte(b) if *b & mask != 0))
            .then_some(*t)
    })
}

/// First `(tick, value)` at which entity `id`'s `SetEntityData` carries
/// synched index `index` with an INT value.
pub(super) fn int_value(log: &[(u64, Vec<(u8, MetaValue)>)], index: u8) -> Option<(u64, i32)> {
    for (t, values) in log {
        for (k, v) in values {
            if *k == index {
                return Some((
                    *t,
                    match v {
                        MetaValue::Int(n) => *n,
                        other => panic!("unexpected value {other:?} at index {index}"),
                    },
                ));
            }
        }
    }
    None
}

/// `(tick, center)` of every `ClientboundExplodePacket` in `events`.
pub(super) fn explodes(events: &[Event]) -> Vec<(u64, [f64; 3])> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Explode { center, .. } => Some((e.tick, *center)),
            _ => None,
        })
        .collect()
}

/// Ticks of every `LevelEventPacket` with the given kind in `events`.
pub(super) fn level_events(events: &[Event], kind: i32) -> Vec<u64> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::LevelEvent { kind: k, .. } if *k == kind => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// `(tick, effect, amplifier, duration)` of every `UpdateMobEffect` packet
/// for entity `id` in `events`.
pub(super) fn effects(events: &[Event], id: i32) -> Vec<(u64, i32, i32, i32)> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateMobEffect {
                id: eid,
                effect,
                amplifier,
                duration,
                ..
            } if *eid == id => Some((e.tick, *effect, *amplifier, *duration)),
            _ => None,
        })
        .collect()
}

/// Fires a bow from `a` (bow in hotbar slot 0, arrows anywhere in the
/// inventory): `use_item` -> hold `draw_ticks` -> `RELEASE_USE_ITEM` -> wait
/// for the arrow `AddEntity` (bounded 6 ticks). Returns `(arrow id, spawn
/// tick, AddEntity velocity)`. The `projectiles_deep::shoot_bow` pattern.
pub(super) async fn shoot_bow3(
    b: &Backend,
    a: &Client,
    yaw: f32,
    pitch: f32,
    draw_ticks: u64,
    seq: i32,
) -> (i32, u64, [f64; 3]) {
    let pos = a.position();
    a.send_all(vec![
        out::move_pos_rot(pos, yaw, pitch, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(1).await;
    let mark = a.mark();
    a.send(out::use_item(0, seq, yaw, pitch));
    b.quiet().await;
    b.tick(draw_ticks).await;
    a.send(out::player_action(
        out::RELEASE_USE_ITEM,
        [0; 3],
        0,
        seq + 1,
    ));
    b.quiet().await;
    let kind = vanilla::entity_type("arrow");
    let mut found: Option<(i32, u64, [f64; 3])> = None;
    for _ in 0..6 {
        let ev = a.events_since(mark);
        if let Some(hit) = ev.iter().find_map(|e| match e.pkt {
            Cb::AddEntity {
                id, kind: k, vel, ..
            } if k == kind => Some((id, e.tick, vel)),
            _ => None,
        }) {
            found = Some(hit);
            break;
        }
        b.tick(1).await;
        b.quiet().await;
    }
    found.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the bow release spawned an arrow within 6 ticks:\n{}",
            quiet(&a.events_since(mark))
        )
    })
}

/// `/enchant <shooter> minecraft:<name> <level>` dual: stock console
/// ("Applied enchantment"), SmolMC player command after `grant_operator`
/// ("commands.enchant.success.single[") — the `pvp_layers::equip_enchantment`
/// pattern re-implemented locally (that helper is `pub(super)` to combat).
pub(super) async fn equip_ench3(b: &Backend, shooter: &Client, name: &str, level: i32) {
    let who = shooter.st().name.clone();
    let command = format!("enchant {who} minecraft:{name} {level}");
    match b {
        Backend::Stock(s) => {
            s.run(&command, "Applied enchantment").await;
        }
        Backend::SmolMc(s) => {
            s.grant_operator(shooter).await;
            s.command_feedback(shooter, &command, "commands.enchant.success.single[", 10)
                .await;
        }
    }
    b.refresh_inventory(shooter).await;
    // Positive precondition evidence: the held weapon really carries the
    // enchantment component — the committed pvp_layers::equip_enchantment
    // exact pattern (registry-checked id + exact single-entry list).
    use crate::vanilla_likeness::harness::packets::Component;
    let state = shooter.st();
    let ench = state
        .registry_index("minecraft:enchantment", &format!("minecraft:{name}"))
        .unwrap_or_else(|| panic!("PRECONDITION: enchantment registry entry {name}"));
    let held = &state.inventory[36];
    assert!(
        held.components.contains(&(
            vanilla::component_id("enchantments"),
            Component::Enchantments(vec![(ench, level)]),
        )),
        "PRECONDITION: held item carries {name} {level}: {}",
        held.show()
    );
}

/// Loads and fires a crossbow from `shooter` along `yaw` (crossbow in hotbar
/// slot 0, arrows in hotbar slot 1): the proven `pvp_crossbow::shot`
/// sequence — `use_item(seq 1)` -> hold 30 (charge completes at 25) ->
/// `RELEASE_USE_ITEM` -> assert nothing launched -> `use_item(seq 3)` ->
/// 12 ticks -> exactly one arrow `AddEntity`. Returns `(arrow id, spawn
/// tick, velocity)`.
pub(super) async fn crossbow_fire3(
    b: &Backend,
    shooter: &Client,
    yaw: f32,
) -> (i32, u64, [f64; 3]) {
    shooter.send_all(vec![out::use_item(0, 1, yaw, 0.0), out::client_tick_end()]);
    b.quiet().await;
    b.tick_bulk(30).await;
    shooter.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    let load_mark = shooter.mark();
    // The charged crossbow must NOT have launched during load/release.
    b.tick_bulk(2).await;
    let kind = vanilla::entity_type("arrow");
    assert!(
        shooter
            .events_since(load_mark)
            .iter()
            .all(|e| !matches!(&e.pkt, Cb::AddEntity { kind: k, .. } if *k == kind)),
        "PRECONDITION: loading/releasing the crossbow launched no arrow"
    );
    let mark = shooter.mark();
    shooter.send_all(vec![out::use_item(0, 3, yaw, 0.0), out::client_tick_end()]);
    b.quiet().await;
    b.tick_bulk(12).await;
    b.quiet().await;
    let ev = shooter.events_since(mark);
    let launches: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity {
                id, kind: k, vel, ..
            } if k == kind => Some((id, e.tick, vel)),
            _ => None,
        })
        .collect();
    assert_eq!(
        launches.len(),
        1,
        "PRECONDITION: the loaded crossbow fired exactly one arrow within \
         12 ticks of the release packet:\n{}",
        quiet(&shooter.events_since(mark))
    );
    launches.into_iter().next().unwrap()
}

/// Spawns one zombie of the row at `pos` (dual): stock `summon
/// minecraft:zombie <pos> {NoAI:1b,Tags:["<tag>"]}` with per-tag `AddEntity`
/// capture; SmolMC `fixture_mob("zombie")`. Returns the observer-seen id.
pub(super) async fn zombie3(b: &Backend, obs: &Client, tag: &str, pos: [f64; 3]) -> i32 {
    let want = vanilla::entity_type("zombie");
    match b {
        Backend::Stock(s) => {
            let mark = obs.mark();
            s.summon(
                "minecraft:zombie",
                pos,
                Some(&format!("{{NoAI:1b,Tags:[\"{tag}\"]}}")),
            )
            .await;
            s.step(1).await;
            s.quiet().await;
            obs.events_since(mark)
                .iter()
                .find_map(|e| match e.pkt {
                    Cb::AddEntity { id, kind: k, .. } if k == want => Some(id),
                    _ => None,
                })
                .unwrap_or_else(|| {
                    panic!("PRECONDITION: stock zombie summon {tag} emitted AddEntity")
                })
        }
        Backend::SmolMc(s) => {
            let id = s.fixture_mob("zombie", pos).await;
            s.tick(1).await;
            id
        }
    }
}

/// Stock-only: the save-NBT `Health` of the tagged entity
/// (`LivingEntity.java:761` `output.putFloat("Health", ...)`; the
/// `data get entity` console command reads the save form).
pub(super) async fn data_health3(
    s: &crate::vanilla_likeness::harness::stock::Stock,
    tag: &str,
) -> f64 {
    let line = s
        .run(
            &format!("data get entity @e[tag={tag},limit=1] Health"),
            "has the following entity data",
        )
        .await;
    parse_data_float(&line)
}

/// Stock-only: the save-NBT `Health` of a NAMED entity — a player by name
///   (`data get entity <name> Health`; `@e` excludes players and carries no
///   implicit tag) or any selector string. The save form stores `Health`
///   (`LivingEntity.java:761`); `data get entity` reads it.
pub(super) async fn data_health_name3(
    s: &crate::vanilla_likeness::harness::stock::Stock,
    name: &str,
) -> f64 {
    let line = s
        .run(
            &format!("data get entity {name} Health"),
            "has the following entity data",
        )
        .await;
    parse_data_float(&line)
}

/// Stock-only: one server-side `data get entity <sel> Pos[i]` sample.
pub(super) async fn data_pos3(
    s: &crate::vanilla_likeness::harness::stock::Stock,
    sel: &str,
    axis: usize,
) -> f64 {
    let line = s
        .run(
            &format!("data get entity {sel} Pos[{axis}]"),
            "has the following entity data",
        )
        .await;
    parse_data_float(&line)
}

/// Stock-only: a `data get entity <sel> Pos[i]` sample that TOLERATES the
/// one-tick dead-entity race — an entity discarded during world tick N's
/// entity phase is gone from the server immediately, but the observer's
/// `RemoveEntities` only arrives at tick N+1's sendChanges phase
/// (ServerLevel.java:387 before :413), so a sample taken right after tick N
/// would query a dead selector. The probe matches BOTH outcomes
/// (the data needle and the selector's exact failure text "No entity was
/// found" — `argument.entity.notfound.entity`,
/// `unz/assets/minecraft/lang/en_us.json`) and returns None for the latter.
pub(super) async fn data_pos3_opt(
    s: &crate::vanilla_likeness::harness::stock::Stock,
    sel: &str,
    axis: usize,
) -> Option<f64> {
    let m = s.mark();
    s.command(&format!("data get entity {sel} Pos[{axis}]"));
    let line = s
        .wait_line(
            m,
            |l| l.contains("has the following entity data") || l.contains("No entity was found"),
            std::time::Duration::from_secs(2),
            &format!("data get Pos[{axis}] probe"),
        )
        .await;
    if line.contains("No entity was found") {
        return None;
    }
    Some(parse_data_float(&line))
}

/// Stock-only: one server-side `data get entity <sel> Motion[i]` sample.
pub(super) async fn data_motion3(
    s: &crate::vanilla_likeness::harness::stock::Stock,
    sel: &str,
    axis: usize,
) -> f64 {
    let line = s
        .run(
            &format!("data get entity {sel} Motion[{axis}]"),
            "has the following entity data",
        )
        .await;
    parse_data_float(&line)
}

/// Steps one tick at a time (exact per-tick stamps) until `pred` holds on
/// the watcher's window since `mark`, at most `max` ticks; returns the final
/// window (empty predicate result = caller asserts the failure).
pub(super) async fn poll3(
    b: &Backend,
    w: &Client,
    mark: usize,
    max: u64,
    pred: impl Fn(&[Event]) -> bool,
) -> Vec<Event> {
    for _ in 0..max {
        b.tick(1).await;
        b.quiet().await;
        let ev = w.events_since(mark);
        if pred(&ev) {
            return ev;
        }
    }
    w.events_since(mark)
}

/// Current virtual game time (SmolMC) / stepped game time (Stock) — used to
/// compute bounded bulk-step counts against an observed anchor tick.
pub(super) async fn now3(b: &Backend) -> u64 {
    match b {
        Backend::SmolMc(s) => s.now(),
        Backend::Stock(s) => s.game_time().await,
    }
}

/// `(tick, code)` of every `ClientboundEntityEventPacket` for `id` in
/// `events`, in arrival order (the `edge_evt_support::evt_at` pattern).
pub(super) fn evt3(events: &[Event], id: i32) -> Vec<(u64, i8)> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityEvent { id: i, event } if *i == id => Some((e.tick, *event)),
            _ => None,
        })
        .collect()
}
