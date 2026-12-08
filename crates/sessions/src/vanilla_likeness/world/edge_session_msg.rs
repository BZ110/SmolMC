//! Private, emote and team messages: `/msg` `/tell` `/w` `/me` `/teammsg`
//! `/tm` (`edge_session`). Status: awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/commands/MsgCommand.java`: `/msg <targets: players()> <message>`
//!   at `LEVEL_ALL`; `/tell` and `/w` redirect to it. `sendMessage`: for
//!   each target in order, first `source.sendChatMessage(outgoing)` with
//!   `ChatType.bind(MSG_COMMAND_OUTGOING, source).withTargetName(target
//!   display name)`, then `target.sendChatMessage(incoming)` with
//!   `ChatType.bind(MSG_COMMAND_INCOMING, source)` (no target name).
//!   Messaging yourself therefore yields outgoing then incoming to the
//!   sender.
//! - `commands/arguments/MessageArgument.java` `resolveChatMessage`: an
//!   unsigned `ServerboundChatCommandPacket` has no signing context, so the
//!   message is `PlayerChatMessage.system(text)` -> `OutgoingChatMessage
//!   .Disguised` -> `ClientboundDisguisedChatPacket(content, bound)`.
//!   `Message.parseText`: more than 256 remaining chars throws
//!   `argument.message.too_long` (length, 256). Selectors inside the
//!   message are resolved only with `COMMANDS_ENTITY_SELECTORS`
//!   (`LevelBasedPermissionSet`: GAMEMASTERS); otherwise the text is
//!   literal.
//! - `commands/arguments/EntityArgument.java` `getPlayers`: an empty result
//!   throws `argument.entity.notfound.player`; `EntitySelectorParser` throws
//!   `argument.entity.selector.not_allowed` for `@` without the selector
//!   permission.
//! - `server/commands/EmoteCommands.java`: `/me <action>` at LEVEL_ALL,
//!   `PlayerList.broadcastChatMessage` with `ChatType.EMOTE_COMMAND`.
//! - `server/commands/TeamMsgCommand.java`: `/teammsg` (`/tm` redirect),
//!   `commands.teammsg.failed.noteam` without a team; otherwise the sender
//!   gets `TEAM_MSG_COMMAND_OUTGOING`, every other team member
//!   `TEAM_MSG_COMMAND_INCOMING`, both with target name
//!   `team.getFormattedDisplayName()` (`chat.square_brackets[<name>]`) styled
//!   with hover `chat.type.team.hover` and click suggest `/teammsg `.
//! - `commands/Commands.java` `finishParsing`: a node without an executor
//!   (`/me`, `/msg <target>`) fails with `command.unknown.command`.
//! - Chat type registry ids: `network/chat/ChatType.java` keys, encoded by
//!   `ByteBufCodecs.holder` as registry index + 1 (the registry order is the
//!   one the client received in configuration).
use super::edge_session_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;

fn ct(c: &Client, key: &str) -> Option<i32> {
    let idx = c
        .st()
        .registry_index("minecraft:chat_type", &format!("minecraft:{key}"));
    assert!(idx.is_some(), "chat type {key} missing from the registry");
    idx
}

async fn run(b: &Backend, c: &Client, cmd: &str) -> usize {
    let mark = c.mark();
    c.send(out::chat_command(cmd));
    settle(b).await;
    pass(b, 2).await;
    mark
}

/// Failure texts (first SystemChat) after `mark`.
fn failures(events: &[Event]) -> Vec<String> {
    system_texts(events, false)
}

