//! Nether portal travel: player portal delay, portal cooldown, coordinate
//! scaling, exit-portal search and creation, the dimension-change packet
//! sequence, `/execute in` scaling, the `allow_entering_nether_using_portals`
//! rule and items following through a portal. SmolMC has no other
//! dimension, so its side fails at the first fixture or operator gate
//! (MISSING); the stock witnesses prove the expectations. Awaiting
//! independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - Entry: `NetherPortalBlock.entityInside` → `Entity.setAsInsidePortal`
//!   (on cooldown: `setPortalCooldown()` again, else a `PortalProcessor`).
//!   Players detect it in `LivingEntity.aiStep` → `applyEffectsFromBlocks`
//!   (after `baseTick`), every player tick.
//! - `Entity.handlePortal` (from `baseTick`, before `aiStep`):
//!   `processPortalCooldown`, then `PortalProcessor
//!   .processPortalTeleportation`: `portalTime++ >= getPortalTransitionTime`.
//!   `NetherPortalBlock.getPortalTransitionTime`: players
//!   `players_nether_portal_creative_delay` (default 0) when
//!   `abilities.invulnerable`, else `players_nether_portal_default_delay`
//!   (default 80); other entities 0. So a player teleports in the
//!   `delay + 2`-th player tick counted from the tick that detects the
//!   entry. On success: `setPortalCooldown()` (`Player
//!   .getDimensionChangingDelay` = 10; other entities 300), then
//!   `getPortalDestination`, `teleportToPortalDestination`
//!   (`ServerLevel.isAllowedToEnterPortal`: the Nether needs
//!   `allow_entering_nether_using_portals`).
//! - `NetherPortalBlock.getPortalDestination`: approximate exit =
//!   border-clamped (x * scale, y, z * scale), scale =
//!   `DimensionType.getTeleportationScale` = old/new `coordinate_scale`
//!   (overworld 1, nether 8). `PortalForcer.findClosestPortalPosition`:
//!   nether-portal POIs in the square of radius 16 (to the Nether) or 128
//!   (to the overworld) in x/z (`PoiManager.getInSquare`), closest by
//!   `distSqr`, then lowest y. None: `PortalForcer.createPortal` (spiral
//!   radius 16; the closest column whose 4 x 5 x 3 box fits; frame of
//!   obsidian around a 2 x 3 portal along the source axis).
//! - `createDimensionTransition`: the entity keeps its relative position
//!   in the portal (`PortalShape.getRelativePosition`): right = clamp((pos
//!   - (min + w/2)) / (W - w)), up = clamp((y - min) / (H - h)), forward =
//!   pos - (min + 0.5); exit = min + (w/2 + (W - w) * right, (H - h) * up,
//!   0.5 + forward); rotation 0 (same axis) relative; relatives DELTA ∪
//!   ROTATION; `PLAY_PORTAL_SOUND` (`LevelEvent 1032` at the origin, to the
//!   player) then `PLACE_PORTAL_TICKET`.
//! - `ServerPlayer.teleport` (other level): Respawn(`createCommonSpawnInfo`,
//!   `dataToKeep` 3), ChangeDifficulty, `sendPlayerPermissionLevel`
//!   (EntityEvent, Commands), PlayerPosition, PlayerAbilities,
//!   `sendLevelInfo` (InitializeBorder, SetTime, SetDefaultSpawnPosition,
//!   GameEvent 13, ticking state), `sendAllPlayerInfo` (inventory content,
//!   SetHeldSlot), `sendActivePlayerEffects`, the post-teleport transition,
//!   then `lastSentExp`/`lastSentHealth`/`lastSentFood` reset so the next
//!   tick resends Experience and Health.
//! - `CommandSourceStack.withLevel` (`execute in`): scales the source
//!   position by the same teleportation scale; `TeleportCommand
//!   .getRelatives` drops position relatives across levels.
//!
//! Layout: overworld portal interior (24..25, 64..66, 16), axis x, frame
//! bottom row replacing the grass at y = 63 (inside SmolMC's 64 x 64
//! generated area); the player starts at (24.5, 64, 14.5). Nether working
//! area: `nether_area` (obsidian floor y = 63, air 64..72, x -2..30,
//! z -4..8). Entering at (24.5, 64, 16.5) gives the approximate exit
//! (3, 64, 2) (24.5 / 8 = 3.0625, 16.5 / 8 = 2.0625).
use super::edge_dims_support::*;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const T: &str = "DimsT";
const NETHER: &str = "minecraft:the_nether";
const N: Option<&str> = Some(NETHER);
const OW_INNER: [i32; 3] = [24, 64, 16];
const START: [f64; 3] = [24.5, 64.0, 14.5];
const INSIDE: [f64; 3] = [24.5, 64.0, 16.5];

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

