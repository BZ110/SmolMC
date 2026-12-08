//! Player data that must survive logging out and back in (stock: reconnect;
//! SmolMC: checkpoint + restart, see `edge_dims_support`). Closes gaps left
//! by `persistence.rs` / `persistence_deep.rs`, which cover inventory,
//! armor, offhand, health/food/saturation, XP level/total, effects and the
//! bed respawn point. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - Save: `server/players/PlayerList.java` `remove` → `save` →
//!   `PlayerDataStorage.save` → `Entity.saveWithoutId` (`Pos`, `Rotation`,
//!   `fall_distance`, `Fire`, `Air`, `PortalCooldown`, ...) →
//!   `Player.addAdditionalSaveData` (`SelectedItemSlot`, `abilities`,
//!   `EnderItems`, `LastDeathLocation`, XP, food) →
//!   `ServerPlayer.addAdditionalSaveData` (`playerGameType`,
//!   `previousPlayerGameType`, `seenCredits`, `RootVehicle`, `respawn`).
//!   Stats: `PlayerList.save` → `ServerStatsCounter.save`.
//! - Load: `server/network/config/PrepareSpawnTask.java` `start` reads
//!   `ServerPlayer.SavedPosition` (`Dimension`, `Pos`, `Rotation`) for the
//!   spawn position and angle; `Ready.spawn` → `ServerPlayer.load` →
//!   `snapTo(position, yaw, pitch)` → `PlayerList.placeNewPlayer` →
//!   `loadAndSpawnParentVehicle`.
//! - `placeNewPlayer` sends Login (`createCommonSpawnInfo`: game mode,
//!   previous game mode, last death location), PlayerAbilities,
//!   SetHeldSlot(selected slot), then `teleport(x, y, z, yRot, xRot)` (an
//!   absolute PlayerPosition).
use super::edge_dims_support::*;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const P: &str = "DimsP";