/// VANILLA: `MsgCommand.sendMessage` order and bindings (module doc).
/// EXPECT: `/msg Self text` gives the sender exactly two DisguisedChat
/// packets: (msg_command_outgoing, name = own display name, target = own
/// display name) then (msg_command_incoming, name = own display name, no
/// target); the bystander gets nothing.
/// DETECTS: refusing self-messages, only one copy, reversed order, or a
/// missing target name on the outgoing copy.
async fn msg_self(b: &Backend) {
    let me = b.join("MsgSelf").await;
    let other = b.join("MsgBystander").await;
    let (out_t, in_t) = (
        ct(&me, "msg_command_outgoing"),
        ct(&me, "msg_command_incoming"),
    );
    let om = other.mark();
    let m = run(b, &me, "msg MsgSelf self_note").await;
    let got = disguised_chats(&me.events_since(m));
    let shape: Vec<_> = got
        .iter()
        .map(|d| {
            (
                d.message.plain(),
                d.bound.chat_type,
                d.bound.target.as_ref().map(|t| t.plain()),
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            ("self_note".to_owned(), out_t, Some("MsgSelf".to_owned())),
            ("self_note".to_owned(), in_t, None),
        ],
        "{}",
        fmt_events(&me.events_since(m))
    );
    for d in &got {
        let issues = display_name_issues(&d.bound.name.0, "MsgSelf", me.uuid());
        assert!(issues.is_empty(), "sender name: {issues:?}");
    }
    let issues = display_name_issues(
        &got[0].bound.target.as_ref().unwrap().0,
        "MsgSelf",
        me.uuid(),
    );
    assert!(issues.is_empty(), "target name: {issues:?}");
    assert!(disguised_chats(&other.events_since(om)).is_empty());
    me.assert_healthy();
}

/// VANILLA: `MsgCommand.sendMessage` bindings for a remote target.
/// EXPECT: sender: one msg_command_outgoing, name = sender, target =
/// recipient's decorated display name; recipient: one msg_command_incoming,
/// name = sender's decorated display name, no target; content literal.
/// The same holds for the `/tell` and `/w` redirects.
/// DETECTS: swapped chat types, recipient name used as sender, a target
/// leaked into the incoming copy, or player-chat packets for an unsigned
/// command.
async fn msg_bindings(b: &Backend) {
    let src = b.join("MsgSrc").await;
    let dst = b.join("MsgDst").await;
    let (out_t, in_t) = (
        ct(&src, "msg_command_outgoing"),
        ct(&src, "msg_command_incoming"),
    );
    for verb in ["msg", "tell", "w"] {
        let dm = dst.mark();
        let sm = run(b, &src, &format!("{verb} MsgDst hello_{verb}")).await;
        let s = disguised_chats(&src.events_since(sm));
        let d = disguised_chats(&dst.events_since(dm));
        assert_eq!(s.len(), 1, "/{verb}: sender copies {s:?}");
        assert_eq!(d.len(), 1, "/{verb}: recipient copies {d:?}");
        assert_eq!(s[0].message.plain(), format!("hello_{verb}"));
        assert_eq!(d[0].message.plain(), format!("hello_{verb}"));
        assert_eq!(
            (s[0].bound.chat_type, d[0].bound.chat_type),
            (out_t, in_t),
            "/{verb}"
        );
        let mut issues = display_name_issues(&s[0].bound.name.0, "MsgSrc", src.uuid());
        issues.extend(display_name_issues(
            &s[0]
                .bound
                .target
                .as_ref()
                .map(|t| t.0.clone())
                .unwrap_or(crate::vanilla_likeness::harness::codec::Nbt::End),
            "MsgDst",
            dst.uuid(),
        ));
        issues.extend(display_name_issues(
            &d[0].bound.name.0,
            "MsgSrc",
            src.uuid(),
        ));
        assert!(issues.is_empty(), "/{verb}: {issues:?}");
        assert!(
            d[0].bound.target.is_none(),
            "/{verb}: incoming copy has a target"
        );
        assert!(
            !src.events_since(sm)
                .iter()
                .chain(dst.events_since(dm).iter())
                .any(|e| e.id == cb::PLAYER_CHAT),
            "/{verb}: unsigned command produced PlayerChat"
        );
    }
    src.assert_healthy();
    dst.assert_healthy();
}

/// VANILLA: `EntityArgument.getPlayers` / `EntitySelectorParser` errors,
/// `finishParsing` for an incomplete command.
/// EXPECT (non-operator): `/msg Nobody hi` -> failure
/// `argument.entity.notfound.player`; `/msg @a hi` -> failure starting with
/// `argument.entity.selector.not_allowed`; `/msg MsgErrPeer` (no message) ->
/// `command.unknown.command`; `/me` alone -> `command.unknown.command`; no
/// chat of any kind reaches the peer.
/// DETECTS: silently dropping errors, letting non-operators use selectors,
/// or executing incomplete commands.
async fn msg_errors(b: &Backend) {
    let c = b.join("MsgErr").await;
    let peer = b.join("MsgErrPeer").await;
    let pm = peer.mark();
    for (cmd, want) in [
        ("msg Nobody hi", "argument.entity.notfound.player"),
        ("msg @a hi", "argument.entity.selector.not_allowed"),
        ("msg MsgErrPeer", "command.unknown.command"),
        ("me", "command.unknown.command"),
    ] {
        let m = run(b, &c, cmd).await;
        let f = failures(&c.events_since(m));
        assert!(
            f.first().is_some_and(|t| t == want),
            "/{cmd}: first failure must be {want}: {f:?}"
        );
    }
    let ev = peer.events_since(pm);
    assert!(
        disguised_chats(&ev).is_empty() && player_chats(&ev).is_empty(),
        "peer got chat:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `MessageArgument.Message.parseText` 256-char cap and
/// non-operator literal selectors (module doc).
/// EXPECT: `/me` with a 256-char action is broadcast verbatim (emote
/// chat type, name = sender); 257 chars fail with
/// `argument.message.too_long[257,256]` and broadcast nothing; a
/// non-operator's `/me hi @a` is broadcast as the literal `hi @a`.
/// DETECTS: a different cap, truncating instead of failing, or resolving
/// selectors for non-operators.
async fn me_bounds(b: &Backend) {
    let c = b.join("MeLen").await;
    let peer = b.join("MeLenPeer").await;
    let emote = ct(&c, "emote_command");
    let long = "e".repeat(256);
    let pm = peer.mark();
    run(b, &c, &format!("me {long}")).await;
    run(b, &c, "me hi @a").await;
    let got: Vec<_> = disguised_chats(&peer.events_since(pm))
        .into_iter()
        .map(|d| (d.message.plain(), d.bound.chat_type))
        .collect();
    assert_eq!(got, [(long.clone(), emote), ("hi @a".to_owned(), emote)]);
    let pm = peer.mark();
    let m = run(b, &c, &format!("me {long}x")).await;
    let f = failures(&c.events_since(m));
    assert_eq!(
        f.first().map(String::as_str),
        Some("argument.message.too_long[257,256]"),
        "{f:?}"
    );
    assert!(disguised_chats(&peer.events_since(pm)).is_empty());
    c.assert_healthy();
}

/// VANILLA: operator selector resolution in a message
/// (`MessageArgument.Message.toComponent`, `EntitySelector.joinNames`).
/// EXPECT: an operator's `/me hi @a` is broadcast with `@a` replaced by
/// both player names (no literal `@a`).
/// DETECTS: never resolving selectors in messages.
async fn me_operator_selector(b: &Backend) {
    let c = b.join("MeOp").await;
    let peer = b.join("MeOpPeer").await;
    op(b, &c, "MeOp").await;
    let pm = peer.mark();
    run(b, &c, "me hi @a").await;
    let got: Vec<_> = disguised_chats(&peer.events_since(pm))
        .into_iter()
        .map(|d| d.message.plain())
        .collect();
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].starts_with("hi ")
            && got[0].contains("MeOp")
            && got[0].contains("MeOpPeer")
            && !got[0].contains('@'),
        "resolved selector: {got:?}"
    );
}

/// VANILLA: `TeamMsgCommand` (module doc).
/// EXPECT: without a team `/teammsg x` and `/tm x` fail with
/// `commands.teammsg.failed.noteam`. After an operator puts TmA and TmB in
/// team `Tm`: TmA's `/tm team_note` gives TmA one team_msg_command_outgoing
/// and TmB one team_msg_command_incoming, both with name = TmA's display
/// name and target `chat.square_brackets[Tm]` (hover
/// `chat.type.team.hover`, click suggest `/teammsg `); outsider TmC gets
/// nothing.
/// DETECTS: missing `/teammsg`/`/tm`, leaking to non-members, wrong chat
/// types or a missing team target name.
async fn teammsg(b: &Backend) {
    let a = b.join("TmA").await;
    let bb = b.join("TmB").await;
    let outsider = b.join("TmC").await;
    for cmd in ["teammsg x", "tm x"] {
        let m = run(b, &a, cmd).await;
        let f = failures(&a.events_since(m));
        assert_eq!(
            f.first().map(String::as_str),
            Some("commands.teammsg.failed.noteam"),
            "/{cmd}: {f:?}"
        );
    }
    op(b, &outsider, "TmC").await;
    run(b, &outsider, "team add Tm").await;
    run(b, &outsider, "team join Tm TmA").await;
    run(b, &outsider, "team join Tm TmB").await;
    let (am, bm, om) = (a.mark(), bb.mark(), outsider.mark());
    run(b, &a, "tm team_note").await;
    let (out_t, in_t) = (
        ct(&a, "team_msg_command_outgoing"),
        ct(&a, "team_msg_command_incoming"),
    );
    let sa = disguised_chats(&a.events_since(am));
    let sb = disguised_chats(&bb.events_since(bm));
    assert_eq!(sa.len(), 1, "sender copies {sa:?}");
    assert_eq!(sb.len(), 1, "member copies {sb:?}");
    assert_eq!(
        (sa[0].bound.chat_type, sb[0].bound.chat_type),
        (out_t, in_t)
    );
    for d in [&sa[0], &sb[0]] {
        assert_eq!(d.message.plain(), "team_note");
        let t = d.bound.target.as_ref().expect("team target name");
        assert_eq!(t.plain(), "chat.square_brackets[Tm]");
        let hover = t.0.get("hover_event").map(|h| {
            (
                h.get("action").and_then(|x| x.as_str()).map(str::to_owned),
                h.get("value")
                    .map(|v| crate::vanilla_likeness::harness::codec::Text(v.clone()).plain()),
            )
        });
        assert_eq!(
            hover,
            Some((
                Some("show_text".to_owned()),
                Some("chat.type.team.hover".to_owned())
            ))
        );
        let click =
            t.0.get("click_event")
                .and_then(|c| c.get("command"))
                .and_then(|x| x.as_str());
        assert_eq!(click, Some("/teammsg "));
        let issues = display_name_issues(&d.bound.name.0, "TmA", a.uuid());
        assert!(issues.is_empty(), "sender name: {issues:?}");
    }
    assert!(
        disguised_chats(&outsider.events_since(om)).is_empty(),
        "outsider received team chat"
    );
}

dual! {
    msg_to_self_sends_outgoing_then_incoming_to_sender
        / stock_msg_to_self_sends_outgoing_then_incoming_to_sender => msg_self();
    msg_tell_w_bind_outgoing_with_target_and_incoming_without
        / stock_msg_tell_w_bind_outgoing_with_target_and_incoming_without => msg_bindings();
    msg_unknown_player_selector_and_incomplete_commands_fail
        / stock_msg_unknown_player_selector_and_incomplete_commands_fail => msg_errors();
    me_action_256_accepted_257_too_long_and_selectors_literal_for_non_op
        / stock_me_action_256_accepted_257_too_long_and_selectors_literal_for_non_op => me_bounds();
    me_operator_selector_resolves_to_player_names
        / stock_me_operator_selector_resolves_to_player_names => me_operator_selector();
    teammsg_requires_team_and_reaches_only_members
        / stock_teammsg_requires_team_and_reaches_only_members => teammsg();
}
