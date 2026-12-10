//! Shared setup, decoders and bit-faithful physics ports for the
//! `edge_phys_*` modules (non-player entity physics and environmental
//! hazards). Status: AWAITING INDEPENDENT VALIDATION.
//!
//! Nothing here computes an expected value from SmolMC. The physics ports
//! below are line-by-line transcriptions of vanilla 26.3 (paths relative to
//! `unz/net/minecraft/`), using the same float/double operations in the same
//! order, so the expectation each test asserts is the value vanilla itself
//! computes:
//!
//! - `world/entity/LivingEntity.java` `aiStep` (each velocity component with
//!   `|v| < 0.003` is zeroed before travel), `travelInAir` (`move` with the
//!   current motion, then `y = (y - getEffectiveGravity()) *
//!   computeModifiedFriction(0.98F, AIR_DRAG_MODIFIER)`),
//!   `getEffectiveGravity` (`deltaMovement.y <= 0 && SLOW_FALLING` →
//!   `min(gravity, 0.01)`), `Attributes.GRAVITY` default 0.08.
//! - `world/entity/item/{ItemEntity,PrimedTnt,FallingBlockEntity}.java`
//!   `tick`: `applyGravity` (`y -= 0.04`) BEFORE `move`, then
//!   `scale(getAirDrag())` (`Entity.getAirDrag` = 0.98F). TNT on the ground
//!   multiplies by (0.7, -0.5, 0.7) afterwards.
//! - `world/entity/Entity.java` `move` → `checkFallDamage(clipped.y, ...)`:
//!   `fallDistance -= (double) (float) ya` while not in water and `ya < 0`;
//!   a vertical collision zeroes `y` motion
//!   (`Block.updateEntityMovementAfterFallOn`).
//! - `world/entity/LivingEntity.java` `calculateFallDamage`:
//!   `floor((fallDistance + 1.0E-6 - SAFE_FALL_DISTANCE) * 1.0F *
//!   FALL_DAMAGE_MULTIPLIER)`, safe distance 3.0.
//! - `world/entity/item/ItemEntity.java` `setUnderwaterMovement`
//!   (`y += 5.0E-4F` while `y < 0.06F`, x/z × 0.99) replaces gravity while
//!   the item's water height exceeds 0.1.
//!
//! Wire reconstruction (`network/protocol/game/VecDeltaCodec.java`):
//! `encode(v) = Math.round(v * 4096)`; a non-zero delta component decodes as
//! `(encode(base) + delta) / 4096`, a zero component keeps the base. The
//! client's position after a relative move is therefore the server position
//! rounded to 1/4096: |error| ≤ 1/8192. `ClientboundEntityPositionSyncPacket`
//! and `ClientboundTeleportEntityPacket` carry exact doubles.
//!
//! Timing on stock: `tick freeze` stops non-player entities
//! (`TickRateManager.isEntityFrozen`), but `ServerChunkCache.tick` still runs
//! `ChunkMap.tick` every real-time tick, so `ServerEntity.sendChanges` keeps
//! counting `tickCount` while frozen. The phase of an entity's
//! `updateInterval` is therefore unknown on stock; tests assert intervals only
//! inside one contiguous `tick step N` and positions only by value.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

pub(super) use crate::vanilla_likeness::combat::quiet;

/// Observer name and stand position (flat world: grass top y = 63, feet 64).
pub(super) const WATCHER: &str = "Watcher";
pub(super) const W_POS: [f64; 3] = [0.5, 64.0, 0.5];
/// Test site block column (entity centre x 6.5, z 3.5).
pub(super) const SITE: [i32; 3] = [6, 64, 3];
pub(super) const SITE_X: f64 = 6.5;
pub(super) const SITE_Z: f64 = 3.5;
/// Feet height of anything resting on the grass surface.
pub(super) const GROUND: f64 = 64.0;

