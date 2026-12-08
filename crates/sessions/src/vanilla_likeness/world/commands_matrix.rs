//! Vanilla 26.3 parity matrix for server commands, target selectors, and
//! operator permission boundaries.
//!
//! Status: **Awaiting validation**.

use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb};

fn send_move(c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
}

fn send_move_rot(c: &Client, pos: [f64; 3], yaw: f32, pitch: f32, on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![
        out::move_pos_rot(pos, yaw, pitch, on_ground),
        out::client_tick_end(),
    ]);
}

fn item_count(c: &Client, name: &str) -> i32 {
    c.st()
        .inventory
        .iter()
        .filter(|s| !s.is_empty() && s.name() == name)
        .map(|s| s.count)
        .sum()
}

fn latest_clock_ticks(ev: &[Event]) -> Option<i64> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::SetTime { clocks, .. } if !clocks.is_empty() => Some(clocks[0].1),
        _ => None,
    })
}

fn event_mentions(e: &Event, needle: &str) -> bool {
    match &e.pkt {
        Cb::SystemChat { text, .. } => text.plain().contains(needle),
        Cb::Other { id, .. } if *id == cb::PLAYER_CHAT || *id == cb::DISGUISED_CHAT => {
            e.raw.windows(needle.len()).any(|w| w == needle.as_bytes())
        }
        _ => false,
    }
}

/// Decodes `ClientboundTickingStatePacket` (`network/protocol/game/ClientboundTickingStatePacket.java:13-24`):
/// `FLOAT tickRate`, `BOOL isFrozen`.
fn decode_ticking_state(raw: &[u8]) -> Option<(f32, bool)> {
    let mut r = Rd::new(raw);
    let rate = r.f32().ok()?;
    let frozen = r.bool().ok()?;
    r.finish().ok()?;
    Some((rate, frozen))
}

/// Decodes `ClientboundTickingStepPacket` (`network/protocol/game/ClientboundTickingStepPacket.java:13-23`):
/// `VAR_INT tickSteps`.
fn decode_ticking_step(raw: &[u8]) -> Option<i32> {
    let mut r = Rd::new(raw);
    let steps = r.varint().ok()?;
    r.finish().ok()?;
    Some(steps)
}

#[derive(Debug, PartialEq)]
struct TeamPacket {
    name: String,
    method: i8,
    color: Option<i32>,
    options: Option<u8>,
    players: Vec<String>,
}

/// Decodes `ClientboundSetPlayerTeamPacket` (`network/protocol/game/ClientboundSetPlayerTeamPacket.java:51-89, 149-155`).
fn decode_set_player_team(raw: &[u8]) -> Option<TeamPacket> {
    let mut r = Rd::new(raw);
    let name = r.string().ok()?;
    let method = r.i8().ok()?;
    let (color, options) = if method == 0 || method == 2 {
        let _display = r.text().ok()?;
        let _prefix = r.text().ok()?;
        let _suffix = r.text().ok()?;
        let _nametag_vis = r.varint().ok()?;
        let _collision = r.varint().ok()?;
        let color = r.optional(|r| r.varint()).ok()?;
        let opts = r.u8().ok()?;
        (color, Some(opts))
    } else {
        (None, None)
    };
    let players = if method == 0 || method == 3 || method == 4 {
        let n = r.varint().ok()?;
        let mut out = Vec::with_capacity(n.max(0) as usize);
        for _ in 0..n {
            out.push(r.string().ok()?);
        }
        out
    } else {
        Vec::new()
    };
    r.finish().ok()?;
    Some(TeamPacket {
        name,
        method,
        color,
        options,
        players,
    })
}

#[derive(Debug)]
struct DisguisedChat {
    message: String,
    /// Registry index in `minecraft:chat_type`, if sent by registry holder ID.
    chat_type_index: Option<i32>,
    /// Translation key from inline `ChatTypeDecoration`, if sent inline (holder 0).
    inline_key: Option<String>,
}

fn skip_decoration(r: &mut Rd<'_>) -> Option<String> {
    let key = r.string().ok()?;
    let n = r.varint().ok()?;
    for _ in 0..n {
        r.varint().ok()?;
    }
    r.nbt().ok()?;
    Some(key)
}

/// Decodes `ClientboundDisguisedChatPacket` (`network/protocol/game/ClientboundDisguisedChatPacket.java:13`,
/// `network/chat/ChatType.java:24-25, 65`, `network/chat/ChatTypeDecoration.java:20`).
fn decode_disguised_chat(raw: &[u8]) -> Option<DisguisedChat> {
    let mut r = Rd::new(raw);
    let message = r.text().ok()?.plain();
    let holder = r.varint().ok()?;
    let (chat_type_index, inline_key) = if holder == 0 {
        let chat_key = skip_decoration(&mut r)?;
        let _narration_key = skip_decoration(&mut r)?;
        (None, Some(chat_key))
    } else {
        (Some(holder - 1), None)
    };
    let _sender_name = r.text().ok()?;
    let _target_name = r.optional(|r| r.text()).ok()?;
    r.finish().ok()?;
    Some(DisguisedChat {
        message,
        chat_type_index,
        inline_key,
    })
}

// ===========================================================================
// /scoreboard
// ===========================================================================