/// Joins `T`, builds and lights the overworld portal, prepares the Nether
/// area, optionally lights a Nether portal with interior bottom-left
/// `nether_portal_at`, and places the player at `START` in `mode`.
async fn setup(r: &Rig, mode: &str, nether_portal_at: Option<[i32; 3]>) -> Client {
    let c = r.join(T).await;
    lit_portal(r, &c, None, OW_INNER, Axis::X, Some(&c)).await;
    nether_area(r, &c).await;
    if let Some(p) = nether_portal_at {
        lit_portal(r, &c, N, p, Axis::X, None).await;
    }
    if mode != "survival" {
        r.game_mode(&c, T, mode).await;
    }
    r.place(&c, T, START, Some((0.0, 0.0))).await;
    r.b().tick(1).await;
    c
}

/// One move packet (+ tick end) without advancing ticks.
fn walk(c: &Client, pos: [f64; 3]) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, true), out::client_tick_end()]);
}

/// Walks into the portal and waits for the Respawn into `dim`, the arrival
/// teleport and the chunk at `probe`. Returns the events since the move.
async fn enter(r: &Rig, c: &Client, to: [f64; 3], dim: &str, probe: [i32; 3]) -> Vec<Event> {
    let m = c.mark();
    walk(c, to);
    r.b().quiet().await;
    arrive(r, c, m, dim, probe, 200).await;
    r.b().tick(2).await;
    c.events_since(m)
}

/// The PlayerPosition that follows the (first) Respawn in `ev`.
fn arrival(ev: &[Event]) -> ([f64; 3], f32, f32, i32) {
    let after = from_first(ev, vanilla::play_cb::RESPAWN);
    positions(&after)
        .first()
        .copied()
        .unwrap_or_else(|| panic!("no PlayerPosition after the Respawn:\n{}", fmt_events(ev)))
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= 1e-9)
}

/// Bits of `Relative.union(DELTA, ROTATION)`: Y_ROT 3, X_ROT 4, DELTA_X 5,
/// DELTA_Y 6, DELTA_Z 7, ROTATE_DELTA 8.
const PORTAL_RELATIVES: i32 = (1 << 3) | (1 << 4) | (1 << 5) | (1 << 6) | (1 << 7) | (1 << 8);