/// One SmolMC `#[tokio::test]` and one stock witness per scenario call.
macro_rules! dual {
    ($($(#[$m:meta])* $smol:ident / $stock:ident => $scenario:ident ( $($arg:expr),* );)*) => {$(
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $smol() {
            let b = crate::vanilla_likeness::harness::backend::Backend::smolmc(
                crate::vanilla_likeness::harness::Spec::survival(),
            )
            .await;
            $scenario(&b $(, $arg)*).await;
        }
        $(#[$m])*
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = crate::vanilla_likeness::harness::backend::Backend::stock("smolmc-flat").await;
            $scenario(&b $(, $arg)*).await;
        }
    )*};
}
pub(super) use dual;

// ------------------------------------------------------------------ setup

/// Joins the creative observer at `W_POS` and prepares the environment.
///
/// Stock: `gamerule spawn_mobs false` / `spawn_monsters false` (no natural
/// mob can wander into a scenario; SmolMC has no natural spawner), then
/// `tick freeze`, `gamemode creative`, `tp`. SmolMC: operator grant (the
/// scenarios drive vanilla commands as an operator), the game-mode fixture
/// and a real move packet. Creative: undead and hoglins never target the
/// observer (`EntitySelector.NO_CREATIVE_OR_SPECTATOR`) and explosions
/// cannot hurt it.
pub(super) async fn watcher(b: &Backend) -> Client {
    let w = b.join(WATCHER).await;
    match b {
        Backend::Stock(s) => {
            s.run("gamerule spawn_mobs false", "spawn_mobs").await;
            s.run("gamerule spawn_monsters false", "spawn_monsters")
                .await;
            b.freeze().await;
            s.gamemode("creative", WATCHER).await;
            s.tp(WATCHER, W_POS, Some((-90.0, 0.0))).await;
            s.step(1).await;
        }
        Backend::SmolMc(s) => {
            s.grant_operator(&w).await;
            s.fixture_game_mode(&w, 1).await;
            w.st().position = Some(W_POS);
            w.send_all(vec![
                crate::vanilla_likeness::harness::packets::out::move_pos_rot(
                    W_POS, -90.0, 0.0, true,
                ),
                crate::vanilla_likeness::harness::packets::out::client_tick_end(),
            ]);
            s.tick(1).await;
        }
    }
    b.tick_bulk(2).await;
    assert_eq!(
        w.st().game_mode,
        Some(1),
        "PRECONDITION: observer in creative mode"
    );
    w.assert_healthy();
    w
}

/// Runs an operator command: the console on stock (waits for the English
/// feedback `stock`), a real chat command from the operator observer on
/// SmolMC (waits at most 10 ticks for a SystemChat starting with `key`).
pub(super) async fn cmd(b: &Backend, w: &Client, command: &str, stock: &str, key: &str) {
    match b {
        Backend::Stock(s) => {
            s.run(command, stock).await;
            s.quiet().await;
        }
        Backend::SmolMc(s) => {
            s.command_feedback(w, command, key, 10).await;
        }
    }
}

/// `x y z` for a command, Rust's shortest round-trip formatting (whole
/// numbers print without a decimal point; x/z are always given with a
/// fraction so `WorldCoordinates` does not re-centre them).
pub(super) fn coords(p: [f64; 3]) -> String {
    format!("{} {} {}", p[0], p[1], p[2])
}

/// `/summon minecraft:<kind> <pos> <nbt>` (`server/commands/SummonCommand.java`:
/// with an NBT argument `finalizeSpawn` is skipped, so no random equipment,
/// baby or variant roll). Returns the id of the first AddEntity of that type
/// the observer receives. No server tick runs on stock between the command
/// and the AddEntity (console commands run after the level tick of a frozen
/// tick), so the entity's first tick is the first stepped tick.
pub(super) async fn summon(b: &Backend, w: &Client, kind: &str, pos: [f64; 3], nbt: &str) -> i32 {
    let want = vanilla::entity_type(kind);
    let mark = w.mark();
    let command = format!("summon minecraft:{kind} {} {nbt}", coords(pos));
    cmd(b, w, &command, "Summoned new ", "commands.summon.success[").await;
    if let Backend::SmolMc(s) = b {
        s.until(
            w,
            3,
            &format!("PRECONDITION: AddEntity for /{command}"),
            |st| {
                st.events[mark..]
                    .iter()
                    .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == want))
            },
        )
        .await;
    }
    w.events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == want => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: /{command} sent no AddEntity to the observer:\n{}",
                quiet(&w.events_since(mark))
            )
        })
}

/// `/setblock x y z minecraft:<spec>` as an operator command
/// (`server/commands/SetBlockCommand.java`, mode replace: `Level.setBlock`
/// with neighbour updates and `onPlace`, unlike a fixture edit).
pub(super) async fn setblock(b: &Backend, w: &Client, pos: [i32; 3], spec: &str) {
    let command = format!("setblock {} {} {} minecraft:{spec}", pos[0], pos[1], pos[2]);
    match b {
        Backend::Stock(s) => {
            s.setblock(pos, &format!("minecraft:{spec}")).await;
            s.quiet().await;
        }
        Backend::SmolMc(s) => {
            s.command_feedback(w, &command, "commands.setblock.success[", 10)
                .await;
        }
    }
}

