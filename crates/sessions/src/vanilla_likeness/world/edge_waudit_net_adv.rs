//! `/advancement`, advancement announcements and sync, `/waypoint` and the
//! `locator_bar` rule (World audit, fork 5). Status: awaiting independent
//! validation.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `server/commands/AdvancementCommands.java`: `perform` (single
//!   advancement → `one.to.one` [name, player]; several → `many.to.one`
//!   [`advancements.size()`, player]; nothing changed → the matching
//!   `.failure` exception), `performCriterion` (`criterionNotFound`
//!   [name, criterion] when the criterion is unknown, else
//!   `criterion.to.one.success` [criterion, name, player]), `getAdvancements`
//!   (UNTIL = parents from the nearest up, then the target; FROM = target
//!   then all descendants depth first; THROUGH = both), `everything` =
//!   `getAllAdvancements()` with `showAdvancements` false (flushes before
//!   and after with true / false).
//! - `advancements/Advancement.java` `name` (display title decorated in
//!   `chat.square_brackets`). `data/minecraft/advancement/**`: 1866 JSON
//!   files (16 in `story/`); story tree: root → mine_stone → upgrade_tools
//!   → smelt_iron → {iron_tools → mine_diamond → {enchant_item,
//!   shiny_gear}, lava_bucket → form_obsidian → enter_the_nether →
//!   {cure_zombie_villager (goal), follow_ender_eye → enter_the_end},
//!   obtain_armor → deflect_arrow}; `story/root` has
//!   `announce_to_chat: false`, the others the default true.
//! - `server/PlayerAdvancements.java` `award` 218-241 (announcement
//!   `chat.type.advancement.<frame>` [player, name] via
//!   `PlayerList.broadcastSystemMessage` when `announceToChat` and rule
//!   `show_advancement_messages`), `flushDirty` 305-338 (packet only when
//!   something visible changed; `isFirstPacket` cleared on the first call,
//!   whatever was sent), `server/advancements/AdvancementVisibilityEvaluator`
//!   (an unfinished advancement is visible only when one of its two
//!   nearest ancestors, or itself, is done: `VISIBILITY_DEPTH` 2).
//!   `ClientboundUpdateAdvancementsPacket` codec: BOOL reset, added,
//!   removed, progress, BOOL showAdvancements (last byte).
//! - `server/commands/WaypointCommand.java` (`list` → `list.success`
//!   [count, dimension, names] or `list.empty` [dimension]; `modify color`
//!   → `modify.color` [color name]; `color reset` → `modify.color.reset`;
//!   `style set` → `modify.style`; each `mutateIcon` untracks and re-tracks
//!   the waypoint).
//! - `server/waypoints/ServerWaypointManager.java`: `breakAllConnections`
//!   (rule off: every connection sends UNTRACK), `updatePlayer` (rule on:
//!   `MinecraftServer.onGameRuleChanged` 2388-2398 creates the missing
//!   connections), `createConnection` (only when the receiver's level has
//!   the rule on); `world/entity/LivingEntity.java`
//!   `makeWaypointConnectionWith` 4375-4387 (source chunk in the receiver's
//!   view → `EntityBlockConnection`, TRACK VEC3I of `blockPosition()`);
//!   `world/waypoints/Waypoint.java` `Icon` (style `minecraft:default`,
//!   color = `TeamColor.rgb()`, RED = 0xFF5555).
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, Text};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};

use super::edge_cmds_support::{
    args_of, dual, exec_error, idle, int_arg as int_of, op, run_key, wait_events,
};
use super::edge_session_support::position;
use super::edge_social_support::{args, chats, int_arg, place};
use super::edge_waudit_net_support::*;

async fn join(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    b.quiet().await;
    position(b, &c).await;
    c
}

fn arg(t: &Text, i: usize) -> Nbt {
    match t.0.get("with") {
        Some(Nbt::List(v)) => v[i].clone(),
        other => panic!("no args in {t:?}: {other:?}"),
    }
}

fn find(ev: &[Event], key: &str) -> Text {
    chats(ev)
        .into_iter()
        .find(|t| t.translate_key() == Some(key))
        .unwrap_or_else(|| fail(&format!("no {key}"), ev))
}

