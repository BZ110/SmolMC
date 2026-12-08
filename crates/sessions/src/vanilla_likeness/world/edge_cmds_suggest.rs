//! Server-side command suggestions and console feedback routing
//! (Awaiting validation).
//!
//! VANILLA: `server/network/ServerGamePacketListenerImpl.java`
//! `handleCustomCommandSuggestions` → `ServerCommandSuggestionsProvider.request`
//! (parses with the player's own `CommandSourceStack`, skipping one leading
//! `/`) → `ClientboundCommandSuggestionsPacket(id, suggestions)`:
//! VarInt id, VarInt start, VarInt length, list of (STRING text, optional
//! NBT tooltip component).
use super::edge_cmds_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Rd, Wr};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

#[derive(Debug, PartialEq)]
struct Sugg {
    id: i32,
    start: i32,
    length: i32,
    texts: Vec<String>,
}

fn suggestions(ev: &[Event]) -> Vec<Sugg> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::COMMAND_SUGGESTIONS)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let id = r.varint().unwrap();
            let start = r.varint().unwrap();
            let length = r.varint().unwrap();
            let n = r.varint().unwrap();
            let mut texts = Vec::new();
            for _ in 0..n {
                texts.push(r.string().unwrap());
                if r.bool().unwrap() {
                    r.text().unwrap();
                }
            }
            r.finish().unwrap();
            Sugg {
                id,
                start,
                length,
                texts,
            }
        })
        .collect()
}

async fn ask(b: &Backend, c: &Client, id: i32, cmd: &str) -> Sugg {
    let mark = c.mark();
    c.send(
        Wr::packet(vanilla::play_sb::COMMAND_SUGGESTION)
            .varint(id)
            .string(cmd)
            .finish(),
    );
    let ev = wait_events(b, c, mark, 10, &format!("suggestions for {cmd:?}"), |ev| {
        ev.iter()
            .any(|e| e.id == vanilla::play_cb::COMMAND_SUGGESTIONS)
    })
    .await;
    let mut s = suggestions(&ev);
    assert_eq!(
        s.len(),
        1,
        "one suggestions packet for {cmd:?}:\n{}",
        fmt_events(&ev)
    );
    let mut out = s.remove(0);
    out.texts.sort();
    out
}

/// VANILLA: suggestion requests are answered with the request id; the
///   parse uses the player's permissions, so a level-0 player gets
///   `TriggerCommand.suggestObjectives` (only TRIGGER objectives whose score
///   for the player exists and is unlocked — none here → empty), and
///   nothing for a root the player cannot use (`gamemode`: the parse does
///   not enter a node whose requirement fails).
/// EXPECT: id echo; `/trigger ` → []; `/gamemode ` → [].
/// LIMITS: the suggestion range (start/length) and literal-suggestion
///   mechanics are brigadier's `getCompletionSuggestions` (not in unz) and
///   are not asserted (stock: an empty result carries range 0..0, and
///   `/random ` suggests reset/roll/value to a non-op: child literals of a
///   usable node are suggested without a `canUse` check).
/// DETECTS: unanswered requests, wrong id echo, operator-only literals
///   suggested to non-operators via an unusable root.
async fn nonop_suggestions(b: &Backend) {
    let c = b.join("SugZero").await;
    idle(b, 3).await;
    let r = ask(b, &c, 7, "/trigger ").await;
    assert_eq!((r.id, r.texts), (7, vec![]), "/trigger suggestions");
    let g = ask(b, &c, 9, "/gamemode ").await;
    assert_eq!(
        (g.id, g.texts.len()),
        (9, 0),
        "/gamemode suggestions for a non-op: {g:?}"
    );
    c.assert_healthy();
}

