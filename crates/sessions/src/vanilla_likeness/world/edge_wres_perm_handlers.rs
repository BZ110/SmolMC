//! Serverbound handler permission gates at operator levels 0 (with and
//! without an `ops.json` entry), 1 and 2. Closes the audit's level-2
//! tag-query, debug-subscription and `canUseGameMasterBlocks` rows.
//! Status: awaiting independent validation.
//!
//! VANILLA (`server/network/ServerGamePacketListenerImpl.java`):
//! - `handleEntityTagQuery` (1160) / `handleBlockEntityTagQuery` (1212):
//!   reply only if `permissions().hasPermission(COMMANDS_GAMEMASTER)`.
//! - `sendGameRuleValues` (2220, REQUEST_GAMERULE_VALUES): same gate.
//! - `handleSetGameRule` (861): same gate; each applied rule is echoed as
//!   `commands.gamerule.set` to every player with `PlayerList.isOp`
//!   (`broadcastGameRuleChangeToOperators`, 891-899), i.e. to anyone with an
//!   `ops.json` entry whatever its level.
//! - `handleChangeDifficulty` (2420) / `handleLockDifficulty` (2440): same
//!   gate (`isSingleplayerOwner` is false on a dedicated server);
//!   `MinecraftServer.setDifficulty` / `setDifficultyLocked` send
//!   ChangeDifficulty(difficulty, locked) to every player.
//! - `handleChangeGameMode` (2430): `GameModeCommand.PERMISSION_CHECK`
//!   (GAMEMASTERS).
//! - `handleSetCommandBlock` (630) / `handleSetCommandMinecart` (700):
//!   `Player.canUseGameMasterBlocks` (1838) = creative `instabuild` AND
//!   GAMEMASTERS, else `advMode.notAllowed`; an accepted non-empty command
//!   replies `advMode.setCommand.success` [command] (692, 723).
//! - `handleDebugSubscriptionRequest` (2492) stores the request;
//!   `ServerPlayer.debugSubscriptions` (2469) returns it only if
//!   `ServerDebugSubscribers.hasRequiredPermissions`, which is
//!   `PlayerList.isOp` on a dedicated server (`IS_RUNNING_IN_IDE` false):
//!   NO level check, so an `ops.json` entry at level 0 qualifies.
//! - `server/players/PlayerList.java` `isOp` (652): `ops.contains(...)`.
//!
//! "Nothing arrived" is proven with `edge_waudit_net_support::sync` (a far
//! UseItemOn and its BlockChangedAck as an ordering sentinel).
use super::edge_cmds_support::{idle, wait_events};
use super::edge_social_support::{args, change_game_mode, chats, set_mode};
use super::edge_waudit_net_support::*;
use super::edge_wres_perm_support::*;
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::harness::{Event, fmt_events};
use crate::vanilla_likeness::vanilla;
use crate::vanilla_likeness::vanilla::{play_cb as cb, play_sb as sb};

fn handler_options() -> StockOptions {
    StockOptions::default()
        .op("HOp0", 0)
        .op("HMod1", 1)
        .op("HGm2", 2)
}

/// `ServerboundSetCommandMinecartPacket`: VarInt entity, STRING command,
/// BOOL trackOutput.
fn set_command_minecart(entity: i32, command: &str, track_output: bool) -> Vec<u8> {
    Wr::packet(sb::SET_COMMAND_MINECART)
        .varint(entity)
        .string(command)
        .bool(track_output)
        .finish()
}

/// `(key, args)` of every non-overlay SystemChat.
fn keyed(ev: &[Event]) -> Vec<(String, Vec<String>)> {
    chats(ev)
        .iter()
        .map(|t| (t.translate_key().unwrap_or("").to_owned(), args(t)))
        .collect()
}

fn game_mode_events(ev: &[Event]) -> Vec<f32> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::GameEvent { event: 3, param } => Some(param),
            _ => None,
        })
        .collect()
}

fn none_of(ev: &[Event], what: &str, bad: impl Fn(&Event) -> bool) {
    assert!(!ev.iter().any(bad), "{what}\n{}", fmt_events(ev));
}

