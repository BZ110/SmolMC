//! Game-rule behaviour with no test outside `gamerules_catalog`, and the
//! SetCommandBlock handler (World audit, fork 5). Status: awaiting
//! independent validation.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `world/level/gamerules/GameRules.java`: defaults `command_blocks_work`
//!   true (30), `command_block_output` true (31), `entity_drops` true (35),
//!   `global_sound_events` true (41), `projectiles_can_break_blocks` true
//!   (62), `reduced_debug_info` false (66), `tnt_explodes` true (80).
//! - Command blocks: `world/level/block/CommandBlock.java` `neighborChanged`
//!   → `setPoweredAndUpdate` schedules a 1-tick block tick for a REDSTONE
//!   block → `tick` → `execute` → `BaseCommandBlock.performCommand`
//!   (94-150: needs `ServerLevel.isCommandBlockEnabled` = rule
//!   `command_blocks_work`, 2021-2023). Source name `@`
//!   (`BaseCommandBlock.DEFAULT_NAME`), `CloseableCommandBlockSource`
//!   `shouldInformAdmins` = rule `command_block_output`.
//!   `commands/CommandSourceStack.java` `sendSuccess` 285-300 /
//!   `broadcastToAdmins` 303-323: `chat.type.admin` [source display name,
//!   message] GRAY ITALIC to every operator other than the source.
//!   `server/commands/SetBlockCommand.java` 72-74:
//!   `commands.setblock.success` [x, y, z], broadcast = true.
//! - `ServerGamePacketListenerImpl.handleSetCommandBlock` 630-697:
//!   `canUseGameMasterBlocks` (`Player` 1838-1840: instabuild AND
//!   GAMEMASTERS) else `advMode.notAllowed`; a position without a
//!   CommandBlockEntity does nothing; otherwise the command is stored and,
//!   for a non-empty command, `advMode.setCommand.success` or (rule off)
//!   `advMode.setCommand.disabled` [command] is sent.
//! - `MinecraftServer.onGameRuleChanged` 2376-2386 (`reduced_debug_info` →
//!   EntityEvent 22/23 to every player); `PlayerList.placeNewPlayer` 164
//!   puts the rule into the Login packet.
//! - `server/level/ServerLevel.java` `globalLevelEvent` 1145-1167 (rule on:
//!   every player gets a global LevelEvent, at the event position if
//!   closer than 32 blocks, else 32 blocks from the player towards it;
//!   rule off: `levelEvent` → `PlayerList.broadcast` within 64 blocks,
//!   global false). `world/item/EnderEyeItem.java` `useOn` 38-75 raises
//!   1038 when the 12th eye completes the frame ring.
//! - `world/entity/item/PrimedTnt.java` `explode` 130-139 (rule
//!   `tnt_explodes` gates `level.explode`; the entity is discarded anyway).
//! - `world/entity/vehicle/VehicleEntity.java` `hurtServer`/`destroy`
//!   (damage × 10 > 40 destroys; drop only with `entity_drops`).
//! - `world/entity/projectile/Projectile.java` `mayInteract` 417-421 (no
//!   owner → allowed), `mayBreak` 423-425 (`impact_projectiles` tag and
//!   rule `projectiles_can_break_blocks`);
//!   `world/level/block/DecoratedPotBlock.java` `onProjectileHit` 210-220.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, Text};
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

use super::edge_cmds_support::{dual, idle, op, run_key, wait_events};
use super::edge_session_support::position;
use super::edge_social_support::{args, chats, place, set_mode};
use super::edge_waudit_net_support::*;

async fn join(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    b.quiet().await;
    position(b, &c).await;
    c
}

fn admin_echoes(ev: &[Event]) -> Vec<Text> {
    chats(ev)
        .into_iter()
        .filter(|t| t.translate_key() == Some("chat.type.admin"))
        .collect()
}

