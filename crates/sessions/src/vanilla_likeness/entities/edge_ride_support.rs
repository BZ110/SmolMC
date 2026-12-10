//! Shared setup, decoders, packet builders and vanilla physics ports for the
//! `edge_ride_*` modules (boats, minecarts, rails and the riding surface).
//! Status: AWAITING INDEPENDENT VALIDATION.
//!
//! Nothing here computes an expected value from SmolMC. The ports below are
//! line-by-line transcriptions of vanilla 26.3 (paths relative to
//! `unz/net/minecraft/`) using the same float/double operations in the same
//! order:
//!
//! - `world/entity/vehicle/minecart/OldMinecartBehavior.java` `tick` /
//!   `moveAlongTrack` / `comeOffTrack`: a cart on a flat rail keeps its
//!   projected horizontal motion, moves `clamp(xx * v, ±maxSpeed)` with
//!   `xx = isVehicle ? 0.75 : 1.0` and `maxSpeed = 0.4` on land
//!   (`OldMinecartBehavior.getMaxSpeed`), then `AbstractMinecart.applyNaturalSlowdown`
//!   scales x/z by `getSlowdownFactor()` = `isVehicle ? 0.997 : 0.96`
//!   (`OldMinecartBehavior.getSlowdownFactor`). A player first passenger's
//!   `getLastClientMoveIntent()` adds `moveIntent * 0.001` per tick while the
//!   cart's horizontal speed² < 0.01 (`moveAlongTrack`, `MINECART_RIDABLE_THRESHOLD`
//!   is the 0.01 gate used there).
//! - `server/level/ServerPlayer.java` `getLastClientMoveIntent` +
//!   `world/entity/Entity.java` `getInputVector`: the intent of a pure
//!   forward input is `(-sin(yaw * 0.017453292F), 0, cos(yaw * 0.017453292F))`
//!   with the degree→radian conversion in `float`.
//! - `world/entity/vehicle/boat/AbstractBoat.java` `floatBoat` /
//!   `getDefaultGravity`: an IN_AIR boat applies `x/z × 0.9` and
//!   `y += -0.04` before `move`; a landing `move` clips y to the ground.
//! - `world/entity/vehicle/minecart/MinecartFurnace.java` `interact` /
//!   `addFuel` / `applyNaturalSlowdown` / `getMaxSpeed`: coal or charcoal
//!   (`data/minecraft/tags/item/furnace_minecart_fuel.json`) adds 3600 fuel
//!   while `fuel + 3600 <= 32000`, sets `push = cartPos - interactPos`
//!   (horizontal) and consumes one item; the fueled cart moves at
//!   `clamp(v, ±0.2)` per tick (`getMaxSpeed` = 0.5 × 0.4 on land).
//! - `server/level/ServerEntity.java` `sendChanges`: position reports go out
//!   on `updateInterval` ticks (boats/minecarts keep the `EntityType.Builder`
//!   default 3, `world/entity/EntityType.java` Builder ctor) when the encoded
//!   delta changed by ≥ 7.62939453125E-6 (2⁻¹⁷) or every 60 ticks;
//!   `SetEntityMotion` when the motion changed by > 1.0E-7; `SetPassengers`
//!   whenever the passenger list changes.
//! - `network/LpVec3.java` (wire motion) and `network/protocol/game/
//!   VecDeltaCodec.java` (wire position, 1/4096): reproduced by
//!   `combat::formulas::lp_vec3_roundtrip` and the replay below.
//! - `util/Mth.java` `packDegrees`: `(byte) floor(angle * 256.0F / 360.0F)`.
//!
//! Timing on stock: `tick freeze` stops entity ticks but not player ticks and
//! not `ChunkMap.tick`, so an entity's `updateInterval` phase is unknown;
//! tests anchor exact arithmetic on an observed packet tick and use bounded
//! windows elsewhere (the documented edge_sync/edge_phys pattern).

use crate::vanilla_likeness::combat::formulas::lp_vec3_roundtrip;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Rd, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

pub(super) use crate::vanilla_likeness::combat::quiet;