/// VANILLA: `server/commands/ScoreboardCommand.java:119-136, 452-464, 520-544`,
/// `server/ServerScoreboard.java:96-117, 156-163, 200-278`, `world/scores/DisplaySlot.java:9`:
/// `objectives add <name> dummy` creates the objective; `objectives setdisplay sidebar <name>`
/// starts tracking it and broadcasts `ClientboundSetObjectivePacket(method=0)` followed by
/// `ClientboundSetDisplayObjectivePacket(slot=1 /* SIDEBAR */, name)`; `objectives remove <name>`
/// stops tracking and broadcasts `ClientboundSetObjectivePacket(method=1)`.
/// EXPECT: exact feedback keys and `SetObjective(0)`, `SetDisplayObjective(1)`, `SetObjective(1)` packets.
/// DETECTS: missing objective tracking, wrong `DisplaySlot::SIDEBAR` ordinal (must be 1), or leaked objective on remove.
#[tokio::test(start_paused = true)]
async fn scoreboard_objectives_add_setdisplay_sidebar_and_remove() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("ScoreOp").await;
    s.grant_operator(&op).await;

    s.command_feedback(
        &op,
        "scoreboard objectives add pts dummy",
        "commands.scoreboard.objectives.add.success[",
        5,
    )
    .await;

    let mark_disp = op.mark();
    s.command_feedback(
        &op,
        "scoreboard objectives setdisplay sidebar pts",
        "commands.scoreboard.objectives.display.set[",
        5,
    )
    .await;
    s.tick(2).await;
    let ev_disp = op.events_since(mark_disp);
    assert!(
        ev_disp
            .iter()
            .any(|e| matches!(&e.pkt, Cb::SetObjective { name, method: 0, .. } if name == "pts")),
        "setdisplay sidebar must emit SetObjective(method=0, name=pts):\n{}",
        fmt_events(&ev_disp)
    );
    assert!(
        ev_disp
            .iter()
            .any(|e| matches!(&e.pkt, Cb::SetDisplayObjective { slot: 1, name } if name == "pts")),
        "setdisplay sidebar must emit SetDisplayObjective(slot=1, name=pts):\n{}",
        fmt_events(&ev_disp)
    );

    let mark_rem = op.mark();
    s.command_feedback(
        &op,
        "scoreboard objectives remove pts",
        "commands.scoreboard.objectives.remove.success[",
        5,
    )
    .await;
    s.tick(2).await;
    let ev_rem = op.events_since(mark_rem);
    assert!(
        ev_rem
            .iter()
            .any(|e| matches!(&e.pkt, Cb::SetObjective { name, method: 1, .. } if name == "pts")),
        "objectives remove must emit SetObjective(method=1, name=pts):\n{}",
        fmt_events(&ev_rem)
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/ScoreboardCommand.java:141-152, 309-337, 369-399`,
/// `server/ServerScoreboard.java:60-67, 86-93`:
/// for a tracked objective, `players set/add/remove` broadcast `ClientboundSetScorePacket`
/// with the new score, and `players reset <target> <objective>` broadcasts
/// `ClientboundResetScorePacket(owner, Some(objective))`.
/// EXPECT: `set 10` -> score 10, `add 5` -> score 15, `remove 3` -> score 12,
///   `reset` -> `ResetScore { owner: "ScorePlayer", objective: Some("pts") }`.
/// DETECTS: wrong arithmetic on add/remove, missing `SetScore`, or missing `ResetScore`.
#[tokio::test(start_paused = true)]
async fn scoreboard_players_set_add_remove_and_reset() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("ScorePlayer").await;
    s.grant_operator(&op).await;

    s.command_feedback(
        &op,
        "scoreboard objectives add pts dummy",
        "commands.scoreboard.objectives.add.success[",
        5,
    )
    .await;
    s.command_feedback(
        &op,
        "scoreboard objectives setdisplay sidebar pts",
        "commands.scoreboard.objectives.display.set[",
        5,
    )
    .await;

    let m1 = op.mark();
    s.command_feedback(
        &op,
        "scoreboard players set ScorePlayer pts 10",
        "commands.scoreboard.players.set.success.single[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m1).iter().any(|e| matches!(&e.pkt, Cb::SetScore { owner, objective, score: 10 } if owner == "ScorePlayer" && objective == "pts")),
        "expected SetScore(ScorePlayer, pts, 10)"
    );

    let m2 = op.mark();
    s.command_feedback(
        &op,
        "scoreboard players add ScorePlayer pts 5",
        "commands.scoreboard.players.add.success.single[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m2).iter().any(|e| matches!(&e.pkt, Cb::SetScore { owner, objective, score: 15 } if owner == "ScorePlayer" && objective == "pts")),
        "expected SetScore(ScorePlayer, pts, 15)"
    );

    let m3 = op.mark();
    s.command_feedback(
        &op,
        "scoreboard players remove ScorePlayer pts 3",
        "commands.scoreboard.players.remove.success.single[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m3).iter().any(|e| matches!(&e.pkt, Cb::SetScore { owner, objective, score: 12 } if owner == "ScorePlayer" && objective == "pts")),
        "expected SetScore(ScorePlayer, pts, 12)"
    );

    let m4 = op.mark();
    s.command_feedback(
        &op,
        "scoreboard players reset ScorePlayer pts",
        "commands.scoreboard.players.reset.specific.single[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m4).iter().any(|e| matches!(&e.pkt, Cb::ResetScore { owner, objective: Some(obj) } if owner == "ScorePlayer" && obj == "pts")),
        "expected ResetScore(ScorePlayer, Some(pts))"
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/ScoreboardCommand.java:163-165, 249-270`,
/// `commands/arguments/OperationArgument.java:57-77`:
/// `+=` adds source to target, `=` assigns source to target, and `><` swaps
/// target and source scores atomically.
/// EXPECT: starting with `Alpha=10, Beta=4`, `Alpha += Beta` -> `Alpha=14`;
///   `Gamma = Alpha` -> `Gamma=14`; `Alpha >< Beta` -> `Alpha=4, Beta=14`.
/// DETECTS: broken scoreboard arithmetic operators or non-atomic `><` swap overwriting both with one value.
#[tokio::test(start_paused = true)]
async fn scoreboard_players_operation_add_assign_and_swap() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("MathOp").await;
    s.grant_operator(&op).await;

    s.command_feedback(
        &op,
        "scoreboard objectives add pts dummy",
        "commands.scoreboard.objectives.add.success[",
        5,
    )
    .await;
    s.command_feedback(
        &op,
        "scoreboard objectives setdisplay sidebar pts",
        "commands.scoreboard.objectives.display.set[",
        5,
    )
    .await;
    s.command_feedback(
        &op,
        "scoreboard players set Alpha pts 10",
        "commands.scoreboard.players.set.success.single[",
        5,
    )
    .await;
    s.command_feedback(
        &op,
        "scoreboard players set Beta pts 4",
        "commands.scoreboard.players.set.success.single[",
        5,
    )
    .await;

    let m_add = op.mark();
    s.command_feedback(
        &op,
        "scoreboard players operation Alpha pts += Beta pts",
        "commands.scoreboard.players.operation.success.single[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_add).iter().any(|e| matches!(&e.pkt, Cb::SetScore { owner, objective, score: 14 } if owner == "Alpha" && objective == "pts")),
        "Alpha += Beta must yield SetScore(Alpha, pts, 14)"
    );

    let m_eq = op.mark();
    s.command_feedback(
        &op,
        "scoreboard players operation Gamma pts = Alpha pts",
        "commands.scoreboard.players.operation.success.single[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_eq).iter().any(|e| matches!(&e.pkt, Cb::SetScore { owner, objective, score: 14 } if owner == "Gamma" && objective == "pts")),
        "Gamma = Alpha must yield SetScore(Gamma, pts, 14)"
    );

    let m_swap = op.mark();
    s.command_feedback(
        &op,
        "scoreboard players operation Alpha pts >< Beta pts",
        "commands.scoreboard.players.operation.success.single[",
        5,
    )
    .await;
    s.tick(1).await;
    let ev_swap = op.events_since(m_swap);
    assert!(
        ev_swap.iter().any(|e| matches!(&e.pkt, Cb::SetScore { owner, objective, score: 4 } if owner == "Alpha" && objective == "pts"))
            && ev_swap.iter().any(|e| matches!(&e.pkt, Cb::SetScore { owner, objective, score: 14 } if owner == "Beta" && objective == "pts")),
        "Alpha >< Beta must swap to Alpha=4 and Beta=14:\n{}",
        fmt_events(&ev_swap)
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/ScoreboardCommand.java:52, 533-535`:
/// adding an objective with an existing name throws `commands.scoreboard.objectives.add.duplicate`.
/// EXPECT: duplicate `scoreboard objectives add pts dummy` replies `commands.scoreboard.objectives.add.duplicate`.
/// DETECTS: silently overwriting an existing objective and wiping its scores.
#[tokio::test(start_paused = true)]
async fn scoreboard_duplicate_objective_fails() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("DupOp").await;
    s.grant_operator(&op).await;

    s.command_feedback(
        &op,
        "scoreboard objectives add pts dummy",
        "commands.scoreboard.objectives.add.success[",
        5,
    )
    .await;
    s.command_feedback(
        &op,
        "scoreboard objectives add pts dummy",
        "commands.scoreboard.objectives.add.duplicate",
        5,
    )
    .await;
    op.assert_healthy();
}

// ===========================================================================
// /bossbar
// ===========================================================================

/// VANILLA: `server/commands/BossBarCommands.java:57-61, 95-98, 237-255, 273-297`,
/// `server/bossevents/CustomBossEvent.java:30-35`, `server/level/ServerBossEvent.java:115-140`,
/// `world/BossEvent.java:91-120`:
/// `bossbar add` creates a bar with `progress=0.0`, `color=WHITE(6)`, `overlay=PROGRESS(0)`, no players.
/// `bossbar set <id> players @a` sends `ClientboundBossEventPacket` ADD (`op=0`);
/// `bossbar remove <id>` calls `removeAllPlayers()` and sends REMOVE (`op=1`) with the same UUID.
/// EXPECT: `BossEvent(op=0)` with name containing `"Raid"`, `progress=0.0`, `color=6`, `overlay=0`,
///   then `BossEvent(op=1)` with the same UUID on remove.
/// DETECTS: missing bossbar packet delivery, wrong default color/progress, or mismatched remove UUID.
#[tokio::test(start_paused = true)]
async fn bossbar_add_players_and_remove_emits_add_and_remove_packets() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("BossOp").await;
    s.grant_operator(&op).await;

    s.command_feedback(
        &op,
        "bossbar add custom:raid \"Raid\"",
        "commands.bossbar.create.success[",
        5,
    )
    .await;

    let m_add = op.mark();
    s.command_feedback(
        &op,
        "bossbar set custom:raid players @a",
        "commands.bossbar.set.players.success.some[",
        5,
    )
    .await;
    s.tick(2).await;
    let ev_add = op.events_since(m_add);
    let bar_uuid = ev_add
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::BossEvent {
                id,
                op: 0,
                name: Some(n),
                progress: Some(p),
                color: Some(6),
                overlay: Some(0),
                ..
            } if n.plain().contains("Raid") && p.abs() < 1e-5 => Some(*id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "expected BossEvent ADD(op=0, Raid, progress=0, WHITE=6, PROGRESS=0):\n{}",
                fmt_events(&ev_add)
            )
        });

    let m_rem = op.mark();
    s.command_feedback(
        &op,
        "bossbar remove custom:raid",
        "commands.bossbar.remove.success[",
        5,
    )
    .await;
    s.tick(2).await;
    let ev_rem = op.events_since(m_rem);
    assert!(
        ev_rem
            .iter()
            .any(|e| matches!(e.pkt, Cb::BossEvent { id, op: 1, .. } if id == bar_uuid)),
        "bossbar remove must emit BossEvent REMOVE(op=1) for bar UUID:\n{}",
        fmt_events(&ev_rem)
    );
    op.assert_healthy();
}

/// VANILLA: `server/bossevents/CustomBossEvent.java:77-87`, `server/level/ServerBossEvent.java:29-35`:
/// `setValue(v)` sets `progress = clamp(v / max, 0, 1)` and broadcasts `UPDATE_PROGRESS` (`op=2`);
/// `setMax(m)` recomputes `progress = clamp(value / m, 0, 1)` and broadcasts `UPDATE_PROGRESS` (`op=2`).
/// EXPECT: default `max=100`, `set value 50` -> `BossEvent(op=2, progress=0.5)`,
///   then `set max 200` -> `BossEvent(op=2, progress=0.25)`.
/// DETECTS: unscaled raw integer progress, stale progress after max change, or missing `op=2` packet.
#[tokio::test(start_paused = true)]
async fn bossbar_set_value_and_max_updates_progress_ratio() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("BarValOp").await;
    s.grant_operator(&op).await;

    s.command_feedback(
        &op,
        "bossbar add custom:hp \"HP\"",
        "commands.bossbar.create.success[",
        5,
    )
    .await;
    s.command_feedback(
        &op,
        "bossbar set custom:hp players @a",
        "commands.bossbar.set.players.success.some[",
        5,
    )
    .await;

    let m_val = op.mark();
    s.command_feedback(
        &op,
        "bossbar set custom:hp value 50",
        "commands.bossbar.set.value.success[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_val).iter().any(|e| matches!(e.pkt, Cb::BossEvent { op: 2, progress: Some(p), .. } if (p - 0.5).abs() < 1e-4)),
        "value 50 / default max 100 must emit BossEvent(op=2, progress=0.5)"
    );

    let m_max = op.mark();
    s.command_feedback(
        &op,
        "bossbar set custom:hp max 200",
        "commands.bossbar.set.max.success[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_max).iter().any(|e| matches!(e.pkt, Cb::BossEvent { op: 2, progress: Some(p), .. } if (p - 0.25).abs() < 1e-4)),
        "value 50 / new max 200 must emit BossEvent(op=2, progress=0.25)"
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/BossBarCommands.java:65-89, 199-221`,
/// `server/level/ServerBossEvent.java:39-56`, `world/BossEvent.java:93, 120`:
/// `BossBarColor.RED` has ordinal 2; `BossBarOverlay.NOTCHED_10` has ordinal 2.
/// Both `set color` and `set style` broadcast `UPDATE_STYLE` (`op=4`).
/// EXPECT: `set color red` -> `BossEvent(op=4, color=Some(2), overlay=Some(0))`;
///   `set style notched_10` -> `BossEvent(op=4, color=Some(2), overlay=Some(2))`.
/// DETECTS: wrong color/overlay enum ordinals or missing `UPDATE_STYLE` packet.
#[tokio::test(start_paused = true)]
async fn bossbar_set_color_and_style_emits_update_style() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("BarStyleOp").await;
    s.grant_operator(&op).await;

    s.command_feedback(
        &op,
        "bossbar add custom:st \"Style\"",
        "commands.bossbar.create.success[",
        5,
    )
    .await;
    s.command_feedback(
        &op,
        "bossbar set custom:st players @a",
        "commands.bossbar.set.players.success.some[",
        5,
    )
    .await;

    let m_col = op.mark();
    s.command_feedback(
        &op,
        "bossbar set custom:st color red",
        "commands.bossbar.set.color.success[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_col).iter().any(|e| matches!(
            e.pkt,
            Cb::BossEvent {
                op: 4,
                color: Some(2),
                overlay: Some(0),
                ..
            }
        )),
        "set color red must emit BossEvent(op=4, color=RED(2), overlay=PROGRESS(0))"
    );

    let m_sty = op.mark();
    s.command_feedback(
        &op,
        "bossbar set custom:st style notched_10",
        "commands.bossbar.set.style.success[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_sty).iter().any(|e| matches!(
            e.pkt,
            Cb::BossEvent {
                op: 4,
                color: Some(2),
                overlay: Some(2),
                ..
            }
        )),
        "set style notched_10 must emit BossEvent(op=4, color=RED(2), overlay=NOTCHED_10(2))"
    );
    op.assert_healthy();
}

// ===========================================================================
// /title
// ===========================================================================