/// States sent for `pos` by BlockUpdate or SectionBlocksUpdate (vanilla
/// `ChunkHolder.broadcastChanges` uses the section packet whenever a
/// section has more than one change in the tick).
fn block_updates_at(ev: &[Event], pos: [i32; 3]) -> Vec<i32> {
    let mut out = Vec::new();
    for e in ev {
        match &e.pkt {
            Cb::BlockUpdate { pos: p, state } if *p == pos => out.push(*state),
            Cb::SectionBlocks { updates } => {
                out.extend(updates.iter().filter(|(p, _)| *p == pos).map(|(_, s)| *s))
            }
            _ => {}
        }
    }
    out
}

async fn gamerule(b: &Backend, c: &Client, rule: &str, value: &str) {
    run_key(
        b,
        c,
        &format!("gamerule {rule} {value}"),
        "commands.gamerule.set",
    )
    .await;
}

// ---------------------------------------------------------------------------
// SetCommandBlock
// ---------------------------------------------------------------------------

const CB_POS: [i32; 3] = [6, 64, 6];

fn keyed(ev: &[Event]) -> Vec<(String, Vec<String>)> {
    chats(ev)
        .iter()
        .map(|t| (t.translate_key().unwrap_or("").to_owned(), args(t)))
        .collect()
}

/// VANILLA: module docs (`handleSetCommandBlock`, `canUseGameMasterBlocks`).
/// EXPECT, each checked up to the UseItemOn sentinel: survival operator →
///   [`advMode.notAllowed`]; creative non-operator → [`advMode.notAllowed`];
///   creative operator at a position without command block → nothing;
///   creative operator, command `say hi` → [`advMode.setCommand.success`
///   ["say hi"]]; empty command → nothing; after `gamerule
///   command_blocks_work false`, `say hi` → [`advMode.setCommand.disabled`
///   ["say hi"]].
/// DETECTS: missing creative or permission gate, feedback for empty
///   commands, ignoring `command_blocks_work`.
async fn set_command_block_paths(b: &Backend) {
    let o = join(b, "CbOp").await;
    op(b, &o).await;
    let n = join(b, "CbPlain").await;
    run_key(
        b,
        &o,
        "setblock 6 64 6 minecraft:command_block",
        "commands.setblock.success",
    )
    .await;
    let cmd = |c: &str| set_command_block(CB_POS, c, MODE_REDSTONE, 1);
    let not_allowed = vec![("advMode.notAllowed".to_owned(), vec![])];

    let m = o.mark();
    o.send(cmd("say hi"));
    assert_eq!(
        keyed(&sync(b, &o, m).await),
        not_allowed,
        "survival operator"
    );

    set_mode(b, &n, "CbPlain", 1).await;
    let m = n.mark();
    n.send(cmd("say hi"));
    assert_eq!(
        keyed(&sync(b, &n, m).await),
        not_allowed,
        "creative non-operator"
    );

    set_mode(b, &o, "CbOp", 1).await;
    let m = o.mark();
    o.send(set_command_block([7, 64, 6], "say hi", MODE_REDSTONE, 1));
    assert_eq!(
        keyed(&sync(b, &o, m).await),
        vec![],
        "no command block at the position"
    );

    let m = o.mark();
    o.send(cmd("say hi"));
    assert_eq!(
        keyed(&sync(b, &o, m).await),
        vec![(
            "advMode.setCommand.success".to_owned(),
            vec!["say hi".to_owned()]
        )],
        "stored"
    );

    let m = o.mark();
    o.send(cmd(""));
    assert_eq!(
        keyed(&sync(b, &o, m).await),
        vec![],
        "empty command: no message"
    );

    gamerule(b, &o, "command_blocks_work", "false").await;
    let m = o.mark();
    o.send(cmd("say hi"));
    assert_eq!(
        keyed(&sync(b, &o, m).await),
        vec![(
            "advMode.setCommand.disabled".to_owned(),
            vec!["say hi".to_owned()]
        )],
        "command blocks disabled"
    );
    o.assert_healthy();
    n.assert_healthy();
}

