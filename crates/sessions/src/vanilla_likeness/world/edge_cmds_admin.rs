//! Administrative commands: op/deop, ban/pardon/banlist, whitelist, kick,
//! save-*, tick (Awaiting validation).
use super::edge_cmds_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Rd, Text};
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event};
use crate::vanilla_likeness::vanilla;

fn fargs(t: &Text) -> Vec<String> {
    args_of(t).iter().map(flat).collect()
}

async fn disconnected(b: &Backend, c: &Client, mark: usize, what: &str) -> Text {
    let ev = wait_events(b, c, mark, 10, what, |ev| {
        ev.iter().any(|e| matches!(e.pkt, Cb::Disconnect { .. }))
    })
    .await;
    ev.iter()
        .find_map(|e| match &e.pkt {
            Cb::Disconnect { reason } => Some(reason.clone()),
            _ => None,
        })
        .unwrap()
}

/// VANILLA: `server/commands/OpCommand.java` (already op → execution error
///   `commands.op.failed`; else `commands.op.success` [name] and
///   `PlayerList.op` → EntityEvent 28 + Commands), `DeOpCommands.java`
///   (not op → `commands.deop.failed`; else `commands.deop.success` [name],
///   EntityEvent 24 + Commands).
/// EXPECT: op self → failed; op peer → success [OpPeer] + peer EntityEvent 28;
///   op peer again → failed; deop peer → success + EntityEvent 24; deop
///   again → failed.
/// DETECTS: idempotent op/deop reported as success, missing failure keys.
async fn op_deop_failures(b: &Backend) {
    let a = b.join("OpBoss").await;
    let p = b.join("OpPeer").await;
    op(b, &a).await;
    let pid = p.entity();
    exec_error(b, &a, "op OpBoss", "commands.op.failed").await;
    let m = p.mark();
    let t = expect_key(b, &a, "op OpPeer", "commands.op.success").await;
    assert_eq!(fargs(&t), ["OpPeer"]);
    wait_events(b, &p, m, 10, "peer EntityEvent 28", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 28 } if id == pid))
    })
    .await;
    exec_error(b, &a, "op OpPeer", "commands.op.failed").await;
    let m = p.mark();
    let t = expect_key(b, &a, "deop OpPeer", "commands.deop.success").await;
    assert_eq!(fargs(&t), ["OpPeer"]);
    wait_events(b, &p, m, 10, "peer EntityEvent 24", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 24 } if id == pid))
    })
    .await;
    exec_error(b, &a, "deop OpPeer", "commands.deop.failed").await;
    a.assert_healthy();
    p.assert_healthy();
}