/// VANILLA: `server/commands/TitleCommand.java:64-77, 101-113`:
/// `/title <targets> title|subtitle|actionbar <text>` sends `ClientboundSetTitleTextPacket`,
/// `ClientboundSetSubtitleTextPacket`, and `ClientboundSetActionBarTextPacket` respectively.
/// EXPECT: exact `SetTitleText`, `SetSubtitleText`, and `SetActionBarText` packets with matching plain text.
/// DETECTS: swapped title/subtitle/actionbar packet IDs or sending actionbar as SystemChat overlay instead of `SetActionBarText`.
#[tokio::test(start_paused = true)]
async fn title_subtitle_and_actionbar_emit_exact_text_packets() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("TitleOp").await;
    s.grant_operator(&op).await;

    let m1 = op.mark();
    s.command_feedback(
        &op,
        "title @s title \"Wave 1\"",
        "commands.title.show.title.single[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m1)
            .iter()
            .any(|e| matches!(&e.pkt, Cb::SetTitleText { text } if text.plain() == "Wave 1")),
        "expected SetTitleText(\"Wave 1\")"
    );

    let m2 = op.mark();
    s.command_feedback(
        &op,
        "title @s subtitle \"Defend\"",
        "commands.title.show.subtitle.single[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m2)
            .iter()
            .any(|e| matches!(&e.pkt, Cb::SetSubtitleText { text } if text.plain() == "Defend")),
        "expected SetSubtitleText(\"Defend\")"
    );

    let m3 = op.mark();
    s.command_feedback(
        &op,
        "title @s actionbar \"Ready\"",
        "commands.title.show.actionbar.single[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m3)
            .iter()
            .any(|e| matches!(&e.pkt, Cb::SetActionBarText { text } if text.plain() == "Ready")),
        "expected SetActionBarText(\"Ready\")"
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/TitleCommand.java:74-76, 115-117`:
/// `/title <targets> times <fadeIn> <stay> <fadeOut>` sends
/// `ClientboundSetTitlesAnimationPacket(fadeIn, stay, fadeOut)`.
/// EXPECT: `/title @s times 10 40 15` emits `SetTitlesAnimation { fade_in: 10, stay: 40, fade_out: 15 }`.
/// DETECTS: missing animation packet or swapped fade/stay field order.
#[tokio::test(start_paused = true)]
async fn title_times_emits_animation_packet() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("TimesOp").await;
    s.grant_operator(&op).await;

    let mark = op.mark();
    s.command_feedback(
        &op,
        "title @s times 10 40 15",
        "commands.title.times.single[",
        5,
    )
    .await;
    s.tick(1).await;
    let ev = op.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(
            e.pkt,
            Cb::SetTitlesAnimation {
                fade_in: 10,
                stay: 40,
                fade_out: 15
            }
        )),
        "expected SetTitlesAnimation(10, 40, 15):\n{}",
        fmt_events(&ev)
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/TitleCommand.java:64-68, 93-99`:
/// `/title <targets> clear` sends `ClientboundClearTitlesPacket(false)`;
/// `/title <targets> reset` sends `ClientboundClearTitlesPacket(true)`.
/// EXPECT: `clear` -> `ClearTitles { reset_times: false }`, `reset` -> `ClearTitles { reset_times: true }`.
/// DETECTS: inverted `reset_times` boolean or missing `ClearTitles` packet.
#[tokio::test(start_paused = true)]
async fn title_clear_and_reset_emit_clear_titles_packets() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("ClearTitleOp").await;
    s.grant_operator(&op).await;

    let m_clear = op.mark();
    s.command_feedback(&op, "title @s clear", "commands.title.cleared.single[", 5)
        .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_clear)
            .iter()
            .any(|e| matches!(e.pkt, Cb::ClearTitles { reset_times: false })),
        "title clear must emit ClearTitles {{ reset_times: false }}"
    );

    let m_reset = op.mark();
    s.command_feedback(&op, "title @s reset", "commands.title.reset.single[", 5)
        .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_reset)
            .iter()
            .any(|e| matches!(e.pkt, Cb::ClearTitles { reset_times: true })),
        "title reset must emit ClearTitles {{ reset_times: true }}"
    );
    op.assert_healthy();
}

// ===========================================================================
// /team
// ===========================================================================