// ---------------------------------------------------------------------------
// command_block_output / command_blocks_work
// ---------------------------------------------------------------------------

const STONE_AT: [i32; 3] = [5, 64, 5];

/// VANILLA: module docs (command block execution, `broadcastToAdmins`).
/// EXPECT: a redstone-powered command block running `setblock 5 64 5
///   minecraft:stone` places stone (BlockUpdate). With
///   `command_block_output` true the operator gets exactly one
///   `chat.type.admin` ["@", `commands.setblock.success` [5, 64, 5]], gray
///   and italic; with false none. The non-operator never gets one.
/// DETECTS: echoing command-block output to non-operators or with the rule
///   off, a wrong source name, not echoing at all.
async fn command_block_output(b: &Backend, rule: bool) {
    let o = join(b, "OutOp").await;
    op(b, &o).await;
    let n = join(b, "OutPlain").await;
    if !rule {
        gamerule(b, &o, "command_block_output", "false").await;
    }
    run_key(
        b,
        &o,
        "setblock 3 64 3 minecraft:command_block{Command:\"setblock 5 64 5 minecraft:stone\"}",
        "commands.setblock.success",
    )
    .await;
    let (mo, mn) = (o.mark(), n.mark());
    run_key(
        b,
        &o,
        "setblock 3 64 4 minecraft:redstone_block",
        "commands.setblock.success",
    )
    .await;
    let stone = vanilla::default_state("stone");
    wait_events(b, &o, mo, 20, "stone placed by the command block", |ev| {
        block_updates_at(ev, STONE_AT).contains(&stone)
    })
    .await;
    idle(b, 3).await;
    let ev = o.events_since(mo);
    let echoes = admin_echoes(&ev);
    if rule {
        assert_eq!(echoes.len(), 1, "one admin echo:\n{}", fmt_events(&ev));
        let e = &echoes[0];
        let with = match e.0.get("with") {
            Some(Nbt::List(v)) => v.clone(),
            other => panic!("no args: {other:?}"),
        };
        assert_eq!(Text(with[0].clone()).plain(), "@", "source name");
        assert_eq!(
            Text(with[1].clone()).plain(),
            "commands.setblock.success[5,64,5]",
            "message"
        );
        assert_eq!(e.0.get("color").and_then(Nbt::as_str), Some("gray"));
        assert_eq!(e.0.get("italic"), Some(&Nbt::Byte(1)));
    } else {
        assert!(
            echoes.is_empty(),
            "command_block_output false: no echo\n{}",
            fmt_events(&ev)
        );
    }
    let nev = n.events_since(mn);
    assert!(
        admin_echoes(&nev).is_empty(),
        "non-operator gets no echo:\n{}",
        fmt_events(&nev)
    );
    o.assert_healthy();
}

/// VANILLA: module docs (`performCommand` needs `command_blocks_work`).
/// EXPECT: with the rule false, powering the command block places no stone
///   within 20 ticks and sends no admin echo; the redstone block itself
///   is placed.
/// DETECTS: command blocks running while disabled.
async fn command_blocks_disabled(b: &Backend) {
    let o = join(b, "WorkOp").await;
    op(b, &o).await;
    gamerule(b, &o, "command_blocks_work", "false").await;
    run_key(
        b,
        &o,
        "setblock 3 64 3 minecraft:command_block{Command:\"setblock 5 64 5 minecraft:stone\"}",
        "commands.setblock.success",
    )
    .await;
    let m = o.mark();
    run_key(
        b,
        &o,
        "setblock 3 64 4 minecraft:redstone_block",
        "commands.setblock.success",
    )
    .await;
    idle(b, 20).await;
    let ev = o.events_since(m);
    assert!(
        block_updates_at(&ev, [3, 64, 4]).contains(&vanilla::default_state("redstone_block")),
        "redstone block placed:\n{}",
        fmt_events(&ev)
    );
    assert!(
        block_updates_at(&ev, STONE_AT).is_empty() && admin_echoes(&ev).is_empty(),
        "disabled command block must not run:\n{}",
        fmt_events(&ev)
    );
    o.assert_healthy();
}

