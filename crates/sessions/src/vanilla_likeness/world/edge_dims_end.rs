//! The End: entering through an end portal (platform rebuild, arrival),
//! command teleports (no rebuild), leaving through the exit portal (credits once,
//! `seenCredits` across a rejoin), and nether portals not lighting there.
//! SmolMC has no End (MISSING expected); stock witnesses prove the
//! expectations. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/level/block/EndPortalBlock.java` `entityInside`: in the End, a
//!   `ServerPlayer` with `!seenCredits` gets `showEndCredits` instead of a
//!   portal; otherwise `setAsInsidePortal` (transition time 0,
//!   `Portal.getPortalTransitionTime` default). `getPortalDestination`:
//!   to the End: `EndPlatformFeature.createEndPlatform(newLevel,
//!   containing(atBottomCenterOf(END_SPAWN_POINT)).below(), true)` with
//!   `ServerLevel.END_SPAWN_POINT` = (100, 50, 0): origin (100, 49, 0),
//!   obsidian at y = 48 and air at y = 49..51 for x 98..102, z -2..2
//!   (`EndPlatformFeature.createEndPlatform`: dy -1 obsidian, 0..2 air);
//!   players arrive at (100.5, 49.0, 0.5) (`spawnPos.subtract(0, 1, 0)`),
//!   yaw `Direction.WEST.toYRot()` = 90 absolute, pitch 0 relative
//!   (`Relative.union(DELTA, Set.of(X_ROT))`), `PLAY_PORTAL_SOUND`.
//!   From the End: players → `findRespawnPositionAndUseSpawnBlock(false,
//!   DO_NOTHING)` (no sound).
//! - `server/level/ServerPlayer.java` `showEndCredits`: `unRide`,
//!   `removePlayerImmediately`, and only if `!wonGame`: `wonGame = true`,
//!   `ClientboundGameEventPacket(WIN_GAME = 4, 0.0)`, `seenCredits = true`.
//!   `seenCredits` is saved (`addAdditionalSaveData`) and loaded.
//! - `ServerGamePacketListenerImpl.handleClientCommand` PERFORM_RESPAWN
//!   with `wonGame`: `PlayerList.respawn(player, true, CHANGED_DIMENSION)`
//!   → Respawn with `dataToKeep` 1 (`keepAllPlayerData ? 1 : 0`) at the
//!   world spawn (`TeleportTransition.createDefault`, respawn radius 0 on
//!   the reference profile).
//! - `BaseFireBlock.inPortalDimension`: only the overworld and the Nether.
use super::edge_dims_support::*;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const E: &str = "DimsEnd";
const END: &str = "minecraft:the_end";
const OVERWORLD: &str = "minecraft:overworld";
/// Overworld end portal block next to the spawn.
const OW_PORTAL: [i32; 3] = [3, 64, 0];
/// End exit portal block beside the platform.
const END_PORTAL: [i32; 3] = [100, 49, 2];

macro_rules! dual {
    ($($(#[$m:meta])* $smol:ident / $stock:ident => $scenario:ident ( $($arg:expr),* );)*) => {$(
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $smol() {
            let mut r = Rig::smolmc(Spec::survival(), stringify!($smol)).await;
            $scenario(&mut r $(, $arg)*).await;
        }
        $(#[$m])*
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let mut r = Rig::stock("smolmc-flat").await;
            $scenario(&mut r $(, $arg)*).await;
        }
    )*};
}

fn walk(c: &Client, pos: [f64; 3]) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, true), out::client_tick_end()]);
}

/// Walks from the spawn into the overworld end portal and waits for the
/// End arrival with the platform chunk. Returns the events since the move.
async fn into_end(r: &Rig, c: &Client) -> Vec<Event> {
    let m = c.mark();
    walk(c, [3.5, 64.0, 0.5]);
    r.b().quiet().await;
    arrive(r, c, m, END, [100, 48, 0], 200).await;
    r.b().tick(2).await;
    c.events_since(m)
}

async fn end_portal_setup(r: &Rig) -> Client {
    let c = r.join(E).await;
    r.setblock(&c, None, OW_PORTAL, "end_portal", &[]).await;
    c
}