/// VANILLA: module docs.
/// EXPECT (each "nothing" up to the sentinel ack):
/// - Entity and block-entity tag queries: level 1 (HMod1) → no TagQuery;
///   level 2 (HGm2) → TagQuery(tx) for both (block query at air → End).
/// - REQUEST_GAMERULE_VALUES: level 1 → no GameRuleValues; level 2 → one.
/// - SetGameRule `minecraft:pvp=false`: level 1 → no echo to anyone;
///   level 2 → `commands.gamerule.set` ["pvp", "false"] to HGm2, HMod1 and
///   HOp0 (ops.json entries), none to the plain player.
/// - ChangeDifficulty(3): level 1 → no ChangeDifficulty anywhere; level 2 →
///   ChangeDifficulty(3, false) to every player. LockDifficulty(true): level
///   1 → nothing; level 2 → ChangeDifficulty(3, true) to every player.
/// - ChangeGameMode(creative): level 1 → no GameEvent 3; level 2 →
///   GameEvent 3 with param 1.0.
/// DETECTS: gates at level 1 (MODERATORS) instead of 2, gates keyed on
///   "is operator" instead of the level, echoes going to non-operators or
///   only to the sender.
async fn gamemaster_packet_gates(b: &Backend) {
    let plain = join_at(b, "HPlain", 0).await;
    let op0 = join_at(b, "HOp0", 0).await;
    let l1 = join_at(b, "HMod1", 1).await;
    let l2 = join_at(b, "HGm2", 2).await;
    idle(b, 3).await;

    // Tag queries.
    let m = l1.mark();
    l1.send(entity_tag_query(31, plain.entity()));
    l1.send(block_entity_tag_query(32, [5, 64, 5]));
    let ev = sync(b, &l1, m).await;
    assert!(
        tag_queries(&ev).is_empty(),
        "level 1: no TagQuery\n{}",
        fmt_events(&ev)
    );
    let m = l2.mark();
    l2.send(entity_tag_query(33, plain.entity()));
    l2.send(block_entity_tag_query(34, [5, 64, 5]));
    let ev = wait_events(b, &l2, m, 10, "two TagQuery replies", |ev| {
        tag_queries(ev).len() >= 2
    })
    .await;
    let q = tag_queries(&ev);
    assert_eq!(q.len(), 2, "level 2: two TagQuery\n{}", fmt_events(&ev));
    assert_eq!(q[0].0, 33);
    assert!(
        matches!(q[0].1, Nbt::Compound(_)),
        "entity tag: {:?}",
        q[0].1
    );
    assert_eq!(q[1], (34, Nbt::End), "block query at air → null tag");

    // Game rule values.
    let m = l1.mark();
    l1.send(out::client_command(2));
    let ev = sync(b, &l1, m).await;
    none_of(&ev, "level 1: no GameRuleValues", |e| {
        e.id == cb::GAME_RULE_VALUES
    });
    let m = l2.mark();
    l2.send(out::client_command(2));
    wait_events(b, &l2, m, 10, "GameRuleValues", |ev| {
        ev.iter().any(|e| e.id == cb::GAME_RULE_VALUES)
    })
    .await;

    // SetGameRule.
    let marks: Vec<usize> = [&plain, &op0, &l1, &l2].iter().map(|c| c.mark()).collect();
    l1.send(set_game_rule(&[("minecraft:pvp", "false")]));
    sync(b, &l1, marks[2]).await;
    idle(b, 3).await;
    for (c, m) in [&plain, &op0, &l1, &l2].iter().zip(&marks) {
        let ev = c.events_since(*m);
        let k = keyed(&ev);
        assert!(
            !k.iter().any(|(key, _)| key == "commands.gamerule.set"),
            "level-1 SetGameRule must be ignored (no echo); {} got {k:?}",
            c.st().name
        );
    }
    let marks: Vec<usize> = [&plain, &op0, &l1, &l2].iter().map(|c| c.mark()).collect();
    l2.send(set_game_rule(&[("minecraft:pvp", "false")]));
    wait_events(b, &l2, marks[3], 10, "commands.gamerule.set echo", |ev| {
        keyed(ev).iter().any(|(k, _)| k == "commands.gamerule.set")
    })
    .await;
    idle(b, 3).await;
    let echo = (
        "commands.gamerule.set".to_owned(),
        vec!["pvp".to_owned(), "false".to_owned()],
    );
    for (i, c) in [&plain, &op0, &l1, &l2].iter().enumerate() {
        let got: Vec<_> = keyed(&c.events_since(marks[i]))
            .into_iter()
            .filter(|(k, _)| k == "commands.gamerule.set")
            .collect();
        let want = if i == 0 { vec![] } else { vec![echo.clone()] };
        assert_eq!(
            got,
            want,
            "{}: gamerule echo goes to every ops.json entry (PlayerList.isOp), not to the plain player",
            c.st().name
        );
    }

    // ChangeDifficulty and LockDifficulty.
    let marks: Vec<usize> = [&plain, &op0, &l1, &l2].iter().map(|c| c.mark()).collect();
    l1.send(change_difficulty(3));
    l1.send(lock_difficulty(true));
    sync(b, &l1, marks[2]).await;
    idle(b, 3).await;
    for (c, m) in [&plain, &op0, &l1, &l2].iter().zip(&marks) {
        let d = difficulties(&c.events_since(*m));
        assert!(
            d.is_empty(),
            "level-1 difficulty packets must be ignored; {} got {d:?}",
            c.st().name
        );
    }
    let marks: Vec<usize> = [&plain, &op0, &l1, &l2].iter().map(|c| c.mark()).collect();
    l2.send(change_difficulty(3));
    wait_events(b, &l2, marks[3], 10, "ChangeDifficulty(3)", |ev| {
        !difficulties(ev).is_empty()
    })
    .await;
    l2.send(lock_difficulty(true));
    wait_events(b, &l2, marks[3], 10, "ChangeDifficulty(3, locked)", |ev| {
        difficulties(ev).len() >= 2
    })
    .await;
    idle(b, 3).await;
    for (c, m) in [&plain, &op0, &l1, &l2].iter().zip(&marks) {
        assert_eq!(
            difficulties(&c.events_since(*m)),
            vec![(3, false), (3, true)],
            "{}: level-2 change then lock reach every player",
            c.st().name
        );
    }

    // ChangeGameMode.
    let m = l1.mark();
    l1.send(change_game_mode(1));
    let ev = sync(b, &l1, m).await;
    assert!(
        game_mode_events(&ev).is_empty(),
        "level 1: ChangeGameMode ignored\n{}",
        fmt_events(&ev)
    );
    let m = l2.mark();
    l2.send(change_game_mode(1));
    let ev = wait_events(b, &l2, m, 10, "GameEvent CHANGE_GAME_MODE", |ev| {
        !game_mode_events(ev).is_empty()
    })
    .await;
    assert_eq!(game_mode_events(&ev), vec![1.0], "level 2: creative");
    for c in [&plain, &op0, &l1, &l2] {
        c.assert_healthy();
    }
}