// ---------------------------------------------------------------------------
// reduced_debug_info
// ---------------------------------------------------------------------------

fn login_reduced_debug(c: &Client) -> Option<bool> {
    c.st().events.iter().find_map(|e| match e.pkt {
        Cb::Login { reduced_debug, .. } => Some(reduced_debug),
        _ => None,
    })
}

/// VANILLA: module docs (`onGameRuleChanged`, `PlayerList.placeNewPlayer`).
/// EXPECT: `/gamerule reduced_debug_info true` → operator and peer each get
///   EntityEvent(self, 22); a player joining afterwards gets Login
///   reduced_debug = true; `/gamerule reduced_debug_info false` → all three
///   get EntityEvent(self, 23).
/// DETECTS: missing live toggle, the toggle sent only to the operator, a
///   stale Login flag.
async fn reduced_debug_info(b: &Backend) {
    let o = join(b, "RdiOp").await;
    op(b, &o).await;
    let p = join(b, "RdiPeer").await;
    let (mo, mp) = (o.mark(), p.mark());
    gamerule(b, &o, "reduced_debug_info", "true").await;
    let (oe, pe) = (o.entity(), p.entity());
    wait_events(b, &p, mp, 10, "peer EntityEvent 22", |ev| {
        entity_events(ev, pe).contains(&22)
    })
    .await;
    assert_eq!(entity_events(&o.events_since(mo), oe), vec![22], "operator");
    assert_eq!(entity_events(&p.events_since(mp), pe), vec![22], "peer");
    let late = join(b, "RdiLate").await;
    assert_eq!(
        login_reduced_debug(&late),
        Some(true),
        "Login flag of a later joiner"
    );
    let marks = [o.mark(), p.mark(), late.mark()];
    gamerule(b, &o, "reduced_debug_info", "false").await;
    for (c, m) in [&o, &p, &late].into_iter().zip(marks) {
        let id = c.entity();
        wait_events(b, c, m, 10, "EntityEvent 23", |ev| {
            entity_events(ev, id).contains(&23)
        })
        .await;
        assert_eq!(
            entity_events(&c.events_since(m), id),
            vec![23],
            "{}",
            c.st().name
        );
    }
    o.assert_healthy();
}

// ---------------------------------------------------------------------------
// global_sound_events
// ---------------------------------------------------------------------------

fn level_events(ev: &[Event], kind: i32) -> Vec<([i32; 3], i32, bool)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::LevelEvent {
                kind: k,
                pos,
                data,
                global,
            } if k == kind => Some((pos, data, global)),
            _ => None,
        })
        .collect()
}

const FAR: [f64; 3] = [8.5, 64.0, 90.5];

