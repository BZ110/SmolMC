//! `/bossbar` edge cases: every colour and style ordinal, value/max clamping
//! and no-op progress, names, visibility (packets suppressed while hidden,
//! full re-add on show), player-set changes, queries, lists, errors and the
//! re-add on reconnect. Awaiting independent validation.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `server/commands/BossBarCommands.java`: `unchanged` errors for equal
//!   value, max, colour, style, name, visibility and player set;
//!   `value` takes `integer(0)`, `max` `integer(1)`; `create.failed` for an
//!   existing id, `commands.bossbar.unknown` for a missing one; `get` and
//!   `list` replies.
//! - `server/bossevents/CustomBossEvent.java`: new bar WHITE / PROGRESS,
//!   value 0, max 100; `setValue`/`setMax` → `setProgress(clamp(value / max,
//!   0, 1))` (float division); `setPlayers` 97-187; `onPlayerConnect` re-adds
//!   a remembered player UUID; `onPlayerDisconnect` forgets only the
//!   connection.
//! - `server/level/ServerBossEvent.java`: `setProgress`/`setColor`/
//!   `setOverlay`/`setName` broadcast only on a change and only while
//!   visible (`broadcast` 101-112); `setVisible` sends ADD or REMOVE to every
//!   player; `addPlayer`/`removePlayer` send ADD/REMOVE only while visible.
//! - `world/BossEvent.java`: `BossBarColor` PINK 0, BLUE 1, RED 2, GREEN 3,
//!   YELLOW 4, PURPLE 5, WHITE 6; `BossBarOverlay` PROGRESS 0, NOTCHED_6 1,
//!   NOTCHED_10 2, NOTCHED_12 3, NOTCHED_20 4.
//! - `network/protocol/game/ClientboundBossEventPacket.java`: operations
//!   0 add (name, progress, colour, overlay, property flags darken 1 /
//!   music 2 / fog 4), 1 remove, 2 progress, 3 name, 4 style, 5 properties.
use super::edge_social_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};

#[derive(Clone, Debug, PartialEq)]
struct Bar {
    op: i32,
    name: Option<String>,
    progress: Option<f32>,
    color: Option<i32>,
    overlay: Option<i32>,
    flags: Option<u8>,
}

fn bars(ev: &[Event]) -> Vec<([u8; 16], Bar)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::BossEvent {
                id,
                op,
                name,
                progress,
                color,
                overlay,
                flags,
            } => Some((
                *id,
                Bar {
                    op: *op,
                    name: name.as_ref().map(|t| t.plain()),
                    progress: *progress,
                    color: *color,
                    overlay: *overlay,
                    flags: *flags,
                },
            )),
            _ => None,
        })
        .collect()
}

fn ops(ev: &[Event]) -> Vec<Bar> {
    bars(ev).into_iter().map(|(_, b)| b).collect()
}

fn add(name: &str, progress: f32, color: i32, overlay: i32) -> Bar {
    Bar {
        op: 0,
        name: Some(name.into()),
        progress: Some(progress),
        color: Some(color),
        overlay: Some(overlay),
        flags: Some(0),
    }
}
fn remove() -> Bar {
    Bar {
        op: 1,
        name: None,
        progress: None,
        color: None,
        overlay: None,
        flags: None,
    }
}
fn progress(p: f32) -> Bar {
    Bar {
        op: 2,
        progress: Some(p),
        ..remove()
    }
}
fn rename(n: &str) -> Bar {
    Bar {
        op: 3,
        name: Some(n.into()),
        ..remove()
    }
}
fn style(color: i32, overlay: i32) -> Bar {
    Bar {
        op: 4,
        color: Some(color),
        overlay: Some(overlay),
        ..remove()
    }
}

/// `/bossbar <a>` with feedback `key`; `c` must see exactly `expect`.
async fn bb(b: &Backend, op: &Client, a: &str, key: &str, expect: Vec<Bar>) -> Vec<Event> {
    let ev = cmd(b, op, &format!("bossbar {a}"), key).await;
    assert_eq!(
        ops(&ev),
        expect,
        "`/bossbar {a}` boss events:\n{}",
        fmt_events(&ev)
    );
    ev
}

const S: &str = "commands.bossbar.set";

/// Creates `edge:<id>` named `name` and shows it to the operator.
async fn shown(b: &Backend, op: &Client, id: &str, name: &str) {
    bb(
        b,
        op,
        &format!("add edge:{id} \"{name}\""),
        "commands.bossbar.create.success",
        vec![],
    )
    .await;
    bb(
        b,
        op,
        &format!("set edge:{id} players SocialOp"),
        &format!("{S}.players.success.some"),
        vec![add(name, 0.0, 6, 0)],
    )
    .await;
}