fn announcements(ev: &[Event]) -> Vec<Text> {
    chats(ev)
        .into_iter()
        .filter(|t| {
            t.translate_key()
                .is_some_and(|k| k.starts_with("chat.type.advancement."))
        })
        .collect()
}

fn title(id: &str) -> String {
    format!("advancements.story.{id}.title")
}

/// VANILLA: module docs (`AdvancementCommands`, story tree, `award`).
/// EXPECT, as player AdvOp (operator):
///   1 `grant @s only story/root` → `grant.one.to.one.success` [root
///     title, AdvOp], no announcement (`announce_to_chat` false);
///   2 again → failure `grant.one.to.one.failure`;
///   3 `grant @s only story/mine_stone get_stone` →
///     `grant.criterion.to.one.success` [get_stone, title, AdvOp] and one
///     `chat.type.advancement.task` [AdvOp, mine_stone title];
///   4 `... mine_stone nope` → failure `criterionNotFound` [title, nope];
///   5 `grant @s until story/smelt_iron` → `grant.many.to.one.success`
///     [4, AdvOp], 2 announcements (upgrade_tools, smelt_iron);
///   6 `grant @s from story/smelt_iron` → `grant.many.to.one.success`
///     [13, AdvOp], 12 announcements, exactly one of them `.goal`;
///   7 `grant @s through story/root` → failure `grant.many.to.one.failure`
///     [16, AdvOp];
///   8 `revoke @s only story/mine_stone get_stone` →
///     `revoke.criterion.to.one.success`; 9 `revoke @s only story/root` →
///     `revoke.one.to.one.success`; 10 again → `revoke.one.to.one.failure`;
///   11 `revoke @s everything` → `revoke.many.to.one.success` [1866, AdvOp].
/// DETECTS: wrong mode expansion, counting changed instead of selected
///   advancements, missing failures, wrong announcement frames.
async fn advancement_command_paths(b: &Backend) {
    let c = join(b, "AdvOp").await;
    op(b, &c).await;
    let ev = run_key(
        b,
        &c,
        "advancement grant @s only minecraft:story/root",
        "commands.advancement.grant.one.to.one.success",
    )
    .await;
    let t = find(&ev, "commands.advancement.grant.one.to.one.success");
    assert!(
        mentions_key(&arg(&t, 0), &title("root")) && args(&t)[1] == "AdvOp",
        "1: {t:?}"
    );
    assert!(
        announcements(&ev).is_empty(),
        "1: root is not announced\n{}",
        fmt_events(&ev)
    );

    let t = exec_error(
        b,
        &c,
        "advancement grant @s only minecraft:story/root",
        "commands.advancement.grant.one.to.one.failure",
    )
    .await;
    assert!(mentions_key(&t.0, &title("root")), "2: {t:?}");

    let ev = run_key(
        b,
        &c,
        "advancement grant @s only minecraft:story/mine_stone get_stone",
        "commands.advancement.grant.criterion.to.one.success",
    )
    .await;
    let t = find(&ev, "commands.advancement.grant.criterion.to.one.success");
    assert!(
        args(&t)[0] == "get_stone"
            && mentions_key(&arg(&t, 1), &title("mine_stone"))
            && args(&t)[2] == "AdvOp",
        "3: {t:?}"
    );
    let a = announcements(&ev);
    assert!(
        a.len() == 1
            && a[0].translate_key() == Some("chat.type.advancement.task")
            && args(&a[0])[0] == "AdvOp"
            && mentions_key(&arg(&a[0], 1), &title("mine_stone")),
        "3: announcement {a:?}"
    );

    let t = exec_error(
        b,
        &c,
        "advancement grant @s only minecraft:story/mine_stone nope",
        "commands.advancement.criterionNotFound",
    )
    .await;
    assert!(
        mentions_key(&t.0, &title("mine_stone")) && Text(t.0.clone()).plain().contains("nope"),
        "4: {t:?}"
    );

    let ev = run_key(
        b,
        &c,
        "advancement grant @s until minecraft:story/smelt_iron",
        "commands.advancement.grant.many.to.one.success",
    )
    .await;
    let t = find(&ev, "commands.advancement.grant.many.to.one.success");
    assert_eq!((int_arg(&t, 0), args(&t)[1].as_str()), (4, "AdvOp"), "5");
    assert_eq!(
        announcements(&ev).len(),
        2,
        "5: announcements\n{}",
        fmt_events(&ev)
    );

    let ev = run_key(
        b,
        &c,
        "advancement grant @s from minecraft:story/smelt_iron",
        "commands.advancement.grant.many.to.one.success",
    )
    .await;
    let t = find(&ev, "commands.advancement.grant.many.to.one.success");
    assert_eq!(int_arg(&t, 0), 13, "6: count");
    let a = announcements(&ev);
    let goals = a
        .iter()
        .filter(|t| t.translate_key() == Some("chat.type.advancement.goal"))
        .count();
    assert_eq!((a.len(), goals), (12, 1), "6: announcements {a:?}");

    let t = exec_error(
        b,
        &c,
        "advancement grant @s through minecraft:story/root",
        "commands.advancement.grant.many.to.one.failure",
    )
    .await;
    let a7 = args_of(&t);
    assert_eq!(int_of(&a7[0]), Some(16), "7: {t:?}");

    run_key(
        b,
        &c,
        "advancement revoke @s only minecraft:story/mine_stone get_stone",
        "commands.advancement.revoke.criterion.to.one.success",
    )
    .await;
    run_key(
        b,
        &c,
        "advancement revoke @s only minecraft:story/root",
        "commands.advancement.revoke.one.to.one.success",
    )
    .await;
    exec_error(
        b,
        &c,
        "advancement revoke @s only minecraft:story/root",
        "commands.advancement.revoke.one.to.one.failure",
    )
    .await;
    let ev = run_key(
        b,
        &c,
        "advancement revoke @s everything",
        "commands.advancement.revoke.many.to.one.success",
    )
    .await;
    let t = find(&ev, "commands.advancement.revoke.many.to.one.success");
    assert_eq!(int_arg(&t, 0), 1866, "11: all loaded advancements");
    c.assert_healthy();
}