/// VANILLA: module docs (`globalLevelEvent`, `EnderEyeItem.useOn`).
/// EXPECT: an end-portal frame ring around (8, 64, 8) with 11 eyes; the
///   near player (8.5, 64, 12.5) uses an ender eye on (8, 64, 10). Rule
///   true: the near player gets LevelEvent 1038 data 0 global true at a
///   position inside the ring (x, z in [6, 10], y 64); the far player at
///   (8.5, 64, 90.5) gets 1038 global true 31..33 blocks from its own
///   block position, on the ring side (z < 90). Rule false: the near
///   player gets 1038 global false inside the ring; the far player (> 64
///   blocks) gets nothing.
/// WHY: the exact event position depends on which `BlockPattern`
///   orientation matches first; only guaranteed bounds are asserted.
/// DETECTS: global events limited by distance, ignoring the rule, wrong
///   global flag.
async fn global_sound_events(b: &Backend, rule: bool) {
    let o = join(b, "EyeOp").await;
    op(b, &o).await;
    let f = join(b, "EyeFar").await;
    if !rule {
        gamerule(b, &o, "global_sound_events", "false").await;
    }
    for c in [
        "fill 7 64 6 9 64 6 minecraft:end_portal_frame[facing=south,eye=true]",
        "fill 7 64 10 9 64 10 minecraft:end_portal_frame[facing=north,eye=true]",
        "fill 6 64 7 6 64 9 minecraft:end_portal_frame[facing=east,eye=true]",
        "fill 10 64 7 10 64 9 minecraft:end_portal_frame[facing=west,eye=true]",
    ] {
        run_key(b, &o, c, "commands.fill.success").await;
    }
    run_key(
        b,
        &o,
        "setblock 8 64 10 minecraft:end_portal_frame[facing=north,eye=false]",
        "commands.setblock.success",
    )
    .await;
    run_key(
        b,
        &o,
        "give @s minecraft:ender_eye 1",
        "commands.give.success.single",
    )
    .await;
    place(b, &o, "EyeOp", [8.5, 64.0, 12.5], true).await;
    place(b, &f, "EyeFar", FAR, true).await;
    idle(b, 5).await;
    let (mo, mf) = (o.mark(), f.mark());
    o.send(out::use_item_on(
        0,
        [8, 64, 10],
        1,
        [0.5, 0.8125, 0.5],
        false,
        77,
    ));
    wait_events(b, &o, mo, 20, "LevelEvent 1038", |ev| {
        !level_events(ev, 1038).is_empty()
    })
    .await;
    idle(b, 5).await;
    let near = level_events(&o.events_since(mo), 1038);
    assert_eq!(
        near.len(),
        1,
        "near player: one 1038:\n{}",
        fmt_events(&o.events_since(mo))
    );
    let (p, data, global) = near[0];
    assert!(
        data == 0
            && global == rule
            && (6..=10).contains(&p[0])
            && (6..=10).contains(&p[2])
            && p[1] == 64,
        "near 1038 {:?} (rule {rule})",
        near[0]
    );
    let fev = f.events_since(mf);
    let far = level_events(&fev, 1038);
    if rule {
        assert_eq!(
            far.len(),
            1,
            "far player: one global 1038:\n{}",
            fmt_events(&fev)
        );
        let (q, data, global) = far[0];
        let d = (((q[0] as f64 - 8.0).powi(2)
            + (q[1] as f64 - 64.0).powi(2)
            + (q[2] as f64 - 90.0).powi(2)) as f64)
            .sqrt();
        assert!(
            data == 0 && global && (31.0..=33.0).contains(&d) && q[2] < 90,
            "far 1038 {:?}, distance {d}",
            far[0]
        );
    } else {
        assert!(
            far.is_empty(),
            "rule false: far player gets nothing:\n{}",
            fmt_events(&fev)
        );
    }
    o.assert_healthy();
    f.assert_healthy();
}

// ---------------------------------------------------------------------------
// tnt_explodes, entity_drops, projectiles_can_break_blocks
// ---------------------------------------------------------------------------

fn added(ev: &[Event], kind: &str) -> Vec<i32> {
    let k = vanilla::entity_type(kind);
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == k => Some(id),
            _ => None,
        })
        .collect()
}

fn removed(ev: &[Event], id: i32) -> bool {
    ev.iter()
        .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)))
}