/// VANILLA: `BossBarCommands.createBar` / `getBossBar`,
///   `CustomBossEvent` defaults, `ServerBossEvent.addPlayer`.
/// EXPECT: `add` sends nothing; showing it sends ADD("Bar", 0.0, WHITE 6,
///   PROGRESS 0, flags 0); a second `add edge:b1` fails
///   `commands.bossbar.create.failed[edge:b1]`; `set`/`remove` on
///   `edge:nope` fail `commands.bossbar.unknown[edge:nope]`; none of the
///   failures send a boss event.
/// DETECTS: wrong defaults or property flags, overwriting on duplicate add.
async fn add_defaults_errors(b: &Backend) {
    let op = op_join(b, OP).await;
    shown(b, &op, "b1", "Bar").await;
    bb(
        b,
        &op,
        "add edge:b1 \"Other\"",
        "commands.bossbar.create.failed",
        vec![],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:nope value 1",
        "commands.bossbar.unknown",
        vec![],
    )
    .await;
    bb(
        b,
        &op,
        "remove edge:nope",
        "commands.bossbar.unknown",
        vec![],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `BossBarCommands.setColor`/`setStyle`, `ServerBossEvent.
///   setColor`/`setOverlay` (UPDATE_STYLE with both fields).
/// EXPECT: `color white` and `style progress` (the defaults) fail
///   `set.color.unchanged` / `set.style.unchanged` with no packet; pink,
///   blue, red, green, yellow, purple, white send UPDATE_STYLE(0..=6, current
///   overlay); notched_6/10/12/20 and progress send UPDATE_STYLE(white 6,
///   1..=4, then 0).
/// DETECTS: wrong ordinals, missing unchanged checks, style packets that
///   reset the other field.
async fn colors_styles(b: &Backend) {
    let op = op_join(b, OP).await;
    shown(b, &op, "c", "C").await;
    bb(
        b,
        &op,
        "set edge:c color white",
        &format!("{S}.color.unchanged"),
        vec![],
    )
    .await;
    for (i, c) in ["pink", "blue", "red", "green", "yellow", "purple", "white"]
        .iter()
        .enumerate()
    {
        bb(
            b,
            &op,
            &format!("set edge:c color {c}"),
            &format!("{S}.color.success"),
            vec![style(i as i32, 0)],
        )
        .await;
    }
    bb(
        b,
        &op,
        "set edge:c style progress",
        &format!("{S}.style.unchanged"),
        vec![],
    )
    .await;
    for (s, id) in [
        ("notched_6", 1),
        ("notched_10", 2),
        ("notched_12", 3),
        ("notched_20", 4),
        ("progress", 0),
    ] {
        bb(
            b,
            &op,
            &format!("set edge:c style {s}"),
            &format!("{S}.style.success"),
            vec![style(6, id)],
        )
        .await;
    }
    op.assert_healthy();
}

/// VANILLA: `BossBarCommands.setValue`/`setMax` (unchanged errors,
///   `integer(0)`/`integer(1)`), `CustomBossEvent.setValue`/`setMax`,
///   `ServerBossEvent.setProgress` (no packet when the clamped progress is
///   equal), `getValue`/`getMax`.
/// EXPECT: value 0 → `set.value.unchanged`; 150 → UPDATE_PROGRESS 1.0
///   (clamped); 200 → success but no packet (still 1.0); max 400 → 0.5; max
///   400 → `set.max.unchanged`; value 1 → 1/400 (f32); max 1 → 1.0; max 0
///   and value -1 → `argument.integer.low`; `get value` → 1, `get max` → 1.
/// DETECTS: unclamped progress, packets for no-op progress changes, raw
///   integer progress, accepting max 0.
async fn value_max(b: &Backend) {
    let op = op_join(b, OP).await;
    shown(b, &op, "v", "V").await;
    bb(
        b,
        &op,
        "set edge:v value 0",
        &format!("{S}.value.unchanged"),
        vec![],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:v value 150",
        &format!("{S}.value.success"),
        vec![progress(1.0)],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:v value 200",
        &format!("{S}.value.success"),
        vec![],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:v max 400",
        &format!("{S}.max.success"),
        vec![progress(0.5)],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:v max 400",
        &format!("{S}.max.unchanged"),
        vec![],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:v value 1",
        &format!("{S}.value.success"),
        vec![progress(1.0f32 / 400.0f32)],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:v max 1",
        &format!("{S}.max.success"),
        vec![progress(1.0)],
    )
    .await;
    bb(b, &op, "set edge:v max 0", "argument.integer.low", vec![]).await;
    bb(
        b,
        &op,
        "set edge:v value -1",
        "argument.integer.low",
        vec![],
    )
    .await;
    for (q, key) in [
        ("value", "commands.bossbar.get.value"),
        ("max", "commands.bossbar.get.max"),
    ] {
        let ev = bb(b, &op, &format!("get edge:v {q}"), key, vec![]).await;
        assert_eq!(int_arg(&feedback(&ev, key), 1), 1, "`get {q}`");
    }
    op.assert_healthy();
}

/// VANILLA: `BossBarCommands.setName`, `ServerBossEvent.setName`
///   (UPDATE_NAME).
/// EXPECT: name "New" → UPDATE_NAME("New") and `set.name.success`; the same
///   name again → `set.name.unchanged`, no packet.
/// DETECTS: renames sent as full re-adds, duplicate name packets.
async fn rename_bar(b: &Backend) {
    let op = op_join(b, OP).await;
    shown(b, &op, "n", "Old").await;
    bb(
        b,
        &op,
        "set edge:n name \"New\"",
        &format!("{S}.name.success"),
        vec![rename("New")],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:n name \"New\"",
        &format!("{S}.name.unchanged"),
        vec![],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `ServerBossEvent.setVisible`/`broadcast`/`removePlayer`,
///   `BossBarCommands.setVisible`/`getVisible`/`removeBar`.
/// EXPECT: visible false → REMOVE and `set.visible.success.hidden`; again →
///   `set.visibility.unchanged.hidden`; while hidden, colour red, value 50
///   and name "Hid" succeed without packets and `get visible` replies
///   `get.visible.hidden`; visible true → ADD("Hid", 0.5, RED 2, 0) and
///   `set.visible.success.visible`; again → `set.visibility.unchanged.visible`;
///   hidden again and removed → only the hide's REMOVE.
/// DETECTS: updates leaking while hidden, a stale re-add, a second REMOVE.
async fn visibility(b: &Backend) {
    let op = op_join(b, OP).await;
    shown(b, &op, "h", "Vis").await;
    bb(
        b,
        &op,
        "set edge:h visible false",
        &format!("{S}.visible.success.hidden"),
        vec![remove()],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:h visible false",
        &format!("{S}.visibility.unchanged.hidden"),
        vec![],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:h color red",
        &format!("{S}.color.success"),
        vec![],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:h value 50",
        &format!("{S}.value.success"),
        vec![],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:h name \"Hid\"",
        &format!("{S}.name.success"),
        vec![],
    )
    .await;
    bb(
        b,
        &op,
        "get edge:h visible",
        "commands.bossbar.get.visible.hidden",
        vec![],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:h visible true",
        &format!("{S}.visible.success.visible"),
        vec![add("Hid", 0.5, 2, 0)],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:h visible true",
        &format!("{S}.visibility.unchanged.visible"),
        vec![],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:h visible false",
        &format!("{S}.visible.success.hidden"),
        vec![remove()],
    )
    .await;
    bb(
        b,
        &op,
        "remove edge:h",
        "commands.bossbar.remove.success",
        vec![],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `CustomBossEvent.setPlayers` (diff of UUID sets),
///   `BossBarCommands.setPlayers`/`getPlayers`.
/// EXPECT: `players @a` (SocialOp, BarViewer) → ADD to both; `players
///   SocialOp` → REMOVE to BarViewer only; repeated → `set.players.unchanged`;
///   `players` (none) → REMOVE to SocialOp, `set.players.success.none`;
///   repeated → unchanged; `get players` → `get.players.none`.
/// DETECTS: re-adding kept players, removing everyone on a partial change,
///   missing unchanged detection.
async fn players(b: &Backend) {
    let op = op_join(b, OP).await;
    let v = plain_join(b, "BarViewer").await;
    bb(
        b,
        &op,
        "add edge:p \"P\"",
        "commands.bossbar.create.success",
        vec![],
    )
    .await;
    let mv = v.mark();
    bb(
        b,
        &op,
        "set edge:p players @a",
        &format!("{S}.players.success.some"),
        vec![add("P", 0.0, 6, 0)],
    )
    .await;
    assert_eq!(
        ops(&v.events_since(mv)),
        vec![add("P", 0.0, 6, 0)],
        "viewer ADD"
    );
    let mv = v.mark();
    bb(
        b,
        &op,
        "set edge:p players SocialOp",
        &format!("{S}.players.success.some"),
        vec![],
    )
    .await;
    assert_eq!(ops(&v.events_since(mv)), vec![remove()], "viewer REMOVE");
    bb(
        b,
        &op,
        "set edge:p players SocialOp",
        &format!("{S}.players.unchanged"),
        vec![],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:p players",
        &format!("{S}.players.success.none"),
        vec![remove()],
    )
    .await;
    bb(
        b,
        &op,
        "set edge:p players",
        &format!("{S}.players.unchanged"),
        vec![],
    )
    .await;
    bb(
        b,
        &op,
        "get edge:p players",
        "commands.bossbar.get.players.none",
        vec![],
    )
    .await;
    op.assert_healthy();
    v.assert_healthy();
}

/// VANILLA: `BossBarCommands.listBars`/`getPlayers`.
/// EXPECT: no bars → `list.bars.none`; two bars → `list.bars.some` with 2;
///   after showing one to SocialOp, `get players` → `get.players.some` with
///   count 1.
/// DETECTS: wrong list branches or counts.
async fn lists(b: &Backend) {
    let op = op_join(b, OP).await;
    bb(b, &op, "list", "commands.bossbar.list.bars.none", vec![]).await;
    shown(b, &op, "l1", "L1").await;
    bb(
        b,
        &op,
        "add edge:l2 \"L2\"",
        "commands.bossbar.create.success",
        vec![],
    )
    .await;
    let ev = bb(b, &op, "list", "commands.bossbar.list.bars.some", vec![]).await;
    assert_eq!(
        int_arg(&feedback(&ev, "commands.bossbar.list.bars.some"), 0),
        2
    );
    let k = "commands.bossbar.get.players.some";
    let ev = bb(b, &op, "get edge:l1 players", k, vec![]).await;
    assert_eq!(int_arg(&feedback(&ev, k), 1), 1);
    op.assert_healthy();
}

/// VANILLA: `PlayerList.placeNewPlayer` 201 (`CustomBossEvents.
///   onPlayerConnect` → `CustomBossEvent.onPlayerConnect`: a remembered UUID
///   is re-added), `PlayerList.remove` 337 (`onPlayerDisconnect` keeps the
///   UUID).
/// EXPECT: BarViewer, shown green bar "R" at value 30, reconnects and
///   receives ADD with the same bar UUID, "R", progress 0.3 (30f/100f),
///   GREEN 3, PROGRESS 0, flags 0; SocialOp receives no boss event.
/// DETECTS: forgetting bar membership on disconnect, a new bar identity,
///   stale state on re-add.
async fn reconnect(b: &Backend) {
    let op = op_join(b, OP).await;
    let v = plain_join(b, "BarViewer").await;
    bb(
        b,
        &op,
        "add edge:r \"R\"",
        "commands.bossbar.create.success",
        vec![],
    )
    .await;
    let ev = cmd(
        b,
        &op,
        "bossbar set edge:r players @a",
        &format!("{S}.players.success.some"),
    )
    .await;
    let id = bars(&ev)[0].0;
    cmd(
        b,
        &op,
        "bossbar set edge:r color green",
        &format!("{S}.color.success"),
    )
    .await;
    cmd(
        b,
        &op,
        "bossbar set edge:r value 30",
        &format!("{S}.value.success"),
    )
    .await;
    v.disconnect().await;
    b.quiet().await;
    b.tick(3).await;
    let mo = op.mark();
    let v = plain_join(b, "BarViewer").await;
    b.tick(2).await;
    assert_eq!(
        bars(&v.events_since(0)),
        vec![(id, add("R", 30.0f32 / 100.0f32, 3, 0))],
        "re-added bar on reconnect"
    );
    assert!(ops(&op.events_since(mo)).is_empty(), "operator unaffected");
    op.assert_healthy();
    v.assert_healthy();
}

social_cases! {
    bossbar_add_defaults_duplicate_and_unknown: add_defaults_errors();
    bossbar_every_color_and_style_ordinal: colors_styles();
    bossbar_value_max_clamp_and_noop_progress: value_max();
    bossbar_rename_and_unchanged: rename_bar();
    bossbar_hidden_suppresses_updates_and_readds: visibility();
    bossbar_player_set_diff_and_unchanged: players();
    bossbar_list_and_get_players: lists();
    bossbar_readded_to_reconnecting_member: reconnect();
}