/// VANILLA: `TriggerCommand.suggestObjectives`: objectives with
///   `ObjectiveCriteria.TRIGGER` and an existing, unlocked score for the
///   source entity; `getScore` locks the score when used;
///   `ScoreboardCommand` `players enable` creates/unlocks it.
/// EXPECT: before enable → []; after enabling trigA → ["trigA"] (not trigB
///   nor the dummy objective); after `/trigger trigA` → [] again.
/// DETECTS: suggesting locked, unenabled or non-trigger objectives.
async fn trigger_suggestions(b: &Backend) {
    let o = b.join("SugOp").await;
    let n = b.join("SugUser").await;
    op(b, &o).await;
    for cmd in [
        "scoreboard objectives add trigA trigger",
        "scoreboard objectives add trigB trigger",
        "scoreboard objectives add dum dummy",
    ] {
        expect_key(b, &o, cmd, "commands.scoreboard.objectives.add.success").await;
    }
    assert_eq!(
        ask(b, &n, 1, "/trigger ").await.texts,
        Vec::<String>::new(),
        "nothing enabled"
    );
    expect_key(
        b,
        &o,
        "scoreboard players enable SugUser trigA",
        "commands.scoreboard.players.enable.success.single",
    )
    .await;
    assert_eq!(
        ask(b, &n, 2, "/trigger ").await.texts,
        vec!["trigA".to_string()],
        "trigA enabled"
    );
    expect_key(b, &n, "trigger trigA", "commands.trigger.simple.success").await;
    assert_eq!(
        ask(b, &n, 3, "/trigger ").await.texts,
        Vec::<String>::new(),
        "trigA locked after use"
    );
    o.assert_healthy();
    n.assert_healthy();
}

/// VANILLA: `MinecraftServer.createCommandSourceStack`: console source
///   named/displayed "Server" with OWNER permissions; `GameModeCommand`
///   with a non-entity source takes the "other" branch: the target gets
///   `gameMode.changed` and `sendSuccess(success.other, true)`;
///   `CommandSourceStack.broadcastToAdmins` sends `chat.type.admin`
///   ["Server", message] to every operator other than the source.
/// EXPECT: the op watcher gets exactly that echo; the non-op target gets
///   only `gameMode.changed` [gameMode.creative] and GameEvent(3, 1).
/// DETECTS: console commands without operator echo, echo to non-ops, wrong
///   source name.
async fn console_feedback(b: &Backend) {
    let w = b.join("ConsWatch").await;
    let t = b.join("ConsTarget").await;
    op(b, &w).await;
    idle(b, 3).await;
    let (wm, tm) = (w.mark(), t.mark());
    console(
        b,
        "gamemode creative ConsTarget",
        "Set ConsTarget's game mode to",
    )
    .await;
    let ev = wait_events(b, &w, wm, 10, "op echo of console command", |ev| {
        msgs(ev)
            .iter()
            .any(|t| key_of(t).as_deref() == Some("chat.type.admin"))
    })
    .await;
    idle(b, 3).await;
    let _ = ev;
    let wt = msgs(&w.events_since(wm));
    assert_eq!(wt.len(), 1, "watcher: one echo:\n{}", show(&wt));
    let args = args_of(&wt[0]);
    assert_eq!(flat(&args[0]), "Server", "console display name");
    assert_eq!(
        flat(&args[1]),
        "commands.gamemode.success.other[ConsTarget,gameMode.creative]",
        "echoed message"
    );
    let tev = t.events_since(tm);
    let tt = msgs(&tev);
    assert_eq!(tt.len(), 1, "target: one message:\n{}", show(&tt));
    assert_eq!(flat(&tt[0].0), "gameMode.changed[gameMode.creative]");
    assert_eq!(game_mode_events(&tev), vec![1.0]);
    w.assert_healthy();
    t.assert_healthy();
}

dual! {
    nonop_suggestions_echo_id_and_filter_by_permission => nonop_suggestions();
    trigger_suggestions_follow_enable_and_lock => trigger_suggestions();
    console_command_feedback_reaches_ops_as_server => console_feedback();
}
