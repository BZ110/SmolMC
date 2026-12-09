//! Shared helpers for the `world::edge_move_*` slice (player movement
//! validation, teleports, vehicles and pose). Awaiting independent validation.
//!
//! # Exact player ticks on stock
//!
//! This is a copy of the driver in `combat/pvp_support.rs` (that module is
//! private to `combat`). Its reasoning applies unchanged
//! (`server/MinecraftServer.java` `tickServer`/`tickChildren`/
//! `waitUntilNextTick`, `server/dedicated/DedicatedServer.java`
//! `tickConnection`/`handleConsoleInputs`): client packets are handled
//! between ticks, a console reply printed at the end of a tick marks a tick
//! boundary, and at [`DRIVER_TPS`] a loopback round trip always fits inside
//! the gap. It panics with `INFRA:` when a catch-up tick closes the window.
//! (Precisely: 26.3 queues client packets in `PacketProcessor` and handles
//! them at the start of the next tick, `MinecraftServer` →
//! `packetProcessor.processQueuedPackets()` before `tickServer`, so still
//! before that tick's player tick; replies to them arrive at that point.)
//! The driver runs at 2 TPS here (the combat copy uses 4) for more margin
//! on long float-kick windows.
//!
//! One difference: [`begin_exact`] also unfreezes the stock server. The
//! speed check in `ServerGamePacketListenerImpl.handlePlayerPositionChange`
//! only runs when `level.tickRateManager().runsNormally()`
//! (`world/TickRateManager.java`: `runGameElements = !isFrozen ||
//! frozenTicksToRun > 0`), so a frozen stock server would skip it. Every
//! exact segment therefore runs the game normally at the driver tick rate,
//! and [`end_exact`] freezes again (`Stock::freeze` re-reads the game time).
//!
//! On SmolMC the same calls map to the virtual clock.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Rd, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb, play_sb as sb};

/// Runs one scenario as a SmolMC test and as an ignored stock witness.
macro_rules! dual {
    ($($(#[$m:meta])* $smol:ident / $stock:ident => $scenario:ident ( $($arg:expr),* );)*) => {$(
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $smol() {
            let b = Backend::smolmc(Spec::survival()).await;
            $scenario(&b $(, $arg)*).await;
        }
        /// Stock vanilla 26.3 witness of the SmolMC test of the same scenario.
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            $scenario(&b $(, $arg)*).await;
        }
    )*};
}
pub(super) use dual;

/// Tick rate while the exact driver runs (`/tick rate`).
pub(super) const DRIVER_TPS: u32 = 2;
const HALF_PERIOD: std::time::Duration = std::time::Duration::from_millis(500 / DRIVER_TPS as u64);
const SEND_DEADLINE: std::time::Duration =
    std::time::Duration::from_millis(800 / DRIVER_TPS as u64);