macro_rules! dual {
    ($($(#[$m:meta])* $smol:ident / $stock:ident => $scenario:ident;)*) => {$(
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $smol() {
            let mut r = Rig::smolmc(Spec::survival(), stringify!($smol)).await;
            $scenario(&mut r).await;
        }
        $(#[$m])*
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let mut r = Rig::stock("smolmc-flat").await;
            $scenario(&mut r).await;
        }
    )*};
}

/// One client tick of movement (`ServerboundMovePlayerPacket.Pos` +
/// `ServerboundClientTickEndPacket`, which clears `receivedPositionThisTick`)
/// followed by one server tick.
async fn step(r: &Rig, c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
    r.b().quiet().await;
    r.b().tick(1).await;
}

/// The first PlayerPosition the client received.
fn first_position(c: &Client) -> ([f64; 3], f32, f32, i32) {
    let ev = c.events_since(0);
    positions(&ev)
        .first()
        .copied()
        .unwrap_or_else(|| panic!("no PlayerPosition after rejoin:\n{}", fmt_events(&ev)))
}

/// VANILLA: `Entity.saveWithoutId` stores `Pos` and `Rotation`;
///   `PrepareSpawnTask.start` uses the loaded `SavedPosition` position and
///   rotation instead of the world spawn; `placeNewPlayer` →
///   `ServerGamePacketListenerImpl.teleport(x, y, z, yRot, xRot)` sends
///   `ClientboundPlayerPositionPacket.of(id, pos/zero delta/rot, Set.of())`.
/// EXPECT: after moving to (5.5, 64, -3.5) facing yaw 90, pitch 30 and
///   rejoining, the first PlayerPosition is exactly (5.5, 64.0, -3.5),
///   yaw 90.0, pitch 30.0, with no relative flags.
/// WHY: positions and rotations travel as doubles/floats unchanged; 90 and
///   30 are inside `Mth.wrapDegrees` / the pitch clamp.
/// DETECTS: rejoining at the world spawn, a lost or reset rotation, a
///   relative teleport.
async fn position_rotation(r: &mut Rig) {
    let c = r.join(P).await;
    r.place(&c, P, [5.5, 64.0, -3.5], Some((90.0, 30.0))).await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    let (pos, yaw, pitch, rel) = first_position(&c);
    assert_eq!(
        (pos, yaw, pitch, rel),
        ([5.5, 64.0, -3.5], 90.0, 30.0, 0),
        "rejoin position, rotation and relative flags"
    );
    healthy(&c);
}

/// VANILLA: `ServerPlayerGameMode.changeGameModeForPlayer` →
///   `setGameModeForPlayer(creative, previous = survival)`;
///   `ServerPlayer.storeGameTypes` saves both; `readAdditionalSaveData`
///   restores them (`calculateGameModeForNewPlayer`: no forced game mode);
///   `GameType.updatePlayerAbilities(CREATIVE)` sets mayfly, instabuild and
///   invulnerable and leaves flying alone.
/// EXPECT: after `/gamemode creative` and a rejoin, the Login carries game
///   type 1 and previous game type 0, and the first PlayerAbilities flags
///   are 13 (invulnerable 1 | can fly 4 | instabuild 8, not flying).
/// DETECTS: a rejoin in the default game mode, a lost previous game mode
///   (F3+F4 toggles back to the wrong mode), wrong creative abilities.
async fn game_mode_and_previous(r: &mut Rig) {
    let c = r.join(P).await;
    r.game_mode(&c, P, "creative").await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    let ev = c.events_since(0);
    let login = last_login(&ev);
    assert_eq!(
        (login.game_type, login.previous),
        (1, Some(0)),
        "Login game type / previous game type after rejoin:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        ability_flags(&ev).first().copied(),
        Some(13),
        "first PlayerAbilities after rejoin:\n{}",
        fmt_events(&ev)
    );
    healthy(&c);
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePlayerAbilities`:
///   `flying = packet.isFlying() && mayfly`; `Player.addAdditionalSaveData`
///   stores `abilities` (`Abilities.Packed`, including `flying`); on load
///   `Player.readAdditionalSaveData` restores them before
///   `ServerPlayer.readAdditionalSaveData` → `updatePlayerAbilities(CREATIVE)`,
///   which does not touch `flying`.
/// EXPECT: a creative player who starts flying and rejoins receives
///   PlayerAbilities flags 15 (invulnerable | flying | can fly | instabuild)
///   first.
/// DETECTS: flying state dropped on rejoin (the creative player falls).
async fn creative_flying(r: &mut Rig) {
    let c = r.join(P).await;
    r.game_mode(&c, P, "creative").await;
    c.send(out::player_abilities(true));
    r.b().quiet().await;
    r.b().tick(2).await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    let ev = c.events_since(0);
    assert_eq!(
        ability_flags(&ev).first().copied(),
        Some(15),
        "first PlayerAbilities after rejoin:\n{}",
        fmt_events(&ev)
    );
    healthy(&c);
}

/// VANILLA: `ServerGamePacketListenerImpl.handleSetCarriedItem` →
///   `Inventory.setSelectedSlot`; `Player.addAdditionalSaveData` stores
///   `SelectedItemSlot`, `readAdditionalSaveData` restores it;
///   `placeNewPlayer` sends `ClientboundSetHeldSlotPacket(getSelectedSlot())`.
/// EXPECT: after selecting hotbar slot 4 and rejoining, the first
///   SetHeldSlot carries 4.
/// DETECTS: the selected slot reset to 0 on rejoin.
async fn selected_slot(r: &mut Rig) {
    let c = r.join(P).await;
    c.send(out::set_carried_item(4));
    r.b().quiet().await;
    r.b().tick(1).await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    let ev = c.events_since(0);
    let held: Vec<i32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::HeldSlot { slot } => Some(slot),
            _ => None,
        })
        .collect();
    assert_eq!(
        held.first().copied(),
        Some(4),
        "SetHeldSlot after rejoin: {held:?}\n{}",
        fmt_events(&ev)
    );
    healthy(&c);
}

/// Client-reported fall from the current position: rise to `peak` (4
/// blocks per packet, `handlePlayerPositionChange` resets the fall
/// distance on upward moves), then descend 1 block per packet to `stop`
/// (not on ground).
async fn rise_and_descend(r: &Rig, c: &Client, peak: f64, stop: f64) {
    let p = c.position();
    step(r, c, p, false).await;
    let mut y = p[1];
    while y < peak {
        y = (y + 4.0).min(peak);
        step(r, c, [p[0], y, p[2]], false).await;
    }
    while y > stop {
        y -= 1.0;
        step(r, c, [p[0], y, p[2]], false).await;
    }
}

/// VANILLA: `ServerPlayer.die` (`ServerPlayer.java:1052`) sets the last
///   death location to `GlobalPos(level.dimension(), blockPosition())`;
///   `restoreFrom` copies it to the respawned player;
///   `Player.addAdditionalSaveData` stores `LastDeathLocation`,
///   `readAdditionalSaveData` restores it; `placeNewPlayer` sends it in
///   the Login's `CommonPlayerSpawnInfo.lastDeathLocation`.
/// EXPECT: a player who died by falling onto (0.5, 64, 0.5) (24 blocks:
///   `LivingEntity.calculateFallDamage` = floor(24 + 1e-6 - 3) = 21 >= 20),
///   respawned and rejoined gets a Login whose last death location is
///   block (0, 64, 0) in `minecraft:overworld`.
/// DETECTS: death location lost on rejoin (recovery compass, death
///   screen), stored as the respawn point, wrong level key.
async fn last_death_location(r: &mut Rig) {
    let c = r.join(P).await;
    rise_and_descend(r, &c, 88.0, 65.0).await;
    step(r, &c, [0.5, 64.0, 0.5], true).await;
    r.wait(&c, 10, "death by fall", |st| {
        st.health.is_some_and(|h| h.0 <= 0.0)
    })
    .await;
    let m = c.mark();
    c.send(out::client_command(0));
    r.wait(&c, 20, "Respawn after PERFORM_RESPAWN", move |st| {
        st.events[m..]
            .iter()
            .any(|e| e.id == vanilla::play_cb::RESPAWN)
    })
    .await;
    c.send(out::player_loaded());
    r.b().quiet().await;
    r.b().tick(2).await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    let ev = c.events_since(0);
    let death = last_login(&ev).death;
    assert_eq!(
        death.as_ref().map(|d| d.1),
        Some([0, 64, 0]),
        "Login last death position after rejoin:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        death.map(|d| d.0).as_deref(),
        Some("minecraft:overworld"),
        "Login last death dimension"
    );
    healthy(&c);
}

/// VANILLA: `Entity.saveWithoutId` stores `fall_distance`
///   (`Entity.java:2252`), `Entity.load` restores it; neither
///   `PrepareSpawnTask`, `placeNewPlayer`'s teleport
///   (`teleportSetPosition`) nor `handleAcceptTeleportPacket` resets it.
///   `handlePlayerPositionChange` → `doCheckFallDamage` adds downward
///   movement and applies `causeFallDamage` on landing:
///   `calculateFallDamage` = floor(fallDistance + 1e-6 - 3)
///   (`safe_fall_distance` 3, multiplier 1).
/// EXPECT: rise to y = 74, descend to 69 (5 blocks), rejoin (still at y =
///   69, in the air), descend to 65 and land on y = 64: the fall is 10
///   blocks, damage 7, so SetHealth reports 13.0.
/// WHY: without the persisted 5 blocks the landing would deal
///   floor(5 - 3) = 2 (health 18).
/// DETECTS: fall distance reset by logging out mid-fall (a fall-damage
///   escape), or doubled.
async fn fall_distance(r: &mut Rig) {
    let c = r.join(P).await;
    rise_and_descend(r, &c, 74.0, 69.0).await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    let (pos, ..) = first_position(&c);
    assert_eq!(
        pos,
        [0.5, 69.0, 0.5],
        "PRECONDITION: rejoined mid-air at y = 69"
    );
    let m = c.mark();
    for y in [68.0, 67.0, 66.0, 65.0] {
        step(r, &c, [0.5, y, 0.5], false).await;
    }
    step(r, &c, [0.5, 64.0, 0.5], true).await;
    r.wait(&c, 10, "SetHealth after landing", move |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::Health { .. }))
    })
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        healths(&ev).first().map(|h| h.0),
        Some(13.0),
        "health after a 5 + 5 block fall across the rejoin:\n{}",
        fmt_events(&ev)
    );
    healthy(&c);
}

/// VANILLA: lava: `Entity.lavaIgnite` → `igniteForSeconds(15)` (300 fire
///   ticks); `Entity.saveWithoutId` stores `Fire` (remaining fire ticks),
///   `Entity.load` restores it; `Entity.baseTick` then runs
///   `setSharedFlagOnFire(remainingFireTicks > 0)` (shared flags bit 0x01,
///   `DATA_SHARED_FLAGS_ID` index 0, sent to the player itself by
///   `ServerEntity.sendDirtyEntityData`).
/// EXPECT: a player who stepped through a lava source, left it and
///   rejoined within about a second has shared flags with bit 0x01 set
///   within 20 ticks of the rejoin.
/// WHY: at most ~40 of the 300 fire ticks elapse before the rejoin; a
///   fresh player has no fire ticks and never sets the flag.
/// DETECTS: burning reset by logging out.
/// LIMITS: on stock the player ticks in real time, so only "still burning"
///   is asserted, not the exact remaining ticks.
async fn fire_ticks(r: &mut Rig) {
    let c = r.join(P).await;
    r.setblock(&c, None, [2, 64, 0], "lava", &[]).await;
    step(r, &c, [1.5, 64.0, 0.5], true).await;
    step(r, &c, [2.5, 64.0, 0.5], true).await;
    r.b().tick(2).await;
    step(r, &c, [1.5, 64.0, 0.5], true).await;
    step(r, &c, [0.5, 64.0, 0.5], true).await;
    r.wait(&c, 20, "PRECONDITION: burning before the rejoin", |st| {
        matches!(st.self_meta.get(&0), Some(crate::vanilla_likeness::harness::packets::MetaValue::Byte(b)) if b & 1 != 0)
    })
    .await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    r.wait(&c, 20, "own shared flag ON_FIRE after rejoin", |st| {
        matches!(st.self_meta.get(&0), Some(crate::vanilla_likeness::harness::packets::MetaValue::Byte(b)) if b & 1 != 0)
    })
    .await;
    assert!(
        own_shared_flags(&c).is_some_and(|b| b & 1 != 0),
        "on-fire flag after rejoin"
    );
    healthy(&c);
}

/// Opens the ender chest at `pos` (clicking its west face from spawn) and
/// waits for the `generic_9x3` menu with all 63 slots.
async fn open_ender_chest(r: &Rig, c: &Client, pos: [i32; 3], seq: i32) -> (i32, i32) {
    c.send(out::use_item_on(0, pos, 4, [0.0, 0.5, 0.5], false, seq));
    r.wait(c, 10, "ender chest menu open", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("generic_9x3"))
            && st.window_items.len() == 63
    })
    .await;
    let st = c.st();
    (st.window.unwrap().0, st.window_state)
}

/// VANILLA: `EnderChestBlock.useWithoutItem` opens `ChestMenu.threeRows`
///   over `Player.getEnderChestInventory()`; `Player.addAdditionalSaveData`
///   stores `EnderItems`, `readAdditionalSaveData` restores them.
/// EXPECT: 5 diamonds moved from the hotbar into ender chest slot 0 are in
///   slot 0 of the ender chest menu after a rejoin.
/// DETECTS: ender chest contents lost or kept per block instead of per
///   player.
async fn ender_chest(r: &mut Rig) {
    let pos = [2, 64, 0];
    let c = r.join(P).await;
    r.setblock(&c, None, pos, "ender_chest", &[("facing", "west")])
        .await;
    r.b().set_hotbar0(&c, P, Some(("diamond", 5))).await;
    let (win, state) = open_ender_chest(r, &c, pos, 1).await;
    // ChestMenu(3 rows): 0..27 container, 27..54 main inventory, 54..63
    // hotbar; hotbar 0 is menu slot 54.
    c.send(out::container_click(
        win,
        state,
        54,
        0,
        out::PICKUP,
        &[],
        None,
    ));
    r.b().quiet().await;
    let state = c.st().window_state;
    c.send(out::container_click(
        win,
        state,
        0,
        0,
        out::PICKUP,
        &[],
        None,
    ));
    r.b().quiet().await;
    c.send(out::container_close(win));
    r.b().quiet().await;
    r.b().tick(1).await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    open_ender_chest(r, &c, pos, 1).await;
    let slot0 = c.st().window_items[0].clone();
    assert_eq!(
        (slot0.name(), slot0.count),
        ("diamond", 5),
        "ender chest slot 0 after rejoin"
    );
    healthy(&c);
}

/// VANILLA: `PlayerList.remove`: a passenger player whose root vehicle
///   `hasExactlyOnePlayerPassenger` stops riding and the vehicle is removed
///   (`UNLOADED_WITH_PLAYER`); `ServerPlayer.saveParentVehicle` stores
///   `RootVehicle` (`Attach` UUID + the vehicle entity);
///   `PrepareSpawnTask.Ready.spawn` → `loadAndSpawnParentVehicle` (after
///   `placeNewPlayer`) re-adds it with its UUID and remounts the player
///   (`startRiding` → `ClientboundSetPassengersPacket`).
/// EXPECT: an observer who is online before the rider logs back in sees no
///   minecart until the rider rejoins, then an AddEntity minecart with the
///   original UUID and a SetPassengers(minecart → [rider]).
/// DETECTS: the vehicle left behind in the world (duplicated on rejoin),
///   the rider rejoining unmounted, a fresh vehicle UUID.
async fn root_vehicle(r: &mut Rig) {
    const O: &str = "DimsObs";
    let o = r.join(O).await;
    let c = r.join(P).await;
    let cart = r.b().summon_mob(&o, "minecart", [3.5, 64.0, 0.5]).await;
    let cart_uuid = o
        .st()
        .entities
        .get(&cart)
        .map(|e| e.uuid)
        .expect("minecart tracked");
    r.admin(
        &o,
        &format!("ride {P} mount @e[type=minecart,limit=1]"),
        "started riding",
        "commands.ride.mount.success",
    )
    .await;
    let pid = c.entity();
    r.wait(&o, 10, "PRECONDITION: rider mounted", move |st| {
        set_passengers(&st.events)
            .iter()
            .any(|(v, ps)| *v == cart && ps.contains(&pid))
    })
    .await;
    let mut v = r.rejoin(vec![o, c], &[O, P]).await;
    let c = v.pop().unwrap();
    let o = v.pop().unwrap();
    r.b().tick(2).await;
    let ev = o.events_since(0);
    let minecart = vanilla::entity_type("minecart");
    let carts: Vec<(usize, i32, [u8; 16])> = ev
        .iter()
        .enumerate()
        .filter_map(|(i, e)| match e.pkt {
            Cb::AddEntity { id, kind, uuid, .. } if kind == minecart => Some((i, id, uuid)),
            _ => None,
        })
        .collect();
    let rider = c.entity();
    let rider_added = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::AddEntity { id, .. } if id == rider))
        .unwrap_or_else(|| panic!("observer never saw the rider:\n{}", fmt_events(&ev)));
    assert_eq!(
        carts.len(),
        1,
        "exactly one minecart after the rejoin:\n{}",
        fmt_events(&ev)
    );
    let (idx, id, uuid) = carts[0];
    assert!(
        idx > rider_added,
        "the minecart is spawned with the rider (loadAndSpawnParentVehicle after placeNewPlayer), not left in the world:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(uuid, cart_uuid, "the restored minecart keeps its UUID");
    assert!(
        set_passengers(&ev)
            .iter()
            .any(|(v, ps)| *v == id && ps == &vec![rider]),
        "SetPassengers(minecart -> [rider]) after the rejoin:\n{}",
        fmt_events(&ev)
    );
    healthy(&o);
    healthy(&c);
}

/// `ClientboundAwardStatsPacket` (`STAT_VALUES_STREAM_CODEC`): VarInt
/// count, then per entry `Stat.STREAM_CODEC` (stat type registry id VarInt,
/// then the type's value registry id VarInt) and a VarInt value.
fn award_stats(raw: &[u8]) -> Vec<((i32, i32), i32)> {
    let mut r = crate::vanilla_likeness::harness::codec::Rd::new(raw);
    let n = r.varint().unwrap();
    (0..n)
        .map(|_| {
            let t = r.varint().unwrap();
            let v = r.varint().unwrap();
            ((t, v), r.varint().unwrap())
        })
        .collect()
}

/// `stats/Stats.java`: `minecraft:custom` is the 9th `makeRegistryStatType`
/// (id 8); `leave_game` is the first `makeCustomStat` (id 0) and `jump`
/// the 24th (id 23).
const CUSTOM: i32 = 8;
const LEAVE_GAME: i32 = 0;
const JUMP: i32 = 23;

/// VANILLA: `ServerPlayer.jumpFromGround` (triggered by
///   `handlePlayerPositionChange` when an on-ground player moves up off the
///   ground) awards `Stats.JUMP`; `PlayerList.remove` awards
///   `Stats.LEAVE_GAME` before `save` → `ServerStatsCounter.save`; the
///   counter is reloaded on join and `placeNewPlayer` marks all stats
///   dirty; `REQUEST_STATS` (`handleClientCommand`) →
///   `ServerStatsCounter.sendStats` sends every dirty stat.
/// EXPECT: 3 jumps, rejoin, 2 jumps, REQUEST_STATS → AwardStats has
///   `custom:jump` = 5 and `custom:leave_game` = 1.
/// DETECTS: statistics not persisted or reset per session, the logout not
///   counted.
async fn stats(r: &mut Rig) {
    async fn jumps(r: &Rig, c: &Client, n: usize) {
        for _ in 0..n {
            step(r, c, [0.5, 64.42, 0.5], false).await;
            step(r, c, [0.5, 64.0, 0.5], true).await;
        }
    }
    let c = r.join(P).await;
    step(r, &c, [0.5, 64.0, 0.5], true).await;
    jumps(r, &c, 3).await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    step(r, &c, [0.5, 64.0, 0.5], true).await;
    jumps(r, &c, 2).await;
    let m = c.mark();
    c.send(out::client_command(1));
    r.wait(&c, 10, "AwardStats", move |st| {
        st.events[m..]
            .iter()
            .any(|e| e.id == vanilla::play_cb::AWARD_STATS)
    })
    .await;
    let ev = c.events_since(m);
    let stats = award_stats(
        &ev.iter()
            .find(|e| e.id == vanilla::play_cb::AWARD_STATS)
            .unwrap()
            .raw,
    );
    let get = |k: i32| stats.iter().find(|s| s.0 == (CUSTOM, k)).map(|s| s.1);
    assert_eq!(
        (get(JUMP), get(LEAVE_GAME)),
        (Some(5), Some(1)),
        "custom:jump and custom:leave_game after the rejoin: {stats:?}"
    );
    healthy(&c);
}

/// Last `ClientboundSetExperiencePacket` (progress, level, total) in `ev`.
fn last_xp(ev: &[crate::vanilla_likeness::harness::Event]) -> Option<(f32, i32, i32)> {
    ev.iter().rev().find_map(|e| match e.pkt {
        Cb::Experience {
            progress,
            level,
            total,
        } => Some((progress, level, total)),
        _ => None,
    })
}

/// VANILLA: `Player.addAdditionalSaveData` stores `XpP` (float progress),
///   `XpLevel`, `XpTotal`; `readAdditionalSaveData` restores them;
///   `ServerPlayer.doTick` sends SetExperience when `totalExperience !=
///   lastSentExp` (`lastSentExp` starts at -99999999, so the first tick of
///   the new session sends it). `xp add <p> 10 points` →
///   `Player.giveExperiencePoints(10)` leaves level 1 with a fractional
///   progress.
/// EXPECT: the first SetExperience after the rejoin equals the last one
///   before it, bit for bit: same float progress, level 1, total 10.
/// DETECTS: progress recomputed from the total, rounded, or reset (the
///   bar jumps), XP lost.
async fn xp_progress(r: &mut Rig) {
    let c = r.join(P).await;
    r.admin(
        &c,
        &format!("xp add {P} 10 points"),
        "Gave 10 experience points",
        "commands.experience.add.points.success.single",
    )
    .await;
    r.b().tick(2).await;
    let before = last_xp(&c.events_since(0)).expect("PRECONDITION: SetExperience after xp add");
    assert_eq!(
        (before.1, before.2),
        (1, 10),
        "PRECONDITION: level 1, total 10"
    );
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    r.b().tick(2).await;
    let ev = c.events_since(0);
    let after = ev.iter().find_map(|e| match e.pkt {
        Cb::Experience {
            progress,
            level,
            total,
        } => Some((progress.to_bits(), level, total)),
        _ => None,
    });
    assert_eq!(
        after,
        Some((before.0.to_bits(), 1, 10)),
        "first SetExperience after the rejoin (progress bits, level, total); before: {before:?}\n{}",
        fmt_events(&ev)
    );
    healthy(&c);
}

/// The air supply (`Entity.DATA_AIR_SUPPLY_ID`, index 1, VarInt) last sent
/// for the client's own entity.
fn own_air(c: &Client) -> Option<i32> {
    match c.st().self_meta.get(&1) {
        Some(crate::vanilla_likeness::harness::packets::MetaValue::Int(v)) => Some(*v),
        _ => None,
    }
}

/// VANILLA: `LivingEntity.baseTick`: eyes in water and no water breathing
///   → `decreaseAirSupply` (-1 per tick without Respiration);
///   `Entity.saveWithoutId` stores `Air`, `Entity.load` →
///   `setAirSupply(Air)` (a dirty data value, sent to the player by the
///   next `ServerEntity.sendDirtyEntityData`). The saved position is still
///   under water, so the supply keeps falling from the saved value.
/// EXPECT: a player who stayed under water until the supply was at most
///   250 and rejoined gets an own air-supply value of at most 250 as the
///   first one after the rejoin.
/// WHY: a reset supply would first be reported as 299 (300 is the default
///   and is not sent until it changes).
/// DETECTS: air refilled by logging out (a drowning escape).
async fn air_supply(r: &mut Rig) {
    let c = r.join(P).await;
    r.fill(&c, None, [2, 64, 0], [2, 65, 0], "water", &[]).await;
    step(r, &c, [1.5, 64.0, 0.5], true).await;
    step(r, &c, [2.5, 64.0, 0.5], false).await;
    r.wait(&c, 120, "PRECONDITION: air supply at most 250", |st| {
        matches!(st.self_meta.get(&1), Some(crate::vanilla_likeness::harness::packets::MetaValue::Int(v)) if *v <= 250)
    })
    .await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    r.wait(&c, 20, "own air supply after the rejoin", |st| {
        st.self_meta.contains_key(&1)
    })
    .await;
    let first = c.events_since(0).iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == c.entity() => {
            values.iter().find_map(|(k, v)| match (k, v) {
                (1, crate::vanilla_likeness::harness::packets::MetaValue::Int(a)) => Some(*a),
                _ => None,
            })
        }
        _ => None,
    });
    assert!(
        first.is_some_and(|a| a <= 250),
        "first air supply after the rejoin: {first:?} (latest {:?})",
        own_air(&c)
    );
    healthy(&c);
}

