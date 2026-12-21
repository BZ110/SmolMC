//! Saved-position restore on rejoin — the `PrepareSpawnTask` fallback chain
//! (residual R4). EXPAND slice, test-only. Status: Awaiting validation
//! (author-created; no independent review yet).
//!
//! Source map (all re-verified against `unz/`, MC 26.3 / protocol 777; paths
//! relative to `unz/net/minecraft/`):
//! - `server/network/config/PrepareSpawnTask.java` `start` (48-85): the join
//!   configuration task loads the player's NBT
//!   (`getPlayerList().loadPlayerData`, :52-54), reads
//!   `ServerPlayer.SavedPosition.MAP_CODEC` orElse `SavedPosition.EMPTY`
//!   (:55-57), then resolves the spawn by fallback:
//!   dimension = saved `Dimension` → `getLevel`, else the world respawn
//!   data's dimension, else the overworld (:58-67); position = saved `Pos`
//!   (`completedFuture`) else `PlayerSpawnFinder.findSpawn(spawnLevel,
//!   respawnData.pos())` (:68-70); rotation = saved `Rotation` else
//!   `new Vec2(respawnData.yaw(), respawnData.pitch())` (:71).
//!   `Ready.spawn` (225-260) re-loads the playerdata, `player.load(input)`
//!   (:235-240), then `player.snapTo(spawnPosition, spawnAngle.x,
//!   spawnAngle.y)` (:241) — the saved `Pos`/`Rotation` become the player's
//!   position — and only then `placeNewPlayer(connection, player, cookie)`
//!   (:242).
//! - `server/level/ServerPlayer.java` (2509-2514): `SavedPosition` record;
//!   `MAP_CODEC` optional fields `"Dimension"` (`ResourceKey<Level>`),
//!   `"Pos"` (`Vec3`), `"Rotation"` (`Vec2`); `EMPTY` when absent. The keys
//!   are written by `world/entity/Entity.java` `addAdditionalSaveData`
//!   (:2246 `output.store("Pos", Vec3.CODEC, this.position())`, :2250
//!   `output.store("Rotation", Vec2.CODEC, new Vec2(getYRot(), getXRot()))`)
//!   and `server/level/ServerPlayer.java:481`
//!   (`output.putString("Dimension", ...)`); loaded back at
//!   `Entity.java:2327-2329`.
//! - Save timing: `server/players/PlayerList.java` `remove` (308-312) saves
//!   the player on disconnect (`this.save(player)`, :312 → `playerIo.save`,
//!   :292-306) and `saveAll` (687-692) runs from
//!   `server/MinecraftServer.java` `stopServer` (:668, :679) — so the saved
//!   `Pos`/`Rotation` are the player's position at quit/stop.
//! - Wire observables: `PlayerList.placeNewPlayer` (146) sends
//!   `ClientboundLoginPacket` — whose `CommonPlayerSpawnInfo`
//!   (`network/protocol/game/CommonPlayerSpawnInfo.java:15`) carries NO
//!   player position — then `playerConnection.teleport(player.getX(),
//!   player.getY(), player.getZ(), player.getYRot(), player.getXRot())`
//!   (:188) → `server/network/ServerGamePacketListenerImpl.java` `teleport`
//!   (1442-1455): `ClientboundPlayerPositionPacket.of(++awaitingTeleport,
//!   PositionMoveRotation(pos, Vec3.ZERO, yRot, xRot), emptySet())`. The
//!   codec (`network/protocol/game/ClientboundPlayerPositionPacket.java:14`
//!   + `world/entity/PositionMoveRotation.java:14`) writes the position as
//!   doubles and the angles as floats: the wire values are exact, no
//!   quantisation.
//! - Walk preconditions (how the mover reaches the position under test):
//!   `ServerGamePacketListenerImpl.handleMovePlayer` (1223-1253) requires
//!   `hasClientLoaded()` (the harness sends `ServerboundPlayerLoaded` after
//!   the first chunk batch; the rig waits for it) and, once the join
//!   teleport is acknowledged (`updateAwaitingTeleport`, 1409-1422),
//!   `handlePlayerPositionChange` (1256+) stores the claimed pose:
//!   clampHorizontal/Vertical (449-456), the 100 m^2/tick speed check only
//!   under `runsNormally()` (1288-1300 — a frozen stock server skips it),
//!   then `player.move(...)` + `absSnapTo(targetX, targetY, targetZ,
//!   targetYRot, targetXRot)` with `Mth.wrapDegrees` on both angles
//!   (`Entity.absSnapRotationTo`: `yRot % 360`, `xRot` clamped to
//!   [-90, 90] then `% 360` — identity for the values used here).
//!   SmolMC's movecheck (`movecheck.rs` `handle`) mirrors the same
//!   100·packets-per-tick limit under `runs_normally`, which is true in the
//!   virtual-clock harness — hence the ≤ 8-block hops below (64 < 100).
//! - Watcher proof of the walk: a second client that joins after the mover
//!   settled sees the mover through player tracking
//!   (`ServerEntity.java:337` `getAddEntityPacket`;
//!   `network/protocol/game/ClientboundAddEntityPacket.java:76-78` writes
//!   x/y/z as exact doubles plus the entity UUID).
//!
//! Dedup overlaps (read-only inventory):
//! - `protocol/join.rs` covers the join-wire shape and the FALLBACK row
//!   (no playerdata → `findSpawn`): `join_first_teleport_id_one_absolute_
//!   zero_velocity`, `join_default_spawn_position_is_in_overworld`, the join
//!   sequence. This slice asserts ONLY the saved-position RESTORE dimension
//!   (playerdata present, server restarted), not the teleport packet shape.
//! - `protocol/lifecycle_play_entry.rs` (accept-teleport id gate, fly-kick)
//!   and `protocol/state_transitions.rs` (movement/world transitions):
//!   disjoint.
//! - `world/persistence.rs`, `world/edge_persist*`, `edge_dims_support`,
//!   `edge_wres_rst_*`: the save/restart RIG idiom (checkpoint +
//!   `Server::start_with_save`; `Stock::restart`) and block/chest/weather/
//!   entity persistence. NOTE (gate-1 F1): `world/edge_dims_persist.rs`
//!   `position_and_rotation_persist_across_rejoin` asserts the SAME
//!   restore contract via `/tp` setup and is already recorded FAILED as
//!   `WLD-edge_dims-01` (`areas/world-edge_dims.md`) — this slice's
//!   incremental coverage is the client-driven walk (no operator list),
//!   the watcher AddEntity liveness proof, the latest-pose/stale-save
//!   ordering (S2), and exact-float rotation on the final hop.
//!   `world/edge_wres_misc_budget.rs`
//!   `rejoin_inside_the_nether_restores_dimension_and_position`
//!   (stock-only) covers the nether dimension+position branch stock-side.
//! - `world/edge_social_tablist.rs` `rejoin_login_keeps_game_mode_and_
//!   previous`: rejoin game mode, not position.
//!
//! Uncovered branches (recorded, not authored):
//! - saved non-overworld `Dimension` → `spawnLevel` selection (59-67): the
//!   harness is single-world; no nether/end travel.
//! - `PlayerSpawnFinder.findSpawn` search internals on a fresh world: the
//!   first-join fallback row belongs to `protocol/join.rs` coverage.
//! - partial/corrupt playerdata (e.g. `Pos` without `Rotation`): not
//!   naturally reachable through the harness.
//! - `loadAndSpawnEnderPearls` / `loadAndSpawnParentVehicle` (:243-246):
//!   out of slice scope.
//! - autosave while online (`MinecraftServer` periodic save): real-time
//!   dependent; the rig's checkpoint/`stop` are the save mechanisms.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::harness::{Client, ClientState, Server, Spec, fmt_events};
use crate::world_save::WorldSave;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