/// `fmt_events` for a filtered subset of event references (the harness
/// `Event` is `Clone`, so the subset can be materialised cheaply).
pub(super) fn fmt_refs(ev: &[&Event]) -> String {
    fmt_events(&ev.iter().map(|&e| e.clone()).collect::<Vec<_>>())
}

/// One SmolMC `#[tokio::test]` and one stock witness per scenario call
/// (same shape as `edge_phys_support::dual`).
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

// ------------------------------------------------------------- synched data

/// `Entity.java` declares the eight base accessors (declaration order,
/// `SynchedEntityData.defineId` assigns the ids in static-init order through
/// `ClassTreeIdRegistry`): shared flags 0, air supply 1, custom name 2,
/// name-visible 3, silent 4, no-gravity 5, pose 6, ticks frozen 7.
pub(super) const META_FLAGS: u8 = 0;
pub(super) const META_AIR: u8 = 1;
pub(super) const META_POSE: u8 = 6;
pub(super) const META_FROZEN: u8 = 7;
/// `ItemEntity.java` extends `Entity` directly: `DATA_ITEM` is index 8.
pub(super) const META_ITEM: u8 = 8;
/// `VehicleEntity.java` (extends `Entity`): `DATA_ID_HURT` 8 (int, default 0),
/// `DATA_ID_HURTDIR` 9 (int, default 1), `DATA_ID_DAMAGE` 10 (float, default 0.0).
pub(super) const META_HURT: u8 = 8;
pub(super) const META_HURT_DIR: u8 = 9;
pub(super) const META_DAMAGE: u8 = 10;
/// `AbstractBoat.java`: `DATA_ID_PADDLE_LEFT` 11, `DATA_ID_PADDLE_RIGHT` 12,
/// `DATA_ID_BUBBLE_TIME` 13 (the 11/12 pair is confirmed by
/// `entities/vehicles_villagers.rs`'s stock-validated paddle test).
pub(super) const META_PADDLE_LEFT: u8 = 11;
pub(super) const META_PADDLE_RIGHT: u8 = 12;
pub(super) const META_BUBBLE_TIME: u8 = 13;
/// `AbstractMinecart.java`: `DATA_ID_CUSTOM_DISPLAY_BLOCK` 11,
/// `DATA_ID_DISPLAY_OFFSET` 12; `MinecartFurnace.java`: `DATA_ID_FUEL` 13.
pub(super) const META_DISPLAY_BLOCK: u8 = 11;
pub(super) const META_DISPLAY_OFFSET: u8 = 12;
pub(super) const META_FUEL: u8 = 13;

// ------------------------------------------------------------------- setup

