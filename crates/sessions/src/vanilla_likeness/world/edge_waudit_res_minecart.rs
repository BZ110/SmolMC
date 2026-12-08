//! Serverbound SetCommandMinecart (World audit, residual slice). Status:
//! awaiting independent validation.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `server/network/ServerGamePacketListenerImpl.java`
//!   `handleSetCommandMinecart` 700-727: `canUseGameMasterBlocks` (`Player`
//!   1838-1840: `abilities.instabuild` AND GAMEMASTERS) else system message
//!   `advMode.notAllowed`; `packet.getCommandBlock(level)` is null unless
//!   the entity id is a `MinecartCommandBlock` → nothing; otherwise
//!   `setCommand`, `setTrackOutput`, then `onUpdated` only when
//!   `ServerLevel.isCommandBlockEnabled` (rule `command_blocks_work`), and
//!   for a non-empty command `advMode.setCommand.success` or
//!   `advMode.setCommand.disabled` [command].
//! - `network/protocol/game/ServerboundSetCommandMinecartPacket.java`:
//!   VarInt entity, String command, Boolean trackOutput.
//! - `world/entity/vehicle/minecart/MinecartCommandBlock.java`
//!   `MinecartCommandBase.onUpdated` 125-128 sets `DATA_ID_COMMAND_NAME`
//!   (STRING) and `DATA_ID_LAST_OUTPUT`. Entity data index of the command:
//!   `Entity` 0-7, `VehicleEntity` 8-10 (hurt, hurt dir, damage),
//!   `AbstractMinecart` 11-12 (display block, display offset),
//!   `MinecartCommandBlock` 13 = command name, 14 = last output. A changed
//!   value is dirty and reaches trackers through `ServerEntity.sendChanges`
//!   (`getEntityData().isDirty()`); `SynchedEntityData.set` ignores equal
//!   values (the unchanged empty last output is not re-sent).
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;
use crate::vanilla_likeness::vanilla::play_sb as sb;

use super::edge_cmds_support::{dual, idle, op, run_key, wait_events};
use super::edge_session_support::position;
use super::edge_social_support::{args, chats, set_mode};
use super::edge_waudit_net_support::sync;

/// `MinecartCommandBlock.DATA_ID_COMMAND_NAME` (see module docs).
const COMMAND_INDEX: u8 = 13;

/// `ServerboundSetCommandMinecartPacket` (see module docs).
fn set_command_minecart(entity: i32, command: &str, track_output: bool) -> Vec<u8> {
    Wr::packet(sb::SET_COMMAND_MINECART)
        .varint(entity)
        .string(command)
        .bool(track_output)
        .finish()
}

async fn join(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    b.quiet().await;
    position(b, &c).await;
    c
}

fn keyed(ev: &[Event]) -> Vec<(String, Vec<String>)> {
    chats(ev)
        .iter()
        .map(|t| (t.translate_key().unwrap_or("").to_owned(), args(t)))
        .collect()
}

/// Values of entity data `index` of `id` in `ev`, in order.
fn data_values(ev: &[Event], id: i32, index: u8) -> Vec<MetaValue> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => Some(values),
            _ => None,
        })
        .flat_map(|v| {
            v.iter()
                .filter(|(k, _)| *k == index)
                .map(|(_, x)| x.clone())
        })
        .collect()
}

/// Summons `kind` with an operator command and returns its id as seen by `c`.
async fn summon(b: &Backend, c: &Client, kind: &str, pos: &str) -> i32 {
    let m = c.mark();
    run_key(
        b,
        c,
        &format!("summon minecraft:{kind} {pos}"),
        "commands.summon.success",
    )
    .await;
    let k = vanilla::entity_type(kind);
    let added = |ev: &[Event]| {
        ev.iter().find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == k => Some(id),
            _ => None,
        })
    };
    let ev = wait_events(b, c, m, 20, &format!("{kind} added"), |ev| {
        added(ev).is_some()
    })
    .await;
    added(&ev).unwrap()
}