/// VANILLA: `server/commands/TeamCommand.java:56-142, 224-236, 274-302`,
/// `server/ServerScoreboard.java:120-137, 166-186`,
/// `network/protocol/game/ClientboundSetPlayerTeamPacket.java:22-49`,
/// `world/scores/TeamColor.java:15` (`RED = 12`):
/// `team add` emits method 0, `team join` emits method 3, `team modify color red`
/// emits method 2 with `color = Some(12)`, `team leave` emits method 4, and
/// `team remove` emits method 1.
/// EXPECT: all five `SET_PLAYER_TEAM` packets decode cleanly with exact method, team name,
///   player list, and color id `12` (`TeamColor.RED`).
/// DETECTS: missing team replication, wrong `ClientboundSetPlayerTeamPacket` method byte, or wrong `TeamColor` ID.
#[tokio::test(start_paused = true)]
async fn team_add_join_color_leave_and_remove_lifecycle() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("TeamOp").await;
    s.grant_operator(&op).await;

    let m_add = op.mark();
    s.command_feedback(&op, "team add red", "commands.team.add.success[", 5)
        .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_add)
            .iter()
            .filter(|e| e.id == cb::SET_PLAYER_TEAM)
            .filter_map(|e| decode_set_player_team(&e.raw))
            .any(|p| p.name == "red" && p.method == 0 && p.options == Some(3)),
        "team add must emit SET_PLAYER_TEAM method=0 with default options=3 (friendlyFire|seeInvisibles)"
    );

    let m_join = op.mark();
    s.command_feedback(
        &op,
        "team join red TeamOp",
        "commands.team.join.success.single[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_join)
            .iter()
            .filter(|e| e.id == cb::SET_PLAYER_TEAM)
            .filter_map(|e| decode_set_player_team(&e.raw))
            .any(|p| p.name == "red" && p.method == 3 && p.players.iter().any(|n| n == "TeamOp")),
        "team join must emit SET_PLAYER_TEAM method=3 containing TeamOp"
    );

    let m_color = op.mark();
    s.command_feedback(
        &op,
        "team modify red color red",
        "commands.team.option.color.success[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_color)
            .iter()
            .filter(|e| e.id == cb::SET_PLAYER_TEAM)
            .filter_map(|e| decode_set_player_team(&e.raw))
            .any(|p| p.name == "red" && p.method == 2 && p.color == Some(12)),
        "team modify color red must emit SET_PLAYER_TEAM method=2 with TeamColor::RED(12)"
    );

    let m_leave = op.mark();
    s.command_feedback(
        &op,
        "team leave TeamOp",
        "commands.team.leave.success.single[",
        5,
    )
    .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_leave)
            .iter()
            .filter(|e| e.id == cb::SET_PLAYER_TEAM)
            .filter_map(|e| decode_set_player_team(&e.raw))
            .any(|p| p.name == "red" && p.method == 4 && p.players.iter().any(|n| n == "TeamOp")),
        "team leave must emit SET_PLAYER_TEAM method=4 containing TeamOp"
    );

    let m_rem = op.mark();
    s.command_feedback(&op, "team remove red", "commands.team.remove.success[", 5)
        .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_rem)
            .iter()
            .filter(|e| e.id == cb::SET_PLAYER_TEAM)
            .filter_map(|e| decode_set_player_team(&e.raw))
            .any(|p| p.name == "red" && p.method == 1),
        "team remove must emit SET_PLAYER_TEAM method=1"
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/TeamCommand.java:81-83, 196-210`,
/// `world/entity/Entity.java:2710-2715` (`doTeamsAllowDamage`),
/// `world/entity/player/Player.java:726-728` (`canHarmPlayer`),
/// `server/level/ServerPlayer.java:1110-1134`:
/// when two players share a team with `allowFriendlyFire == false`, `canHarmPlayer`
/// returns `false` and melee PvP attacks deal zero damage.
/// EXPECT: after `team modify blue friendlyFire false`, `AllyA` melee-attacking `AllyB`
///   produces NO `DamageEvent` and leaves `AllyB` at full `20.0` health.
/// DETECTS: PvP damage path ignoring team `friendlyFire` flag.
#[tokio::test(start_paused = true)]
async fn team_friendly_fire_false_blocks_same_team_pvp_melee() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let ally_a = s.join("AllyA").await;
    let ally_b = s.join("AllyB").await;
    s.grant_operator(&ally_a).await;

    s.command_feedback(&ally_a, "team add blue", "commands.team.add.success[", 5)
        .await;
    s.command_feedback(
        &ally_a,
        "team join blue AllyA",
        "commands.team.join.success.single[",
        5,
    )
    .await;
    s.command_feedback(
        &ally_a,
        "team join blue AllyB",
        "commands.team.join.success.single[",
        5,
    )
    .await;
    s.command_feedback(
        &ally_a,
        "team modify blue friendlyFire false",
        "commands.team.option.friendlyfire.disabled[",
        5,
    )
    .await;

    send_move_rot(&ally_a, [2.5, 64.0, 0.5], -90.0, 0.0, true);
    send_move(&ally_b, [4.0, 64.0, 0.5], true);
    s.tick(2).await;

    let mark_b = ally_b.mark();
    let target_id = ally_b.entity();
    ally_a.send(out::attack(target_id));
    s.tick(5).await;

    let ev_b = ally_b.events_since(mark_b);
    assert!(
        !ev_b
            .iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == target_id)),
        "friendlyFire=false must block same-team melee DamageEvent:\n{}",
        fmt_events(&ev_b)
    );
    let hp = ally_b.st().health.map(|h| h.0).unwrap_or(20.0);
    assert!(
        (hp - 20.0).abs() < 1e-4,
        "AllyB health must stay 20.0 when friendlyFire=false, got {hp}"
    );
    ally_a.assert_healthy();
    ally_b.assert_healthy();
}

/// VANILLA: `world/scores/PlayerTeam.java:207` (`allowFriendlyFire` defaults to `true`),
/// `world/entity/Entity.java:2710-2715`:
/// same-team players with `friendlyFire=true` CAN harm each other via melee PvP.
/// EXPECT: positive control — `AllyA` attacking teammate `AllyB` with default `friendlyFire=true`
///   emits `DamageEvent` and lowers `AllyB` health below `20.0`.
/// DETECTS: unconditionally blocking all same-team attacks regardless of `friendlyFire`.
#[tokio::test(start_paused = true)]
async fn team_friendly_fire_default_true_allows_same_team_pvp_melee() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let ally_a = s.join("SparA").await;
    let ally_b = s.join("SparB").await;
    s.grant_operator(&ally_a).await;

    s.command_feedback(&ally_a, "team add spar", "commands.team.add.success[", 5)
        .await;
    s.command_feedback(
        &ally_a,
        "team join spar SparA",
        "commands.team.join.success.single[",
        5,
    )
    .await;
    s.command_feedback(
        &ally_a,
        "team join spar SparB",
        "commands.team.join.success.single[",
        5,
    )
    .await;

    send_move_rot(&ally_a, [2.5, 64.0, 0.5], -90.0, 0.0, true);
    send_move(&ally_b, [4.0, 64.0, 0.5], true);
    s.tick(2).await;

    let mark_b = ally_b.mark();
    let target_id = ally_b.entity();
    ally_a.send(out::attack(target_id));
    s.until(
        &ally_b,
        8,
        "teammate damaged when friendlyFire=true",
        |st| {
            st.events[mark_b..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == target_id))
        },
    )
    .await;
    let hp = ally_b.st().health.map(|h| h.0).unwrap_or(20.0);
    assert!(
        hp < 20.0,
        "SparB must lose health when friendlyFire=true, got {hp}"
    );
    ally_a.assert_healthy();
    ally_b.assert_healthy();
}

// ===========================================================================
// /tag
// ===========================================================================

/// VANILLA: `server/commands/TagCommand.java:23-120`:
/// `/tag <targets> add <name>`, `/tag <targets> list`, `/tag <targets> remove <name>`
/// mutate `Entity.entityTags()` and reply with `commands.tag.{add,list,remove}.*`.
/// EXPECT: add `vip` -> `list` reports `vip` (`commands.tag.list.single.success`),
///   remove `vip` -> `list` reports empty (`commands.tag.list.single.empty`).
/// DETECTS: missing `/tag` command or failure to persist/remove entity tags.
#[tokio::test(start_paused = true)]
async fn tag_add_list_and_remove_lifecycle() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("TagOp").await;
    s.grant_operator(&op).await;

    s.command_feedback(&op, "tag @s add vip", "commands.tag.add.success.single[", 5)
        .await;
    let ev_list = s
        .command_feedback(&op, "tag @s list", "commands.tag.list.single.success[", 5)
        .await;
    assert!(
        ev_list.iter().any(|e| event_mentions(e, "vip")),
        "tag list must include added tag `vip`:\n{}",
        fmt_events(&ev_list)
    );
    s.command_feedback(
        &op,
        "tag @s remove vip",
        "commands.tag.remove.success.single[",
        5,
    )
    .await;
    s.command_feedback(&op, "tag @s list", "commands.tag.list.single.empty[", 5)
        .await;
    op.assert_healthy();
}

/// VANILLA: `commands/arguments/selector/options/EntitySelectorOptions.java:386-393`:
/// `tag=foo` matches entities whose `entityTags()` contain `"foo"`;
/// `tag=!foo` matches entities whose `entityTags()` do NOT contain `"foo"`.
/// EXPECT: with `Tagged` having tag `foo` and `Untagged` without it,
///   `give @a[tag=foo] apple 1` gives apple ONLY to `Tagged`, and
///   `give @a[tag=!foo] bread 1` gives bread ONLY to `Untagged`.
/// DETECTS: missing `tag=` selector option or broken `!` inversion on `tag=!foo`.
#[tokio::test(start_paused = true)]
async fn tag_positive_and_negated_selectors_filter_players() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let tagged = s.join("Tagged").await;
    let untagged = s.join("Untagged").await;
    s.grant_operator(&tagged).await;

    s.command_feedback(
        &tagged,
        "tag Tagged add foo",
        "commands.tag.add.success.single[",
        5,
    )
    .await;

    s.command_feedback(
        &tagged,
        "give @a[tag=foo] apple 1",
        "commands.give.success.single[",
        5,
    )
    .await;
    s.tick(2).await;
    assert_eq!(
        item_count(&tagged, "apple"),
        1,
        "Tagged must receive apple via @a[tag=foo]"
    );
    assert_eq!(
        item_count(&untagged, "apple"),
        0,
        "Untagged must NOT receive apple via @a[tag=foo]"
    );

    s.command_feedback(
        &tagged,
        "give @a[tag=!foo] bread 1",
        "commands.give.success.single[",
        5,
    )
    .await;
    s.tick(2).await;
    assert_eq!(
        item_count(&tagged, "bread"),
        0,
        "Tagged must NOT receive bread via @a[tag=!foo]"
    );
    assert_eq!(
        item_count(&untagged, "bread"),
        1,
        "Untagged must receive bread via @a[tag=!foo]"
    );

    tagged.assert_healthy();
    untagged.assert_healthy();
}

// ===========================================================================
// /setblock
// ===========================================================================

/// VANILLA: `server/commands/SetBlockCommand.java:39-41, 46-78`:
/// `/setblock <pos> <block> replace` replaces any existing block at `<pos>`.
/// EXPECT: stone at `[2, 64, 0]` is overwritten by `gold_block`.
/// DETECTS: failing to parse explicit `replace` mode or refusing to overwrite solid blocks.
#[tokio::test(start_paused = true)]
async fn setblock_replace_overwrites_existing_block() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("SetRepOp").await;
    s.grant_operator(&op).await;
    s.fixture_block([2, 64, 0], "stone", &[]).await;

    s.command_feedback(
        &op,
        "setblock 2 64 0 gold_block replace",
        "commands.setblock.success[",
        5,
    )
    .await;
    let gold = vanilla::default_state("gold_block");
    s.until(&op, 8, "gold_block replaced stone", |st| {
        st.block([2, 64, 0]) == Some(gold)
    })
    .await;
    op.assert_healthy();
}

/// VANILLA: `server/commands/SetBlockCommand.java:29-31, 37-39, 51-52`:
/// `/setblock <pos> <block> keep` checks `level.isEmptyBlock(pos)` and throws
/// `commands.setblock.failed` when the target is non-air.
/// EXPECT: `keep` on `stone` at `[2, 64, 0]` replies `commands.setblock.failed` and leaves `stone`;
///   `keep` on air at `[3, 64, 0]` replies `commands.setblock.success` and places `gold_block`.
/// DETECTS: `keep` overwriting non-air blocks or rejecting empty air cells.
#[tokio::test(start_paused = true)]
async fn setblock_keep_fails_on_non_air_and_succeeds_on_air() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("SetKeepOp").await;
    s.grant_operator(&op).await;
    let stone = vanilla::default_state("stone");
    let gold = vanilla::default_state("gold_block");
    s.fixture_block([2, 64, 0], "stone", &[]).await;
    s.until(&op, 8, "stone fixture synced", |st| {
        st.block([2, 64, 0]) == Some(stone)
    })
    .await;

    s.command_feedback(
        &op,
        "setblock 2 64 0 gold_block keep",
        "commands.setblock.failed",
        5,
    )
    .await;
    s.tick(2).await;
    assert_eq!(
        op.st().block([2, 64, 0]),
        Some(stone),
        "keep must leave existing stone intact"
    );

    s.command_feedback(
        &op,
        "setblock 3 64 0 gold_block keep",
        "commands.setblock.success[",
        5,
    )
    .await;
    s.until(&op, 8, "gold_block placed in air via keep", |st| {
        st.block([3, 64, 0]) == Some(gold)
    })
    .await;
    op.assert_healthy();
}

/// VANILLA: `server/commands/SetBlockCommand.java:35-37, 56-59`,
/// `world/level/Level.java:268-282` (`destroyBlock(pos, true)`),
/// `world/level/block/Block.java:496-502` (`levelEvent(null, 2001, pos, Block.getId(state))`):
/// `/setblock <pos> <block> destroy` destroys the existing block with resource drops
/// and emits `LevelEvent(2001, pos, oldBlockStateId)` before placing the new block.
/// EXPECT: replacing `oak_planks` at `[4, 64, 0]` with `glass` via `destroy` emits
///   `LevelEvent { kind: 2001, pos: [4, 64, 0], data: oak_planks_state }`, spawns an
///   `item` entity, and sets `[4, 64, 0]` to `glass`.
/// DETECTS: `destroy` silently replacing without `LevelEvent 2001` or without dropping loot.
#[tokio::test(start_paused = true)]
async fn setblock_destroy_breaks_block_with_level_event_2001_and_drop() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("SetDestOp").await;
    s.grant_operator(&op).await;
    let planks = vanilla::default_state("oak_planks");
    let glass = vanilla::default_state("glass");
    let item_kind = vanilla::entity_type("item");
    s.fixture_block([4, 64, 0], "oak_planks", &[]).await;
    s.until(&op, 8, "oak_planks synced", |st| {
        st.block([4, 64, 0]) == Some(planks)
    })
    .await;

    let mark = op.mark();
    s.command_feedback(
        &op,
        "setblock 4 64 0 glass destroy",
        "commands.setblock.success[",
        5,
    )
    .await;
    s.until(&op, 8, "glass placed after destroy", |st| {
        st.block([4, 64, 0]) == Some(glass)
    })
    .await;
    s.tick(2).await;

    let ev = op.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(e.pkt, Cb::LevelEvent { kind: 2001, pos: [4, 64, 0], data, .. } if data == planks)),
        "setblock destroy must emit LevelEvent(2001, [4,64,0], oak_planks={planks}):\n{}",
        fmt_events(&ev)
    );
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == item_kind)),
        "setblock destroy must drop an item entity for oak_planks:\n{}",
        fmt_events(&ev)
    );
    op.assert_healthy();
}

// ===========================================================================
// /fill
// ===========================================================================

/// VANILLA: `server/commands/FillCommand.java:53-63, 107`:
/// `/fill <from> <to> <block> replace <filter>` replaces only cells matching `<filter>`.
/// EXPECT: with `stone` at `[1, 64, 1]` and `dirt` at `[2, 64, 1]`,
///   `fill 1 64 1 2 64 1 gold_block replace stone` turns `[1, 64, 1]` into `gold_block`
///   and leaves `[2, 64, 1]` as `dirt`.
/// DETECTS: ignoring the `<filter>` predicate in `/fill ... replace <filter>`.
#[tokio::test(start_paused = true)]
async fn fill_replace_filter_only_replaces_matching_blocks() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("FillFiltOp").await;
    s.grant_operator(&op).await;
    let dirt = vanilla::default_state("dirt");
    let gold = vanilla::default_state("gold_block");
    s.fixture_block([1, 64, 1], "stone", &[]).await;
    s.fixture_block([2, 64, 1], "dirt", &[]).await;

    s.command_feedback(
        &op,
        "fill 1 64 1 2 64 1 gold_block replace stone",
        "commands.fill.success[",
        5,
    )
    .await;
    s.until(&op, 8, "filtered stone replaced", |st| {
        st.block([1, 64, 1]) == Some(gold)
    })
    .await;
    assert_eq!(
        op.st().block([2, 64, 1]),
        Some(dirt),
        "non-matching dirt must remain untouched"
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/FillCommand.java:63-67`:
/// `/fill <from> <to> <block> keep` fills only empty (`isEmptyBlock`) cells.
/// EXPECT: `dirt` at `[1, 64, 1]` stays `dirt` while air at `[2, 64, 1]` becomes `stone`.
/// DETECTS: `/fill ... keep` overwriting non-air blocks.
#[tokio::test(start_paused = true)]
async fn fill_keep_only_fills_air_blocks() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("FillKeepOp").await;
    s.grant_operator(&op).await;
    let dirt = vanilla::default_state("dirt");
    let stone = vanilla::default_state("stone");
    s.fixture_block([1, 64, 1], "dirt", &[]).await;

    s.command_feedback(
        &op,
        "fill 1 64 1 2 64 1 stone keep",
        "commands.fill.success[",
        5,
    )
    .await;
    s.until(&op, 8, "air cell filled with stone", |st| {
        st.block([2, 64, 1]) == Some(stone)
    })
    .await;
    assert_eq!(
        op.st().block([1, 64, 1]),
        Some(dirt),
        "fill keep must preserve existing dirt"
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/FillCommand.java:39, 75-77, 166-168`:
/// `Mode.HOLLOW` places the requested block on the outer 6 faces of the bounding box
/// and replaces every strict interior cell with `Blocks.AIR`.
/// EXPECT: after pre-filling `(1..=3, 64..=66, 1..=3)` with `dirt`,
///   `fill 1 64 1 3 66 3 stone hollow` turns the 26 shell cells into `stone` and
///   clears the interior `[2, 65, 2]` to `air` (`0`).
/// DETECTS: `hollow` failing to carve interior blocks to air or leaving gaps in the shell.
#[tokio::test(start_paused = true)]
async fn fill_hollow_builds_shell_and_clears_interior_to_air() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("FillHollowOp").await;
    s.grant_operator(&op).await;
    let stone = vanilla::default_state("stone");
    s.fixture_block([2, 65, 2], "dirt", &[]).await;

    s.command_feedback(
        &op,
        "fill 1 64 1 3 66 3 stone hollow",
        "commands.fill.success[",
        5,
    )
    .await;
    s.until(&op, 8, "hollow shell corner synced", |st| {
        st.block([3, 66, 3]) == Some(stone)
    })
    .await;

    let st = op.st();
    for x in 1..=3 {
        for y in 64..=66 {
            for z in 1..=3 {
                let expected = if x == 2 && y == 65 && z == 2 {
                    0
                } else {
                    stone
                };
                assert_eq!(
                    st.block([x, y, z]),
                    Some(expected),
                    "hollow cell [{x},{y},{z}]"
                );
            }
        }
    }
    drop(st);
    op.assert_healthy();
}

/// VANILLA: `server/commands/FillCommand.java:73-75, 164-166`:
/// `Mode.OUTLINE` places the requested block on the outer faces and returns `null`
/// for strict interior cells, leaving them unchanged.
/// EXPECT: `gold_block` at `[2, 65, 2]` survives `fill 1 64 1 3 66 3 stone outline`
///   while all 26 shell cells become `stone`.
/// DETECTS: `outline` clearing interior blocks like `hollow` or overwriting them with `stone`.
#[tokio::test(start_paused = true)]
async fn fill_outline_builds_shell_and_preserves_interior() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("FillOutOp").await;
    s.grant_operator(&op).await;
    let stone = vanilla::default_state("stone");
    let gold = vanilla::default_state("gold_block");
    s.fixture_block([2, 65, 2], "gold_block", &[]).await;

    s.command_feedback(
        &op,
        "fill 1 64 1 3 66 3 stone outline",
        "commands.fill.success[",
        5,
    )
    .await;
    s.until(&op, 8, "outline shell corner synced", |st| {
        st.block([3, 66, 3]) == Some(stone)
    })
    .await;

    let st = op.st();
    for x in 1..=3 {
        for y in 64..=66 {
            for z in 1..=3 {
                let expected = if x == 2 && y == 65 && z == 2 {
                    gold
                } else {
                    stone
                };
                assert_eq!(
                    st.block([x, y, z]),
                    Some(expected),
                    "outline cell [{x},{y},{z}]"
                );
            }
        }
    }
    drop(st);
    op.assert_healthy();
}

/// VANILLA: `server/commands/FillCommand.java:77-79, 168-170`, `world/level/Level.java:268-282`:
/// `Mode.DESTROY` calls `level.destroyBlock(pos, true)` on each cell before placing the
/// replacement block, emitting `LevelEvent(2001)` and dropping items.
/// EXPECT: `fill 4 64 1 5 64 1 glass destroy` over two `oak_planks` blocks emits
///   `LevelEvent(2001)` for both positions, drops item entities, and replaces both with `glass`.
/// DETECTS: `/fill ... destroy` skipping block destruction particles or drops.
#[tokio::test(start_paused = true)]
async fn fill_destroy_breaks_existing_blocks_with_level_event_and_drops() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("FillDestOp").await;
    s.grant_operator(&op).await;
    let planks = vanilla::default_state("oak_planks");
    let glass = vanilla::default_state("glass");
    let item_kind = vanilla::entity_type("item");
    s.fixture_block([4, 64, 1], "oak_planks", &[]).await;
    s.fixture_block([5, 64, 1], "oak_planks", &[]).await;
    s.until(&op, 8, "planks synced", |st| {
        st.block([5, 64, 1]) == Some(planks)
    })
    .await;

    let mark = op.mark();
    s.command_feedback(
        &op,
        "fill 4 64 1 5 64 1 glass destroy",
        "commands.fill.success[",
        5,
    )
    .await;
    s.until(&op, 8, "glass filled", |st| {
        st.block([4, 64, 1]) == Some(glass) && st.block([5, 64, 1]) == Some(glass)
    })
    .await;
    s.tick(2).await;

    let ev = op.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(e.pkt, Cb::LevelEvent { kind: 2001, pos: [4, 64, 1], data, .. } if data == planks))
            && ev.iter().any(|e| matches!(e.pkt, Cb::LevelEvent { kind: 2001, pos: [5, 64, 1], data, .. } if data == planks)),
        "fill destroy must emit LevelEvent(2001) for both destroyed planks:\n{}",
        fmt_events(&ev)
    );
    let dropped = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == item_kind))
        .count();
    assert!(
        dropped >= 2,
        "fill destroy of 2 planks must drop >= 2 item entities, got {dropped}"
    );
    op.assert_healthy();
}

// ===========================================================================
// /clone
// ===========================================================================

/// VANILLA: `server/commands/CloneCommands.java:118-267`:
/// `/clone <begin> <end> <destination>` copies every block in the inclusive bounding box
/// `BoundingBox.fromCorners(begin, end)` to `destination` offset by `dest - min(from)`
/// while leaving the source region intact (default `NORMAL` mode).
/// EXPECT: a 2x2x2 heterogeneous region at `(1..=2, 64..=65, 1..=2)` is replicated
///   cell-for-cell to `(6..=7, 64..=65, 1..=2)` and source cells remain unchanged.
/// DETECTS: off-by-one axis offsets, transposed X/Y/Z axes, or accidental destructive move.
#[tokio::test(start_paused = true)]
async fn clone_copies_2x2x2_region_accurately_to_destination() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("CloneOp").await;
    s.grant_operator(&op).await;

    let pattern: [([i32; 3], &str); 8] = [
        ([1, 64, 1], "stone"),
        ([2, 64, 1], "gold_block"),
        ([1, 64, 2], "iron_block"),
        ([2, 64, 2], "oak_planks"),
        ([1, 65, 1], "cobblestone"),
        ([2, 65, 1], "bricks"),
        ([1, 65, 2], "glass"),
        ([2, 65, 2], "diamond_block"),
    ];
    for &(pos, name) in &pattern {
        s.fixture_block(pos, name, &[]).await;
    }
    let last_state = vanilla::default_state("diamond_block");
    s.until(&op, 8, "source pattern synced", |st| {
        st.block([2, 65, 2]) == Some(last_state)
    })
    .await;

    s.command_feedback(
        &op,
        "clone 1 64 1 2 65 2 6 64 1",
        "commands.clone.success[",
        5,
    )
    .await;
    s.until(&op, 8, "cloned corner synced", |st| {
        st.block([7, 65, 2]) == Some(last_state)
    })
    .await;

    let st = op.st();
    for &(src, name) in &pattern {
        let want = vanilla::default_state(name);
        let dst = [src[0] + 5, src[1], src[2]];
        assert_eq!(
            st.block(dst),
            Some(want),
            "cloned destination {dst:?} must be {name}"
        );
        assert_eq!(
            st.block(src),
            Some(want),
            "source {src:?} must remain {name} in default clone mode"
        );
    }
    drop(st);
    op.assert_healthy();
}

// ===========================================================================
// /damage
// ===========================================================================

/// VANILLA: `server/commands/DamageCommand.java:27-49`:
/// `/damage <target> <amount> <damageType>` calls `target.hurtServer(level, new DamageSource(type), amount)`,
/// emitting `ClientboundDamageEventPacket` with the registry ID of `<damageType>` and
/// reducing target health by `<amount>` (for unarmored `minecraft:magic`).
/// EXPECT: `damage Victim 4 minecraft:magic` emits `DamageEvent { id: victim, source_type: magic_idx }`
///   and drops `Victim` health from `20.0` to `16.0`.
/// DETECTS: missing `/damage`, wrong `damage_type` registry lookup, or wrong damage amount.
#[tokio::test(start_paused = true)]
async fn damage_command_deals_exact_amount_and_damage_type() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("DmgOp").await;
    let victim = s.join("Victim").await;
    s.grant_operator(&op).await;

    let magic_idx = victim
        .st()
        .registry_index("minecraft:damage_type", "minecraft:magic")
        .expect("minecraft:magic in damage_type registry");
    let vid = victim.entity();
    let mark = victim.mark();

    s.command_feedback(
        &op,
        "damage Victim 4 minecraft:magic",
        "commands.damage.success[",
        5,
    )
    .await;
    s.until(&victim, 8, "DamageEvent for magic damage", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == vid && source_type == magic_idx))
    })
    .await;
    s.tick(1).await;
    let hp = victim.st().health.expect("health synced").0;
    assert!(
        (hp - 16.0).abs() < 1e-4,
        "expected health 16.0 after 4 magic damage, got {hp}"
    );
    op.assert_healthy();
    victim.assert_healthy();
}

// ===========================================================================
// /attribute
// ===========================================================================

/// VANILLA: `server/commands/AttributeCommand.java:48-60, 117-125, 149-155`:
/// `/attribute <target> minecraft:max_health base get` returns `commands.attribute.base_value.get.success`;
/// `/attribute <target> minecraft:max_health base set 30` updates `AttributeInstance.baseValue`
/// and syncs `ClientboundUpdateAttributesPacket` with `base = 30.0`.
/// EXPECT: `base get` reports `20`, `base set 30` emits `UpdateAttributes` for `max_health` with `base == 30.0`.
/// DETECTS: missing `/attribute`, wrong attribute registry mapping, or unsynced attribute base updates.
#[tokio::test(start_paused = true)]
async fn attribute_base_get_and_set_syncs_max_health() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("AttrOp").await;
    s.grant_operator(&op).await;

    let ev_get = s
        .command_feedback(
            &op,
            "attribute AttrOp minecraft:max_health base get",
            "commands.attribute.base_value.get.success[",
            5,
        )
        .await;
    assert!(
        ev_get.iter().any(|e| event_mentions(e, "20")),
        "default max_health base get must report 20:\n{}",
        fmt_events(&ev_get)
    );

    let max_health = vanilla::attribute("max_health");
    let eid = op.entity();
    let mark = op.mark();
    s.command_feedback(
        &op,
        "attribute AttrOp minecraft:max_health base set 30",
        "commands.attribute.base_value.set.success[",
        5,
    )
    .await;
    s.until(&op, 8, "UpdateAttributes max_health base=30", |st| {
        st.events[mark..].iter().any(|e| match &e.pkt {
            Cb::UpdateAttributes { id, values } if *id == eid => values
                .iter()
                .any(|v| v.attribute == max_health && (v.base - 30.0).abs() < 1e-6),
            _ => false,
        })
    })
    .await;
    op.assert_healthy();
}

/// VANILLA: `server/commands/AttributeCommand.java:60-70, 172-198`,
/// `world/entity/ai/attributes/AttributeModifier.java:28` (`ADD_VALUE = 0`):
/// `modifier add <id> <value> add_value` adds a permanent modifier and syncs it in
/// `ClientboundUpdateAttributesPacket`; `modifier remove <id>` removes it and resyncs.
/// EXPECT: `UpdateAttributes` includes `("custom:boost", 4.0, 0)` after add, and
///   omits `"custom:boost"` after remove.
/// DETECTS: missing attribute modifier support, wrong `Operation` ID, or stale modifier after removal.
#[tokio::test(start_paused = true)]
async fn attribute_modifier_add_and_remove_syncs_modifiers() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("AttrModOp").await;
    s.grant_operator(&op).await;

    let max_health = vanilla::attribute("max_health");
    let eid = op.entity();

    let m_add = op.mark();
    s.command_feedback(
        &op,
        "attribute AttrModOp minecraft:max_health modifier add custom:boost 4 add_value",
        "commands.attribute.modifier.add.success[",
        5,
    )
    .await;
    s.until(&op, 8, "UpdateAttributes includes custom:boost", |st| {
        st.events[m_add..].iter().any(|e| match &e.pkt {
            Cb::UpdateAttributes { id, values } if *id == eid => values.iter().any(|v| {
                v.attribute == max_health
                    && v.modifiers.iter().any(|(mid, amt, op_id)| {
                        mid == "custom:boost" && (*amt - 4.0).abs() < 1e-6 && *op_id == 0
                    })
            }),
            _ => false,
        })
    })
    .await;

    let m_rem = op.mark();
    s.command_feedback(
        &op,
        "attribute AttrModOp minecraft:max_health modifier remove custom:boost",
        "commands.attribute.modifier.remove.success[",
        5,
    )
    .await;
    s.until(&op, 8, "UpdateAttributes removes custom:boost", |st| {
        st.events[m_rem..].iter().any(|e| match &e.pkt {
            Cb::UpdateAttributes { id, values } if *id == eid => values.iter().any(|v| {
                v.attribute == max_health
                    && !v.modifiers.iter().any(|(mid, _, _)| mid == "custom:boost")
            }),
            _ => false,
        })
    })
    .await;
    op.assert_healthy();
}

// ===========================================================================
// /experience & /xp
// ===========================================================================

/// VANILLA: `server/commands/ExperienceCommand.java:30-46, 60-103`,
/// `world/entity/player/Player.java:1544-1546` (`getXpNeededForNextLevel` at level 2 = `7 + 2*2 = 11`):
/// `/experience add <p> 2 levels` sets `level = 2`; `/experience set <p> 5 points` sets
/// within-level progress to `5 / 11` and syncs `ClientboundSetExperiencePacket`.
/// EXPECT: `Experience { level: 2, .. }` after `add 2 levels`, then `Experience { level: 2, progress ≈ 5/11, .. }`
///   after `set 5 points`.
/// DETECTS: confusing levels vs points, wrong XP-per-level denominator, or missing `SetExperience` sync.
#[tokio::test(start_paused = true)]
async fn experience_add_levels_and_set_points_sync_experience_packet() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("XpOp").await;
    s.grant_operator(&op).await;

    let m_lvl = op.mark();
    s.command_feedback(
        &op,
        "experience add XpOp 2 levels",
        "commands.experience.add.levels.success.single[",
        5,
    )
    .await;
    s.until(&op, 8, "Experience level=2", |st| {
        st.events[m_lvl..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::Experience { level: 2, .. }))
    })
    .await;

    let m_pts = op.mark();
    s.command_feedback(
        &op,
        "experience set XpOp 5 points",
        "commands.experience.set.points.success.single[",
        5,
    )
    .await;
    s.until(&op, 8, "Experience progress=5/11 at level 2", |st| {
        st.events[m_pts..].iter().any(|e| {
            matches!(e.pkt, Cb::Experience { level: 2, progress, .. } if (progress - (5.0 / 11.0)).abs() < 1e-4)
        })
    })
    .await;
    op.assert_healthy();
}

/// VANILLA: `server/commands/ExperienceCommand.java:48, 89-103`,
/// `world/entity/player/Player.java:1489-1509, 1545`:
/// `/xp` redirects to `/experience`; adding 7 points at level 0 crosses the 7-XP threshold
/// to `level = 1, total = 7, progress = 0.0`, and `/xp query <p> levels` reports `1`.
/// EXPECT: `Experience { level: 1, total: 7, progress: 0.0 }` and `commands.experience.query.levels[XpAlias,1]`.
/// DETECTS: broken `/xp` alias redirect or off-by-one level-up threshold at 7 XP.
#[tokio::test(start_paused = true)]
async fn xp_alias_add_points_and_query_levels() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("XpAlias").await;
    s.grant_operator(&op).await;

    let mark = op.mark();
    s.command_feedback(
        &op,
        "xp add XpAlias 7 points",
        "commands.experience.add.points.success.single[",
        5,
    )
    .await;
    s.until(&op, 8, "Experience level=1 total=7", |st| {
        st.events[mark..].iter().any(|e| {
            matches!(e.pkt, Cb::Experience { level: 1, total: 7, progress } if progress.abs() < 1e-4)
        })
    })
    .await;

    let ev_q = s
        .command_feedback(
            &op,
            "xp query XpAlias levels",
            "commands.experience.query.levels[",
            5,
        )
        .await;
    assert!(
        ev_q.iter().any(|e| event_mentions(e, "1")),
        "xp query levels must report 1:\n{}",
        fmt_events(&ev_q)
    );
    op.assert_healthy();
}

// ===========================================================================
// /tick
// ===========================================================================

/// VANILLA: `server/commands/TickCommand.java:30-36, 61-119`,
/// `server/ServerTickRateManager.java:116-120`,
/// `network/protocol/game/ClientboundTickingStatePacket.java:9-24`:
/// `/tick query` reports running status and rate; `/tick rate 40` sets the tick rate to
/// `40.0` and broadcasts `ClientboundTickingStatePacket(40.0F, false)`.
/// EXPECT: `commands.tick.query.rate.running[` on query; `commands.tick.rate.success[` and
///   `TICKING_STATE(40.0, false)` on `tick rate 40`.
/// DETECTS: missing `/tick` command or missing/malformed `ClientboundTickingStatePacket`.
#[tokio::test(start_paused = true)]
async fn tick_query_and_rate_broadcast_ticking_state() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("TickOp").await;
    s.grant_operator(&op).await;

    s.command_feedback(&op, "tick query", "commands.tick.query.rate.running[", 5)
        .await;

    let mark = op.mark();
    s.command_feedback(&op, "tick rate 40", "commands.tick.rate.success[", 5)
        .await;
    s.tick(1).await;
    let ev = op.events_since(mark);
    assert!(
        ev.iter()
            .filter(|e| e.id == cb::TICKING_STATE)
            .filter_map(|e| decode_ticking_state(&e.raw))
            .any(|(rate, frozen)| (rate - 40.0).abs() < 1e-4 && !frozen),
        "tick rate 40 must emit ClientboundTickingStatePacket(40.0, false):\n{}",
        fmt_events(&ev)
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/TickCommand.java:36-44, 50-55, 136-172`,
/// `server/ServerTickRateManager.java:29-50`,
/// `network/protocol/game/ClientboundTickingStatePacket.java:9-24`,
/// `network/protocol/game/ClientboundTickingStepPacket.java:9-23`:
/// `/tick freeze` broadcasts `TickingState(rate, true)`; `/tick step 5` while frozen
/// broadcasts `TickingStep(5)`; `/tick unfreeze` broadcasts `TickingState(rate, false)`.
/// EXPECT: exact `TickingState(_, true)`, `TickingStep(5)`, and `TickingState(_, false)` packets.
/// DETECTS: broken freeze state toggle or missing `ClientboundTickingStepPacket`.
#[tokio::test(start_paused = true)]
async fn tick_freeze_step_and_unfreeze_broadcast_state_and_step_packets() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("FreezeOp").await;
    s.grant_operator(&op).await;

    let m_frz = op.mark();
    s.command_feedback(&op, "tick freeze", "commands.tick.status.frozen", 5)
        .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_frz)
            .iter()
            .filter(|e| e.id == cb::TICKING_STATE)
            .filter_map(|e| decode_ticking_state(&e.raw))
            .any(|(_, frozen)| frozen),
        "tick freeze must emit ClientboundTickingStatePacket(_, true)"
    );

    let m_step = op.mark();
    s.command_feedback(&op, "tick step 5", "commands.tick.step.success[", 5)
        .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_step)
            .iter()
            .filter(|e| e.id == cb::TICKING_STEP)
            .filter_map(|e| decode_ticking_step(&e.raw))
            .any(|steps| steps == 5),
        "tick step 5 must emit ClientboundTickingStepPacket(5)"
    );

    let m_unfrz = op.mark();
    s.command_feedback(&op, "tick unfreeze", "commands.tick.status.running", 5)
        .await;
    s.tick(1).await;
    assert!(
        op.events_since(m_unfrz)
            .iter()
            .filter(|e| e.id == cb::TICKING_STATE)
            .filter_map(|e| decode_ticking_state(&e.raw))
            .any(|(_, frozen)| !frozen),
        "tick unfreeze must emit ClientboundTickingStatePacket(_, false)"
    );
    op.assert_healthy();
}

