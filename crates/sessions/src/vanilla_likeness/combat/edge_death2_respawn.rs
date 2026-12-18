//! Respawn points: beds (stand-up position and yaw, missing and obstructed
//! beds), `/spawnpoint` (forced, angle wrap and pitch clamp, obstruction),
//! respawn anchors (overworld explosion message, charge use, forced
//! spawnpoints, depleted anchors), and hardcore respawn.
//! Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/players/PlayerList.java` `respawn`: `findRespawnPositionAnd
//!   UseSpawnBlock(true)`; if `missingRespawnBlock` the new player does NOT
//!   copy the respawn config and `ClientboundGameEventPacket(
//!   NO_RESPAWN_BLOCK_AVAILABLE = 0, 0.0F)` is sent BEFORE the Respawn
//!   packet; then Respawn, teleport (PlayerPosition with `snapTo`'s yaw and
//!   pitch), ...; finally, if the (copied) respawn block is a respawn
//!   anchor, `ClientboundSoundPacket(RESPAWN_ANCHOR_DEPLETE, BLOCKS, block
//!   x, y, z, 1, 1)`.
//! - `server/level/ServerPlayer.java` `findRespawnAndUseSpawnBlock`:
//!   anchor with (forced or CHARGE > 0) and `RespawnAnchorBlock.canSetSpawn`
//!   → `RespawnAnchorBlock.findStandUpPosition`, charge - 1 only when NOT
//!   forced; a bed whose `BedRule.canSetSpawn` → `AbstractBedBlock
//!   .findStandUpPosition(type, level, pos, FACING, respawnData.yaw)`; both
//!   with `RespawnPosAngle.of(pos, block, 0)` (`calculateLookAtYaw`, pitch
//!   0). Otherwise: not forced → empty (missing); forced → (x + 0.5, y +
//!   0.1, z + 0.5) with the respawn data yaw/pitch if both the block and the
//!   one above are `isPossibleToRespawnInThis`, else empty.
//!   `findRespawnPositionAndUseSpawnBlock`: empty → `TeleportTransition
//!   .missingRespawnBlock` (world spawn, missing flag).
//!   `startSleepInBed`: in range and not obstructed → `setRespawnPosition(
//!   RespawnData(dim, pos, getYRot(), getXRot()), forced false, message
//!   true)` → system message `block.minecraft.set_spawn` before the sleep
//!   check (daytime still sets the spawn).
//! - `world/level/block/AbstractBedBlock.java` `useWithoutItem`,
//!   `findStandUpPosition` (side = `forward.getClockWise()`, flipped when it
//!   `isFacingAngle(yaw)`; offsets `bedSurroundStandUpOffsets` then
//!   `bedAboveStandUpOffsets`, safe pass then unsafe pass), and
//!   `world/entity/vehicle/DismountHelper.java` `findSafeDismountLocation`
//!   (floor from the block's or the block below's collision, the player box
//!   must be collision free).
//! - `world/level/block/RespawnAnchorBlock.java`: `useWithoutItem` with
//!   CHARGE > 0: `!canSetSpawn` (overworld: `RESPAWN_ANCHOR_WORKS` false) →
//!   `explode` with `damageSources().badRespawnPointExplosion`; else set a
//!   non-forced spawn (yaw/pitch 0) with `block.minecraft.set_spawn`.
//!   `RESPAWN_HORIZONTAL_OFFSETS` start with (0, 0, -1).
//! - `world/damagesource/CombatTracker.java` `getDeathMessage`:
//!   INTENTIONAL_GAME_DESIGN → `death.attack.<msgId>.message` (victim,
//!   `wrapInSquareBrackets(translatable(<...>.link))` styled with
//!   `ClickEvent.OpenUrl(CommonLinks.INTENTIONAL_GAME_DESIGN_BUG)` =
//!   https://bugs.mojang.com/browse/MCPE-28723 and `HoverEvent.ShowText(
//!   literal "MCPE-28723")`); `data/minecraft/damage_type/
//!   bad_respawn_point.json` msgId `badRespawnPoint`.
//! - `server/commands/SetSpawnCommand.java`: forced config, yaw =
//!   `Mth.wrapDegrees(rotation.y)`, pitch = `clamp(rotation.x, -90, 90)`.
//! - `server/network/ServerGamePacketListenerImpl.java` `handleClientCommand`
//!   PERFORM_RESPAWN: after `respawn`, `if (server.isHardcore())
//!   player.setGameMode(SPECTATOR)` → GameEvent(CHANGE_GAME_MODE 3, 3.0),
//!   abilities (spectator: invulnerable, flying, may fly = flags 7).