/// VANILLA: `server/commands/SpawnPointCommand.java` →
///   `ServerPlayer.setRespawnPosition(RespawnConfig(RespawnData.of(level,
///   pos, yaw, pitch), forced = true))`; `addAdditionalSaveData` stores
///   `respawn`, `readAdditionalSaveData` restores it; on death
///   `findRespawnAndUseSpawnBlock` with `forced` and free bottom/top blocks
///   gives (x + 0.5, y + 0.1, z + 0.5) with the stored angle.
/// EXPECT: `/spawnpoint DimsP 5 64 3 90 0`, rejoin, fall to death,
///   PERFORM_RESPAWN: the PlayerPosition after the Respawn is (5.5,
///   64.0 + 0.1, 3.5), yaw 90, pitch 0.
/// DETECTS: a command-set (forced) spawn point lost on rejoin.
async fn forced_spawnpoint(r: &mut Rig) {
    let c = r.join(P).await;
    r.admin(
        &c,
        &format!("spawnpoint {P} 5 64 3 90 0"),
        "Set spawn point to",
        "commands.spawnpoint.success.single[",
    )
    .await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    rise_and_descend(r, &c, 88.0, 65.0).await;
    step(r, &c, [0.5, 64.0, 0.5], true).await;
    r.wait(&c, 10, "death by fall", |st| {
        st.health.is_some_and(|h| h.0 <= 0.0)
    })
    .await;
    let m = c.mark();
    c.send(out::client_command(0));
    r.wait(&c, 20, "Respawn after PERFORM_RESPAWN", move |st| {
        st.events[m..]
            .iter()
            .any(|e| e.id == vanilla::play_cb::RESPAWN)
    })
    .await;
    r.b().tick(1).await;
    let ev = c.events_since(m);
    let after = from_first(&ev, vanilla::play_cb::RESPAWN);
    let pos = positions(&after).first().map(|p| (p.0, p.1, p.2));
    assert_eq!(
        pos,
        Some(([5.5, 64.0 + 0.1, 3.5], 90.0, 0.0)),
        "respawn at the forced spawn point after the rejoin:\n{}",
        fmt_events(&ev)
    );
    healthy(&c);
}