// ===========================================================================
// /time
// ===========================================================================

/// VANILLA: `server/commands/TimeCommand.java:79-85, 189-207`,
/// `world/timeline/Timelines.java:45` (`DAY=1000, NOON=6000, NIGHT=13000, MIDNIGHT=18000`, period `24000`),
/// `world/clock/ClockTimeMarker.java:22-30`, `world/clock/ServerClockManager.java:90-143`:
/// `/time set day|noon|night|midnight` moves the overworld clock to the marker tick mod 24000
/// and broadcasts `ClientboundSetTimePacket` immediately.
/// EXPECT: each marker replies `commands.time.set.time_marker[` and emits `SetTime` with
///   `clock % 24000 == 1000 / 6000 / 13000 / 18000`.
/// DETECTS: wrong time marker tick constants or missing immediate `SetTime` broadcast.
#[tokio::test(start_paused = true)]
async fn time_set_day_noon_night_midnight_markers_update_clock() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("TimeMarkerOp").await;
    s.grant_operator(&op).await;

    for (marker, want_mod) in [
        ("day", 1000i64),
        ("noon", 6000),
        ("night", 13000),
        ("midnight", 18000),
    ] {
        let mark = op.mark();
        s.command_feedback(
            &op,
            &format!("time set {marker}"),
            "commands.time.set.time_marker[",
            5,
        )
        .await;
        s.tick(1).await;
        let ev = op.events_since(mark);
        let ticks = latest_clock_ticks(&ev).unwrap_or_else(|| {
            panic!(
                "time set {marker} must broadcast SetTime:\n{}",
                fmt_events(&ev)
            )
        });
        let got_mod = ticks.rem_euclid(24_000);
        assert!(
            (got_mod - want_mod).abs() <= 2,
            "time set {marker} must set clock mod 24000 to {want_mod}, got {got_mod} (total={ticks})"
        );
    }
    op.assert_healthy();
}