use super::edge_death_common::*;
use super::edge_death2_support::*;
use super::pvp_layers::hit;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const BED_STAND: [f64; 3] = [20.5, 64.0, 0.5];
const BED_HEAD: [i32; 3] = [22, 64, 0];
const BED_FOOT: [i32; 3] = [22, 64, 1];

fn chat(ev: &[Event], overlay_wanted: bool) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat { text, overlay } if *overlay == overlay_wanted => Some(text.plain()),
            _ => None,
        })
        .collect()
}

/// D walks to `BED_STAND` facing -x (yaw 90), a white bed FACING north
/// (head `BED_HEAD`, foot `BED_FOOT`) is placed, the time is set to day,
/// and D uses the bed head with an empty hand.
async fn bed_spawn(b: &Backend) -> (Client, Client) {
    let (a, d) = duelists(b, &[], &[]).await;
    b.time_set(1000).await;
    relocate(b, &d, DEFENDER, BED_STAND, YAW_NEG_X).await;
    b.set_block(
        BED_FOOT,
        "white_bed",
        &[("facing", "north"), ("part", "foot")],
    )
    .await;
    b.set_block(
        BED_HEAD,
        "white_bed",
        &[("facing", "north"), ("part", "head")],
    )
    .await;
    b.tick_bulk(2).await;
    let m = d.mark();
    d.send(out::use_item_on(
        0,
        BED_HEAD,
        1,
        [0.5, 0.5625, 0.5],
        false,
        1,
    ));
    b.quiet().await;
    b.tick_bulk(2).await;
    let ev = d.events_since(m);
    assert!(
        chat(&ev, false).contains(&"block.minecraft.set_spawn".to_owned()),
        "PRECONDITION daytime bed use sets the spawn:\n{}",
        quiet(&ev)
    );
    (a, d)
}

/// Asserts the world-spawn fallback of a missing respawn block: exactly one
/// NO_RESPAWN_BLOCK_AVAILABLE before the Respawn, a position within the
/// respawn radius (0 on stock, vanilla default 10) of the
/// SetDefaultSpawnPosition sent by the respawn, and the overworld.
fn assert_missing_block_fallback(ev: &[Event], login_dim: &str, what: &str) {
    let v = respawn_view(ev);
    assert_eq!(
        v.notices.len(),
        1,
        "{what}: one GameEvent(NO_RESPAWN_BLOCK_AVAILABLE):\n{}",
        quiet(ev)
    );
    assert!(
        v.notices[0] < v.respawn.0,
        "{what}: the notice precedes the Respawn packet:\n{}",
        quiet(ev)
    );
    assert_eq!(
        v.respawn.1.dimension, login_dim,
        "{what}: fallback dimension"
    );
    let (_, spawn, _, _) = last_default_spawn(ev)
        .unwrap_or_else(|| panic!("{what}: SetDefaultSpawnPosition:\n{}", quiet(ev)));
    let (p, _, _) = v.tp;
    assert_eq!(p[1], 64.0, "{what}: flat surface");
    let (dx, dz) = (
        (p[0] - 0.5) as i32 - spawn[0],
        (p[2] - 0.5) as i32 - spawn[2],
    );
    assert!(
        dx.abs() <= 10 && dz.abs() <= 10,
        "{what}: fallback {p:?} not at the world spawn {spawn:?}"
    );
}

fn login_dimension(c: &Client) -> String {
    let st = c.st();
    let e = st
        .events
        .iter()
        .find(|e| e.id == vanilla::play_cb::LOGIN)
        .expect("Login packet");
    login_spawn_info(&e.raw).dimension
}