/// Entry count of a `ClientboundRecipeBookAddPacket` (`Entry.STREAM_CODEC`
/// list: VarInt count first).
fn recipe_count(raw: &[u8]) -> i32 {
    crate::vanilla_likeness::harness::codec::Rd::new(raw)
        .varint()
        .unwrap()
}

/// Recipes given in `recipe_book`: their unlock advancements
/// (`data/minecraft/advancement/recipes/...`) need items an empty-handed
/// fresh player does not have. (`crafting_table` is already known at
/// join: stock replies `commands.recipe.give.failed`.)
const RECIPES: [&str; 3] = [
    "minecraft:diamond_sword",
    "minecraft:golden_apple",
    "minecraft:beacon",
];

/// Entry count of the first RecipeBookAdd in `c`'s stream (the
/// `sendInitialRecipeBook` packet of `placeNewPlayer`).
fn initial_recipes(c: &Client) -> Option<i32> {
    c.events_since(0)
        .iter()
        .find(|e| e.id == vanilla::play_cb::RECIPE_BOOK_ADD)
        .map(|e| recipe_count(&e.raw))
}

/// VANILLA: `server/commands/RecipeCommand.java` `give` →
///   `ServerPlayer.awardRecipes` → `ServerRecipeBook.addRecipes` (sends a
///   RecipeBookAdd listing the newly known recipes); `ServerPlayer
///   .addAdditionalSaveData` stores `recipeBook`, `readAdditionalSaveData`
///   `loadUntrusted`s it; `placeNewPlayer` → `sendInitialRecipeBook` sends
///   every known recipe in one RecipeBookAdd.
/// EXPECT: after `/recipe give DimsP <r>` for 3 recipes (N entries added)
///   and a rejoin, DimsP's initial RecipeBookAdd lists at least N more
///   recipes than that of a fresh player DimsQ joining afterwards.
/// DETECTS: unlocked recipes forgotten on rejoin.
/// LIMITS: three recipes, not `*`: the 1745-entry RecipeBookAdd of
///   `/recipe give DimsP *` made the harness client drop the connection
///   (stock console: "DimsP lost connection: Disconnected"), see the area
///   doc's harness notes.
async fn recipe_book(r: &mut Rig) {
    let c = r.join(P).await;
    let m = c.mark();
    for id in RECIPES {
        r.admin(
            &c,
            &format!("recipe give {P} {id}"),
            "Unlocked ",
            "commands.recipe.give.success.single",
        )
        .await;
    }
    r.b().tick(1).await;
    let given: i32 = c
        .events_since(m)
        .iter()
        .filter(|e| e.id == vanilla::play_cb::RECIPE_BOOK_ADD)
        .map(|e| recipe_count(&e.raw))
        .sum();
    assert!(given > 0, "PRECONDITION: /recipe give added recipes");
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    let q = r.join("DimsQ").await;
    let (mine, fresh) = (initial_recipes(&c), initial_recipes(&q));
    assert!(
        matches!((mine, fresh), (Some(a), Some(b)) if a >= b + given),
        "initial RecipeBookAdd after the rejoin lists {mine:?} recipes, a fresh player {fresh:?}, {given} were given"
    );
    healthy(&c);
    healthy(&q);
}