/// `/fill a b minecraft:<spec>` as an operator command.
pub(super) async fn fill(b: &Backend, w: &Client, a: [i32; 3], c: [i32; 3], spec: &str) {
    let command = format!(
        "fill {} {} {} {} {} {} minecraft:{spec}",
        a[0], a[1], a[2], c[0], c[1], c[2]
    );
    match b {
        Backend::Stock(s) => {
            s.fill(a, c, &format!("minecraft:{spec}")).await;
            s.quiet().await;
        }
        Backend::SmolMc(s) => {
            s.command_feedback(w, &command, "commands.fill.success[", 10)
                .await;
        }
    }
}

/// `/gamerule <rule> <value>` (feedback `commands.gamerule.set`).
pub(super) async fn gamerule(b: &Backend, w: &Client, rule: &str, value: &str) {
    cmd(
        b,
        w,
        &format!("gamerule {rule} {value}"),
        &format!("is now set to {value}"),
        &format!("commands.gamerule.set[{rule},{value}]"),
    )
    .await;
}

/// Advances in contiguous runs of `chunk` ticks (one `tick step` each on
/// stock, where per-tick stepping is slow) until `pred` holds, at most
/// `chunks` runs. Panics with `what` otherwise. Use only where exact tick
/// stamps are not asserted.
pub(super) async fn until_bulk(
    b: &Backend,
    w: &Client,
    chunks: u64,
    chunk: u64,
    what: &str,
    pred: impl Fn(&crate::vanilla_likeness::harness::ClientState) -> bool,
) {
    b.quiet().await;
    for _ in 0..chunks {
        if pred(&w.st()) {
            return;
        }
        b.tick_bulk(chunk).await;
        b.quiet().await;
    }
    if pred(&w.st()) {
        return;
    }
    let evs = w.st().events.clone();
    panic!(
        "condition `{what}` not reached within {} ticks:\n{}",
        chunks * chunk,
        quiet(&evs[evs.len().saturating_sub(30)..])
    );
}

// --------------------------------------------------------------- decoders

/// Damage-type names of the observer's synchronised `minecraft:damage_type`
/// registry, indexed like `ClientboundDamageEventPacket.sourceTypeId`.
pub(super) fn damage_type_name(w: &Client, index: i32) -> String {
    let names = w
        .st()
        .registries
        .get("minecraft:damage_type")
        .cloned()
        .unwrap_or_default();
    names
        .get(index as usize)
        .cloned()
        .unwrap_or_else(|| format!("#{index}"))
}

/// DamageEvents for `id`: (tick, damage type without `minecraft:`).
pub(super) fn hits(w: &Client, ev: &[Event], id: i32) -> Vec<(u64, String)> {
    let raw: Vec<(u64, i32)> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id: i, source_type, ..
            } if i == id => Some((e.tick, source_type)),
            _ => None,
        })
        .collect();
    raw.into_iter()
        .map(|(t, s)| {
            let n = damage_type_name(w, s);
            (t, n.strip_prefix("minecraft:").unwrap_or(&n).to_owned())
        })
        .collect()
}

/// Ticks of DamageEvents of type `name` for `id`.
pub(super) fn hit_ticks(w: &Client, ev: &[Event], id: i32, name: &str) -> Vec<u64> {
    hits(w, ev, id)
        .into_iter()
        .filter(|(_, n)| n == name)
        .map(|(t, _)| t)
        .collect()
}

/// Every SetEntityData value at `index` for `id`, with arrival ticks.
pub(super) fn meta_values(ev: &[Event], id: i32, index: u8) -> Vec<(u64, MetaValue)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => values
                .iter()
                .find(|(k, _)| *k == index)
                .map(|(_, v)| (e.tick, v.clone())),
            _ => None,
        })
        .collect()
}
pub(super) fn meta_ints(ev: &[Event], id: i32, index: u8) -> Vec<(u64, i32)> {
    meta_values(ev, id, index)
        .into_iter()
        .map(|(t, v)| match v {
            MetaValue::Int(x) => (t, x),
            other => panic!("entity data {index} of #{id} is not an INT: {other:?}"),
        })
        .collect()
}
pub(super) fn meta_floats(ev: &[Event], id: i32, index: u8) -> Vec<(u64, f32)> {
    meta_values(ev, id, index)
        .into_iter()
        .map(|(t, v)| match v {
            MetaValue::Float(x) => (t, x),
            other => panic!("entity data {index} of #{id} is not a FLOAT: {other:?}"),
        })
        .collect()
}
pub(super) fn meta_bytes(ev: &[Event], id: i32, index: u8) -> Vec<(u64, i8)> {
    meta_values(ev, id, index)
        .into_iter()
        .map(|(t, v)| match v {
            MetaValue::Byte(x) => (t, x),
            other => panic!("entity data {index} of #{id} is not a BYTE: {other:?}"),
        })
        .collect()
}