/// Damages the End spawn platform before anyone enters the End: the
/// worldgen copy (`the_end.json` biome feature `end_platform`, placed at
/// `END_SPAWN_POINT.below()` by `EndPlacements.END_PLATFORM`) already
/// exists, so the portal's rebuild is only visible after damage. Row
/// y = 48 becomes end_stone, and stone fills (102, 50, 2).
async fn damage_platform(r: &Rig, c: &Client) {
    r.admin(
        c,
        &format!("execute in {END} run forceload add 96 -4 104 4"),
        "force loaded",
        "commands.forceload.added",
    )
    .await;
    r.fill(c, Some(END), [98, 48, -2], [102, 48, 2], "end_stone", &[])
        .await;
    r.setblock(c, Some(END), [102, 50, 2], "stone", &[]).await;
}

/// VANILLA: module docs (`createEndPlatform(..., dropResources = true)`
///   replaces every block of the 5 x 5 x 4 box that is not obsidian (y =
///   48) or air (y = 49..51)).
/// EXPECT: after the platform was damaged (end_stone floor, a stone block
///   at (102, 50, 2)), walking into an overworld end portal gives a Respawn
///   (the_end, keep 3, portal cooldown 10), then PlayerPosition (100.5,
///   49.0, 0.5), yaw 90, pitch 0 with relatives exactly DELTA ∪ {X_ROT}
///   (bits 4..8), a LevelEvent 1032; obsidian at (98..102, 48, -2..2) and
///   air at y = 49..51 above it.
/// DETECTS: no platform rebuild on portal entry, a misplaced platform,
///   arrival in the void, wrong facing, a missing portal sound.
async fn enter_end(r: &mut Rig) {
    let c = end_portal_setup(r).await;
    damage_platform(r, &c).await;
    let ev = into_end(r, &c).await;
    let (info, keep, _) = respawns(&ev).first().cloned().expect("Respawn");
    assert_eq!(
        (info.dimension.as_str(), keep, info.portal_cooldown),
        (END, 3, 10),
        "Respawn into the End"
    );
    let after = from_first(&ev, vanilla::play_cb::RESPAWN);
    let pos = positions(&after).first().copied().expect("PlayerPosition");
    let rel = (1 << 4) | (1 << 5) | (1 << 6) | (1 << 7) | (1 << 8);
    assert_eq!(
        pos,
        ([100.5, 49.0, 0.5], 90.0, 0.0, rel),
        "End arrival:\n{}",
        fmt_events(&after)
    );
    assert!(
        level_events(&after)
            .iter()
            .any(|l| *l == (1032, [0, 0, 0], 0, false)),
        "LevelEvent 1032 after entering the End"
    );
    let obsidian = vanilla::default_state("obsidian");
    let st = c.st();
    for x in 98..=102 {
        for z in -2..=2 {
            assert_eq!(
                st.block([x, 48, z]),
                Some(obsidian),
                "platform ({x}, 48, {z})"
            );
            for y in 49..=51 {
                assert_eq!(st.block([x, y, z]), Some(0), "cleared ({x}, {y}, {z})");
            }
        }
    }
    drop(st);
    healthy(&c);
}

/// VANILLA: module docs: only `EndPortalBlock.getPortalDestination`
///   rebuilds the platform; `/execute in ... tp` → `Entity.teleportTo` →
///   `TeleportTransition.DO_NOTHING`.
/// EXPECT: after the same damage, `/execute in minecraft:the_end run tp
///   DimsEnd 100.5 49 0.5` arrives with (98..102, 48, -2..2) still
///   end_stone and (102, 50, 2) still stone.
/// DETECTS: a platform rebuilt by command teleports.
/// CORRECTION 2026-12-08 (before copy-back): the first version expected
///   no obsidian at all; the stock witness showed the worldgen platform
///   (`end_platform` feature), so the damage step was added.
async fn command_tp_no_platform(r: &mut Rig) {
    let c = r.join(E).await;
    damage_platform(r, &c).await;
    let m = c.mark();
    r.admin(
        &c,
        &format!("execute in {END} run tp {E} 100.5 49 0.5"),
        "Teleported ",
        "commands.teleport.success",
    )
    .await;
    arrive(r, &c, m, END, [100, 48, 0], 200).await;
    let end_stone = vanilla::default_state("end_stone");
    let st = c.st();
    let changed: Vec<[i32; 3]> = (98..=102)
        .flat_map(|x| (-2..=2).map(move |z| [x, 48, z]))
        .filter(|p| st.block(*p) != Some(end_stone))
        .collect();
    assert!(
        changed.is_empty(),
        "floor changed by a command teleport at {changed:?}"
    );
    assert_eq!(
        st.block([102, 50, 2]),
        Some(vanilla::default_state("stone")),
        "stone at (102, 50, 2) after a command teleport"
    );
    drop(st);
    healthy(&c);
}