/// Joins a creative observer at `pos` and prepares the environment
/// (edge_phys pattern: stock `gamerule spawn_mobs/spawn_monsters false`,
/// `tick freeze`, creative, tp; SmolMC operator grant, game-mode fixture and
/// a real move packet).
pub(super) async fn observer(b: &Backend, name: &str, pos: [f64; 3]) -> Client {
    let w = b.join(name).await;
    match b {
        Backend::Stock(s) => {
            s.run("gamerule spawn_mobs false", "spawn_mobs").await;
            s.run("gamerule spawn_monsters false", "spawn_monsters")
                .await;
            b.freeze().await;
            s.gamemode("creative", name).await;
            s.tp(name, pos, Some((-90.0, 0.0))).await;
            s.step(1).await;
        }
        Backend::SmolMc(s) => {
            s.grant_operator(&w).await;
            s.fixture_game_mode(&w, 1).await;
            w.st().position = Some(pos);
            w.send_all(vec![
                crate::vanilla_likeness::harness::packets::out::move_pos_rot(
                    pos, -90.0, 0.0, true,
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
        "PRECONDITION: observer {name} in creative mode"
    );
    w.assert_healthy();
    w
}

/// Joins a second creative observer at `pos` without re-running the
/// environment gamerules (calling `observer` twice would re-issue
/// `gamerule spawn_mobs false`, which fails on stock when already set —
/// WORLD_EDGE_BRIEF: "A /gamerule set to its current value fails").
pub(super) async fn extra_watcher(b: &Backend, name: &str, pos: [f64; 3]) -> Client {
    let w = b.join(name).await;
    match b {
        Backend::Stock(s) => {
            s.gamemode("creative", name).await;
            s.tp(name, pos, Some((-90.0, 0.0))).await;
            s.step(1).await;
        }
        Backend::SmolMc(s) => {
            s.grant_operator(&w).await;
            s.fixture_game_mode(&w, 1).await;
            w.st().position = Some(pos);
            w.send_all(vec![
                crate::vanilla_likeness::harness::packets::out::move_pos_rot(
                    pos, -90.0, 0.0, true,
                ),
                crate::vanilla_likeness::harness::packets::out::client_tick_end(),
            ]);
            s.tick(1).await;
        }
    }
    b.tick_bulk(1).await;
    assert_eq!(
        w.st().game_mode,
        Some(1),
        "PRECONDITION: extra observer {name} in creative mode"
    );
    w.assert_healthy();
    w
}

/// Like [`observer`], but in SURVIVAL mode. Needed whenever the scenario
/// depends on item CONSUMPTION: `world/entity/player/Player.java`
/// `interactOn` restores the used stack for a creative player
/// (`hasInfiniteMaterials()` → `itemStack.setCount(clone)`), so a creative
/// observer's hotbar count never drops after an entity interaction.
pub(super) async fn survival_observer(b: &Backend, name: &str, pos: [f64; 3]) -> Client {
    let w = b.join(name).await;
    match b {
        Backend::Stock(s) => {
            s.run("gamerule spawn_mobs false", "spawn_mobs").await;
            s.run("gamerule spawn_monsters false", "spawn_monsters")
                .await;
            b.freeze().await;
            // A fresh join lands in the server default mode: the Login packet
            // carries `game_mode`, decoded into `st.game_mode`
            // (`harness/mod.rs:1576`). `gamemode survival` on an ALREADY-survival
            // player is a no-op — `ServerPlayer.setGameMode:1948` returns false
            // when `changeGameModeForPlayer` rejects the same mode, so
            // `GameModeCommand.setGameMode:75` never logs "Set ... game mode to"
            // and the harness `gamemode` helper would time out waiting. Only issue
            // it when the mode is not already survival; the post-join assert below
            // still proves the end state.
            if w.st().game_mode != Some(0) {
                s.gamemode("survival", name).await;
            }
            s.tp(name, pos, Some((-90.0, 0.0))).await;
            s.step(1).await;
        }
        Backend::SmolMc(s) => {
            s.grant_operator(&w).await;
            s.fixture_game_mode(&w, 0).await;
            w.st().position = Some(pos);
            w.send_all(vec![
                crate::vanilla_likeness::harness::packets::out::move_pos_rot(
                    pos, -90.0, 0.0, true,
                ),
                crate::vanilla_likeness::harness::packets::out::client_tick_end(),
            ]);
            s.tick(1).await;
        }
    }
    b.tick_bulk(2).await;
    assert_eq!(
        w.st().game_mode,
        Some(0),
        "PRECONDITION: survival observer {name} in survival mode"
    );
    w.assert_healthy();
    w
}

/// Runs a command: the console on stock (waits for the English feedback
/// `expect`), a chat command from the operator observer on SmolMC (waits at
/// most 10 ticks for a SystemChat starting with `key`).
pub(super) async fn cmd(b: &Backend, w: &Client, command: &str, expect: &str, key: &str) {
    match b {
        Backend::Stock(s) => {
            s.run(command, expect).await;
            s.quiet().await;
        }
        Backend::SmolMc(s) => {
            s.command_feedback(w, command, key, 10).await;
        }
    }
}

/// `x y z` with fractional x/z so `WorldCoordinates` does not re-centre
/// (edge_phys `coords`).
pub(super) fn coords(p: [f64; 3]) -> String {
    format!("{} {} {}", p[0], p[1], p[2])
}

/// `/summon minecraft:<kind> <pos> <nbt>`; returns the id of the first
/// AddEntity of that type the observer receives. With an NBT argument
/// `SummonCommand` skips `finalizeSpawn` (edge_phys `summon`), so a freshly
/// summoned vehicle carries no random state; on stock the entity's first tick
/// is the first stepped tick after the command.
pub(super) async fn summon(b: &Backend, w: &Client, kind: &str, pos: [f64; 3], nbt: &str) -> i32 {
    let want = vanilla::entity_type(kind);
    let mark = w.mark();
    let command = format!("summon minecraft:{kind} {} {nbt}", coords(pos));
    cmd(b, w, &command, "Summoned new ", "commands.summon.success[").await;
    if let Backend::SmolMc(s) = b {
        s.until(w, 3, &format!("PRECONDITION: AddEntity for /{command}"), |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == want))
        })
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

/// `/setblock x y z minecraft:<spec>` as an operator/console command
/// (`Level.setBlock` with neighbour updates and `onPlace`, unlike a fixture
/// edit — needed so rail neighbour/power updates run).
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

/// `/fill a b minecraft:<spec>` as an operator/console command.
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

/// `/damage <selector> <amount>` (`server/commands/DamageCommand.java`:
/// `target.hurtServer(level, damageSources().generic(), amount)`, success
/// feedback `commands.damage.success` = "Applied %s damage to %s").
pub(super) async fn damage(b: &Backend, w: &Client, selector: &str, amount: f32) {
    let command = format!("damage {selector} {amount}");
    cmd(b, w, &command, "Applied ", "commands.damage.success").await;
}

/// `/tp <selector> x y z` (`server/commands/TeleportCommand.java`; success
/// feedback `commands.teleport.success.location.single` =
/// "Teleported %s to %s, %s, %s").
pub(super) async fn tp_entity(b: &Backend, w: &Client, selector: &str, pos: [f64; 3]) {
    let command = format!("tp {selector} {}", coords(pos));
    cmd(b, w, &command, "Teleported ", "commands.teleport.success").await;
}

/// Count in the observer's hotbar slot `slot` (0..=8) after an authoritative
/// inventory resync (`Backend::refresh_inventory`, the documented stale-state
/// click of `items/`).
pub(super) async fn hotbar_count(b: &Backend, c: &Client, slot: usize) -> i32 {
    b.refresh_inventory(c).await;
    let st = c.st();
    st.inventory
        .get(36 + slot)
        .map(|s| s.count)
        .unwrap_or(0)
}

// ------------------------------------------------------------- decoders

/// `ClientboundSetPassengersPacket` (varint vehicle, varint count, passenger
/// varints) from the untyped `Cb::Other` stream, as in
/// `entities/vehicles_villagers.rs`.
pub(super) fn set_passengers_events(ev: &[Event]) -> Vec<(u64, i32, Vec<i32>)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Other { id, .. } if *id == vanilla::play_cb::SET_PASSENGERS => {
                let mut r = Rd::new(&e.raw);
                let vehicle = r.varint().expect("SetPassengers vehicle varint");
                let count = r.varint().expect("SetPassengers count varint");
                let mut passengers = Vec::with_capacity(count.max(0) as usize);
                for _ in 0..count {
                    passengers.push(r.varint().expect("SetPassengers passenger varint"));
                }
                r.finish().expect("SetPassengers trailing bytes");
                Some((e.tick, vehicle, passengers))
            }
            _ => None,
        })
        .collect()
}