dual! {
    position_and_rotation_persist_across_rejoin / stock_position_and_rotation_persist_across_rejoin => position_rotation;
    game_mode_and_previous_game_mode_persist / stock_game_mode_and_previous_game_mode_persist => game_mode_and_previous;
    creative_flying_state_persists / stock_creative_flying_state_persists => creative_flying;
    selected_hotbar_slot_persists / stock_selected_hotbar_slot_persists => selected_slot;
    last_death_location_persists_in_login / stock_last_death_location_persists_in_login => last_death_location;
    fall_distance_persists_across_mid_air_rejoin / stock_fall_distance_persists_across_mid_air_rejoin => fall_distance;
    remaining_fire_ticks_persist / stock_remaining_fire_ticks_persist => fire_ticks;
    ender_chest_contents_persist_per_player / stock_ender_chest_contents_persist_per_player => ender_chest;
    root_vehicle_leaves_and_returns_with_rider / stock_root_vehicle_leaves_and_returns_with_rider => root_vehicle;
    jump_and_leave_game_stats_persist / stock_jump_and_leave_game_stats_persist => stats;
    xp_progress_persists_bit_exact / stock_xp_progress_persists_bit_exact => xp_progress;
    air_supply_persists_under_water / stock_air_supply_persists_under_water => air_supply;
    forced_spawnpoint_persists / stock_forced_spawnpoint_persists => forced_spawnpoint;
    recipe_book_persists / stock_recipe_book_persists => recipe_book;
}