/// VANILLA: `server/commands/TimeCommand.java:71-73, 85-87, 93-101, 116-147, 177-187`,
/// `world/timeline/Timelines.java:25`:
/// `/time add <n>` advances total clock ticks; `/time query minecraft:day` queries the
/// 24000-tick day timeline (`commands.time.query.timeline`); `/time query gametime`
/// queries `ServerLevel.getGameTime()` (`commands.time.query.gametime`).
/// EXPECT: after `time set 100` and `time add 500`, `SetTime` shows `>= 600`,
///   `time query minecraft:day` replies `commands.time.query.timeline[`, and
///   `time query gametime` replies `commands.time.query.gametime[`.
/// DETECTS: broken `/time query gametime` or 26.3 timeline query path.
#[tokio::test(start_paused = true)]
async fn time_add_and_query_timeline_and_gametime() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("TimeQueryOp").await;
    s.grant_operator(&op).await;

    s.command_feedback(&op, "time set 100", "commands.time.set.absolute[", 5)
        .await;
    let mark = op.mark();
    s.command_feedback(&op, "time add 500", "commands.time.set.absolute[", 5)
        .await;
    s.tick(1).await;
    let ticks = latest_clock_ticks(&op.events_since(mark)).expect("SetTime after time add");
    assert!(
        ticks >= 600,
        "time set 100 + time add 500 must be >= 600, got {ticks}"
    );

    s.command_feedback(
        &op,
        "time query minecraft:day",
        "commands.time.query.timeline[",
        5,
    )
    .await;
    s.command_feedback(
        &op,
        "time query gametime",
        "commands.time.query.gametime[",
        5,
    )
    .await;
    op.assert_healthy();
}