/// VANILLA: module docs (`award` announcement gate).
/// EXPECT: with the default rule, granting story/mine_stone to the
///   operator sends the peer one `chat.type.advancement.task`; after
///   `gamerule show_advancement_messages false`, granting
///   story/upgrade_tools sends neither player an announcement.
/// DETECTS: announcements that ignore the rule or skip other players.
async fn show_advancement_messages(b: &Backend) {
    let o = join(b, "AnnOp").await;
    op(b, &o).await;
    let p = join(b, "AnnPeer").await;
    let mp = p.mark();
    run_key(
        b,
        &o,
        "advancement grant @s only minecraft:story/mine_stone",
        "commands.advancement.grant.one.to.one.success",
    )
    .await;
    wait_events(b, &p, mp, 10, "peer announcement", |ev| {
        !announcements(ev).is_empty()
    })
    .await;
    let a = announcements(&p.events_since(mp));
    assert!(
        a.len() == 1 && args(&a[0])[0] == "AnnOp",
        "peer announcement {a:?}"
    );

    run_key(
        b,
        &o,
        "gamerule show_advancement_messages false",
        "commands.gamerule.set",
    )
    .await;
    let (mo, mp) = (o.mark(), p.mark());
    run_key(
        b,
        &o,
        "advancement grant @s only minecraft:story/upgrade_tools",
        "commands.advancement.grant.one.to.one.success",
    )
    .await;
    idle(b, 3).await;
    assert!(
        announcements(&o.events_since(mo)).is_empty(),
        "operator: no announcement"
    );
    assert!(
        announcements(&p.events_since(mp)).is_empty(),
        "peer: no announcement"
    );
    o.assert_healthy();
    p.assert_healthy();
}