/// VANILLA: module docs.
/// EXPECT, each packet followed by the UseItemOn sentinel
///   (`edge_waudit_net_support::sync`):
///   1 survival operator → exactly [`advMode.notAllowed`];
///   2 creative non-operator → exactly [`advMode.notAllowed`];
///   3 creative operator, unknown entity id → no message;
///   4 creative operator, id of a plain minecart → no message;
///   5 creative operator, command minecart, `say hi` → exactly
///     [`advMode.setCommand.success` ["say hi"]], and within 10 ticks the
///     operator (a tracker) receives entity data 13 = "say hi" for the cart;
///   6 empty command → no message, entity data 13 = "" arrives;
///   7 after `gamerule command_blocks_work false`, `say bye` → exactly
///     [`advMode.setCommand.disabled` ["say bye"]] and no entity data 13
///     within 10 ticks (`onUpdated` skipped).
/// DETECTS: missing creative or permission gate, accepting other entities,
///   feedback for an empty command, ignoring `command_blocks_work`, not
///   syncing the stored command to trackers.
async fn set_command_minecart_paths(b: &Backend) {
    let o = join(b, "CartOp").await;
    op(b, &o).await;
    let n = join(b, "CartPlain").await;
    let cart = summon(b, &o, "command_block_minecart", "6.5 64 6.5").await;
    let plain = summon(b, &o, "minecart", "8.5 64 6.5").await;
    let not_allowed = vec![("advMode.notAllowed".to_owned(), vec![])];

    let m = o.mark();
    o.send(set_command_minecart(cart, "say hi", true));
    assert_eq!(
        keyed(&sync(b, &o, m).await),
        not_allowed,
        "1: survival operator"
    );

    set_mode(b, &n, "CartPlain", 1).await;
    let m = n.mark();
    n.send(set_command_minecart(cart, "say hi", true));
    assert_eq!(
        keyed(&sync(b, &n, m).await),
        not_allowed,
        "2: creative non-operator"
    );

    set_mode(b, &o, "CartOp", 1).await;
    let m = o.mark();
    o.send(set_command_minecart(999_999, "say hi", true));
    assert_eq!(keyed(&sync(b, &o, m).await), vec![], "3: unknown entity id");

    let m = o.mark();
    o.send(set_command_minecart(plain, "say hi", true));
    assert_eq!(keyed(&sync(b, &o, m).await), vec![], "4: plain minecart");
    assert!(
        data_values(&o.events_since(m), cart, COMMAND_INDEX).is_empty(),
        "1-4 must not change the command cart's data"
    );

    let m = o.mark();
    o.send(set_command_minecart(cart, "say hi", true));
    assert_eq!(
        keyed(&sync(b, &o, m).await),
        vec![(
            "advMode.setCommand.success".to_owned(),
            vec!["say hi".to_owned()]
        )],
        "5: stored"
    );
    let ev = wait_events(b, &o, m, 10, "5: command data synced", |ev| {
        !data_values(ev, cart, COMMAND_INDEX).is_empty()
    })
    .await;
    assert_eq!(
        data_values(&ev, cart, COMMAND_INDEX),
        vec![MetaValue::String("say hi".into())],
        "5: entity data 13\n{}",
        fmt_events(&ev)
    );

    let m = o.mark();
    o.send(set_command_minecart(cart, "", true));
    assert_eq!(
        keyed(&sync(b, &o, m).await),
        vec![],
        "6: empty command, no message"
    );
    let ev = wait_events(b, &o, m, 10, "6: empty command synced", |ev| {
        !data_values(ev, cart, COMMAND_INDEX).is_empty()
    })
    .await;
    assert_eq!(
        data_values(&ev, cart, COMMAND_INDEX),
        vec![MetaValue::String(String::new())],
        "6: entity data 13"
    );

    run_key(
        b,
        &o,
        "gamerule command_blocks_work false",
        "commands.gamerule.set",
    )
    .await;
    let m = o.mark();
    o.send(set_command_minecart(cart, "say bye", true));
    assert_eq!(
        keyed(&sync(b, &o, m).await),
        vec![(
            "advMode.setCommand.disabled".to_owned(),
            vec!["say bye".to_owned()]
        )],
        "7: command blocks disabled"
    );
    idle(b, 10).await;
    let ev = o.events_since(m);
    assert!(
        data_values(&ev, cart, COMMAND_INDEX).is_empty(),
        "7: no data sync without onUpdated\n{}",
        fmt_events(&ev)
    );
    o.assert_healthy();
    n.assert_healthy();
}

dual! {
    set_command_minecart_gates_feedback_and_data_sync => set_command_minecart_paths();
}