/// VANILLA: `server/commands/BanPlayerCommands.java`: new entry →
///   `commands.ban.success` [literal name, `entry.getReasonMessage()`]
///   (`BanListEntry.getReasonMessage`: literal reason, or
///   `multiplayer.disconnect.banned.reason.default` when none) and the
///   online target is disconnected with `multiplayer.disconnect.banned`;
///   already banned → `commands.ban.failed`. `BanListCommands`:
///   `commands.banlist.list` [n] then `commands.banlist.entry` [name,
///   source text name, reason]; empty → `commands.banlist.none`.
///   `PardonCommand`: `commands.pardon.success` [name] / `commands.pardon.failed`.
/// EXPECT: the sequence below with exact arguments.
/// DETECTS: ban without disconnect, reason dropped, double ban accepted,
///   pardon of a non-banned player reported as success.
async fn ban_pardon_banlist(b: &Backend) {
    let a = b.join("BanOp").await;
    let t1 = b.join("BanOne").await;
    let t2 = b.join("BanTwo").await;
    op(b, &a).await;
    let none = expect_key(b, &a, "banlist players", "commands.banlist.none").await;
    assert!(fargs(&none).is_empty());
    let m = t1.mark();
    let t = expect_key(b, &a, "ban BanOne Griefing here", "commands.ban.success").await;
    assert_eq!(fargs(&t), ["BanOne", "Griefing here"]);
    let r = disconnected(b, &t1, m, "BanOne disconnect").await;
    assert_eq!(
        key_of(&r).as_deref(),
        Some("multiplayer.disconnect.banned"),
        "{:?}",
        r.0
    );
    let m = t2.mark();
    let t = expect_key(b, &a, "ban BanTwo", "commands.ban.success").await;
    assert_eq!(
        fargs(&t),
        ["BanTwo", "multiplayer.disconnect.banned.reason.default"]
    );
    disconnected(b, &t2, m, "BanTwo disconnect").await;
    exec_error(b, &a, "ban BanOne", "commands.ban.failed").await;
    let ev = run_key(b, &a, "banlist players", "commands.banlist.list").await;
    let ts = msgs(&ev);
    assert_eq!(ts.len(), 3, "banlist: header + 2 entries:\n{}", show(&ts));
    assert_eq!(fargs(&ts[0]), ["2"]);
    let mut entries: Vec<Vec<String>> = ts[1..]
        .iter()
        .map(|t| {
            assert_eq!(key_of(t).as_deref(), Some("commands.banlist.entry"));
            fargs(t)
        })
        .collect();
    entries.sort();
    assert_eq!(
        entries,
        vec![
            vec!["BanOne".to_string(), "BanOp".into(), "Griefing here".into()],
            vec![
                "BanTwo".to_string(),
                "BanOp".into(),
                "multiplayer.disconnect.banned.reason.default".into()
            ],
        ]
    );
    let t = expect_key(b, &a, "pardon BanOne", "commands.pardon.success").await;
    assert_eq!(fargs(&t), ["BanOne"]);
    exec_error(b, &a, "pardon BanOne", "commands.pardon.failed").await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/WhitelistCommand.java`: `list` empty →
///   `commands.whitelist.none`, else `commands.whitelist.list` [n,
///   ", "-joined names]; `on`/`off` → `enabled`/`disabled`, repeated →
///   `alreadyOn`/`alreadyOff`; `add` → `add.success` [name] / `add.failed`;
///   `remove` → `remove.success` [name] / `remove.failed`;
///   `kickUnlistedPlayers` only acts with `enforce-whitelist` (default
///   false), so nobody is kicked.
/// EXPECT: the sequence below; the non-listed non-op peer stays connected.
/// DETECTS: idempotent whitelist toggles reported as success, kicks without
///   enforcement.
async fn whitelist_cycle(b: &Backend) {
    let a = b.join("ListOp").await;
    let p = b.join("ListPeer").await;
    op(b, &a).await;
    let pm = p.mark();
    let seq: &[(&str, &str, &[&str], bool)] = &[
        ("whitelist list", "commands.whitelist.none", &[], false),
        ("whitelist on", "commands.whitelist.enabled", &[], false),
        ("whitelist on", "commands.whitelist.alreadyOn", &[], true),
        (
            "whitelist add ListOp",
            "commands.whitelist.add.success",
            &["ListOp"],
            false,
        ),
        (
            "whitelist add ListOp",
            "commands.whitelist.add.failed",
            &[],
            true,
        ),
        (
            "whitelist list",
            "commands.whitelist.list",
            &["1", "ListOp"],
            false,
        ),
        (
            "whitelist remove ListOp",
            "commands.whitelist.remove.success",
            &["ListOp"],
            false,
        ),
        (
            "whitelist remove ListOp",
            "commands.whitelist.remove.failed",
            &[],
            true,
        ),
        ("whitelist off", "commands.whitelist.disabled", &[], false),
        ("whitelist off", "commands.whitelist.alreadyOff", &[], true),
    ];
    let mut bad = Vec::new();
    for &(cmd, key, want, err) in seq {
        let t = if err {
            exec_error(b, &a, cmd, key).await
        } else {
            expect_key(b, &a, cmd, key).await
        };
        if fargs(&t) != want {
            bad.push(format!("/{cmd}: {:?}, want {want:?}", fargs(&t)));
        }
    }
    assert!(
        bad.is_empty(),
        "whitelist deviations:\n  {}",
        bad.join("\n  ")
    );
    assert!(
        !p.events_since(pm)
            .iter()
            .any(|e| matches!(e.pkt, Cb::Disconnect { .. })),
        "no kick without enforce-whitelist"
    );
    a.assert_healthy();
    p.assert_healthy();
}

/// VANILLA: `server/commands/KickCommand.java`: no reason →
///   `translatable("multiplayer.disconnect.kicked")`; `commands.kick.success`
///   [display name, reason]; dedicated `isPublished()` is true and
///   `isSingleplayerOwner` false, so self-kick works; empty selection →
///   `argument.entity.notfound.player`.
/// EXPECT: default reason on the wire and in the feedback; notfound error;
///   kicking yourself disconnects you with the same default reason.
/// DETECTS: literal default reason, missing feedback argument, self-kick
///   refused on a dedicated server.
async fn kick_default_and_self(b: &Backend) {
    let a = b.join("KickBoss").await;
    let p = b.join("KickPeer").await;
    op(b, &a).await;
    exec_error(
        b,
        &a,
        "kick @a[name=Nobody]",
        "argument.entity.notfound.player",
    )
    .await;
    let m = p.mark();
    let t = expect_key(b, &a, "kick KickPeer", "commands.kick.success").await;
    assert_eq!(fargs(&t), ["KickPeer", "multiplayer.disconnect.kicked"]);
    let r = disconnected(b, &p, m, "peer kicked").await;
    assert_eq!(key_of(&r).as_deref(), Some("multiplayer.disconnect.kicked"));
    let m = a.mark();
    a.send(crate::vanilla_likeness::harness::packets::out::chat_command("kick @s"));
    let r = disconnected(b, &a, m, "self kick").await;
    assert_eq!(key_of(&r).as_deref(), Some("multiplayer.disconnect.kicked"));
}

/// VANILLA: `SaveOffCommand`/`SaveOnCommand`: `MinecraftServer.setAutoSave`
///   returns false when unchanged → `commands.save.alreadyOff` /
///   `alreadyOn` (execution errors), else `commands.save.disabled` /
///   `enabled`; `SaveAllCommand`: `commands.save.saving` (not broadcast)
///   BEFORE `saveEverything`, then `commands.save.success`. All require
///   OWNERS; the dedicated default is autosave on.
/// EXPECT: save-on fails first (already on), then off/off-again/on and
///   save-all's two messages in order.
/// DETECTS: idempotent toggles reported as success, save-all with one message.
async fn save_toggles(b: &Backend) {
    let a = b.join("SaveOp").await;
    op(b, &a).await;
    exec_error(b, &a, "save-on", "commands.save.alreadyOn").await;
    expect_key(b, &a, "save-off", "commands.save.disabled").await;
    exec_error(b, &a, "save-off", "commands.save.alreadyOff").await;
    expect_key(b, &a, "save-on", "commands.save.enabled").await;
    let ev = run_key(b, &a, "save-all", "commands.save.success").await;
    let keys: Vec<_> = msgs(&ev).iter().map(key_of).collect();
    assert_eq!(
        keys,
        vec![
            Some("commands.save.saving".into()),
            Some("commands.save.success".into())
        ],
        "save-all messages"
    );
    a.assert_healthy();
}

fn ticking_states(ev: &[Event]) -> Vec<(f32, bool)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::TICKING_STATE)
        .filter_map(|e| {
            let mut r = Rd::new(&e.raw);
            Some((r.f32().ok()?, r.bool().ok()?))
        })
        .collect()
}

fn ticking_steps(ev: &[Event]) -> Vec<i32> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::TICKING_STEP)
        .filter_map(|e| Rd::new(&e.raw).varint().ok())
        .collect()
}

/// VANILLA: `server/commands/TickCommand.java`: `rate` is
///   `FloatArgumentType.floatArg(1.0, 10000.0)` (BrigadierExceptions
///   `argument.float.low`/`big` [limit, found]); success
///   `commands.tick.rate.success` [String.format("%.1f")];
///   `step` while not frozen → `commands.tick.step.fail`; `step stop` while
///   not stepping → `commands.tick.step.stop.fail`; `sprint stop` while not
///   sprinting → `commands.tick.sprint.stop.fail`; `freeze` is idempotent
///   (`setFreeze` always reports `commands.tick.status.frozen`);
///   `TimeArgument.time(1)`: units t/s/d (`Math.round(value * factor)`),
///   `argument.time.tick_count_too_low` [minimum, ticks], unknown unit →
///   `argument.time.invalid_unit`; `step` → `commands.tick.step.success`
///   [ticks]. `ServerTickRateManager` broadcasts `ClientboundTickingStatePacket`
///   (float rate, bool frozen) and `ClientboundTickingStepPacket` (VarInt).
/// EXPECT: the sequence below; a non-op peer receives the TickingState and
///   TickingStep packets.
/// LIMITS: runs on an unfrozen server and restores rate 20 / unfrozen.
/// DETECTS: rate bounds off-by-one, wrong unit conversion, errors reported
///   as success, state not broadcast.
async fn tick_edges(b: &Backend) {
    let a = b.join("TickOp").await;
    let p = b.join("TickPeer").await;
    op(b, &a).await;
    exec_error(b, &a, "tick step", "commands.tick.step.fail").await;
    exec_error(b, &a, "tick step stop", "commands.tick.step.stop.fail").await;
    exec_error(b, &a, "tick sprint stop", "commands.tick.sprint.stop.fail").await;
    let (e, _) = parse_error(b, &a, "tick rate 0.5", "argument.float.low").await;
    assert_eq!(fargs(&e), ["1.0", "0.5"]);
    let (e, _) = parse_error(b, &a, "tick rate 10000.5", "argument.float.big").await;
    assert_eq!(fargs(&e), ["10000.0", "10000.5"]);
    let pm = p.mark();
    let t = expect_key(b, &a, "tick rate 1", "commands.tick.rate.success").await;
    assert_eq!(fargs(&t), ["1.0"]);
    let t = expect_key(b, &a, "tick rate 10000", "commands.tick.rate.success").await;
    assert_eq!(fargs(&t), ["10000.0"]);
    let t = expect_key(b, &a, "tick rate 20", "commands.tick.rate.success").await;
    assert_eq!(fargs(&t), ["20.0"]);
    idle(b, 3).await;
    assert_eq!(
        ticking_states(&p.events_since(pm)),
        vec![(1.0, false), (10000.0, false), (20.0, false)],
        "peer TickingState sequence"
    );
    let pm = p.mark();
    for _ in 0..2 {
        expect_key(b, &a, "tick freeze", "commands.tick.status.frozen").await;
    }
    let (e, _) = parse_error(
        b,
        &a,
        "tick step 0.024s",
        "argument.time.tick_count_too_low",
    )
    .await;
    assert_eq!(fargs(&e), ["1", "0"]);
    parse_error(b, &a, "tick step 1x", "argument.time.invalid_unit").await;
    let t = expect_key(b, &a, "tick step 0.025s", "commands.tick.step.success").await;
    assert_eq!(fargs(&t), ["1"]);
    let t = expect_key(b, &a, "tick step 2s", "commands.tick.step.success").await;
    assert_eq!(fargs(&t), ["40"]);
    idle(b, 45).await;
    expect_key(b, &a, "tick unfreeze", "commands.tick.status.running").await;
    idle(b, 3).await;
    let ev = p.events_since(pm);
    assert_eq!(
        ticking_states(&ev),
        vec![(20.0, true), (20.0, true), (20.0, false)],
        "peer TickingState: freeze, freeze, unfreeze"
    );
    assert_eq!(
        ticking_steps(&ev).first(),
        Some(&1),
        "first TickingStep carries 1"
    );
    assert!(
        ticking_steps(&ev).contains(&40),
        "a TickingStep of 40 follows `tick step 2s`"
    );
    a.assert_healthy();
    p.assert_healthy();
}

dual! {
    op_deop_success_and_already_failures => op_deop_failures();
    ban_pardon_banlist_reasons_and_failures => ban_pardon_banlist();
    whitelist_toggle_add_remove_list_cycle => whitelist_cycle();
    kick_default_reason_notfound_and_self => kick_default_and_self();
    save_on_off_already_and_save_all_order => save_toggles();
    tick_rate_bounds_units_and_step_failures => tick_edges();
}