/// VANILLA: module docs (`canUseGameMasterBlocks`; `BaseCommandBlock.save`
///   writes `Command`; `MinecartCommandBlock` saves its command block).
/// EXPECT: with both players creative: SetCommandBlock at a command block
///   from level 1 → [`advMode.notAllowed`]; from level 2 →
///   [`advMode.setCommand.success` ["say hi"]]. SetCommandMinecart from
///   level 1 → [`advMode.notAllowed`], and the cart's `Command` (read with a
///   level-2 entity tag query) stays ""; from level 2 →
///   [`advMode.setCommand.success` ["say cart"]] (handler 722-724, non-empty
///   command, `command_blocks_work` true) and `Command` = "say cart".
/// DETECTS: game-master blocks usable at level 1, creative-only gate
///   without the level check, minecart edits applied despite the refusal.
async fn game_master_blocks_need_level_2(b: &Backend) {
    let l1 = join_at(b, "BMod1", 1).await;
    let l2 = join_at(b, "BGm2", 2).await;
    set_mode(b, &l1, "BMod1", 1).await;
    set_mode(b, &l2, "BGm2", 1).await;
    let cb_pos = [6, 64, 6];
    super::edge_cmds_support::console(
        b,
        "setblock 6 64 6 minecraft:command_block",
        "Changed the block",
    )
    .await;
    let m = l2.mark();
    super::edge_cmds_support::console(
        b,
        "summon minecraft:command_block_minecart 3.5 64 3.5 {NoGravity:1b}",
        "Summoned new ",
    )
    .await;
    let kind = vanilla::entity_type("command_block_minecart");
    let ev = wait_events(b, &l2, m, 10, "AddEntity command_block_minecart", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == kind))
    })
    .await;
    let cart = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == kind => Some(id),
            _ => None,
        })
        .unwrap();
    idle(b, 3).await;
    let not_allowed = vec![("advMode.notAllowed".to_owned(), vec![])];

    let m = l1.mark();
    l1.send(set_command_block(cb_pos, "say hi", MODE_REDSTONE, 1));
    assert_eq!(
        keyed(&sync(b, &l1, m).await),
        not_allowed,
        "level 1 SetCommandBlock"
    );
    let m = l2.mark();
    l2.send(set_command_block(cb_pos, "say hi", MODE_REDSTONE, 1));
    assert_eq!(
        keyed(&sync(b, &l2, m).await),
        vec![(
            "advMode.setCommand.success".to_owned(),
            vec!["say hi".to_owned()]
        )],
        "level 2 SetCommandBlock"
    );

    let m = l1.mark();
    l1.send(set_command_minecart(cart, "say nope", true));
    assert_eq!(
        keyed(&sync(b, &l1, m).await),
        not_allowed,
        "level 1 SetCommandMinecart"
    );
    let m = l2.mark();
    l2.send(entity_tag_query(41, cart));
    let ev = wait_events(b, &l2, m, 10, "TagQuery 41", |ev| {
        !tag_queries(ev).is_empty()
    })
    .await;
    let tag = &tag_queries(&ev)[0].1;
    assert_eq!(
        tag.get("Command"),
        Some(&Nbt::String(String::new())),
        "level-1 SetCommandMinecart must not change the command: {tag:?}"
    );
    let m = l2.mark();
    l2.send(set_command_minecart(cart, "say cart", true));
    let ev = sync(b, &l2, m).await;
    assert_eq!(
        keyed(&ev),
        vec![(
            "advMode.setCommand.success".to_owned(),
            vec!["say cart".to_owned()]
        )],
        "level 2 SetCommandMinecart"
    );
    let m = l2.mark();
    l2.send(entity_tag_query(42, cart));
    let ev = wait_events(b, &l2, m, 10, "TagQuery 42", |ev| {
        !tag_queries(ev).is_empty()
    })
    .await;
    let tag = &tag_queries(&ev)[0].1;
    assert_eq!(
        tag.get("Command"),
        Some(&Nbt::String("say cart".into())),
        "level-2 SetCommandMinecart stores the command: {tag:?}"
    );
    l1.assert_healthy();
    l2.assert_healthy();
}