thread_local! {
    static LAST_BOUNDARY: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

async fn boundary(s: &crate::vanilla_likeness::harness::stock::Stock) {
    s.run("time query gametime", "The game time is ").await;
    let now = std::time::Instant::now();
    if let Some(previous) = LAST_BOUNDARY.with(|c| c.replace(Some(now))) {
        let gap = now - previous;
        assert!(
            gap >= HALF_PERIOD,
            "INFRA: stock tick boundaries {gap:?} apart (catch-up tick); the exact-tick window is unreliable"
        );
    }
}

/// Starts exact ticking with the game running normally (see module docs).
pub(super) async fn begin_exact(b: &Backend) {
    match b {
        Backend::Stock(s) => {
            LAST_BOUNDARY.with(|c| c.set(None));
            s.run(
                &format!("tick rate {DRIVER_TPS}"),
                "Set the target tick rate to ",
            )
            .await;
            s.run("tick unfreeze", "The game is running normally").await;
            boundary(s).await;
        }
        Backend::SmolMc(s) => s.settle().await,
    }
}

/// Ends exact ticking: freezes again and restores 20 TPS.
pub(super) async fn end_exact(b: &Backend) {
    match b {
        Backend::Stock(s) => {
            LAST_BOUNDARY.with(|c| c.set(None));
            s.freeze().await;
            s.run("tick rate 20", "Set the target tick rate to ").await;
            s.quiet().await;
        }
        Backend::SmolMc(s) => s.settle().await,
    }
}

/// Sends packets so they are handled before the next player tick.
pub(super) async fn send_exact(b: &Backend, client: &Client, packets: Vec<Vec<u8>>) {
    if b.is_stock()
        && let Some(last) = LAST_BOUNDARY.with(|c| c.get())
    {
        let late = last.elapsed();
        assert!(
            late < SEND_DEADLINE,
            "INFRA: packets sent {late:?} after the tick boundary; the exact-tick window is unreliable"
        );
    }
    client.send_all(packets);
    if let Backend::SmolMc(s) = b {
        s.settle().await;
    }
}

/// Lets exactly `n` player ticks pass.
pub(super) async fn ticks_exact(b: &Backend, n: u64) {
    match b {
        Backend::Stock(s) => {
            for _ in 0..n {
                boundary(s).await;
            }
        }
        Backend::SmolMc(s) => s.tick(n).await,
    }
}

/// Waits until the packets of the last driven tick have arrived.
pub(super) async fn settle_exact(b: &Backend) {
    match b {
        Backend::Stock(_) => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
        Backend::SmolMc(s) => s.settle().await,
    }
}

// ---- geometry and vanilla constants --------------------------------------

/// Base position used by every scenario: spawn column, on the flat surface.
pub(super) const X0: f64 = 0.5;
pub(super) const Y0: f64 = 64.0;
pub(super) const Z0: f64 = 0.5;
pub(super) const BASE: [f64; 3] = [X0, Y0, Z0];

/// Motion of a server player resting on the ground after a player tick:
/// `LivingEntity.travelInAir`: `(0 - 0.08) * (double) 0.98F` (gravity
/// attribute 0.08, `Entity.move` → `Block.updateEntityMovementAfterFallOn`
/// zeroes the y motion on landing first). Settled by stock in wave 1.
pub(super) const RESTING_DM_Y: f64 = -0.08 * (0.98f32 as f64);
/// `LivingEntity.getJumpPower`: `(float) JUMP_STRENGTH (0.42) * 1.0F * 1.0F
/// + 0.0F`, widened to double by `jumpFromGround`'s `Math.max((double)
/// jumpPower, movement.y)`.
pub(super) const JUMP_DM_Y: f64 = 0.42f32 as f64;

/// `Vec3.lengthSqr` of `(0, y, 0)`: `x * x + y * y + z * z`.
pub(super) fn len_sqr_y(y: f64) -> f64 {
    0.0 * 0.0 + y * y + 0.0 * 0.0
}

/// The smallest positive double in `(lo, hi]` for which `pred` holds, `pred`
/// being monotone there (false at `lo`, true at `hi`). Bisects the ordered
/// bit patterns of positive doubles, so it returns the exact double
/// boundary of vanilla's arithmetic.
pub(super) fn first_true(lo: f64, hi: f64, pred: impl Fn(f64) -> bool) -> f64 {
    assert!(
        lo > 0.0 && hi > lo && !pred(lo) && pred(hi),
        "test design: boundary not bracketed by {lo}..{hi}"
    );
    let (mut l, mut h) = (lo.to_bits(), hi.to_bits());
    while h - l > 1 {
        let m = l + (h - l) / 2;
        if pred(f64::from_bits(m)) {
            h = m;
        } else {
            l = m;
        }
    }
    f64::from_bits(h)
}

/// `ServerGamePacketListenerImpl.handlePlayerPositionChange` speed test for a
/// move along +x from `first_good`: `movedDist - expectedDist > (double)
/// (metersPerTick * (float) deltaPackets)` with `movedDist = xDist * xDist +
/// yDist * yDist + zDist * zDist` evaluated left to right.
pub(super) fn too_fast(first_good: [f64; 3], target: [f64; 3], dm_y: f64, limit: f32) -> bool {
    let xd = target[0] - first_good[0];
    let yd = target[1] - first_good[1];
    let zd = target[2] - first_good[2];
    let moved = xd * xd + yd * yd + zd * zd;
    moved - len_sqr_y(dm_y) > f64::from(limit)
}

/// Smallest `x` such that a move to `(x, y, z)` from `first_good` is too fast.
pub(super) fn speed_bound_x(first_good: [f64; 3], y: f64, z: f64, dm_y: f64, limit: f32) -> f64 {
    first_true(
        first_good[0],
        first_good[0] + 2.0 * f64::from(limit).sqrt(),
        |x| too_fast(first_good, [x, y, z], dm_y, limit),
    )
}

// ---- packet views ----------------------------------------------------------

/// `ClientboundPlayerPositionPacket`s: (teleport id, pos, vel, yaw, pitch,
/// relatives bit set).
pub(super) type Tp = (i32, [f64; 3], [f64; 3], f32, f32, i32);
pub(super) fn teleports(ev: &[Event]) -> Vec<Tp> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::PlayerPosition {
                teleport,
                pos,
                vel,
                yaw,
                pitch,
                relatives,
            } => Some((teleport, pos, vel, yaw, pitch, relatives)),
            _ => None,
        })
        .collect()
}