/// VANILLA: module docs (`PortalProcessor`, creative delay 0 vs default
///   delay 80, `abilities.invulnerable` selects the rule).
/// EXPECT: with the exact player-tick driver, after the move into the
///   portal no Respawn arrives during the first `delay + 1` player ticks
///   and the Respawn into the Nether arrives in tick `delay + 2`.
/// WHY: tick 1 detects the entry (`aiStep`), each later `handlePortal`
///   compares `portalTime++` (0, 1, ...) with the delay.
/// DETECTS: off-by-one portal delays, the survival delay applied to
///   creative players (or the reverse), delays counted in wall time.
async fn delay(r: &mut Rig, mode: &str, delay: u64) {
    let c = setup(r, mode, None).await;
    begin_exact(r).await;
    let m = c.mark();
    c.st().position = Some(INSIDE);
    send_exact(
        r,
        &c,
        vec![out::move_pos(INSIDE, true), out::client_tick_end()],
    )
    .await;
    ticks_exact(r, delay + 1).await;
    settle_exact(r).await;
    let early = respawns(&c.events_since(m));
    ticks_exact(r, 1).await;
    settle_exact(r).await;
    let ev = c.events_since(m);
    end_exact(r).await;
    assert!(
        early.is_empty(),
        "Respawn before player tick {} ({mode}): {early:?}",
        delay + 2
    );
    let rs = respawns(&ev);
    assert_eq!(
        rs.iter()
            .map(|x| x.0.dimension.as_str())
            .collect::<Vec<_>>(),
        vec![NETHER],
        "Respawn into the Nether in player tick {} ({mode}):\n{}",
        delay + 2,
        fmt_events(&ev)
    );
    healthy(&c);
}
async fn creative_delay(r: &mut Rig) {
    delay(r, "creative", 0).await;
}
async fn survival_delay(r: &mut Rig) {
    delay(r, "survival", 80).await;
}