/// VANILLA: module docs (`PrimedTnt.explode`).
/// EXPECT: `summon tnt 4.5 64 4.5 {fuse:1}`: rule true → an Explode packet
///   arrives and the TNT is removed; rule false → the TNT is removed with
///   no Explode packet.
/// DETECTS: TNT exploding with the rule off, or never exploding.
async fn tnt_explodes(b: &Backend, rule: bool) {
    let o = join(b, "TntOp").await;
    op(b, &o).await;
    if !rule {
        gamerule(b, &o, "tnt_explodes", "false").await;
    }
    let m = o.mark();
    run_key(
        b,
        &o,
        "summon minecraft:tnt 4.5 64 4.5 {fuse:1}",
        "commands.summon.success",
    )
    .await;
    let ev = wait_events(b, &o, m, 20, "TNT added", |ev| !added(ev, "tnt").is_empty()).await;
    let tnt = added(&ev, "tnt")[0];
    wait_events(b, &o, m, 20, "TNT removed", |ev| removed(ev, tnt)).await;
    idle(b, 3).await;
    let ev = o.events_since(m);
    let explodes = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::Explode { .. }))
        .count();
    assert_eq!(
        explodes,
        usize::from(rule),
        "Explode packets (rule {rule}):\n{}",
        fmt_events(&ev)
    );
    o.assert_healthy();
}

/// VANILLA: module docs (`VehicleEntity.destroy`).
/// EXPECT: `damage @e[type=minecart,limit=1] 10` destroys a summoned
///   minecart (10 × 10 > 40); rule true → exactly one item entity is added
///   when it is removed; rule false → none.
/// DETECTS: vehicle drops ignoring `entity_drops`.
async fn entity_drops(b: &Backend, rule: bool) {
    let o = join(b, "DropOp").await;
    op(b, &o).await;
    if !rule {
        gamerule(b, &o, "entity_drops", "false").await;
    }
    let m = o.mark();
    run_key(
        b,
        &o,
        "summon minecraft:minecart 4.5 64 4.5",
        "commands.summon.success",
    )
    .await;
    let ev = wait_events(b, &o, m, 20, "minecart added", |ev| {
        !added(ev, "minecart").is_empty()
    })
    .await;
    let cart = added(&ev, "minecart")[0];
    let m = o.mark();
    run_key(
        b,
        &o,
        "damage @e[type=minecraft:minecart,limit=1] 10",
        "commands.damage.success",
    )
    .await;
    wait_events(b, &o, m, 20, "minecart removed", |ev| removed(ev, cart)).await;
    idle(b, 3).await;
    let ev = o.events_since(m);
    assert_eq!(
        added(&ev, "item").len(),
        usize::from(rule),
        "item drops (rule {rule}):\n{}",
        fmt_events(&ev)
    );
    o.assert_healthy();
}

/// VANILLA: module docs (`Projectile.mayBreak`, `DecoratedPotBlock.onProjectileHit`).
/// EXPECT: an ownerless snowball summoned at (5.5, 66, 5.5) with Motion
///   (0, -1, 0) hits a decorated pot at (5, 64, 5): rule true → the pot
///   becomes air; rule false → no BlockUpdate at the pot after the
///   snowball is gone.
/// DETECTS: projectiles breaking blocks with the rule off, or never.
async fn projectiles_break_blocks(b: &Backend, rule: bool) {
    let o = join(b, "PotOp").await;
    op(b, &o).await;
    if !rule {
        gamerule(b, &o, "projectiles_can_break_blocks", "false").await;
    }
    run_key(
        b,
        &o,
        "setblock 5 64 5 minecraft:decorated_pot",
        "commands.setblock.success",
    )
    .await;
    let m = o.mark();
    run_key(
        b,
        &o,
        "summon minecraft:snowball 5.5 66 5.5 {Motion:[0.0,-1.0,0.0]}",
        "commands.summon.success",
    )
    .await;
    let ev = wait_events(b, &o, m, 20, "snowball added", |ev| {
        !added(ev, "snowball").is_empty()
    })
    .await;
    let ball = added(&ev, "snowball")[0];
    wait_events(b, &o, m, 20, "snowball removed", |ev| removed(ev, ball)).await;
    idle(b, 3).await;
    let ev = o.events_since(m);
    let pot = block_updates_at(&ev, [5, 64, 5]);
    if rule {
        assert_eq!(
            pot.last(),
            Some(&0),
            "pot broken to air:\n{}",
            fmt_events(&ev)
        );
    } else {
        assert!(
            pot.is_empty(),
            "rule false: pot untouched:\n{}",
            fmt_events(&ev)
        );
    }
    o.assert_healthy();
}