static SAVE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Unique temp save directory per rig (persistence.rs idiom), removed on
/// drop.
struct TempSaveDir(PathBuf);
impl TempSaveDir {
    fn new(tag: &str) -> Self {
        let n = SAVE_SEQ.fetch_add(1, Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "smolmc_vl_savedpos_{tag}_{}_{}",
            std::process::id(),
            n
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp save dir");
        Self(dir)
    }
}
impl Drop for TempSaveDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A backend that can be restarted on the same world (mirror of
/// `world/edge_wres_rst_support::Rr`, kept local to this area file).
struct Rig {
    b: Option<Backend>,
    save: Option<(Arc<WorldSave>, TempSaveDir)>,
}

impl Rig {
    /// SmolMC with a world save (`Server::start_with_save`).
    async fn smolmc(tag: &str) -> Self {
        let dir = TempSaveDir::new(tag);
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        Self {
            b: Some(Backend::SmolMc(s)),
            save: Some((save, dir)),
        }
    }

    /// A fresh stock server (`smolmc-flat`), frozen. `Stock::restart` sends
    /// `stop` — which saves the world including every online player's NBT
    /// (`PlayerList.saveAll` via `MinecraftServer.stopServer`:679) — then
    /// relaunches on the SAME work directory.
    async fn stock() -> Self {
        let b = Backend::stock_with("smolmc-flat", StockOptions::default()).await;
        b.freeze().await;
        Self {
            b: Some(b),
            save: None,
        }
    }

    fn b(&self) -> &Backend {
        self.b.as_ref().expect("backend")
    }

    /// Joins `name` and waits until it has sent `ServerboundPlayerLoaded`
    /// (the harness sends it after the first chunk batch). Vanilla
    /// `handleMovePlayer` (1223-1253) ignores position packets until the
    /// client is loaded, so this gate is a walk precondition.
    async fn join(&self, name: &str) -> Client {
        let c = self.b().join(name).await;
        wait(
            self.b(),
            &c,
            200,
            "client loaded (first chunk batch)",
            |st| st.loaded_sent,
        )
        .await;
        c
    }

    /// Restarts the server on the same world and joins `names` again in
    /// order. `clients` are dropped first. SmolMC: checkpoint the world save
    /// while online, shut down, start a new server on the same save
    /// directory. Stock: `stop` (saves) then relaunch on the same directory,
    /// re-frozen before any player joins.
    async fn restart(&mut self, clients: Vec<Client>, names: &[&str]) -> Vec<Client> {
        match self.b.as_mut().expect("backend") {
            Backend::Stock(s) => {
                drop(clients);
                s.restart().await;
                s.freeze().await;
            }
            Backend::SmolMc(_) => {
                let Some(Backend::SmolMc(s)) = self.b.take() else {
                    unreachable!()
                };
                let (save, dir) = self.save.take().expect("SmolMC save");
                save.checkpoint(&s.service)
                    .await
                    .expect("PRECONDITION: SmolMC world save checkpoint");
                drop(clients);
                s.shutdown().await;
                drop(save);
                let (s2, save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
                self.save = Some((save2, dir));
                self.b = Some(Backend::SmolMc(s2));
            }
        }
        let mut out = Vec::new();
        for name in names {
            out.push(self.join(name).await);
        }
        out
    }
}

/// Waits (bounded) until `pred(client state)` holds (`pred` must not call
/// any other client accessor: the state lock is held while it runs):
/// SmolMC up to `max` virtual ticks; stock up to `max` quiet periods (the
/// level stays frozen; players and the network run in real time).
async fn wait(b: &Backend, c: &Client, max: u64, what: &str, pred: impl Fn(&ClientState) -> bool) {
    for _ in 0..=max {
        if pred(&c.st()) {
            return;
        }
        match b {
            Backend::SmolMc(s) => s.tick(1).await,
            Backend::Stock(s) => s.quiet().await,
        }
    }
    let ev = c.events_since(0);
    panic!(
        "`{what}` not reached within {max} ticks/quiet periods; last events:\n{}",
        fmt_events(&ev[ev.len().saturating_sub(25)..])
    );
}

/// Walks `c` from `from` to `to` with `ServerboundMovePlayerPacket` hops of
/// at most 8 blocks (squared distance ≤ 64, under both vanilla's
/// 100 m^2/tick speed check — `handlePlayerPositionChange`:1288-1300 — and
/// SmolMC's mirrored movecheck limit). Vanilla accepts ONE position packet
/// per client tick: `handleMovePlayer` (1223-1241) disconnects with
/// `invalid_player_movement` when `receivedPositionThisTick` is already set,
/// and it is cleared only by `handleClientTickEnd` (2509-2518), which a real
/// client sends every tick — so each hop pairs the move packet with
/// `out::client_tick_end()` (the harness idiom, `backend.rs` `move_player`).
/// The final hop carries `rot` when given (`move_pos_rot` writes yRot then
/// xRot, stored by `absSnapTo`). Returns the claimed final position (a
/// local: the client mirror `st.position` is only updated by `move_to`, and
/// re-reading it here would be a stale-state read). Bounded at 16 hops.
async fn walk_to(
    b: &Backend,
    c: &Client,
    from: [f64; 3],
    to: [f64; 3],
    rot: Option<(f32, f32)>,
) -> [f64; 3] {
    let mut cur = from;
    for _hop in 1..=16u32 {
        let d = [to[0] - cur[0], to[1] - cur[1], to[2] - cur[2]];
        let dist2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        let last = dist2 <= 64.0;
        let next = if last {
            to
        } else {
            let f = 8.0 / dist2.sqrt();
            [cur[0] + d[0] * f, cur[1] + d[1] * f, cur[2] + d[2] * f]
        };
        let move_packet = match rot {
            Some((yaw, pitch)) if last => out::move_pos_rot(next, yaw, pitch, true),
            _ => out::move_pos(next, true),
        };
        c.send_all(vec![move_packet, out::client_tick_end()]);
        cur = next;
        match b {
            Backend::SmolMc(s) => s.tick(1).await,
            Backend::Stock(s) => s.quiet().await,
        }
        if last {
            return cur;
        }
    }
    panic!("walk from {from:?} to {to:?} exceeded 16 hops");
}

/// Positive proof that the walk actually happened: `watcher` (which joined
/// after the mover settled) must receive the mover's `ClientboundAddEntity`
/// (player tracking, `ServerEntity.java:337`; position exact doubles plus
/// UUID, `ClientboundAddEntityPacket.java:76-78`) at `want`. Pairing for a
/// joiner is driven by the world tick (`ChunkMap.tick` ← `ServerLevel.tick
/// :387` → `TrackedEntity.updatePlayers`), so on the frozen stock backend
/// this steps the world (`Backend::tick` = `step`), not just quiet periods.
/// Bounded at 200 iterations.
async fn prove_live(
    b: &Backend,
    watcher: &Client,
    subject_uuid: [u8; 16],
    want: [f64; 3],
    what: &str,
) {
    for _ in 0..200 {
        let found = watcher.events_since(0).iter().find_map(|e| match &e.pkt {
            Cb::AddEntity { uuid, pos, .. } if *uuid == subject_uuid => Some(*pos),
            _ => None,
        });
        if let Some(pos) = found {
            assert_eq!(
                pos, want,
                "{what}: the watcher must see the subject's AddEntity at the \
                 walked-to position (vanilla: saved/walked pose, exact doubles \
                 via ClientboundAddEntityPacket.java:76-78)"
            );
            return;
        }
        b.tick(1).await;
    }
    let ev = watcher.events_since(0);
    panic!(
        "{what}: the subject's AddEntity never reached the watcher within \
         200 iterations; last events:\n{}",
        fmt_events(&ev[ev.len().saturating_sub(25)..])
    );
}

/// The first `ClientboundPlayerPositionPacket` of a client's event list as
/// `(pos, yaw, pitch)`.
fn first_teleport(c: &Client) -> Option<([f64; 3], f32, f32)> {
    c.events_since(0).iter().find_map(|e| match &e.pkt {
        Cb::PlayerPosition {
            pos, yaw, pitch, ..
        } => Some((*pos, *yaw, *pitch)),
        _ => None,
    })
}

/// Scenario body S1 (registered as
/// `saved_position_and_rotation_restore_on_rejoin_smolmc` / `_stock` below;
/// the §2 doc block travels with the registration).
async fn s1(r: &mut Rig) {
    const P: [f64; 3] = [12.5, 64.0, -8.5];
    const YAW: f32 = 90.0;
    const PITCH: f32 = -25.0;
    let mover = r.join("Saver").await;
    let from = mover.position();
    let end = walk_to(r.b(), &mover, from, P, Some((YAW, PITCH))).await;
    // Vestigial (gate-1 F2): `walk_to` returns its target by construction;
    // the real walk proofs are `prove_live` + the rejoin-teleport asserts.
    assert_eq!(end, P, "walker finished at P");
    let watcher = r.join("Watcher").await;
    let uuid = mover.uuid();
    prove_live(r.b(), &watcher, uuid, P, "walk precondition").await;
    let mut rejoined = r.restart(vec![mover, watcher], &["Saver"]).await;
    let c = rejoined.remove(0);
    let tp = first_teleport(&c).expect("first rejoin teleport packet");
    assert_eq!(
        tp,
        (P, YAW, PITCH),
        "the first rejoin teleport must carry the saved Pos/Rotation \
         (vanilla PrepareSpawnTask.java:55-71,241 + PlayerList.java:188; \
         SmolMC reappearing at the arena spawn is the R4 defect)"
    );
    c.assert_healthy();
}

/// Scenario body S2 (registered as
/// `latest_position_before_restart_is_the_restored_one_smolmc` / `_stock`).
async fn s2(r: &mut Rig) {
    const P1: [f64; 3] = [5.5, 64.0, 6.5];
    const P2: [f64; 3] = [-9.5, 64.0, 11.5];
    const YAW: f32 = -135.0;
    const PITCH: f32 = 40.0;
    let mover = r.join("Walker").await;
    let from = mover.position();
    let mid = walk_to(r.b(), &mover, from, P1, None).await;
    assert_eq!(mid, P1, "first walk finished at P1"); // vestigial, cf. S1 note
    let end = walk_to(r.b(), &mover, mid, P2, Some((YAW, PITCH))).await;
    assert_eq!(end, P2, "second walk finished at P2"); // vestigial, cf. S1 note
    let watcher = r.join("Watcher").await;
    let uuid = mover.uuid();
    prove_live(r.b(), &watcher, uuid, P2, "second walk precondition").await;
    let mut rejoined = r.restart(vec![mover, watcher], &["Walker"]).await;
    let c = rejoined.remove(0);
    let tp = first_teleport(&c).expect("first rejoin teleport packet");
    assert_eq!(
        tp,
        (P2, YAW, PITCH),
        "the first rejoin teleport must carry the LATEST saved Pos/Rotation \
         (vanilla PlayerList.java:312 / MinecraftServer.java:679 save the \
         pose at stop; PrepareSpawnTask.java:55-71,241 restore it)"
    );
    c.assert_healthy();
}

// Paired `smolmc` (normal suite) and `stock` (`#[ignore]`, live vanilla 26.3
// with `Stock::restart`) registrations — protocol-area convention (cf.
// `packet_sb_ignore_paths.rs`). The stock witness is the natural capture
// path for this contract: `stop` saves every online player's NBT, the
// relaunch reloads it, and `PrepareSpawnTask` restores the pose.
macro_rules! saved_position_pair {
    ($($(#[$m:meta])* $smolmc:ident, $stock:ident, $body:ident;)*) => {
        $(
            $(#[$m])*
            #[tokio::test(start_paused = true)]
            async fn $smolmc() {
                let mut r = Rig::smolmc(stringify!($smolmc)).await;
                $body(&mut r).await;
            }
            #[tokio::test]
            #[ignore = "requires stock vanilla 26.3"]
            async fn $stock() {
                let mut r = Rig::stock().await;
                $body(&mut r).await;
            }
        )*
    };
}

saved_position_pair! {
    /// VANILLA: `server/network/config/PrepareSpawnTask.java` `start` (48-85) +
    /// `Ready.spawn` (225-260): on join the server restores the player's saved
    /// position — `SavedPosition` ("Pos"/"Rotation"/"Dimension",
    /// `ServerPlayer.java:2509-2514`, written from the live pose by
    /// `Entity.java:2246,2250` and `ServerPlayer.java:481`, saved on
    /// disconnect/stop via `PlayerList.java:312`/`MinecraftServer.java:679`) —
    /// via `snapTo` (:241) before `placeNewPlayer` (:242), which delivers it as
    /// the first teleport packet (`PlayerList.java:188` →
    /// `ServerGamePacketListenerImpl.teleport`:1442-1455 →
    /// `ClientboundPlayerPositionPacket`, exact doubles/floats).
    /// PATH: join → walk to P (move packets, `handleMovePlayer`:1223-1253) →
    ///   watcher proves P live → restart (stock `stop` saves; SmolMC world-save
    ///   checkpoint) → rejoin → first teleport.
    /// EXPECT: the rejoin client's first `ClientboundPlayerPositionPacket`
    ///   carries pos exactly [12.5, 64.0, -8.5] and yaw/pitch exactly
    ///   (90.0, -25.0) — the walked pose, not the world spawn.
    /// WHY: `snapTo(spawnPosition, angle.x, angle.y)` (:241) puts the saved
    ///   `Pos`/`Rotation` on the player before `placeNewPlayer`; the teleport
    ///   codec writes doubles/floats unquantised (exact equality, no tolerance).
    ///   90/-25 are identity transforms of `absSnapRotationTo`
    ///   (`yRot % 360`, `xRot` clamp ±90 then `% 360`).
    /// DETECTS: position restore missing on rejoin (player reappears at the
    ///   world/arena spawn), stale restore (join-time or intermediate pose),
    ///   rotation not restored, restore via a non-teleport packet.
    /// LIMITS: single-world harness — the saved-`Dimension` branch
    ///   (PrepareSpawnTask:59-67) is not exercised; the walk precondition is
    ///   proven by the watcher's AddEntity, not assumed; flat world, y = 64.0
    ///   on the ground (no fall); stock witness uses `Stock::restart` (real
    ///   `stop` save).
    saved_position_and_rotation_restore_on_rejoin_smolmc,
    saved_position_and_rotation_restore_on_rejoin_stock,
    s1;

    /// VANILLA: same contract as
    /// `saved_position_and_rotation_restore_on_rejoin_smolmc` (module source
    /// map), plus the ordering dimension: the saved position is the pose at
    /// SAVE time (disconnect/stop: `PlayerList.java:312`,
    /// `MinecraftServer.java:679`), not the pose at join time or at any
    /// earlier point of the session.
    /// PATH: join → walk P1 → walk P2 (rotation on the final hop only) →
    ///   watcher proves P2 live → restart → rejoin → first teleport.
    /// EXPECT: the rejoin teleport carries exactly ([−9.5, 64.0, 11.5],
    ///   −135.0, 40.0) — P2 with the final-hop rotation.
    /// WHY: each accepted move packet stores the claimed pose
    ///   (`handlePlayerPositionChange` → `absSnapTo`); the save serialises the
    ///   latest pose (`Entity.java:2246,2250`); restore reads it back
    ///   (PrepareSpawnTask:55-57,241). −135/40 are identity transforms.
    /// DETECTS: restore of the join-time pose or of an intermediate waypoint
    ///   P1 (stale save), rotation captured from the wrong hop.
    /// LIMITS: as the S1 row; the two walks are ≤ 8-block hops each
    ///   (speed-check safe on both backends), and the watcher proves the
    ///   FINAL position live before the restart.
    latest_position_before_restart_is_the_restored_one_smolmc,
    latest_position_before_restart_is_the_restored_one_stock,
    s2;
}