/// `Entity.DATA_SHARED_FLAGS_ID` (index 0), `DATA_AIR_SUPPLY_ID` (1),
/// `DATA_TICKS_FROZEN` (7) — the eight `Entity` accessors come first;
/// `LivingEntity.DATA_HEALTH_ID` is index 9 (living flags 8);
/// `PrimedTnt.DATA_FUSE_ID` is index 8.
pub(super) const META_FLAGS: u8 = 0;
pub(super) const META_AIR: u8 = 1;
pub(super) const META_FROZEN: u8 = 7;
pub(super) const META_HEALTH: u8 = 9;
pub(super) const META_FUSE: u8 = 8;
/// `Entity.FLAG_ONFIRE` bit of the shared flags.
pub(super) const FLAG_ON_FIRE: i8 = 0x01;

/// Health changes of `id` (index 9) in arrival order. The spawn health is
/// sent twice before any change: in the pairing data
/// (`ServerEntity.sendPairingData` → `getNonDefaultValues`, since it differs
/// from the accessor default 1.0) and again by the entity's first
/// `ServerEntity.sendChanges` (loading "Health" through `setHealth` marked it
/// dirty; pairing does not clear dirty flags). Leading values equal to the
/// first one (the spawn health) are therefore dropped; the scenarios never
/// heal back to it.
pub(super) fn healths(ev: &[Event], id: i32) -> Vec<(u64, f32)> {
    let all: Vec<(u64, f32)> = meta_floats(ev, id, META_HEALTH);
    let has_add = added_at(ev, id).is_some();
    match all.first() {
        Some(&(_, spawn)) if has_add => all.into_iter().skip_while(|h| h.1 == spawn).collect(),
        _ => all,
    }
}

/// Tick of the first RemoveEntities naming `id`.
pub(super) fn removed_at(ev: &[Event], id: i32) -> Option<u64> {
    ev.iter().find_map(|e| match &e.pkt {
        Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
        _ => None,
    })
}

/// Tick of the AddEntity for `id`.
pub(super) fn added_at(ev: &[Event], id: i32) -> Option<u64> {
    ev.iter().find_map(|e| match e.pkt {
        Cb::AddEntity { id: i, .. } if i == id => Some(e.tick),
        _ => None,
    })
}

/// AddEntity packets of `kind`: (tick, id, pos, vel, data).
pub(super) fn adds_of(ev: &[Event], kind: &str) -> Vec<(u64, i32, [f64; 3], [f64; 3], i32)> {
    let want = vanilla::entity_type(kind);
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity {
                id,
                kind: k,
                pos,
                vel,
                data,
                ..
            } if k == want => Some((e.tick, id, pos, vel, data)),
            _ => None,
        })
        .collect()
}

/// `ClientboundExplodePacket`s: (tick, centre).
pub(super) fn explosions(ev: &[Event]) -> Vec<(u64, [f64; 3])> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::Explode { center, .. } => Some((e.tick, center)),
            _ => None,
        })
        .collect()
}

/// Which packet produced a position report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Via {
    Add,
    Move,
    Sync,
    Teleport,
}

/// A position the observer's client holds for an entity after one packet.
#[derive(Clone, Copy, Debug)]
pub(super) struct Report {
    pub tick: u64,
    /// `Event.seq` of the packet (global arrival order on this client).
    pub seq: usize,
    pub pos: [f64; 3],
    pub on_ground: bool,
    pub via: Via,
    /// Whether the packet changed the client position.
    pub moved: bool,
}

/// `VecDeltaCodec.encode` (`Math.round(v * 4096)` = floor(v·4096 + 0.5)).
pub(super) fn encode4096(v: f64) -> i64 {
    (v * 4096.0 + 0.5).floor() as i64
}