/// Enters the End, places its exit portal, walks in; returns the events
/// since the walk into the exit portal (10 stepped ticks).
async fn exit_end(r: &Rig, c: &Client) -> Vec<Event> {
    into_end(r, c).await;
    r.setblock(c, Some(END), END_PORTAL, "end_portal", &[])
        .await;
    let m = c.mark();
    walk(c, [100.5, 49.0, 2.5]);
    r.b().quiet().await;
    r.b().tick_bulk(10).await;
    c.events_since(m)
}

/// VANILLA: module docs (`showEndCredits`; PERFORM_RESPAWN with `wonGame`
///   → `respawn(player, true)`, `dataToKeep` 1).
/// EXPECT: the first exit sends GameEvent 4 (WIN_GAME) with 0.0 exactly
///   once and no Respawn; after PERFORM_RESPAWN a Respawn (overworld,
///   keep 1) and the arrival (0.5, 64.0, 0.5) at the world spawn, with no
///   LevelEvent 1032.
/// DETECTS: no credits, credits repeated, the player teleported before
///   the client confirms, wrong keep flags (lost attributes/data).
async fn first_exit_credits(r: &mut Rig) {
    let c = end_portal_setup(r).await;
    respawn_radius(r, &c, 0).await;
    let ev = exit_end(r, &c).await;
    let wins: Vec<f32> = game_events(&ev)
        .into_iter()
        .filter(|g| g.0 == 4)
        .map(|g| g.1)
        .collect();
    assert_eq!(wins, vec![0.0], "WIN_GAME events:\n{}", fmt_events(&ev));
    assert!(
        respawns(&ev).is_empty(),
        "no Respawn before PERFORM_RESPAWN"
    );
    let m = c.mark();
    c.send(out::client_command(0));
    r.b().quiet().await;
    arrive(r, &c, m, OVERWORLD, [0, 63, 0], 100).await;
    r.b().tick(2).await;
    let ev = c.events_since(m);
    let (info, keep, _) = respawns(&ev).first().cloned().expect("Respawn");
    assert_eq!(
        (info.dimension.as_str(), keep),
        (OVERWORLD, 1),
        "credits Respawn"
    );
    let pos = positions(&from_first(&ev, vanilla::play_cb::RESPAWN))
        .first()
        .map(|p| p.0);
    assert_eq!(pos, Some([0.5, 64.0, 0.5]), "arrival at the world spawn");
    assert!(
        !level_events(&ev).iter().any(|l| l.0 == 1032),
        "no portal sound on the credits respawn"
    );
    healthy(&c);
}