/// Translation keys of Play `Disconnect` packets.
pub(super) fn disconnects(ev: &[Event]) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Disconnect { reason } => Some(reason.plain()),
            _ => None,
        })
        .collect()
}

/// `ClientboundMoveVehiclePacket` (`Entity.storePositionAndRotation`:
/// `PositionAndRotation` = double x, y, z, float yRot, xRot).
pub(super) fn vehicle_corrections(ev: &[Event]) -> Vec<([f64; 3], f32, f32)> {
    ev.iter()
        .filter(|e| e.id == cb::MOVE_VEHICLE)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let p = [
                r.f64().expect("MoveVehicle x"),
                r.f64().expect("MoveVehicle y"),
                r.f64().expect("MoveVehicle z"),
            ];
            let yaw = r.f32().expect("MoveVehicle yRot");
            let pitch = r.f32().expect("MoveVehicle xRot");
            r.finish().expect("MoveVehicle trailing bytes");
            (p, yaw, pitch)
        })
        .collect()
}

/// `ClientboundSetPassengersPacket`: (vehicle, passengers).
pub(super) fn passengers(ev: &[Event]) -> Vec<(i32, Vec<i32>)> {
    ev.iter()
        .filter(|e| e.id == cb::SET_PASSENGERS)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let v = r.varint().expect("SetPassengers vehicle");
            let n = r.varint().expect("SetPassengers count");
            let ps = (0..n)
                .map(|_| r.varint().expect("SetPassengers passenger"))
                .collect();
            (v, ps)
        })
        .collect()
}

/// `ClientboundPlayerRotationPacket`: FLOAT yRot, BOOL relativeY, FLOAT
/// xRot, BOOL relativeX.
pub(super) fn rotations(ev: &[Event]) -> Vec<(f32, bool, f32, bool)> {
    ev.iter()
        .filter(|e| e.id == cb::PLAYER_ROTATION)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let v = (
                r.f32().expect("PlayerRotation yRot"),
                r.bool().expect("PlayerRotation relativeY"),
                r.f32().expect("PlayerRotation xRot"),
                r.bool().expect("PlayerRotation relativeX"),
            );
            r.finish().expect("PlayerRotation trailing bytes");
            v
        })
        .collect()
}