// ===========================================================================
// /tell, /w, /me, /say, /seed
// ===========================================================================

/// VANILLA: `server/commands/MsgCommand.java:22-59`:
/// `/tell` and `/w` redirect to `/msg` (`LEVEL_ALL`, no op required) and send
/// `MSG_COMMAND_OUTGOING` to the sender and `MSG_COMMAND_INCOMING` only to the target.
/// EXPECT: non-op `Sender` using `/tell` and `/w` delivers each whisper to both
///   `Sender` and `Recv`, while bystander `Spy` receives neither.
/// DETECTS: missing `/tell` or `/w` aliases, missing sender echo, or whisper leakage to bystanders.
#[tokio::test(start_paused = true)]
async fn tell_and_w_aliases_deliver_private_whisper_to_sender_and_recipient_only() {
    let s = Server::start(Spec::survival()).await;
    let sender = s.join("WhisperSrc").await;
    let recv = s.join("WhisperDst").await;
    let spy = s.join("WhisperSpy").await;

    for (cmd, secret) in [
        ("tell WhisperDst secret_tell_11", "secret_tell_11"),
        ("w WhisperDst secret_w_22", "secret_w_22"),
    ] {
        let ms = sender.mark();
        let mr = recv.mark();
        let mspy = spy.mark();
        sender.send(out::chat_command(cmd));
        s.tick(3).await;

        let ev_s = sender.events_since(ms);
        let ev_r = recv.events_since(mr);
        let ev_spy = spy.events_since(mspy);
        assert!(
            ev_s.iter().any(|e| event_mentions(e, secret)),
            "`/{cmd}` must echo outgoing whisper to sender:\n{}",
            fmt_events(&ev_s)
        );
        assert!(
            ev_r.iter().any(|e| event_mentions(e, secret)),
            "`/{cmd}` must deliver incoming whisper to recipient:\n{}",
            fmt_events(&ev_r)
        );
        assert!(
            !ev_spy.iter().any(|e| event_mentions(e, secret)),
            "`/{cmd}` must NOT leak to bystander:\n{}",
            fmt_events(&ev_spy)
        );
    }
    sender.assert_healthy();
    recv.assert_healthy();
    spy.assert_healthy();
}

/// VANILLA: `server/commands/EmoteCommands.java:15-25` (`LEVEL_ALL`, `ChatType.EMOTE_COMMAND` -> `chat.type.emote`),
/// `server/commands/SayCommand.java:15-25` (`LEVEL_GAMEMASTERS`, `ChatType.SAY_COMMAND` -> `chat.type.announcement`),
/// `commands/arguments/MessageArgument.java:53-57`, `network/chat/OutgoingChatMessage.java:11-21`:
/// unsigned `/me` and `/say` broadcast `ClientboundDisguisedChatPacket` bound to
/// `minecraft:emote_command` (`chat.type.emote`) and `minecraft:say_command` (`chat.type.announcement`).
/// EXPECT: non-op `/me waves_77` reaches both players as `DisguisedChat` with `emote_command`;
///   op `/say notice_88` reaches both players as `DisguisedChat` with `say_command`.
/// DETECTS: missing `/me` or `/say`, wrong permission on `/me`, or wrong `ChatType` binding.
#[tokio::test(start_paused = true)]
async fn me_and_say_broadcast_with_emote_and_announcement_chat_types() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let actor = s.join("EmoteActor").await;
    let viewer = s.join("EmoteViewer").await;

    let emote_idx = viewer
        .st()
        .registry_index("minecraft:chat_type", "minecraft:emote_command");
    let say_idx = viewer
        .st()
        .registry_index("minecraft:chat_type", "minecraft:say_command");

    let m_me = viewer.mark();
    actor.send(out::chat_command("me waves_77"));
    s.tick(3).await;
    let ev_me = viewer.events_since(m_me);
    assert!(
        ev_me
            .iter()
            .filter(|e| e.id == cb::DISGUISED_CHAT)
            .filter_map(|e| decode_disguised_chat(&e.raw))
            .any(|d| d.message.contains("waves_77")
                && (d.chat_type_index == emote_idx && emote_idx.is_some()
                    || d.inline_key.as_deref() == Some("chat.type.emote"))),
        "/me must broadcast DisguisedChat bound to emote_command (chat.type.emote):\n{}",
        fmt_events(&ev_me)
    );

    s.grant_operator(&actor).await;
    let m_say = viewer.mark();
    actor.send(out::chat_command("say notice_88"));
    s.tick(3).await;
    let ev_say = viewer.events_since(m_say);
    assert!(
        ev_say
            .iter()
            .filter(|e| e.id == cb::DISGUISED_CHAT)
            .filter_map(|e| decode_disguised_chat(&e.raw))
            .any(|d| d.message.contains("notice_88")
                && (d.chat_type_index == say_idx && say_idx.is_some()
                    || d.inline_key.as_deref() == Some("chat.type.announcement"))),
        "/say must broadcast DisguisedChat bound to say_command (chat.type.announcement):\n{}",
        fmt_events(&ev_say)
    );
    actor.assert_healthy();
    viewer.assert_healthy();
}

/// VANILLA: `server/commands/SeedCommand.java:15-25`:
/// on dedicated servers (`checkPermissions = true`), `/seed` requires `LEVEL_GAMEMASTERS`
/// and replies `commands.seed.success` containing the level seed.
/// EXPECT: op `/seed` replies `commands.seed.success[`.
/// DETECTS: missing `/seed` command or missing translation feedback key.
#[tokio::test(start_paused = true)]
async fn seed_command_reports_world_seed() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("SeedOp").await;
    s.grant_operator(&op).await;

    s.command_feedback(&op, "seed", "commands.seed.success[", 5)
        .await;
    op.assert_healthy();
}

// ===========================================================================
// /kick, /op, /deop
// ===========================================================================

/// VANILLA: `server/commands/KickCommand.java:24-57`:
/// `/kick <targets> <reason>` requires `LEVEL_ADMINS`, disconnects each target with
/// `ClientboundDisconnectPacket(reason)`, and replies `commands.kick.success`.
/// EXPECT: `Admin` receives `commands.kick.success[`, and `Kicked` receives
///   `Cb::Disconnect` whose plain text contains `"rule_violation_99"`.
/// DETECTS: missing `/kick`, dropping the custom kick reason, or leaving target connected.
#[tokio::test(start_paused = true)]
async fn kick_disconnects_target_with_custom_reason() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let admin = s.join("KickAdmin").await;
    let target = s.join("KickTarget").await;
    s.grant_operator(&admin).await;

    let mark_t = target.mark();
    s.command_feedback(
        &admin,
        "kick KickTarget rule_violation_99",
        "commands.kick.success[",
        5,
    )
    .await;
    s.until(&target, 10, "target disconnected with reason", |st| {
        st.closed.is_some()
    })
    .await;

    let ev_t = target.events_since(mark_t);
    assert!(
        ev_t.iter().any(|e| matches!(&e.pkt, Cb::Disconnect { reason } if reason.plain().contains("rule_violation_99"))),
        "kicked client must receive Disconnect containing reason `rule_violation_99`:\n{}",
        fmt_events(&ev_t)
    );
    assert!(
        target.st().decode_errors.is_empty(),
        "kicked client had decode errors"
    );
    admin.assert_healthy();
}

/// VANILLA: `server/commands/OpCommand.java:23-59`, `server/commands/DeOpCommands.java:23-54`,
/// `server/players/PlayerList.java:591-646`, `world/entity/EntityEvent.java:33, 37`:
/// `/op <target>` grants operator permission, sending `EntityEvent(target, 28)` (`PERMISSION_LEVEL_OWNERS`)
/// followed by `ClientboundCommandsPacket`; `/deop <target>` revokes it, sending
/// `EntityEvent(target, 24)` (`PERMISSION_LEVEL_ALL`) followed by `ClientboundCommandsPacket`.
/// EXPECT: `Promo` sees `EntityEvent(28)` -> `COMMANDS` on `/op`, then `EntityEvent(24)` -> `COMMANDS` on `/deop`.
/// DETECTS: missing `/op` or `/deop`, wrong EntityEvent permission byte, or failing to resend command tree.
#[tokio::test(start_paused = true)]
async fn op_and_deop_emit_permission_entity_events_and_commands_resend() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let admin = s.join("OpAdmin").await;
    let promo = s.join("Promo").await;
    s.grant_operator(&admin).await;
    let pid = promo.entity();

    let m_op = promo.mark();
    s.command_feedback(&admin, "op Promo", "commands.op.success[", 5)
        .await;
    s.until(&promo, 8, "op EntityEvent 28 then Commands", |st| {
        let slice = &st.events[m_op..];
        slice
            .iter()
            .position(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 28 } if id == pid))
            .is_some_and(|i| slice[i + 1..].iter().any(|e| e.id == cb::COMMANDS))
    })
    .await;

    let m_deop = promo.mark();
    s.command_feedback(&admin, "deop Promo", "commands.deop.success[", 5)
        .await;
    s.until(&promo, 8, "deop EntityEvent 24 then Commands", |st| {
        let slice = &st.events[m_deop..];
        slice
            .iter()
            .position(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 24 } if id == pid))
            .is_some_and(|i| slice[i + 1..].iter().any(|e| e.id == cb::COMMANDS))
    })
    .await;

    admin.assert_healthy();
    promo.assert_healthy();
}