/// Replays the vanilla client's position model for `id` over `ev` (which must
/// contain its AddEntity): relative moves through `VecDeltaCodec.decode`,
/// position syncs and absolute teleports exactly. Rotation-only moves are
/// skipped.
pub(super) fn track(ev: &[Event], id: i32) -> Vec<Report> {
    let mut out: Vec<Report> = Vec::new();
    let mut cur: Option<[f64; 3]> = None;
    for e in ev {
        match &e.pkt {
            Cb::AddEntity { id: i, pos, .. } if *i == id => {
                cur = Some(*pos);
                out.push(Report {
                    tick: e.tick,
                    seq: e.seq,
                    pos: *pos,
                    on_ground: false,
                    via: Via::Add,
                    moved: true,
                });
            }
            Cb::MoveEntity {
                id: i,
                delta: Some(d),
                on_ground,
                ..
            } if *i == id => {
                let Some(base) = cur else { continue };
                let mut p = base;
                for a in 0..3 {
                    if d[a] != 0 {
                        p[a] = (encode4096(base[a]) + i64::from(d[a])) as f64 / 4096.0;
                    }
                }
                cur = Some(p);
                out.push(Report {
                    tick: e.tick,
                    seq: e.seq,
                    pos: p,
                    on_ground: *on_ground,
                    via: Via::Move,
                    moved: d.iter().any(|v| *v != 0),
                });
            }
            Cb::EntityPositionSync {
                id: i,
                pos,
                on_ground,
                ..
            } if *i == id => {
                let moved = cur != Some(*pos);
                cur = Some(*pos);
                out.push(Report {
                    tick: e.tick,
                    seq: e.seq,
                    pos: *pos,
                    on_ground: *on_ground,
                    via: Via::Sync,
                    moved,
                });
            }
            Cb::TeleportEntity {
                id: i,
                pos,
                relatives,
                on_ground,
                ..
            } if *i == id => {
                let p = if *relatives == 0 {
                    *pos
                } else {
                    let base = cur.unwrap_or([0.0; 3]);
                    let mut p = *pos;
                    for (a, bit) in [(0usize, 1i32), (1, 2), (2, 4)] {
                        if relatives & bit != 0 {
                            p[a] += base[a];
                        }
                    }
                    p
                };
                let moved = cur != Some(p);
                cur = Some(p);
                out.push(Report {
                    tick: e.tick,
                    seq: e.seq,
                    pos: p,
                    on_ground: *on_ground,
                    via: Via::Teleport,
                    moved,
                });
            }
            _ => {}
        }
    }
    out
}

/// Client-side reconstruction error bound for a relative move (1/8192) plus
/// double rounding slack.
pub(super) const POS_TOL: f64 = 1.0 / 8192.0 + 1e-9;

/// Asserts that every in-flight report's y (strictly above `floor_y`, and
/// below `cap`) equals some `path[k]` within [`POS_TOL`], with `k`
/// non-decreasing over the reports. Returns the matched indices.
pub(super) fn assert_on_path(
    what: &str,
    reports: &[Report],
    path: &[f64],
    floor_y: f64,
    ev: &[Event],
) -> Vec<usize> {
    let mut k = 0usize;
    let mut matched = Vec::new();
    for r in reports.iter().filter(|r| r.via != Via::Add) {
        let y = r.pos[1];
        if y <= floor_y + POS_TOL {
            continue;
        }
        let found = (k..path.len()).find(|&i| (path[i] - y).abs() <= POS_TOL);
        match found {
            Some(i) => {
                k = i;
                matched.push(i);
            }
            None => panic!(
                "{what}: reported y {y} (tick {}, {:?}) is not on the vanilla path at or after step {k}; \
                 path[{k}..]: {:?}\nevents:\n{}",
                r.tick,
                r.via,
                &path[k..path.len().min(k + 12)],
                quiet(ev)
            ),
        }
    }
    matched
}

// ------------------------------------------------------------ physics ports