/// VANILLA: module docs (`ServerPlayer.teleport` packet sequence;
///   `createCommonSpawnInfo` for the Nether: `isFlat` is the server-wide
///   `isFlatWorld` (true here), sea level from `noise_settings/nether.json`
///   = 32, portal cooldown 10 set just before the teleport; previous game
///   mode survival).
/// EXPECT: the Respawn is (the_nether, game type 1, previous 0, flat true,
///   portal cooldown 10, sea level 32, keep 3); after it the first
///   occurrences come in this order: ChangeDifficulty, EntityEvent
///   (permission), Commands, PlayerPosition, PlayerAbilities,
///   InitializeBorder, SetTime, SetDefaultSpawnPosition, GameEvent 13,
///   ContainerSetContent (window 0, holding the 3 diamonds), SetHeldSlot,
///   UpdateMobEffect (speed, amplifier 1), LevelEvent 1032 at (0, 0, 0)
///   with data 0, not global; within 5 ticks Experience (level 5) and
///   SetHealth (20) are resent.
/// DETECTS: missing resyncs after a dimension change (empty inventory,
///   lost effects, stale XP bar), wrong keep flags, a missing travel sound.
async fn sequence(r: &mut Rig) {
    let c = setup(r, "creative", None).await;
    r.b().set_hotbar0(&c, T, Some(("diamond", 3))).await;
    r.admin(
        &c,
        &format!("effect give {T} minecraft:speed 120 1"),
        "Applied effect",
        "commands.effect.give.success.single",
    )
    .await;
    r.admin(
        &c,
        &format!("xp set {T} 5 levels"),
        "Set ",
        "commands.experience.set.levels.success.single",
    )
    .await;
    let ev = enter(r, &c, INSIDE, NETHER, [3, 63, 2]).await;
    let rs = respawns(&ev);
    let (info, keep, _) = rs.first().cloned().expect("Respawn");
    assert_eq!(
        (
            info.dimension.as_str(),
            info.game_type,
            info.previous,
            info.flat,
            info.portal_cooldown,
            info.sea_level,
            keep
        ),
        (NETHER, 1, Some(0), true, 10, 32, 3),
        "Respawn fields"
    );
    let after = from_first(&ev, vanilla::play_cb::RESPAWN);
    let speed = vanilla::mob_effect("speed");
    let diamond = |e: &Event| match &e.pkt {
        Cb::ContainerContent {
            window: 0, items, ..
        } => items
            .get(36)
            .is_some_and(|s| (s.name(), s.count) == ("diamond", 3)),
        _ => false,
    };
    type Probe<'a> = (&'a str, Box<dyn Fn(&Event) -> bool>);
    let probes: Vec<Probe> = vec![
        (
            "ChangeDifficulty",
            Box::new(|e| e.id == vanilla::play_cb::CHANGE_DIFFICULTY),
        ),
        (
            "EntityEvent permission",
            Box::new(|e| matches!(e.pkt, Cb::EntityEvent { event: 24..=28, .. })),
        ),
        ("Commands", Box::new(|e| e.id == vanilla::play_cb::COMMANDS)),
        (
            "PlayerPosition",
            Box::new(|e| e.id == vanilla::play_cb::PLAYER_POSITION),
        ),
        (
            "PlayerAbilities",
            Box::new(|e| e.id == vanilla::play_cb::PLAYER_ABILITIES),
        ),
        (
            "InitializeBorder",
            Box::new(|e| e.id == vanilla::play_cb::INITIALIZE_BORDER),
        ),
        ("SetTime", Box::new(|e| e.id == vanilla::play_cb::SET_TIME)),
        (
            "SetDefaultSpawnPosition",
            Box::new(|e| e.id == vanilla::play_cb::SET_DEFAULT_SPAWN_POSITION),
        ),
        (
            "GameEvent 13",
            Box::new(|e| matches!(e.pkt, Cb::GameEvent { event: 13, .. })),
        ),
        ("ContainerSetContent(0) with diamonds", Box::new(diamond)),
        (
            "SetHeldSlot",
            Box::new(|e| e.id == vanilla::play_cb::SET_HELD_SLOT),
        ),
        (
            "UpdateMobEffect speed 1",
            Box::new(
                move |e| matches!(e.pkt, Cb::UpdateMobEffect { effect, amplifier: 1, .. } if effect == speed),
            ),
        ),
        (
            "LevelEvent 1032",
            Box::new(|e| {
                matches!(
                    e.pkt,
                    Cb::LevelEvent {
                        kind: 1032,
                        pos: [0, 0, 0],
                        data: 0,
                        global: false
                    }
                )
            }),
        ),
    ];
    let mut last = 0;
    for (name, p) in &probes {
        let at = after
            .iter()
            .position(|e| p(e))
            .unwrap_or_else(|| panic!("{name} missing after the Respawn:\n{}", fmt_events(&after)));
        assert!(
            at >= last,
            "{name} (index {at}) arrived before the previous probe (index {last}):\n{}",
            fmt_events(&after)
        );
        last = at;
    }
    assert!(
        after
            .iter()
            .any(|e| matches!(e.pkt, Cb::Experience { level: 5, .. })),
        "Experience (level 5) resent after the dimension change:\n{}",
        fmt_events(&after)
    );
    assert!(
        healths(&after).iter().any(|h| h.0 == 20.0),
        "SetHealth resent after the dimension change:\n{}",
        fmt_events(&after)
    );
    healthy(&c);
}

/// VANILLA: module docs (scale 1/8, search square radius 16 to the
///   Nether, relative position kept: the entry at (24.5, 64, 16.5) in the
///   portal with min corner (24, 64, 16) is right = 0.2 / 1.4, up 0,
///   forward 0).
/// EXPECT: with a lit Nether portal whose interior bottom-left is
///   `exit`, the arrival PlayerPosition is exit + (0.5, 0, 0.5) (to 1e-9:
///   0.3 + 1.4 * (0.2 / 1.4) in doubles), yaw and pitch 0 with exactly the
///   relative flags DELTA ∪ ROTATION (no position bits). `exit` x = 3 is
///   the scaled position, x = 19 is 16 blocks away (still inside the
///   square).
/// DETECTS: unscaled coordinates, a search square smaller than 16, the
///   relative portal offset lost, absolute rotation after a portal.
async fn found_exit(r: &mut Rig, exit: [i32; 3]) {
    let c = setup(r, "creative", Some(exit)).await;
    let ev = enter(r, &c, INSIDE, NETHER, [exit[0], 63, exit[2]]).await;
    let (pos, yaw, pitch, rel) = arrival(&ev);
    let want = [
        f64::from(exit[0]) + 0.5,
        f64::from(exit[1]),
        f64::from(exit[2]) + 0.5,
    ];
    assert!(
        close(pos, want) && (yaw, pitch, rel) == (0.0, 0.0, PORTAL_RELATIVES),
        "arrival {:?} (want {want:?}, yaw 0, pitch 0, relatives {PORTAL_RELATIVES}):\n{}",
        (pos, yaw, pitch, rel),
        fmt_events(&ev)
    );
    healthy(&c);
}
async fn exit_at_scaled(r: &mut Rig) {
    found_exit(r, [3, 64, 2]).await;
}
async fn exit_16_away(r: &mut Rig) {
    found_exit(r, [19, 64, 2]).await;
}