/// Every SetEntityData value at `index` for `id`, with arrival ticks
/// (edge_phys pattern).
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
pub(super) fn meta_bools(ev: &[Event], id: i32, index: u8) -> Vec<(u64, bool)> {
    meta_values(ev, id, index)
        .into_iter()
        .map(|(t, v)| match v {
            MetaValue::Bool(x) => (t, x),
            other => panic!("entity data {index} of #{id} is not a BOOL: {other:?}"),
        })
        .collect()
}

/// Tick of the AddEntity for `id`.
pub(super) fn added_at(ev: &[Event], id: i32) -> Option<u64> {
    ev.iter().find_map(|e| match &e.pkt {
        Cb::AddEntity { id: i, .. } if *i == id => Some(e.tick),
        _ => None,
    })
}

/// Tick of the first RemoveEntities naming `id`.
pub(super) fn removed_at(ev: &[Event], id: i32) -> Option<u64> {
    ev.iter().find_map(|e| match &e.pkt {
        Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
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

/// A position the observer's client holds for an entity after one packet
/// (edge_phys `Report`).
#[derive(Clone, Copy, Debug)]
pub(super) struct Report {
    pub tick: u64,
    pub seq: usize,
    pub pos: [f64; 3],
    pub on_ground: bool,
    pub via: Via,
}

/// `VecDeltaCodec.encode` (`Math.round(v * 4096)`).
pub(super) fn encode4096(v: f64) -> i64 {
    (v * 4096.0 + 0.5).floor() as i64
}

/// Client-side reconstruction error bound for a relative move (1/8192) plus
/// double rounding slack (edge_phys `POS_TOL`).
pub(super) const POS_TOL: f64 = 1.0 / 8192.0 + 1e-9;

/// Replays the vanilla client's position model for `id` over `ev` (which must
/// contain its AddEntity): relative moves through `VecDeltaCodec.decode`,
/// position syncs and absolute teleports exactly. Rotation-only moves are
/// skipped (edge_phys `track`).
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
                });
            }
            Cb::EntityPositionSync {
                id: i,
                pos,
                on_ground,
                ..
            } if *i == id => {
                cur = Some(*pos);
                out.push(Report {
                    tick: e.tick,
                    seq: e.seq,
                    pos: *pos,
                    on_ground: *on_ground,
                    via: Via::Sync,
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
                cur = Some(p);
                out.push(Report {
                    tick: e.tick,
                    seq: e.seq,
                    pos: p,
                    on_ground: *on_ground,
                    via: Via::Teleport,
                });
            }
            _ => {}
        }
    }
    out
}