/// VANILLA: module docs (`flushDirty`, visibility depth 2,
///   `everything` with showAdvancements false).
/// EXPECT: within 40 ticks of joining, exactly one UpdateAdvancements,
///   reset true, mentioning recipes/root and
///   recipes/decorations/crafting_table but not story/root (the
///   `unlock_right_away` criterion uses `minecraft:tick`, fired by
///   `ServerPlayer.doTick` 693 before `flushDirty` 701; a done advancement
///   is visible without a display, and so is its root:
///   `isSelfOrDescendantDone`); after `grant only story/root` one packet with
///   reset false, showAdvancements true, mentioning story/root,
///   story/mine_stone and story/upgrade_tools but not story/smelt_iron.
/// LIMITS: `grant @s everything` (the only path with showAdvancements
///   false) also awards every recipe reward; the resulting ~1745-entry
///   RecipeBookAdd closes the shared harness client (INFRA, noted by
///   world-edge_dims), so that flag is not asserted (NEEDS HARNESS).
/// TRAP: the first stock run showed this packet; the original expectation
///   (no packet) missed the tick-triggered recipe advancement.
/// DETECTS: sending invisible advancements, a reset flag after the first
///   flush, a wrong visibility depth.
async fn update_advancements_sync(b: &Backend) {
    let c = join(b, "SyncOp").await;
    idle(b, 40).await;
    let first = advancement_updates(&c.st().events);
    assert_eq!(
        first.len(),
        1,
        "one UpdateAdvancements after join: {:?}",
        first.iter().map(|x| x.0).collect::<Vec<_>>()
    );
    let (reset, raw) = &first[0];
    assert!(*reset, "the first flush has reset true");
    for (id, want) in [
        ("minecraft:recipes/root", true),
        ("minecraft:recipes/decorations/crafting_table", true),
        ("minecraft:story/root", false),
    ] {
        assert_eq!(contains_identifier(raw, id), want, "first packet: {id}");
    }
    op(b, &c).await;
    let m = c.mark();
    run_key(
        b,
        &c,
        "advancement grant @s only minecraft:story/root",
        "commands.advancement.grant.one.to.one.success",
    )
    .await;
    let ev = wait_events(b, &c, m, 10, "UpdateAdvancements", |ev| {
        !advancement_updates(ev).is_empty()
    })
    .await;
    let u = advancement_updates(&ev);
    assert_eq!(u.len(), 1, "one UpdateAdvancements:\n{}", fmt_events(&ev));
    let (reset, raw) = &u[0];
    assert!(!reset, "reset false after the first flush");
    assert_eq!(raw.last(), Some(&1), "showAdvancements true");
    for (id, want) in [
        ("minecraft:story/root", true),
        ("minecraft:story/mine_stone", true),
        ("minecraft:story/upgrade_tools", true),
        ("minecraft:story/smelt_iron", false),
    ] {
        assert_eq!(contains_identifier(raw, id), want, "visibility of {id}");
    }
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// Waypoints
// ---------------------------------------------------------------------------

fn about(ws: &[Waypoint], uuid: [u8; 16]) -> Vec<Waypoint> {
    ws.iter()
        .filter(|w| w.uuid == Some(uuid))
        .cloned()
        .collect()
}

/// VANILLA: module docs (`WaypointCommand`, `ServerWaypointManager`,
///   `onGameRuleChanged` for `locator_bar`).
/// EXPECT: operator WpOp at spawn, peer WpPeer at (4.5, 64, 8.5).
///   `waypoint list` → `list.success` [2, minecraft:overworld, ..];
///   `execute in minecraft:the_nether run waypoint list` → `list.empty`
///   [minecraft:the_nether]. `locator_bar false` then `true`: WpOp gets
///   exactly one TRACK for WpPeer: VEC3I (4, 64, 8), style
///   minecraft:default, no color (and WpPeer one TRACK for WpOp).
///   `locator_bar false` again: each gets exactly one UNTRACK for the
///   other. While off, `waypoint modify WpPeer color red` →
///   `modify.color` and no waypoint packet; `locator_bar true` → TRACK for
///   WpPeer with color FF5555. `color reset` → `modify.color.reset`,
///   UNTRACK then TRACK without color; `style set minecraft:bowtie` →
///   `modify.style`, UNTRACK then TRACK with style minecraft:bowtie.
/// DETECTS: waypoint traffic while the locator bar is off, missing
///   re-track on icon changes, wrong colors, list counts.
async fn waypoints_and_locator_bar(b: &Backend) {
    let o = join(b, "WpOp").await;
    op(b, &o).await;
    let p = join(b, "WpPeer").await;
    place(b, &p, "WpPeer", [4.5, 64.0, 8.5], true).await;
    idle(b, 3).await;
    let (ou, pu) = (o.st().uuid, p.st().uuid);

    let ev = run_key(b, &o, "waypoint list", "commands.waypoint.list.success").await;
    let t = find(&ev, "commands.waypoint.list.success");
    assert_eq!(
        (int_arg(&t, 0), args(&t)[1].as_str()),
        (2, "minecraft:overworld"),
        "list"
    );
    let ev = run_key(
        b,
        &o,
        "execute in minecraft:the_nether run waypoint list",
        "commands.waypoint.list.empty",
    )
    .await;
    assert_eq!(
        args(&find(&ev, "commands.waypoint.list.empty")),
        ["minecraft:the_nether"]
    );

    let rule = |v: &'static str| format!("gamerule locator_bar {v}");
    run_key(b, &o, &rule("false"), "commands.gamerule.set").await;
    let (mo, mp) = (o.mark(), p.mark());
    run_key(b, &o, &rule("true"), "commands.gamerule.set").await;
    wait_events(b, &p, mp, 10, "peer TRACK", |ev| {
        !about(&waypoints(ev), ou).is_empty()
    })
    .await;
    idle(b, 3).await;
    let track = about(&waypoints(&o.events_since(mo)), pu);
    assert_eq!(
        track,
        vec![Waypoint {
            op: 0,
            uuid: Some(pu),
            style: "minecraft:default".into(),
            color: None,
            kind: 1,
            contents: vec![4, 64, 8],
        }],
        "operator TRACK of the peer"
    );
    let back = about(&waypoints(&p.events_since(mp)), ou);
    assert!(
        back.len() == 1 && back[0].op == 0,
        "peer TRACK of the operator {back:?}"
    );

    let (mo, mp) = (o.mark(), p.mark());
    run_key(b, &o, &rule("false"), "commands.gamerule.set").await;
    idle(b, 3).await;
    let ops = |c: &Client, m, u| {
        about(&waypoints(&c.events_since(m)), u)
            .iter()
            .map(|w| w.op)
            .collect::<Vec<_>>()
    };
    assert_eq!(ops(&o, mo, pu), vec![1], "operator UNTRACK");
    assert_eq!(ops(&p, mp, ou), vec![1], "peer UNTRACK");

    let mo = o.mark();
    let ev = run_key(
        b,
        &o,
        "waypoint modify WpPeer color red",
        "commands.waypoint.modify.color",
    )
    .await;
    assert_eq!(args(&find(&ev, "commands.waypoint.modify.color")), ["red"]);
    idle(b, 3).await;
    assert!(
        waypoints(&o.events_since(mo)).is_empty(),
        "locator bar off: no waypoint packets"
    );
    run_key(b, &o, &rule("true"), "commands.gamerule.set").await;
    idle(b, 3).await;
    let t = about(&waypoints(&o.events_since(mo)), pu);
    assert!(
        t.len() == 1 && t[0].op == 0 && t[0].color == Some([0xFF, 0x55, 0x55]),
        "red TRACK {t:?}"
    );

    for (cmd, key, check) in [
        (
            "waypoint modify WpPeer color reset",
            "commands.waypoint.modify.color.reset",
            0,
        ),
        (
            "waypoint modify WpPeer style set minecraft:bowtie",
            "commands.waypoint.modify.style",
            1,
        ),
    ] {
        let mo = o.mark();
        run_key(b, &o, cmd, key).await;
        idle(b, 3).await;
        let w = about(&waypoints(&o.events_since(mo)), pu);
        assert_eq!(
            w.iter().map(|x| x.op).collect::<Vec<_>>(),
            vec![1, 0],
            "{cmd}: UNTRACK then TRACK"
        );
        if check == 0 {
            assert_eq!(w[1].color, None, "{cmd}");
        } else {
            assert_eq!(w[1].style, "minecraft:bowtie", "{cmd}");
        }
    }
    o.assert_healthy();
    p.assert_healthy();
}

dual! {
    advancement_command_modes_feedback_and_failures => advancement_command_paths();
    show_advancement_messages_gates_announcements => show_advancement_messages();
    update_advancements_sends_only_visible_changes => update_advancements_sync();
    waypoint_commands_and_locator_bar_connections => waypoints_and_locator_bar();
}