/// Noise-free event listing for failure messages.
pub(super) fn quiet(ev: &[Event]) -> String {
    let v: Vec<Event> = ev
        .iter()
        .filter(|e| {
            !matches!(
                e.pkt,
                Cb::Chunk { .. }
                    | Cb::ChunkBatchStart
                    | Cb::ChunkBatchFinished { .. }
                    | Cb::KeepAlive { .. }
                    | Cb::ForgetChunk { .. }
                    | Cb::ChunkCacheCenter { .. }
                    | Cb::SetTime { .. }
            )
        })
        .cloned()
        .collect();
    fmt_events(&v[v.len().saturating_sub(60)..])
}

/// Tracked position of `id` as seen by `viewer`.
pub(super) fn seen_pos(viewer: &Client, id: i32) -> [f64; 3] {
    viewer
        .st()
        .entities
        .get(&id)
        .unwrap_or_else(|| panic!("entity {id} not tracked by viewer"))
        .pos
}

/// Entity shared flags (`Entity.DATA_SHARED_FLAGS_ID`, index 0) of `id` as
/// tracked by `viewer`; 0 when never sent (the defined default).
pub(super) fn flags_of(viewer: &Client, id: i32) -> i8 {
    match viewer.st().entities.get(&id).and_then(|e| e.meta.get(&0)) {
        Some(MetaValue::Byte(b)) => *b,
        None => 0,
        other => panic!("unexpected shared flags {other:?}"),
    }
}

/// `Entity.DATA_POSE` (index 6) of `id` as tracked by `viewer`; STANDING (0)
/// when never sent (the defined default).
pub(super) fn pose_of(viewer: &Client, id: i32) -> i32 {
    match viewer.st().entities.get(&id).and_then(|e| e.meta.get(&6)) {
        Some(MetaValue::Pose(p)) => *p,
        None => 0,
        other => panic!("unexpected pose {other:?}"),
    }
}

/// `Pose` ids (`world/entity/Pose.java`).
pub(super) const POSE_STANDING: i32 = 0;
pub(super) const POSE_FALL_FLYING: i32 = 1;
pub(super) const POSE_SWIMMING: i32 = 3;
pub(super) const POSE_CROUCHING: i32 = 5;
/// Shared flag bits (`Entity.FLAG_*`).
pub(super) const FLAG_SHIFT: i8 = 1 << 1;
pub(super) const FLAG_SPRINT: i8 = 1 << 3;
pub(super) const FLAG_FALL_FLYING: i8 = 1 << 7;

/// `ServerboundPlayerCommandPacket.Action` ordinals.
pub(super) const START_RIDING_JUMP: i32 = 3;
pub(super) const OPEN_INVENTORY: i32 = 5;
pub(super) const START_FALL_FLYING: i32 = 6;

/// `ServerboundMoveVehiclePacket`: `PositionAndRotation` (double x, y, z,
/// float yRot, xRot) then BOOL onGround.
pub(super) fn move_vehicle(pos: [f64; 3], yaw: f32, pitch: f32, on_ground: bool) -> Vec<u8> {
    let mut w = Wr::packet(sb::MOVE_VEHICLE);
    w.f64(pos[0])
        .f64(pos[1])
        .f64(pos[2])
        .f32(yaw)
        .f32(pitch)
        .bool(on_ground);
    w.finish()
}

/// A position packet followed by the client tick end, as a client sends it.
pub(super) fn mv(pos: [f64; 3], on_ground: bool) -> Vec<Vec<u8>> {
    vec![out::move_pos(pos, on_ground), out::client_tick_end()]
}

// ---- fixtures ----------------------------------------------------------------

/// `{:?}` keeps a decimal point, so stock `/tp` never centres the value
/// (`WorldCoordinate.parseDouble` centres only integers).
fn coord(v: f64) -> String {
    format!("{v:?}")
}