/// Asserts that every in-flight position report's `axis` coordinate equals
/// some `path[k]` within [`POS_TOL`], with `k` non-decreasing over the
/// reports (edge_phys `assert_on_path`, axis-generalised). Returns the
/// matched indices.
pub(super) fn assert_axis_on_path(
    what: &str,
    reports: &[Report],
    path: &[f64],
    axis: usize,
    ev: &[Event],
) -> Vec<usize> {
    let mut k = 0usize;
    let mut matched = Vec::new();
    for r in reports.iter().filter(|r| r.via != Via::Add) {
        let v = r.pos[axis];
        let found = (k..path.len()).find(|&i| (path[i] - v).abs() <= POS_TOL);
        match found {
            Some(i) => {
                k = i;
                matched.push(i);
            }
            None => panic!(
                "{what}: reported axis-{axis} {v} (tick {}, {:?}) is not on the vanilla path at or after step {k}; \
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

/// Half-grid of `LpVec3` for a value of largest component `m`
/// (`network/LpVec3.java`: `pack(v) = round((v/scale*0.5+0.5)*32766)`,
/// `scale = ceil(max|component|)`, `unpack(q) = q*2/32766 - 1`, so the
/// decoded value is within `scale/32766` of the true one — the full grid
/// spans [-1, 1] in 32766 steps).
pub(super) fn lp_tol(v: [f64; 3]) -> f64 {
    let m = v[0].abs().max(v[1].abs()).max(v[2].abs());
    if m < 3.051944088384301E-5 {
        0.0
    } else {
        m.ceil() / 32766.0 + 1e-12
    }
}

/// Asserts every `SetEntityMotion` for `id` equals
/// `lp_vec3_roundtrip(path[k])` within [`lp_tol`](self::lp_tol) of the
/// ported velocity, with `k` non-decreasing. Returns the matched (tick, k).
pub(super) fn assert_motion_on_path(
    what: &str,
    ev: &[Event],
    id: i32,
    path: &[[f64; 3]],
) -> Vec<(u64, usize)> {
    let mut k = 0usize;
    let mut matched = Vec::new();
    for e in ev {
        if let Cb::EntityMotion { id: i, vel } = &e.pkt
            && *i == id
        {
            let found = (k..path.len()).find(|&j| {
                let want = lp_vec3_roundtrip(path[j]);
                let tol = lp_tol(path[j]).max(1e-12);
                (0..3).all(|a| (want[a] - vel[a]).abs() <= tol)
            });
            match found {
                Some(j) => {
                    k = j + 1;
                    matched.push((e.tick, j));
                }
                None => panic!(
                    "{what}: motion {vel:?} (tick {}) matches no ported velocity at or after step {k}; \
                     path[{k}..]: {:?}\nevents:\n{}",
                    e.tick,
                    &path[k..path.len().min(k + 12)],
                    quiet(ev)
                ),
            }
        }
    }
    matched
}

// -------------------------------------------------------- packet builders

/// `ServerboundMoveVehiclePacket` (`network/protocol/game/
/// ServerboundMoveVehiclePacket.java`: `PositionAndRotation` = three doubles
/// + two floats + the serverbound `onGround` boolean, as decoded by
/// `entities/vehicles_villagers.rs`).
pub(super) fn move_vehicle(pos: [f64; 3], yaw: f32, pitch: f32, on_ground: bool) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::MOVE_VEHICLE);
    w.f64(pos[0])
        .f64(pos[1])
        .f64(pos[2])
        .f32(yaw)
        .f32(pitch)
        .bool(on_ground);
    w.finish()
}

/// `ServerboundPaddleBoatPacket` (two booleans: left, right).
pub(super) fn paddle_boat(left: bool, right: bool) -> Vec<u8> {
    Wr::packet(vanilla::play_sb::PADDLE_BOAT).bool(left).bool(right).finish()
}

/// `sounds/SoundSource.java` ordinals (MASTER 0 … BLOCKS 4 … NEUTRAL 6);
/// the combat module exports only the hostile/neutral/player tail.
pub(super) const SRC_BLOCKS: i32 = 4;

/// `util/Mth.java` `packDegrees`: `(byte) floor(angle * 256.0F / 360.0F)`
/// (float arithmetic, floor — not truncation).
pub(super) fn pack_degrees(angle: f32) -> i8 {
    ((angle * 256.0f32 / 360.0f32).floor() as i32) as i8
}

// ---------------------------------------------------------- physics ports

/// Flat-rail coast of an unridden minecart with initial horizontal speed
/// `v0` along +x from `x0`: per tick `moveAlongTrack` moves
/// `clamp(v, ±0.4)` (`xx = 1.0`, `OldMinecartBehavior.getMaxSpeed` land 0.4)
/// and `applyNaturalSlowdown` scales by `0.96`
/// (`OldMinecartBehavior.getSlowdownFactor`, not a vehicle). The projection
/// keeps a pure-x motion unchanged on an `east_west` rail. Returns the x
/// position after each tick (`out[0] = x0`) and the motion after each tick
/// (`vel[k] = v0 * 0.96^k`, the value a `SetEntityMotion` on tick k carries).
pub(super) fn flat_coast(x0: f64, v0: f64, ticks: usize) -> (Vec<f64>, Vec<f64>) {
    let mut xs = vec![x0];
    let mut vs = vec![v0];
    let mut x = x0;
    let mut v = v0;
    for _ in 0..ticks {
        x += v.clamp(-0.4, 0.4);
        v *= 0.96;
        xs.push(x);
        vs.push(v);
    }
    (xs, vs)
}

/// `world/entity/player/Input.java` forward flag = 0x01;
/// `server/level/ServerPlayer.java` `getLastClientMoveIntent` builds
/// `(0, 0, 1)` for a pure forward input and `Entity.getInputVector` rotates
/// it by the player yaw with the radian conversion in `float`:
/// `(-sin(yaw * 0.017453292F), 0, cos(yaw * 0.017453292F))`.
pub(super) fn forward_intent(yaw: f32) -> [f64; 3] {
    let rad = (yaw * 0.017453292_f32) as f64;
    [-rad.sin(), 0.0, rad.cos()]
}

/// Rider-push port of `OldMinecartBehavior.moveAlongTrack` for a cart with a
/// player first passenger sending a pure forward input at `yaw`: while the
/// cart speed² < 0.01 the (projected, hence z-free) intent adds
/// `intent * 0.001` to the motion (the `ownDist < 0.01D` gate), the ridden
/// move uses `xx = 0.75` clamped to ±0.4, and the vehicle slowdown is
/// `0.997`. The axis projection at the top of every tick zeroes the tiny z
/// component the rotated intent contributes (`zD = 0` for an `east_west`
/// rail), and `LpVec3` would quantise it to 0 anyway (below
/// `ABS_MIN_VALUE`). Returns the x position after each tick and the motion
/// after each tick (the `SetEntityMotion` value of that tick).
pub(super) fn rider_push(x0: f64, yaw: f32, ticks: usize) -> (Vec<f64>, Vec<f64>) {
    let intent = forward_intent(yaw);
    let mut xs = vec![x0];
    let mut vs = vec![0.0];
    let mut x = x0;
    let mut vx = 0.0; // x motion at the start of a tick (after last slowdown)
    for _ in 0..ticks {
        // The projection keeps a pure-x motion; the gate reads the projected
        // speed², then the push adds the intent's x component.
        if (vx * vx) < 0.01 {
            vx += intent[0] * 0.001;
        }
        // move: xx = 0.75 (isVehicle), clamped to ±0.4 (maxSpeed land).
        x += (0.75 * vx).clamp(-0.4, 0.4);
        // applyNaturalSlowdown: vehicle slowdown 0.997 (z is projected to 0).
        vx *= 0.997;
        xs.push(x);
        vs.push(vx);
    }
    (xs, vs)
}

/// `AbstractBoat.floatBoat` IN_AIR branch + `getDefaultGravity` (0.04): per
/// tick `vy += -0.04` then `move`; a landing move clips y to `ground`
/// (vertical collision). Returns the y position after each tick
/// (`out[0] = y0`) and the tick of the first landing (`None` if it never
/// lands within `ticks`). x/z stay at their spawn values (0 × 0.9).
pub(super) fn boat_air_fall(y0: f64, ground: f64, ticks: usize) -> (Vec<f64>, Option<usize>) {
    let mut ys = vec![y0];
    let mut y = y0;
    let mut vy = 0.0;
    for k in 1..=ticks {
        vy += -0.04;
        y += vy;
        if y <= ground {
            y = ground;
            ys.push(y);
            return (ys, Some(k));
        }
        ys.push(y);
    }
    (ys, None)
}

/// `MinecartFurnace` fueled run on a flat rail (`interact` → `addFuel` sets
/// `push = cartPos - interactPos` horizontal and `fuel += 3600`; the motion
/// itself stays zero). Each `OldMinecartBehavior.moveAlongTrack` tick does, in
/// order (OldMinecartBehavior.java):
///   1. renormalise the horizontal motion to `pow = min(2.0, horizontalDistance)`
///      along the rail direction (lines 166-169: `pow = Math.min(2.0D,
///      movement.horizontalDistance()); movement = new Vec3(pow * xD / length,
///      …)`);
///   2. `move(MoverType.SELF, clamp(xx·v, ±getMaxSpeed))` — the position step is
///      clamped to the furnace land max speed `0.2` (`getMaxSpeed` = 0.5 ×
///      `OldMinecartBehavior` 0.4), so the cart advances ≤ 0.2/tick however fast
///      the motion vector grows (line 228);
///   3. `setDeltaMovement(applyNaturalSlowdown(v))` (line 235):
///      `MinecartFurnace.applyNaturalSlowdown` = `0.96 × (0.8 × v + push)`
///      (MinecartFurnace.java:93 then AbstractMinecart.java:470 × 0.96).
/// The renormalisation cap (step 1) makes the motion saturate: once `|v| ≥ 2.0`
/// the next tick is `0.96 × (0.8 × 2.0 + push) = 2.496` for push = 1.0, and it
/// stays there. Returns the x position and the motion after each tick
/// (`xs[0] = x0`; `xs[1] = x0` — the first tick does not move).
pub(super) fn furnace_run(x0: f64, push: f64, ticks: usize) -> (Vec<f64>, Vec<f64>) {
    let mut xs = vec![x0];
    let mut vs = vec![0.0];
    let mut x = x0;
    let mut v: f64 = 0.0;
    for k in 1..=ticks {
        // Step 1: renormalise the horizontal motion to min(2.0, |v|) along the
        // rail (a flat east-west rail keeps the sign, length 1 ⇒ direction 1).
        let capped = v.clamp(-2.0, 2.0);
        if k > 1 {
            // Step 2: move clamped to the furnace land max speed 0.2.
            x += capped.clamp(-0.2, 0.2);
        }
        // Step 3: applyNaturalSlowdown on the RENORMALISED motion.
        v = 0.96 * (0.8 * capped + push);
        xs.push(x);
        vs.push(v);
    }
    (xs, vs)
}

/// Whole formatted event dump for failure messages.
pub(super) fn dump(ev: &[Event]) -> String {
    fmt_events(ev)
}

#[test]
fn edge_ride_port_self_check() {
    // Mth.packDegrees: 90 → 64, 10 → 7, -10 → floor(-7.111) = -8.
    assert_eq!(pack_degrees(90.0), 64);
    assert_eq!(pack_degrees(10.0), 7);
    assert_eq!(pack_degrees(-10.0), -8);
    // Flat coast: tick 1 moves 0.4, motion decays 0.96.
    let (xs, vs) = flat_coast(2.5, 0.4, 2);
    assert!((xs[1] - 2.9).abs() < 1e-12);
    assert!((xs[2] - 3.284).abs() < 1e-12);
    assert!((vs[1] - 0.384).abs() < 1e-12);
    // Boat air fall: tick 1 moves -0.04; from 70.0 it lands at 64.0 on tick 17.
    let (ys, landed) = boat_air_fall(70.0, 64.0, 40);
    assert!((ys[1] - 69.96).abs() < 1e-12);
    assert!((ys[16] - 64.56).abs() < 1e-9, "ys[16] = {}", ys[16]);
    assert_eq!(landed, Some(17));
    assert_eq!(*ys.last().unwrap(), 64.0);
    // Forward intent at yaw -90 (east): ≈ (1, 0, 0) with the float radian chain.
    let intent = forward_intent(-90.0);
    assert!((intent[0] - 1.0).abs() < 1e-9, "intent = {intent:?}");
    assert!(intent[2].abs() < 1e-6, "intent = {intent:?}");
    // Rider push: tick 1 moves 0.00075, motion 0.000997.
    let (px, pv) = rider_push(2.5, -90.0, 1);
    assert!((px[1] - 2.50075).abs() < 1e-12, "px = {px:?}");
    assert!((pv[1] - 0.000997).abs() < 1e-15, "pv = {pv:?}");
    // Furnace run: first tick moves nothing, motion 0.96; then 0.2/tick.
    let (fx, fv) = furnace_run(2.5, 1.0, 5);
    assert_eq!(fx[1], 2.5);
    assert!((fx[2] - 2.7).abs() < 1e-12, "fx = {fx:?}");
    assert!((fv[1] - 0.96).abs() < 1e-12, "fv = {fv:?}");
    assert!((fv[2] - 1.69728).abs() < 1e-11, "fv = {fv:?}");
    // The min(2.0, |v|) renormalisation (OldMinecartBehavior:166-169) saturates
    // the motion: tick 4 is 0.96×(0.8×2.0+1) = 2.496 and stays there, while the
    // position keeps advancing 0.2/tick (the move clamp binds).
    assert!((fv[4] - 2.496).abs() < 1e-12, "fv[4] = {}", fv[4]);
    assert!((fv[5] - 2.496).abs() < 1e-12, "fv[5] = {}", fv[5]);
    assert!((fx[4] - 3.1).abs() < 1e-12, "fx[4] = {}", fx[4]);
    assert!((fx[5] - 3.3).abs() < 1e-12, "fx[5] = {}", fx[5]);
    // LpVec3 round trip of 0.4 keeps scale 1 within the scale/32766 grid.
    let rt = lp_vec3_roundtrip([0.4, 0.0, 0.0]);
    assert!((rt[0] - 0.4).abs() < 1.0 / 32766.0 + 1e-12, "rt = {rt:?}");
    // The 0.000997 push motion round-trips inside the scale-1 grid too.
    let rt2 = lp_vec3_roundtrip([0.000997, 0.0, 0.0]);
    assert!(
        (rt2[0] - 0.000997).abs() < 1.0 / 32766.0 + 1e-12,
        "rt2 = {rt2:?}"
    );
}