/// VANILLA: module docs (`seenCredits` set by the first exit, saved and
///   loaded; with it the exit portal is an ordinary portal whose
///   destination is the respawn position via
///   `findRespawnPositionAndUseSpawnBlock(false, DO_NOTHING)`).
/// EXPECT: after one credits exit and respawn (and, with `rejoin`, a
///   logout and login), a second trip through the End exit portal sends no
///   WIN_GAME and a Respawn (overworld, keep 3) with no LevelEvent 1032.
/// DETECTS: credits shown every time, `seenCredits` lost on rejoin, a
///   player stuck in the End.
async fn second_exit(r: &mut Rig, rejoin: bool) {
    let mut c = end_portal_setup(r).await;
    respawn_radius(r, &c, 0).await;
    exit_end(r, &c).await;
    let m = c.mark();
    c.send(out::client_command(0));
    r.b().quiet().await;
    arrive(r, &c, m, OVERWORLD, [0, 63, 0], 100).await;
    c.send(out::player_loaded());
    r.b().quiet().await;
    r.b().tick(2).await;
    if rejoin {
        c = r.rejoin(vec![c], &[E]).await.remove(0);
    }
    into_end(r, &c).await;
    // The platform rebuild (`createEndPlatform`) cleared (100, 49, 2).
    r.setblock(&c, Some(END), END_PORTAL, "end_portal", &[])
        .await;
    let m = c.mark();
    walk(&c, [100.5, 49.0, 2.5]);
    r.b().quiet().await;
    arrive(r, &c, m, OVERWORLD, [0, 63, 0], 100).await;
    r.b().tick(2).await;
    let ev = c.events_since(m);
    assert!(
        !game_events(&ev).iter().any(|g| g.0 == 4),
        "WIN_GAME again after seenCredits:\n{}",
        fmt_events(&ev)
    );
    let (info, keep, _) = respawns(&ev).first().cloned().expect("Respawn");
    assert_eq!(
        (info.dimension.as_str(), keep),
        (OVERWORLD, 3),
        "portal Respawn"
    );
    assert!(
        !level_events(&ev).iter().any(|l| l.0 == 1032),
        "no portal sound when leaving the End"
    );
    healthy(&c);
}

/// VANILLA: `BaseFireBlock.onPlace` / `isPortal`: `inPortalDimension` is
///   false in the End, so flint and steel only places fire.
/// EXPECT: in the End, flint and steel on the floor of a valid 2 x 3
///   obsidian frame (axis z, interior (101, 49..51, 0..1)) leaves plain
///   fire at (101, 49, 0) and no portal block.
/// DETECTS: nether portals lit outside the overworld and the Nether.
async fn no_portal_in_end(r: &mut Rig) {
    const D: Option<&str> = Some(END);
    let c = r.join(E).await;
    r.admin(
        &c,
        &format!("execute in {END} run forceload add 96 -4 104 4"),
        "force loaded",
        "commands.forceload.added",
    )
    .await;
    r.fill(&c, D, [96, 48, -4], [104, 48, 4], "obsidian", &[])
        .await;
    r.fill(&c, D, [96, 49, -4], [104, 54, 4], "air", &[]).await;
    frame(r, &c, D, [101, 49, 0], Axis::Z, 2, 3, true).await;
    let m = c.mark();
    r.admin(
        &c,
        &format!("execute in {END} run tp {E} 99.5 49 0.5"),
        "Teleported ",
        "commands.teleport.success",
    )
    .await;
    arrive(r, &c, m, END, [101, 48, 0], 200).await;
    flint(r, &c, E, [101, 48, 0], 1).await;
    let fire = vanilla::default_state("fire");
    r.wait(&c, 5, "fire placed", move |st| {
        st.block([101, 49, 0]) == Some(fire)
    })
    .await;
    let portal = portal_state(Axis::Z);
    let st = c.st();
    let lit: Vec<[i32; 3]> = interior([101, 49, 0], Axis::Z, 2, 3)
        .into_iter()
        .filter(|p| st.block(*p) == Some(portal))
        .collect();
    assert!(lit.is_empty(), "portal blocks in the End at {lit:?}");
    drop(st);
    healthy(&c);
}

async fn second_exit_same_session(r: &mut Rig) {
    second_exit(r, false).await;
}
async fn second_exit_after_rejoin(r: &mut Rig) {
    second_exit(r, true).await;
}

dual! {
    end_portal_entry_builds_platform_and_faces_west / stock_end_portal_entry_builds_platform_and_faces_west => enter_end();
    command_teleport_to_end_builds_no_platform / stock_command_teleport_to_end_builds_no_platform => command_tp_no_platform();
    first_end_exit_shows_credits_then_respawns_keep_1 / stock_first_end_exit_shows_credits_then_respawns_keep_1 => first_exit_credits();
    second_end_exit_skips_credits / stock_second_end_exit_skips_credits => second_exit_same_session();
    seen_credits_persists_across_rejoin / stock_seen_credits_persists_across_rejoin => second_exit_after_rejoin();
    nether_portal_does_not_light_in_the_end / stock_nether_portal_does_not_light_in_the_end => no_portal_in_end();
}