/// Puts `c` at `pos` (yaw 0, pitch 0) at rest: SmolMC through a real client
/// position packet, stock through console `/tp`. Then lets 3 ticks pass so
/// the server player has run its travel physics on the ground
/// ([`RESTING_DM_Y`]) and the per-tick baselines (`resetPosition`) are reset.
pub(super) async fn place(b: &Backend, c: &Client, name: &str, pos: [f64; 3]) {
    match b {
        Backend::SmolMc(s) => {
            c.st().position = Some(pos);
            c.st().rotation = (0.0, 0.0);
            c.send_all(vec![
                out::move_pos_rot(pos, 0.0, 0.0, true),
                out::client_tick_end(),
            ]);
            s.settle().await;
        }
        Backend::Stock(s) => {
            s.run(
                &format!(
                    "tp {name} {} {} {} 0.0 0.0",
                    coord(pos[0]),
                    coord(pos[1]),
                    coord(pos[2])
                ),
                &format!("Teleported {name} to "),
            )
            .await;
        }
    }
    b.quiet().await;
    b.tick(3).await;
    assert_eq!(c.position(), pos, "PRECONDITION: {name} placed at {pos:?}");
}

/// Joins `name`, freezes stock and places the player at `pos`.
pub(super) async fn joined_at(b: &Backend, name: &str, pos: [f64; 3]) -> Client {
    let c = b.join(name).await;
    b.freeze().await;
    b.quiet().await;
    place(b, &c, name, pos).await;
    c
}

/// Joins a watcher at `pos` that tracks `target`.
pub(super) async fn watcher(b: &Backend, name: &str, pos: [f64; 3], target: &Client) -> Client {
    let w = b.join(name).await;
    b.quiet().await;
    place(b, &w, name, pos).await;
    let id = target.entity();
    b.until(&w, 20, "watcher tracks the subject", |st| {
        st.entities.contains_key(&id)
    })
    .await;
    w
}

/// Runs a gamemaster setup command: console on stock, the operator gate and
/// a real chat command on SmolMC.
pub(super) async fn op_setup(
    b: &Backend,
    c: &Client,
    cmd: &str,
    stock_feedback: &str,
    smol_key: &str,
) {
    match b {
        Backend::Stock(s) => {
            s.run(cmd, stock_feedback).await;
        }
        Backend::SmolMc(s) => {
            s.grant_operator(c).await;
            s.command_feedback(c, cmd, smol_key, 10).await;
        }
    }
    b.quiet().await;
}

/// Makes `name` an operator so that it can send gamemaster commands itself:
/// console `/op` on stock, the operator gate on SmolMC.
pub(super) async fn make_operator(b: &Backend, c: &Client, name: &str) {
    match b {
        Backend::Stock(s) => s.op(name).await,
        Backend::SmolMc(s) => s.grant_operator(c).await,
    }
    b.quiet().await;
}

/// Sets a game mode: SmolMC `fixture_game_mode`, stock console `/gamemode`.
pub(super) async fn set_mode(b: &Backend, c: &Client, name: &str, mode: &str) {
    match b {
        Backend::SmolMc(s) => {
            let id = match mode {
                "survival" => 0,
                "creative" => 1,
                "adventure" => 2,
                "spectator" => 3,
                _ => panic!("test design: game mode {mode}"),
            };
            s.fixture_game_mode(c, id).await;
        }
        Backend::Stock(s) => s.gamemode(mode, name).await,
    }
    b.quiet().await;
    b.tick(2).await;
}

/// Gives an effect for `secs` seconds without particles: SmolMC
/// `fixture_effect`, stock console `/effect give ... true`.
pub(super) async fn give_effect(
    b: &Backend,
    c: &Client,
    name: &str,
    kind: &str,
    amp: u8,
    secs: i32,
) {
    match b {
        Backend::SmolMc(s) => s.fixture_effect(c, kind, amp, secs * 20).await,
        Backend::Stock(s) => {
            s.run(
                &format!("effect give {name} minecraft:{kind} {secs} {amp} true"),
                "Applied effect",
            )
            .await;
        }
    }
    b.quiet().await;
    b.tick(1).await;
}