/// VANILLA: module docs (`createPortal`: the origin column (3, 2) with
///   bottom y = 64 hosts a full frame at distance 0, so it wins; frame
///   x 2..5, y 63..67 with portal blocks (3..4, 64..66, 2) on the source
///   axis x).
/// EXPECT: with no Nether portal (or one whose nearest block is 17 blocks
///   away in x, outside the square), the player arrives at (3.5, 64.0,
///   2.5) in a new portal: (3..4, 64..66, 2) are `nether_portal[axis=x]`,
///   (2|5, 64..66, 2) and (2..5, 67, 2) obsidian.
/// DETECTS: no exit portal created, created on the wrong axis or away from
///   the scaled position, a search square larger than 16.
async fn created_exit(r: &mut Rig, decoy: Option<[i32; 3]>) {
    let c = setup(r, "creative", decoy).await;
    let ev = enter(r, &c, INSIDE, NETHER, [3, 63, 2]).await;
    let (pos, ..) = arrival(&ev);
    assert!(
        close(pos, [3.5, 64.0, 2.5]),
        "arrival {pos:?} (want the new portal at (3.5, 64, 2.5)):\n{}",
        fmt_events(&ev)
    );
    let portal = portal_state(Axis::X);
    let obsidian = vanilla::default_state("obsidian");
    let st = c.st();
    for y in 64..=66 {
        for x in [3, 4] {
            assert_eq!(
                st.block([x, y, 2]),
                Some(portal),
                "portal block ({x}, {y}, 2)"
            );
        }
        for x in [2, 5] {
            assert_eq!(st.block([x, y, 2]), Some(obsidian), "frame ({x}, {y}, 2)");
        }
    }
    for x in 2..=5 {
        assert_eq!(
            st.block([x, 67, 2]),
            Some(obsidian),
            "frame top ({x}, 67, 2)"
        );
    }
    drop(st);
    healthy(&c);
}
async fn no_exit(r: &mut Rig) {
    created_exit(r, None).await;
}
async fn exit_17_away(r: &mut Rig) {
    created_exit(r, Some([20, 64, 2])).await;
}

/// VANILLA: module docs (`setAsInsidePortal` on cooldown re-arms the
///   10-tick cooldown, so standing in the arrival portal never teleports
///   back; after leaving, the cooldown runs out; the way back scales by 8
///   (approximate (28, 64, 20)) and searches radius 128, finding the
///   original portal; relative position (3.5, 64, 2.5) in (3, 64, 2) maps
///   to (24.5, 64, 16.5)).
/// EXPECT: 60 ticks standing in the Nether portal bring no second
///   Respawn; stepping out to (3.5, 64, 4.5) for 20 ticks and back in
///   brings a Respawn into the overworld and the arrival (24.5, 64.0,
///   16.5).
/// DETECTS: bouncing between dimensions, a cooldown that ignores the
///   player standing in the portal, a return trip that builds a new portal.
async fn round_trip(r: &mut Rig) {
    let c = setup(r, "creative", Some([3, 64, 2])).await;
    enter(r, &c, INSIDE, NETHER, [3, 63, 2]).await;
    let m = c.mark();
    r.b().tick_bulk(60).await;
    let stay = respawns(&c.events_since(m));
    assert!(
        stay.is_empty(),
        "teleported back while standing in the portal: {stay:?}"
    );
    walk(&c, [3.5, 64.0, 4.5]);
    r.b().quiet().await;
    r.b().tick_bulk(20).await;
    let ev = enter(r, &c, [3.5, 64.0, 2.5], "minecraft:overworld", [24, 63, 16]).await;
    let (pos, ..) = arrival(&ev);
    assert!(
        close(pos, [24.5, 64.0, 16.5]),
        "return arrival {pos:?} (want the original portal at (24.5, 64, 16.5)):\n{}",
        fmt_events(&ev)
    );
    healthy(&c);
}