// ===========================================================================
// Target selectors (EntitySelectorParser.java & EntitySelectorOptions.java)
// ===========================================================================

/// VANILLA: `commands/arguments/selector/EntitySelectorParser.java:239-245, 274-280, 288-293`,
/// `commands/arguments/selector/options/EntitySelectorOptions.java:227-290`:
/// `@a` selects all players, `@s` selects only the executing entity, `@p` selects the single
/// nearest player, and `@a[gamemode=creative]` selects only players in `GameType.CREATIVE`.
/// EXPECT: `give @a stick 1` gives to both players; `give @s apple 1` gives only to sender;
///   `give @p coal 1` gives only to the single nearest player (sender itself);
///   `give @a[gamemode=creative] gold_ingot 1` gives only to the creative player.
/// DETECTS: broken `@a`/`@s`/`@p` dispatch or ignored `gamemode=` selector filter.
#[tokio::test(start_paused = true)]
async fn selectors_all_self_nearest_and_gamemode_filter() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("SelOp").await;
    let creative = s.join("SelCreative").await;
    s.grant_operator(&op).await;
    s.fixture_game_mode(&creative, 1).await;
    send_move(&op, [0.5, 64.0, 0.5], true);
    send_move(&creative, [5.5, 64.0, 0.5], true);
    s.tick(2).await;

    s.command_feedback(&op, "give @a stick 1", "commands.give.success.multiple[", 5)
        .await;
    s.tick(2).await;
    assert_eq!(item_count(&op, "stick"), 1, "@a must include SelOp");
    assert_eq!(
        item_count(&creative, "stick"),
        1,
        "@a must include SelCreative"
    );

    s.command_feedback(&op, "give @s apple 1", "commands.give.success.single[", 5)
        .await;
    s.tick(2).await;
    assert_eq!(item_count(&op, "apple"), 1, "@s must select SelOp");
    assert_eq!(
        item_count(&creative, "apple"),
        0,
        "@s must not select SelCreative"
    );

    s.command_feedback(&op, "give @p coal 1", "commands.give.success.single[", 5)
        .await;
    s.tick(2).await;
    assert_eq!(
        item_count(&op, "coal"),
        1,
        "@p from SelOp must select nearest player (SelOp)"
    );
    assert_eq!(
        item_count(&creative, "coal"),
        0,
        "@p must select only 1 player"
    );

    s.command_feedback(
        &op,
        "give @a[gamemode=creative] gold_ingot 1",
        "commands.give.success.single[",
        5,
    )
    .await;
    s.tick(2).await;
    assert_eq!(
        item_count(&op, "gold_ingot"),
        0,
        "survival SelOp must not match gamemode=creative"
    );
    assert_eq!(
        item_count(&creative, "gold_ingot"),
        1,
        "SelCreative must match gamemode=creative"
    );

    op.assert_healthy();
    creative.assert_healthy();
}

/// VANILLA: `commands/arguments/selector/options/EntitySelectorOptions.java:311-385`:
/// `@e[type=cow]` matches only `minecraft:cow` entities; `@e[type=!player]` matches all
/// alive non-player entities while excluding players.
/// EXPECT: with a `cow` and a `pig` spawned, `kill @e[type=cow]` removes only the cow,
///   then `kill @e[type=!player]` removes the pig while keeping the player alive at 20 HP.
/// DETECTS: broken `type=` or negated `type=!player` entity selector predicates.
#[tokio::test(start_paused = true)]
async fn selectors_entity_type_and_negated_player_filter() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("TypeSelOp").await;
    s.grant_operator(&op).await;

    let cow = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
    let pig = s.fixture_mob("pig", [4.5, 64.0, 0.5]).await;
    s.until(&op, 10, "cow and pig paired", |st| {
        st.entities.contains_key(&cow) && st.entities.contains_key(&pig)
    })
    .await;

    s.command_feedback(&op, "kill @e[type=cow]", "commands.kill.success.single[", 5)
        .await;
    s.until(&op, 25, "cow removed", |st| !st.entities.contains_key(&cow))
        .await;
    assert!(
        op.st().entities.contains_key(&pig),
        "pig must survive kill @e[type=cow]"
    );

    s.command_feedback(
        &op,
        "kill @e[type=!player]",
        "commands.kill.success.single[",
        5,
    )
    .await;
    s.until(&op, 25, "pig removed by type=!player", |st| {
        !st.entities.contains_key(&pig)
    })
    .await;
    let hp = op.st().health.map(|h| h.0).unwrap_or(20.0);
    assert!(
        (hp - 20.0).abs() < 1e-4,
        "player must survive kill @e[type=!player], got hp={hp}"
    );
    op.assert_healthy();
}

/// VANILLA: `commands/arguments/selector/EntitySelectorParser.java:62-66`,
/// `commands/arguments/selector/options/EntitySelectorOptions.java:111-123, 183-226`:
/// `distance=..5` filters to entities within 5 blocks of source position;
/// `limit=1,sort=nearest` sorts by ascending `distanceToSqr(origin)` and keeps only the closest 1.
/// EXPECT: from `[0.5, 64.0, 0.5]`, `kill @e[type=cow,distance=..5]` kills only the cow at `x=3.5`
///   and spares the cow at `x=12.5`; then with cows at `x=2.5` and `x=6.5`,
///   `kill @e[type=cow,limit=1,sort=nearest]` kills the closer cow (`x=2.5`) and spares `x=6.5`.
/// DETECTS: ignored `distance=..5` upper bound or ignored `sort=nearest` ordering under `limit=1`.
#[tokio::test(start_paused = true)]
async fn selectors_distance_bound_and_limit_sort_nearest() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("DistOp").await;
    s.grant_operator(&op).await;
    send_move(&op, [0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let near = s.fixture_mob("cow", [3.5, 64.0, 0.5]).await;
    let far = s.fixture_mob("cow", [12.5, 64.0, 0.5]).await;
    s.until(&op, 10, "near and far cows paired", |st| {
        st.entities.contains_key(&near) && st.entities.contains_key(&far)
    })
    .await;

    s.command_feedback(
        &op,
        "kill @e[type=cow,distance=..5]",
        "commands.kill.success.single[",
        5,
    )
    .await;
    s.until(&op, 25, "near cow removed", |st| {
        !st.entities.contains_key(&near)
    })
    .await;
    assert!(
        op.st().entities.contains_key(&far),
        "far cow at 12 blocks must survive distance=..5"
    );

    // Now place an even closer cow at x=2.5 (dist 2) alongside `far` at x=12.5 (dist 12).
    let closest = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
    s.until(&op, 10, "closest cow paired", |st| {
        st.entities.contains_key(&closest)
    })
    .await;

    s.command_feedback(
        &op,
        "kill @e[type=cow,limit=1,sort=nearest]",
        "commands.kill.success.single[",
        5,
    )
    .await;
    s.until(&op, 25, "closest cow removed by sort=nearest", |st| {
        !st.entities.contains_key(&closest)
    })
    .await;
    assert!(
        op.st().entities.contains_key(&far),
        "farther cow must survive limit=1,sort=nearest"
    );
    op.assert_healthy();
}

// ===========================================================================
// Non-operator permission boundary
// ===========================================================================

/// VANILLA: `commands/Commands.java` `performCommand` -> `finishParsing` rejects any
/// command whose root `.requires(Commands.hasPermission(LEVEL_GAMEMASTERS | LEVEL_ADMINS))`
/// predicate fails with `command.unknown.command` and executes zero side effects:
/// - `ScoreboardCommand.java:119` (`LEVEL_GAMEMASTERS`)
/// - `BossBarCommands.java:57` (`LEVEL_GAMEMASTERS`)
/// - `TitleCommand.java:64` (`LEVEL_GAMEMASTERS`)
/// - `TeamCommand.java:57` (`LEVEL_GAMEMASTERS`)
/// - `TickCommand.java:30` (`LEVEL_ADMINS`)
/// - `DamageCommand.java:27` (`LEVEL_GAMEMASTERS`)
/// - `CloneCommands.java:55` (`LEVEL_GAMEMASTERS`)
/// - `KickCommand.java:25` (`LEVEL_ADMINS`)
/// EXPECT: every listed privileged command sent by non-op `NonOp` returns
///   `command.unknown.command` and emits NO scoreboard, bossbar, title, team,
///   tick-state, damage, block-clone, or kick-disconnect side effects.
/// DETECTS: unprivileged command execution or partial side effects before permission checks.
#[tokio::test(start_paused = true)]
async fn non_op_rejected_for_all_privileged_commands_without_side_effects() {
    let s = Server::start(Spec::survival()).await;
    let non_op = s.join("NonOp").await;
    let bystander = s.join("Bystander").await;
    let stone = vanilla::default_state("stone");
    s.fixture_block([1, 64, 1], "stone", &[]).await;
    s.until(&non_op, 8, "stone fixture synced", |st| {
        st.block([1, 64, 1]) == Some(stone)
    })
    .await;

    let privileged = [
        "scoreboard objectives add x dummy",
        "bossbar add custom:x \"x\"",
        "title @s title \"x\"",
        "team add x",
        "tick freeze",
        "damage @s 5",
        "clone 1 64 1 1 64 1 6 64 1",
        "kick Bystander unauthorized",
    ];

    let mark_all = non_op.mark();
    for cmd in privileged {
        let m = non_op.mark();
        non_op.send(out::chat_command(cmd));
        s.tick(3).await;
        let ev = non_op.events_since(m);
        let chats: Vec<String> = ev
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::SystemChat { text, .. } => Some(text.plain()),
                _ => None,
            })
            .collect();
        assert!(
            chats.iter().any(|t| t.contains("command.unknown.command")),
            "non-op `/{cmd}` must be rejected with `command.unknown.command`, got {chats:?}"
        );
    }

    let ev_all = non_op.events_since(mark_all);
    assert!(
        !ev_all.iter().any(|e| matches!(
            e.pkt,
            Cb::SetObjective { .. }
                | Cb::SetDisplayObjective { .. }
                | Cb::BossEvent { .. }
                | Cb::SetTitleText { .. }
                | Cb::DamageEvent { .. }
        )),
        "rejected non-op commands must emit zero gameplay side-effect packets:\n{}",
        fmt_events(&ev_all)
    );
    assert!(
        !ev_all
            .iter()
            .any(|e| e.id == cb::SET_PLAYER_TEAM || e.id == cb::TICKING_STATE),
        "rejected non-op commands must emit zero team or ticking-state packets:\n{}",
        fmt_events(&ev_all)
    );
    assert_eq!(
        non_op.st().block([6, 64, 1]),
        Some(0),
        "rejected /clone must leave destination air"
    );
    let hp = non_op.st().health.map(|h| h.0).unwrap_or(20.0);
    assert!(
        (hp - 20.0).abs() < 1e-4,
        "rejected /damage must leave NonOp at 20.0 HP, got {hp}"
    );

    non_op.assert_healthy();
    bystander.assert_healthy();
}