/// Per-tick y positions of a falling `LivingEntity` without AI input:
/// `path[k]` is the feet y after `k` ticks (`path[0] = y0`), until it rests on
/// `floor_y`. Also returns the landing tick and the `fallDistance` the
/// landing `move` reports to `checkFallDamage`.
/// `slow_falling`: `getEffectiveGravity` → `min(0.08, 0.01)` while falling,
/// and `aiStep` resets `fallDistance` every tick before `travel`.
pub(super) fn living_fall(y0: f64, floor_y: f64, slow_falling: bool) -> (Vec<f64>, usize, f64) {
    let gravity = 0.08_f64; // Attributes.GRAVITY default
    // computeModifiedFriction(0.98F, AIR_DRAG_MODIFIER = 1.0)
    let fric = (1.0_f32 - (1.0_f32 - 0.98_f32) * 1.0_f32).clamp(0.0, 1.0);
    let mut y = y0;
    let mut v = 0.0_f64;
    let mut fd = 0.0_f64;
    let mut path = vec![y0];
    for k in 1..=2000usize {
        if v.abs() < 0.003 {
            v = 0.0;
        }
        if slow_falling {
            fd = 0.0; // LivingEntity.aiStep: resetFallDistance under SLOW_FALLING
        }
        // travelInAir → move(SELF, deltaMovement)
        let mut ya = v;
        let mut landed = false;
        if y + v <= floor_y {
            ya = floor_y - y;
            landed = true;
        }
        y += ya;
        if ya < 0.0 {
            fd -= f64::from(ya as f32);
        }
        if landed {
            path.push(floor_y);
            return (path, k, fd);
        }
        let g = if slow_falling && v <= 0.0 {
            gravity.min(0.01)
        } else {
            gravity
        };
        v = (v - g) * f64::from(fric);
        path.push(y);
    }
    panic!("living_fall did not land");
}

/// `LivingEntity.calculateFallDamage` with the default attributes
/// (safe fall distance 3.0, multiplier 1.0, damage modifier 1.0F).
pub(super) fn living_fall_damage(fall_distance: f64) -> i32 {
    ((fall_distance + 1.0e-6 - 3.0) * f64::from(1.0_f32) * 1.0).floor() as i32
}

/// Per-tick y of an entity whose `tick` applies gravity 0.04 before `move`
/// and then scales by 0.98F (`ItemEntity`, `PrimedTnt`, `FallingBlockEntity`),
/// starting at rest. Returns (path, landing tick, landing fallDistance).
pub(super) fn drag_fall(y0: f64, floor_y: f64) -> (Vec<f64>, usize, f64) {
    let drag = f64::from(0.98_f32);
    let mut y = y0;
    let mut v = 0.0_f64;
    let mut fd = 0.0_f64;
    let mut path = vec![y0];
    for k in 1..=4000usize {
        v -= 0.04; // applyGravity (getDefaultGravity 0.04)
        let mut ya = v;
        let mut landed = false;
        if y + v <= floor_y {
            ya = floor_y - y;
            landed = true;
        }
        y += ya;
        if ya < 0.0 {
            fd -= f64::from(ya as f32);
        }
        if landed {
            path.push(floor_y);
            return (path, k, fd);
        }
        v *= drag;
        path.push(y);
    }
    panic!("drag_fall did not land");
}

/// Per-tick y of an item entity fully submerged in still water, starting at
/// rest: `setUnderwaterMovement` (`y + 5.0E-4F` while `y < 0.06F`), `move`,
/// then `y × 0.98F`. Valid while the item's water height exceeds 0.1.
pub(super) fn item_rise(y0: f64, ticks: usize) -> Vec<f64> {
    let drag = f64::from(0.98_f32);
    let mut y = y0;
    let mut v = 0.0_f64;
    let mut path = vec![y0];
    for _ in 0..ticks {
        if v < f64::from(0.06_f32) {
            v += f64::from(5.0e-4_f32);
        }
        y += v;
        v *= drag;
        path.push(y);
    }
    path
}

/// Whole formatted event dump for failure messages.
pub(super) fn dump(ev: &[Event]) -> String {
    fmt_events(ev)
}

#[test]
fn edge_phys_port_self_check() {
    // LivingEntity: tick 1 moves 0, tick 2 moves -0.08 * 0.98F.
    let (p, _, _) = living_fall(74.0, 64.0, false);
    assert_eq!(p[1], 74.0);
    assert!((p[2] - (74.0 - 0.08 * f64::from(0.98_f32))).abs() < 1e-12);
    // Gravity-first entities: tick 1 already moves -0.04.
    let (q, _, _) = drag_fall(74.0, 64.0);
    assert!((q[1] - 73.96).abs() < 1e-12);
    // Fall damage boundary: 3.9 blocks → 0, 4.0 → 1, 12 → 9.
    for (h, d) in [(3.9, 0), (4.0, 1), (12.0, 9)] {
        let (_, _, fd) = living_fall(64.0 + h, 64.0, false);
        assert_eq!(living_fall_damage(fd), d, "height {h}: fall distance {fd}");
    }
    assert_eq!(encode4096(-0.5 / 4096.0), 0);
}