/// VANILLA: module docs (`ServerDebugSubscribers.hasRequiredPermissions`
///   = `PlayerList.isOp`; `RemoteSampleLogger` DebugSample of 4 longs,
///   type TICK_TIME 0, while `dedicated_server_tick_time` has a
///   subscriber).
/// EXPECT: all four request `dedicated_server_tick_time` (registry id 0);
///   the `ops.json` level-0 entry, level 1 and level 2 each receive at least
///   3 DebugSample packets shaped (4, 0); the plain player receives none.
/// DETECTS: debug subscriptions gated on a permission level (level 0 or 1
///   operators refused) or open to non-operators.
async fn debug_subscriptions_need_an_op_entry_at_any_level(b: &Backend) {
    let plain = join_at(b, "DPlain", 0).await;
    let op0 = join_at(b, "DOp0", 0).await;
    let l1 = join_at(b, "DMod1", 1).await;
    let l2 = join_at(b, "DGm2", 2).await;
    let pm = plain.mark();
    plain.send(debug_subscriptions(&[DEBUG_DEDICATED_SERVER_TICK_TIME]));
    sync(b, &plain, pm).await;
    for c in [&op0, &l1, &l2] {
        let m = c.mark();
        c.send(debug_subscriptions(&[DEBUG_DEDICATED_SERVER_TICK_TIME]));
        let ev = wait_events(b, c, m, 40, "3 DebugSample", |ev| {
            debug_samples(ev).len() >= 3
        })
        .await;
        let s = debug_samples(&ev);
        assert!(
            s.iter().all(|x| *x == (4, 0)),
            "{}: sample shape {s:?}",
            c.st().name
        );
    }
    let ev = plain.events_since(pm);
    assert!(
        debug_samples(&ev).is_empty(),
        "plain player (no ops.json entry) must get no DebugSample\n{}",
        fmt_events(&ev)
    );
    for c in [&plain, &op0, &l1, &l2] {
        c.assert_healthy();
    }
}

dual_with! {
    gamemaster_packet_gates_at_level_1_versus_2 => gamemaster_packet_gates() [handler_options()];
    command_block_and_minecart_edits_need_level_2_and_creative => game_master_blocks_need_level_2()
        [StockOptions::default().op("BMod1", 1).op("BGm2", 2)];
    debug_subscriptions_reach_every_ops_entry_including_level_0 => debug_subscriptions_need_an_op_entry_at_any_level()
        [StockOptions::default().op("DOp0", 0).op("DMod1", 1).op("DGm2", 2)];
}