/// Puts `spec` (an item argument, optionally with components) into the chest
/// armour slot (menu slot 6) on an otherwise empty inventory.
pub(super) async fn equip_chest(b: &Backend, c: &Client, name: &str, spec: &str) {
    match b {
        Backend::Stock(s) => {
            s.clear(name).await;
            s.run(
                &format!("item replace entity {name} armor.chest with minecraft:{spec} 1"),
                "Replaced ",
            )
            .await;
        }
        Backend::SmolMc(s) => {
            if spec.contains('[') {
                s.grant_operator(c).await;
                s.fixture_inventory(c, &[]).await;
                s.command_feedback(
                    c,
                    &format!("item replace entity {name} armor.chest with minecraft:{spec} 1"),
                    "commands.item.entity.replace.success.single",
                    10,
                )
                .await;
            } else {
                s.fixture_inventory(c, &[(6, spec, 1)]).await;
            }
        }
    }
    b.quiet().await;
    b.tick(2).await;
    b.refresh_inventory(c).await;
    let item = spec.split('[').next().unwrap();
    let st = c.st();
    assert_eq!(
        st.inventory.get(6).map(|s| s.name()),
        Some(item),
        "PRECONDITION: {spec} in the chest slot"
    );
}

/// Summons `kind` with `nbt` and returns its id as seen by `observer`. Stock:
/// console `/summon`. SmolMC: a plain mob through `fixture_mob`, or the
/// operator gate and `/summon` when NBT is needed.
pub(super) async fn summon(
    b: &Backend,
    caller: &Client,
    observer: &Client,
    kind: &str,
    pos: [f64; 3],
    nbt: &str,
) -> i32 {
    let want = vanilla::entity_type(kind);
    let mark = observer.mark();
    let mut cmd = format!(
        "summon minecraft:{kind} {} {} {}",
        coord(pos[0]),
        coord(pos[1]),
        coord(pos[2])
    );
    if !nbt.is_empty() {
        cmd = format!("{cmd} {nbt}");
    }
    match b {
        Backend::Stock(s) => {
            s.run(&cmd, "Summoned new ").await;
            s.step(1).await;
        }
        Backend::SmolMc(s) => {
            if nbt.is_empty() {
                s.fixture_mob(kind, pos).await;
            } else {
                s.grant_operator(caller).await;
                s.command_feedback(caller, &cmd, "commands.summon.success[", 10)
                    .await;
            }
            s.tick(1).await;
        }
    }
    b.quiet().await;
    observer
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == want => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("PRECONDITION: summoned {kind} was not added"))
}

/// Mounts `c` on `vehicle` with a real interaction and waits for the
/// passenger list.
pub(super) async fn mount(b: &Backend, c: &Client, vehicle: i32) {
    let me = c.entity();
    let mark = c.mark();
    c.send(out::interact(vehicle, 0, [0.0, 0.3, 0.0], false));
    b.quiet().await;
    b.until(c, 10, "mounted", |st| {
        passengers(&st.events[mark..])
            .iter()
            .any(|(v, ps)| *v == vehicle && ps.contains(&me))
    })
    .await;
    b.tick(3).await;
}

/// Places a block: `Backend::set_block` plus one tick.
pub(super) async fn block(b: &Backend, pos: [i32; 3], name: &str, props: &[(&str, &str)]) {
    b.set_block(pos, name, props).await;
    b.quiet().await;
}

/// Makes `w` a spectator so it keeps tracking a spectating subject
/// (`ServerPlayer.broadcastToPlayer`: a spectator is broadcast only to
/// spectator viewers; a spectator viewer sees every player whose camera is
/// itself).
pub(super) async fn spectator_watcher(b: &Backend, w: &Client, name: &str, subject: &Client) {
    set_mode(b, w, name, "spectator").await;
    let id = subject.entity();
    b.until(w, 20, "spectator watcher tracks the subject", |st| {
        st.entities.contains_key(&id)
    })
    .await;
}