/// VANILLA: module docs (`CommandSourceStack.withLevel`: (16.5, 64, 8.5)
///   * 1/8; `TeleportCommand.getRelatives` across levels: no position
///   bits; `teleportTo` uses `TeleportTransition.DO_NOTHING`, no portal
///   sound; the portal cooldown is untouched (0)).
/// EXPECT: `/execute as DimsT at @s in minecraft:the_nether run tp @s ~ ~
///   ~` from (16.5, 64, 8.5) gives a Respawn (the_nether, portal cooldown 0,
///   keep 3) and an arrival at exactly (2.0625, 64.0, 1.0625) with the X, Y
///   and Z position bits clear; no LevelEvent 1032.
/// DETECTS: `execute in` without coordinate scaling, relative positions
///   applied across levels, portal effects on a command teleport.
async fn execute_in_scaling(r: &mut Rig) {
    let c = r.join(T).await;
    nether_area(r, &c).await;
    r.place(&c, T, [16.5, 64.0, 8.5], None).await;
    let m = c.mark();
    r.admin(
        &c,
        &format!("execute as {T} at @s in {NETHER} run tp @s ~ ~ ~"),
        "Teleported ",
        "commands.teleport.success",
    )
    .await;
    arrive(r, &c, m, NETHER, [2, 63, 1], 100).await;
    r.b().tick(2).await;
    let ev = c.events_since(m);
    let (info, keep, _) = respawns(&ev).first().cloned().expect("Respawn");
    assert_eq!(
        (info.portal_cooldown, keep),
        (0, 3),
        "Respawn portal cooldown / keep"
    );
    let (pos, _, _, rel) = arrival(&ev);
    assert!(
        pos == [2.0625, 64.0, 1.0625] && rel & 7 == 0,
        "arrival {pos:?} relatives {rel}:\n{}",
        fmt_events(&ev)
    );
    assert!(
        !level_events(&ev).iter().any(|l| l.0 == 1032),
        "no portal travel sound after a command teleport"
    );
    healthy(&c);
}

/// VANILLA: module docs (`isAllowedToEnterPortal`: false blocks the
///   teleport after `handlePortal` already set the cooldown; standing on
///   keeps re-arming it, so re-enabling the rule while still inside does
///   not teleport until the player leaves for the cooldown and re-enters).
/// EXPECT: rule false: 40 ticks in the portal, no Respawn; rule true and
///   20 more ticks inside: still none; out for 20 ticks and back in: a
///   Respawn into the Nether.
/// DETECTS: the rule ignored, the rule checked before the cooldown (a
///   teleport right after re-enabling), a portal that stays blocked.
async fn nether_rule(r: &mut Rig) {
    let c = setup(r, "creative", None).await;
    r.gamerule(&c, "allow_entering_nether_using_portals", "false")
        .await;
    let m = c.mark();
    walk(&c, INSIDE);
    r.b().quiet().await;
    r.b().tick_bulk(40).await;
    assert!(
        respawns(&c.events_since(m)).is_empty(),
        "teleported with the rule false"
    );
    r.gamerule(&c, "allow_entering_nether_using_portals", "true")
        .await;
    r.b().tick_bulk(20).await;
    assert!(
        respawns(&c.events_since(m)).is_empty(),
        "teleported while the re-armed cooldown should hold"
    );
    walk(&c, START);
    r.b().quiet().await;
    r.b().tick_bulk(20).await;
    enter(r, &c, INSIDE, NETHER, [3, 63, 2]).await;
    healthy(&c);
}