/// VANILLA: `world/level/BaseSpawner.java` `serverTick` 103-215 (runs only
///   with `ServerLevel.isSpawnerBlockEnabled` = rule `spawner_blocks_work`
///   and a player within `requiredPlayerRange` 16; first spawn after
///   `Delay`; `spawnCount` 4 attempts; an entity `Pos` fixes the position;
///   `custom_spawn_rules` replace the placement rules with light ranges
///   that default to [0, 15]; `Mob.checkSpawnObstruction` 893-895 →
///   `EntityGetter.isUnobstructed` rejects a position overlapping a
///   `blocksBuilding` entity, which every LivingEntity is (294)).
/// EXPECT: a spawner at (2, 70, 2) with `Delay` 5 and SpawnData pig at
///   Pos (2.5, 72, 2.5), `custom_spawn_rules` {}: rule true → exactly one
///   pig (the other 3 attempts of the cycle overlap it) at (2.5, 72, 2.5)
///   within 40 ticks; rule false → none within 40 ticks.
/// TRAP: the first stock run showed 1 pig, not `spawnCount` 4.
/// DETECTS: spawners ignoring the rule, wrong spawn counts.
async fn spawner_blocks_work(b: &Backend, rule: bool) {
    let o = join(b, "SpawnOp").await;
    op(b, &o).await;
    if !rule {
        gamerule(b, &o, "spawner_blocks_work", "false").await;
    }
    let m = o.mark();
    run_key(
        b,
        &o,
        "setblock 2 70 2 minecraft:spawner{Delay:5s,SpawnData:{entity:{id:\"minecraft:pig\",Pos:[2.5d,72.0d,2.5d]},custom_spawn_rules:{}}}",
        "commands.setblock.success",
    )
    .await;
    if rule {
        wait_events(b, &o, m, 40, "pig spawned", |ev| {
            !added(ev, "pig").is_empty()
        })
        .await;
        idle(b, 3).await;
    } else {
        idle(b, 40).await;
    }
    let ev = o.events_since(m);
    assert_eq!(
        added(&ev, "pig").len(),
        usize::from(rule),
        "pigs (rule {rule}):\n{}",
        fmt_events(&ev)
    );
    let pig = vanilla::entity_type("pig");
    let at: Vec<[f64; 3]> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { kind, pos, .. } if kind == pig => Some(pos),
            _ => None,
        })
        .collect();
    assert!(
        at.iter().all(|p| *p == [2.5, 72.0, 2.5]),
        "pig position {at:?}"
    );
    o.assert_healthy();
}

dual! {
    set_command_block_gates_and_feedback => set_command_block_paths();
    command_block_output_true_echoes_to_operators => command_block_output(true);
    command_block_output_false_suppresses_echo => command_block_output(false);
    command_blocks_work_false_blocks_execution => command_blocks_disabled();
    reduced_debug_info_toggles_entity_event_and_login_flag => reduced_debug_info();
    global_sound_events_true_reaches_far_players => global_sound_events(true);
    global_sound_events_false_is_local_only => global_sound_events(false);
    tnt_explodes_true_explodes => tnt_explodes(true);
    tnt_explodes_false_discards_without_explosion => tnt_explodes(false);
    entity_drops_true_drops_minecart_item => entity_drops(true);
    entity_drops_false_drops_nothing => entity_drops(false);
    projectiles_can_break_blocks_true_breaks_pot => projectiles_break_blocks(true);
    projectiles_can_break_blocks_false_keeps_pot => projectiles_break_blocks(false);
    spawner_blocks_work_true_spawns_one_pig_per_fixed_position => spawner_blocks_work(true);
    spawner_blocks_work_false_spawns_nothing => spawner_blocks_work(false);
}