/// VANILLA: bed FACING north at head (22, 64, 0), respawn data yaw 90 (D's
///   yaw at use): right = east; east `isFacingAngle(90)` is false (90
///   faces -x) → side = east. First surround offset {side} → block (23, 64,
///   0): air over grass → `findSafeDismountLocation` = (23.5, 64.0, 0.5).
///   Yaw = `calculateLookAtYaw` toward (22.5, 64, 0.5), pitch 0. No notice.
/// EXPECT: PlayerPosition (23.5, 64.0, 0.5), that exact float yaw, pitch
///   0.0, no GameEvent 0.
/// DETECTS: respawning on/at the bed block, at world spawn, a stand-up side
///   that ignores the stored yaw, a yaw not facing the bed.
async fn bed_respawn_stand_up(b: &Backend) {
    let (a, d) = bed_spawn(b).await;
    die_by_fall(b, &a, &d).await;
    let ev = respawn(b, &d).await;
    let v = respawn_view(&ev);
    let side = if is_facing_angle((1, 0), YAW_NEG_X) {
        -1
    } else {
        1
    };
    let block = [BED_HEAD[0] + side, 64, BED_HEAD[2]];
    let want = [f64::from(block[0]) + 0.5, 64.0, f64::from(block[2]) + 0.5];
    assert_eq!(
        v.notices,
        Vec::<usize>::new(),
        "no missing-block notice:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        v.tp,
        (want, look_at_yaw(want, BED_HEAD), 0.0),
        "bed stand-up position and rotation:\n{}",
        quiet(&ev)
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: the bed is gone at respawn: not an anchor, not a bed, not
///   forced → missing → GameEvent(0, 0.0) BEFORE Respawn, world spawn.
/// EXPECT: one notice before the Respawn; overworld; position at the world
///   spawn (within the respawn radius), not at the bed 23 blocks away.
/// DETECTS: no notice, notice after Respawn, respawning at the old bed.
async fn missing_bed(b: &Backend) {
    let (a, d) = bed_spawn(b).await;
    b.set_block(BED_HEAD, "air", &[]).await;
    b.set_block(BED_FOOT, "air", &[]).await;
    b.tick_bulk(2).await;
    die_by_fall(b, &a, &d).await;
    let ev = respawn(b, &d).await;
    assert_missing_block_fallback(&ev, &login_dimension(&d), "missing bed");
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: `PlayerList.respawn` copies the respawn config only when the
///   block was found, so after a missing-bed respawn the next death has
///   no config → `createDefault`, no notice.
/// EXPECT: second respawn without GameEvent 0.
/// DETECTS: a stale bed spawn kept after the notice (notice every death).
async fn missing_bed_clears_spawn(b: &Backend) {
    let (a, d) = bed_spawn(b).await;
    b.set_block(BED_HEAD, "air", &[]).await;
    b.set_block(BED_FOOT, "air", &[]).await;
    b.tick_bulk(2).await;
    die_by_fall(b, &a, &d).await;
    let first = respawn(b, &d).await;
    assert_eq!(
        respawn_view(&first).notices.len(),
        1,
        "PRECONDITION first respawn notices the missing bed"
    );
    b.tick_bulk(5).await;
    die_by_fall(b, &a, &d).await;
    let ev = respawn(b, &d).await;
    assert_eq!(
        respawn_view(&ev).notices,
        Vec::<usize>::new(),
        "second respawn: config was cleared:\n{}",
        quiet(&ev)
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: every stand-up candidate is blocked: stone at y 64 on the ten
///   surround offsets (floor height 1.0 is not `< 1.0`) and stone at y 65
///   above both bed halves (the two "above" offsets need 64.5625..66.36
///   free) → `findStandUpPosition` empty (safe and unsafe passes) →
///   missing.
/// EXPECT: one notice before the Respawn; world-spawn fallback.
/// DETECTS: spawning inside blocks, ignoring obstruction.
async fn obstructed_bed(b: &Backend) {
    let (a, d) = bed_spawn(b).await;
    for x in 21..=23 {
        for z in -1..=2 {
            if x == 22 && (z == 0 || z == 1) {
                continue;
            }
            b.set_block([x, 64, z], "stone", &[]).await;
        }
    }
    b.set_block([22, 65, 0], "stone", &[]).await;
    b.set_block([22, 65, 1], "stone", &[]).await;
    b.tick_bulk(2).await;
    die_by_fall(b, &a, &d).await;
    let ev = respawn(b, &d).await;
    assert_missing_block_fallback(&ev, &login_dimension(&d), "obstructed bed");
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: `/spawnpoint PvpDefender 25 64 5 200 -100`: forced config, yaw
///   `wrapDegrees(200F)` = -160, pitch `clamp(-100)` = -90. At respawn air
///   at (25, 64, 5) and (25, 65, 5) → (25.5, 64 + 0.1, 5.5) with yaw -160,
///   pitch -90; no notice.
/// EXPECT: PlayerPosition exactly that.
/// DETECTS: no y + 0.1, unwrapped yaw, unclamped pitch, centring errors.
async fn spawnpoint_angle(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    admin(
        b,
        &a,
        "spawnpoint PvpDefender 25 64 5 200 -100",
        "Set spawn point to",
        "commands.spawnpoint.success.single[",
    )
    .await;
    die_by_fall(b, &a, &d).await;
    let ev = respawn(b, &d).await;
    let v = respawn_view(&ev);
    assert_eq!(
        v.notices,
        Vec::<usize>::new(),
        "no missing-block notice:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        v.tp,
        ([25.5, 64.0 + 0.1, 5.5], -160.0, -90.0),
        "forced spawnpoint position and rotation:\n{}",
        quiet(&ev)
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: forced spawnpoint whose upper block (25, 65, 5) is stone:
///   `freeTop` false → empty → missing → notice and world spawn.
/// EXPECT: one notice before the Respawn; world-spawn fallback.
/// DETECTS: checking only the feet block, spawning in a wall.
async fn spawnpoint_head_obstructed(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    admin(
        b,
        &a,
        "spawnpoint PvpDefender 25 64 5",
        "Set spawn point to",
        "commands.spawnpoint.success.single[",
    )
    .await;
    b.set_block([25, 65, 5], "stone", &[]).await;
    b.tick_bulk(2).await;
    die_by_fall(b, &a, &d).await;
    let ev = respawn(b, &d).await;
    assert_missing_block_fallback(&ev, &login_dimension(&d), "obstructed spawnpoint");
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: a charged anchor used in the overworld explodes
///   (`badRespawnPointExplosion`, no entity); the 1-HP user dies. The
///   death message is the INTENTIONAL_GAME_DESIGN form with the styled
///   link.
/// EXPECT: CombatKill text `death.attack.badRespawnPoint.message[
///   PvpDefender,chat.square_brackets[death.attack.badRespawnPoint.link]]`;
///   the bracket component carries `click_event` {action open_url, url
///   https://bugs.mojang.com/browse/MCPE-28723} and `hover_event` {action
///   show_text, value "MCPE-28723"}; A gets the same text in chat.
/// DETECTS: anchors working in the overworld, a plain explosion message,
///   a missing or wrong link.
/// LIMITS: A is moved 20 blocks away (out of the power-5 blast).
async fn anchor_overworld_explodes(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    relocate(b, &a, ATTACKER, [0.5, 64.0, 20.5], YAW_POS_Z).await;
    weaken(b, &a, &d, DEFENDER, 1.0).await;
    b.set_block([4, 64, 0], "respawn_anchor", &[("charges", "1")])
        .await;
    b.tick_bulk(2).await;
    let (am, dm) = (a.mark(), d.mark());
    d.send(out::use_item_on(
        0,
        [4, 64, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    b.quiet().await;
    b.tick_bulk(2).await;
    let dev = d.events_since(dm);
    let want = "death.attack.badRespawnPoint.message[PvpDefender,chat.square_brackets[death.attack.badRespawnPoint.link]]";
    let msg = dev
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::PlayerCombatKill { message, .. } => Some(message.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "CombatKill after the overworld anchor use:\n{}",
                quiet(&dev)
            )
        });
    assert_eq!(msg.plain(), want, "death message");
    let link = msg
        .0
        .get("with")
        .and_then(|w| nth(w, 1))
        .expect("link argument");
    let click = link.get("click_event").expect("click_event on the link");
    assert_eq!(
        (
            click.get("action").and_then(|v| v.as_str()),
            click.get("url").and_then(|v| v.as_str())
        ),
        (
            Some("open_url"),
            Some("https://bugs.mojang.com/browse/MCPE-28723")
        ),
        "click event {link:?}"
    );
    let hover = link.get("hover_event").expect("hover_event on the link");
    assert_eq!(
        hover.get("action").and_then(|v| v.as_str()),
        Some("show_text"),
        "hover event {link:?}"
    );
    let value = hover
        .get("value")
        .map(|v| crate::vanilla_likeness::harness::codec::Text(v.clone()).plain());
    assert_eq!(value.as_deref(), Some("MCPE-28723"), "hover text {link:?}");
    assert_eq!(
        death_chat(&a.events_since(am)),
        vec![want.to_owned()],
        "A's death chat"
    );
    a.assert_healthy();
    d.assert_healthy();
}

// ---- respawn anchors in the nether ----------------------------------------

/// Anchor and platform in the nether, all inside chunk (0, 0).
const ANCHOR: [i32; 3] = [3, 201, 3];
const NETHER_STAND: [f64; 3] = [1.5, 201.0, 3.5];

/// Force-loads nether chunk (0, 0), builds an obsidian floor at y 200
/// (x, z 0..6) and a respawn anchor with `charges` at `ANCHOR`.
async fn nether_anchor(b: &Backend, a: &Client, charges: i32) {
    admin(
        b,
        a,
        "execute in minecraft:the_nether run forceload add 0 0",
        "Marked chunk",
        "commands.forceload.added.single[",
    )
    .await;
    b.tick_bulk(20).await;
    admin(
        b,
        a,
        "execute in minecraft:the_nether run fill 0 200 0 6 200 6 minecraft:obsidian",
        "Successfully filled",
        "commands.fill.success[",
    )
    .await;
    set_anchor(b, a, charges).await;
}
async fn set_anchor(b: &Backend, a: &Client, charges: i32) {
    let cmd = format!(
        "execute in minecraft:the_nether run setblock {} {} {} minecraft:respawn_anchor[charges={charges}]",
        ANCHOR[0], ANCHOR[1], ANCHOR[2]
    );
    admin(
        b,
        a,
        &cmd,
        "Changed the block",
        "commands.setblock.success[",
    )
    .await;
    b.tick_bulk(2).await;
}
/// `execute in the_nether if block` the anchor has exactly `charges`
/// (`commands.execute.conditional.pass`).
async fn assert_anchor_charges(b: &Backend, a: &Client, charges: i32) {
    let cmd = format!(
        "execute in minecraft:the_nether if block {} {} {} minecraft:respawn_anchor[charges={charges}]",
        ANCHOR[0], ANCHOR[1], ANCHOR[2]
    );
    admin(
        b,
        a,
        &cmd,
        "Test passed",
        "commands.execute.conditional.pass",
    )
    .await;
}
/// Teleports D into the nether next to the anchor (facing +x) and uses
/// the anchor with an empty hand (sets a non-forced spawn).
async fn enter_nether_and_use_anchor(b: &Backend, a: &Client, d: &Client) {
    let m = d.mark();
    let cmd = format!(
        "execute in minecraft:the_nether run tp {DEFENDER} {} {} {} -90 0",
        NETHER_STAND[0], NETHER_STAND[1], NETHER_STAND[2]
    );
    admin(
        b,
        a,
        &cmd,
        "Teleported PvpDefender",
        "commands.teleport.success.location.single[",
    )
    .await;
    b.until(d, 20, "Respawn into the nether", |st| st.events[m..].iter().any(|e| matches!(&e.pkt, Cb::Respawn { dimension, .. } if dimension == "minecraft:the_nether"))).await;
    settle_chunks(b, d).await;
    let m = d.mark();
    d.send(out::use_item_on(0, ANCHOR, 1, [0.5, 1.0, 0.5], false, 1));
    b.quiet().await;
    b.tick_bulk(2).await;
    let ev = d.events_since(m);
    assert!(
        chat(&ev, false).contains(&"block.minecraft.set_spawn".to_owned()),
        "PRECONDITION anchor use sets the spawn:\n{}",
        quiet(&ev)
    );
}
/// Pacing for the harness client (not a vanilla expectation): the
/// harness reader allows 8 MiB of inbound work per second
/// (`harness::Client`, `set_work_limit(8 << 20)`), and a dimension change
/// streams a full set of nether chunks over several ticks. Wait (bounded)
/// until a 5-tick step brings no chunk, then let the one-second budget
/// window roll over on stock before the next chunk-heavy step.
async fn settle_chunks(b: &Backend, c: &Client) {
    for _ in 0..20 {
        let m = c.mark();
        b.tick_bulk(5).await;
        if !c.events_since(m).iter().any(|e| {
            matches!(e.pkt, Cb::Chunk { .. }) || e.id == vanilla::play_cb::LEVEL_CHUNK_WITH_LIGHT
        }) {
            break;
        }
    }
    if b.is_stock() {
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    }
}
/// Pacing for the harness client (not a vanilla expectation): a second
/// visit sends the already generated nether chunks at the harness's
/// acknowledged rate (64 per tick, `ChunkBatchReceived(64)`), which exceeds
/// the harness reader's 8 MiB/s inbound work budget. Acknowledge once with
/// 1 chunk per tick and stop auto-acknowledging, so `PlayerChunkSender`
/// sends at most one chunk per tick and at most 10 unacknowledged batches.
fn slow_chunks(c: &Client) {
    c.st().auto.chunk_batch = false;
    c.send(out::chunk_batch_received(1.0));
}
async fn kill_cmd(b: &Backend, a: &Client, d: &Client) {
    admin(
        b,
        a,
        "kill PvpDefender",
        "Killed PvpDefender",
        "commands.kill.success.single[",
    )
    .await;
    b.tick_bulk(2).await;
    assert_health(d, 0.0, "PRECONDITION /kill");
    settle_chunks(b, d).await;
}
fn deplete_sounds(ev: &[Event], after: usize) -> Vec<([i32; 3], i32, f32, f32)> {
    sounds(&ev[after..])
        .into_iter()
        .filter(|s| s.name == "block.respawn_anchor.deplete")
        .map(|s| (s.pos, s.source, s.volume, s.pitch))
        .collect()
}
/// Stand-up block of the anchor: first `RESPAWN_OFFSETS` entry (0, 0, -1)
/// over the obsidian floor → (3.5, 201.0, 2.5).
fn anchor_stand_up() -> [f64; 3] {
    [
        f64::from(ANCHOR[0]) + 0.5,
        f64::from(ANCHOR[1]),
        f64::from(ANCHOR[2] - 1) + 0.5,
    ]
}

/// VANILLA: a non-forced anchor spawn with 2 charges: respawn in the
///   nether at the first stand-up offset, yaw toward the anchor, pitch 0;
///   CHARGE 2 → 1; RESPAWN_ANCHOR_DEPLETE (BLOCKS = 4, volume 1, pitch 1)
///   at the anchor block's corner coordinates after the Respawn.
/// EXPECT: no notice; Respawn dimension the_nether; PlayerPosition
///   (3.5, 201.0, 2.5) with `calculateLookAtYaw` and pitch 0; one deplete
///   sound at (3, 201, 3) × 8; the anchor now has 1 charge.
/// DETECTS: anchors not consumed, consumed twice, no deplete sound, wrong
///   stand-up offset order or yaw.
/// LIMITS: D's client decodes nether chunks with the overworld section
///   count (harness request); only those decode errors are tolerated.
async fn anchor_respawn_uses_charge(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    nether_anchor(b, &a, 2).await;
    enter_nether_and_use_anchor(b, &a, &d).await;
    slow_chunks(&d);
    kill_cmd(b, &a, &d).await;
    let ev = respawn(b, &d).await;
    let v = respawn_view(&ev);
    let p = anchor_stand_up();
    assert_eq!(
        v.notices,
        Vec::<usize>::new(),
        "no missing-block notice:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        v.respawn.1.dimension, "minecraft:the_nether",
        "respawn dimension"
    );
    assert_eq!(
        v.tp,
        (p, look_at_yaw(p, ANCHOR), 0.0),
        "anchor stand-up position and rotation"
    );
    let pos8 = sound_pos([
        f64::from(ANCHOR[0]),
        f64::from(ANCHOR[1]),
        f64::from(ANCHOR[2]),
    ]);
    assert_eq!(
        deplete_sounds(&ev, v.respawn.0),
        vec![(pos8, 4, 1.0, 1.0)],
        "deplete sound after the Respawn:\n{}",
        quiet(&ev)
    );
    assert_anchor_charges(b, &a, 1).await;
    a.assert_healthy();
    assert_healthy_except_dimension_chunks(&d);
}

/// VANILLA: `/spawnpoint` at the anchor is FORCED: the anchor branch is
///   taken (forced), the stand-up position is used, the charge is NOT
///   decremented (`!forced && consume`), yet `PlayerList.respawn` still
///   plays the deplete sound (it only checks the block type).
/// EXPECT: respawn in the nether at (3.5, 201.0, 2.5) with the look-at yaw;
///   one deplete sound; the anchor still has 2 charges.
/// DETECTS: forced spawnpoints draining anchors, no sound for forced
///   anchor spawns.
async fn forced_spawnpoint_anchor(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    nether_anchor(b, &a, 2).await;
    let cmd = format!(
        "execute in minecraft:the_nether run spawnpoint {DEFENDER} {} {} {}",
        ANCHOR[0], ANCHOR[1], ANCHOR[2]
    );
    admin(
        b,
        &a,
        &cmd,
        "Set spawn point to",
        "commands.spawnpoint.success.single[",
    )
    .await;
    die_by_fall(b, &a, &d).await;
    slow_chunks(&d);
    let ev = respawn(b, &d).await;
    let v = respawn_view(&ev);
    let p = anchor_stand_up();
    assert_eq!(
        v.notices,
        Vec::<usize>::new(),
        "no missing-block notice:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        v.respawn.1.dimension, "minecraft:the_nether",
        "respawn dimension"
    );
    assert_eq!(
        v.tp,
        (p, look_at_yaw(p, ANCHOR), 0.0),
        "anchor stand-up position and rotation"
    );
    let pos8 = sound_pos([
        f64::from(ANCHOR[0]),
        f64::from(ANCHOR[1]),
        f64::from(ANCHOR[2]),
    ]);
    assert_eq!(
        deplete_sounds(&ev, v.respawn.0),
        vec![(pos8, 4, 1.0, 1.0)],
        "deplete sound after the Respawn:\n{}",
        quiet(&ev)
    );
    assert_anchor_charges(b, &a, 2).await;
    a.assert_healthy();
    assert_healthy_except_dimension_chunks(&d);
}

/// VANILLA: a non-forced anchor spawn whose anchor was emptied (CHARGE 0):
///   neither `forced` nor charges → not the anchor branch, not a bed, not
///   forced → missing: notice before Respawn, overworld spawn, no deplete
///   sound (the config was not copied).
/// EXPECT: one notice before the Respawn; Respawn in the overworld at the
///   world spawn; no deplete sound.
/// DETECTS: respawning at an empty anchor, sound without a respawn there.
async fn depleted_anchor_not_valid(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let dim = login_dimension(&d);
    nether_anchor(b, &a, 1).await;
    enter_nether_and_use_anchor(b, &a, &d).await;
    set_anchor(b, &a, 0).await;
    kill_cmd(b, &a, &d).await;
    let ev = respawn(b, &d).await;
    assert_missing_block_fallback(&ev, &dim, "depleted anchor");
    assert_eq!(deplete_sounds(&ev, 0), vec![], "no deplete sound");
    a.assert_healthy();
    assert_healthy_except_dimension_chunks(&d);
}

// ---- hardcore -------------------------------------------------------------

/// VANILLA: on a hardcore server the Login carries hardcore = true;
///   PERFORM_RESPAWN respawns normally (Respawn keeps survival, game type
///   0, copied by `restoreFrom`) and then `setGameMode(SPECTATOR)` sends
///   GameEvent(3, 3.0) and the spectator abilities (flags 1 | 2 | 4 = 7).
/// EXPECT: Login hardcore true; Respawn game type 0; GameEvent(3, 3.0)
///   after the Respawn; the last PlayerAbilities after it has flags 7.
/// DETECTS: hardcore players respawning in survival, the mode change
///   folded into the Respawn packet, missing abilities resync.
async fn hardcore_respawn_spectator(b: &Backend) {
    // CMB-edge_death2-08 resolved: `Spec::survival_hardcore` (SmolMC) and
    // the `smolmc-flat-hardcore` profile (stock) both enable it; the
    // Login-packet assertion below is the live precondition check.
    let (a, d) = duelists(b, &[], &[]).await;
    let hardcore = d.st().events.iter().find_map(|e| match e.pkt {
        Cb::Login { hardcore, .. } => Some(hardcore),
        _ => None,
    });
    assert_eq!(hardcore, Some(true), "PRECONDITION hardcore Login");
    weaken(b, &a, &d, DEFENDER, 1.0).await;
    hit(b, &a, &d).await;
    assert_health(&d, 0.0, "PRECONDITION lethal punch");
    let ev = respawn(b, &d).await;
    let v = respawn_view(&ev);
    assert_eq!(
        v.respawn.1.game_type, 0,
        "Respawn game type (survival copied)"
    );
    let mode = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::GameEvent { event: 3, param } if param == 3.0));
    assert!(
        mode.is_some_and(|i| i > v.respawn.0),
        "GameEvent(CHANGE_GAME_MODE, spectator) after the Respawn:\n{}",
        quiet(&ev)
    );
    let flags = ev[mode.unwrap()..].iter().rev().find_map(|e| match e.pkt {
        Cb::PlayerAbilities { flags, .. } => Some(flags),
        _ => None,
    });
    assert_eq!(flags, Some(7), "spectator abilities after the mode change");
    a.assert_healthy();
    d.assert_healthy();
}

super::edge_mobs_support::dual! {
    bed_respawn_exact_stand_up_and_yaw / stock_bed_respawn_exact_stand_up_and_yaw => bed_respawn_stand_up();
    missing_bed_notice_before_respawn / stock_missing_bed_notice_before_respawn => missing_bed();
    missing_bed_clears_respawn_point / stock_missing_bed_clears_respawn_point => missing_bed_clears_spawn();
    obstructed_bed_notice_and_world_spawn / stock_obstructed_bed_notice_and_world_spawn => obstructed_bed();
    spawnpoint_forced_angle_wrap_pitch_clamp / stock_spawnpoint_forced_angle_wrap_pitch_clamp => spawnpoint_angle();
    spawnpoint_head_obstructed_not_valid / stock_spawnpoint_head_obstructed_not_valid => spawnpoint_head_obstructed();
    anchor_overworld_explodes_intentional_design / stock_anchor_overworld_explodes_intentional_design => anchor_overworld_explodes();
    anchor_respawn_uses_one_charge / stock_anchor_respawn_uses_one_charge => anchor_respawn_uses_charge();
    forced_spawnpoint_anchor_keeps_charge / stock_forced_spawnpoint_anchor_keeps_charge => forced_spawnpoint_anchor();
    depleted_anchor_spawn_not_valid / stock_depleted_anchor_spawn_not_valid => depleted_anchor_not_valid();
}

#[tokio::test(start_paused = true)]
async fn hardcore_respawn_switches_to_spectator() {
    // CMB-edge_death2-08: the harness now carries the hardcore setting
    // (`Spec::survival_hardcore`, the stock side uses the
    // `smolmc-flat-hardcore` reference profile).
    let b = Backend::smolmc(Spec::survival_hardcore()).await;
    hardcore_respawn_spectator(&b).await;
}
/// Needs the `smolmc-flat-hardcore` reference profile (harness request,
/// see docs/vanilla-likeness/areas/combat-edge_death2.md).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_hardcore_respawn_switches_to_spectator() {
    let b = Backend::stock("smolmc-flat-hardcore").await;
    hardcore_respawn_spectator(&b).await;
}