/// VANILLA: module docs (items: transition time 0; `Entity.teleport` →
///   `teleportCrossDimension` re-adds the entity in the Nether, found exit
///   portal; `ItemEntity.tick` → `applyEffectsFromBlocks`).
/// EXPECT: an item summoned in the overworld portal (chunk force-loaded)
///   is added for a player standing in the Nether at (3.5, 64, 6.5), as an
///   `item` entity inside the exit portal's box (x 3..5, y 64..67, z 2..3)
///   within 100 stepped ticks.
/// DETECTS: items not following portals, items arriving away from the exit
///   portal.
async fn item_follows(r: &mut Rig) {
    let c = setup(r, "creative", Some([3, 64, 2])).await;
    r.admin(
        &c,
        "forceload add 24 16",
        "force loaded",
        "commands.forceload.added",
    )
    .await;
    let m = c.mark();
    r.admin(
        &c,
        &format!("execute in {NETHER} run tp {T} 3.5 64 6.5"),
        "Teleported ",
        "commands.teleport.success",
    )
    .await;
    arrive(r, &c, m, NETHER, [3, 63, 2], 100).await;
    let m = c.mark();
    r.admin(
        &c,
        "summon minecraft:item 24.5 64 16.5 {Item:{id:\"minecraft:diamond\",count:1}}",
        "Summoned new",
        "commands.summon.success",
    )
    .await;
    let item = vanilla::entity_type("item");
    r.wait(&c, 100, "item added in the Nether", move |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == item))
    })
    .await;
    let ev = c.events_since(m);
    let pos = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { kind, pos, .. } if kind == item => Some(pos),
            _ => None,
        })
        .unwrap();
    assert!(
        (3.0..=5.0).contains(&pos[0])
            && (64.0..=67.0).contains(&pos[1])
            && (2.0..=3.0).contains(&pos[2]),
        "item arrived at {pos:?}, outside the exit portal"
    );
    healthy(&c);
}

dual! {
    creative_player_portal_delay_is_zero_ticks / stock_creative_player_portal_delay_is_zero_ticks => creative_delay();
    survival_player_portal_delay_is_80_ticks / stock_survival_player_portal_delay_is_80_ticks => survival_delay();
    portal_travel_respawn_fields_and_resync_sequence / stock_portal_travel_respawn_fields_and_resync_sequence => sequence();
    portal_travel_scales_to_existing_exit_portal / stock_portal_travel_scales_to_existing_exit_portal => exit_at_scaled();
    portal_search_finds_exit_16_blocks_away / stock_portal_search_finds_exit_16_blocks_away => exit_16_away();
    portal_travel_creates_exit_portal_at_scaled_position / stock_portal_travel_creates_exit_portal_at_scaled_position => no_exit();
    portal_search_ignores_exit_17_blocks_away / stock_portal_search_ignores_exit_17_blocks_away => exit_17_away();
    portal_cooldown_holds_in_exit_then_round_trip_returns / stock_portal_cooldown_holds_in_exit_then_round_trip_returns => round_trip();
    execute_in_nether_scales_command_position / stock_execute_in_nether_scales_command_position => execute_in_scaling();
    disallowed_nether_portal_entry_rearms_cooldown / stock_disallowed_nether_portal_entry_rearms_cooldown => nether_rule();
    items_follow_through_nether_portal / stock_items_follow_through_nether_portal => item_follows();
}
