//! `/team` edge cases: every subcommand and every `modify` option with the
//! exact `ClientboundSetPlayerTeamPacket` methods, parameters and option
//! bits, "unchanged" errors, membership moves, joiner synchronisation, and
//! the collision-rule push matrix. Awaiting independent validation.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `server/commands/TeamCommand.java`: `createTeam` 288-299 calls
//!   `addPlayerTeam` and then `setDisplayName` (so method 0 is followed by
//!   method 2 even without a display name); every `set*` except prefix and
//!   suffix throws its `unchanged`/`already*` error for an equal value;
//!   `setPrefix`/`setSuffix` always succeed; `leaveTeam` has no zero-result
//!   error (`CommandResponseTracker` NON_ZERO count 0 → the `.multiple`
//!   message with 0); `emptyTeam` throws `commands.team.empty.unchanged` for
//!   an empty team; `clearColor` throws `commands.team.option.color.unchanged`
//!   when no colour is set.
//! - `world/scores/PlayerTeam.java`: defaults (display = literal name, empty
//!   prefix/suffix, friendly fire and see-invisibles true, name tag and death
//!   message visibility ALWAYS, no colour, collision ALWAYS); every setter
//!   calls `Scoreboard.onTeamChanged`; `packOptions` 1 = friendly fire,
//!   2 = see friendly invisibles.
//! - `world/scores/Team.java`: `Visibility` ids ALWAYS 0, NEVER 1,
//!   HIDE_FOR_OTHER_TEAMS 2, HIDE_FOR_OWN_TEAM 3; `CollisionRule` ids ALWAYS 0,
//!   NEVER 1, PUSH_OTHER_TEAMS 2, PUSH_OWN_TEAM 3. `world/scores/TeamColor.java`:
//!   ids 0 (black) .. 15 (white).
//! - `world/scores/Scoreboard.java` `addPlayerToTeam` 312-319: a member of
//!   any team (the same one included) is removed first; `removePlayerTeam`
//!   drops members without per-member events.
//! - `server/ServerScoreboard.java`: `addPlayerToTeam` broadcasts method 3,
//!   `removePlayerFromTeam` method 4, `onTeamAdded` method 0 with the member
//!   list, `onTeamChanged` method 2, `onTeamRemoved` method 1.
//! - `network/protocol/game/ClientboundSetPlayerTeamPacket.java`: methods
//!   0 add, 1 remove, 2 change, 3 join, 4 leave; parameters for 0 and 2
//!   (death-message visibility is not on the wire); players for 0, 3, 4.
//! - `server/players/PlayerList.java` `updateEntireScoreboard` 207-215: a
//!   joining player gets method 0 (full parameters and members) per team.
//! - `world/entity/EntitySelector.java` `pushableBy` 53-87 and
//!   `world/entity/LivingEntity.java` `pushEntities` 3428 (run from `aiStep`
//!   for server players too) / `world/entity/Entity.java` `push` 2013-2064
//!   (`needsSync`, so `ServerEntity.sendChanges` sends SetEntityMotion).
use super::edge_social_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};

fn def(name: &str) -> TeamParams {
    TeamParams {
        display: name.into(),
        prefix: String::new(),
        suffix: String::new(),
        nametag: 0,
        collision: 0,
        color: None,
        options: 3,
    }
}

fn pkt(name: &str, method: i8, params: Option<TeamParams>, players: &[&str]) -> TeamPkt {
    TeamPkt {
        name: name.into(),
        method,
        params,
        players: players.iter().map(|s| s.to_string()).collect(),
    }
}

/// `/team <args>` expecting feedback `key` and exactly `expect` team packets.
async fn team(b: &Backend, op: &Client, a: &str, key: &str, expect: Vec<TeamPkt>) -> Vec<Event> {
    let ev = cmd(b, op, &format!("team {a}"), key).await;
    assert_eq!(
        teams(&ev),
        expect,
        "`/team {a}` SetPlayerTeam packets:\n{}",
        fmt_events(&ev)
    );
    ev
}

/// `team modify <t> <option>`: `Some(p)` → one method-2 packet with `p`;
/// `None` → none.
async fn modify(
    b: &Backend,
    op: &Client,
    t: &str,
    option: &str,
    key: &str,
    p: Option<&TeamParams>,
) {
    let expect = p
        .map(|p| vec![pkt(t, 2, Some(p.clone()), &[])])
        .unwrap_or_default();
    team(b, op, &format!("modify {t} {option}"), key, expect).await;
}

/// VANILLA: `TeamCommand.createTeam` 288-299; `Scoreboard.addPlayerTeam`;
///   `ServerScoreboard.onTeamAdded`/`onTeamChanged`.
/// EXPECT: `team add edgeA` sends method 0 (default parameters, no players)
///   then method 2 (same parameters); feedback `commands.team.add.success
///   [chat.square_brackets[edgeA]]`. A duplicate fails with
///   `commands.team.add.duplicate` and sends nothing. `team add edgeB
///   "Bravo"` sends method 0 with display `edgeB`, then method 2 with
///   `Bravo`.
/// DETECTS: a single add packet, an add packet already carrying the custom
///   display name, re-adding on duplicate.
async fn team_add(b: &Backend) {
    let op = op_join(b, OP).await;
    let ev = team(
        b,
        &op,
        "add edgeA",
        "commands.team.add.success",
        vec![
            pkt("edgeA", 0, Some(def("edgeA")), &[]),
            pkt("edgeA", 2, Some(def("edgeA")), &[]),
        ],
    )
    .await;
    assert_eq!(
        args(&feedback(&ev, "commands.team.add.success")),
        vec!["chat.square_brackets[edgeA]".to_string()]
    );
    team(b, &op, "add edgeA", "commands.team.add.duplicate", vec![]).await;
    let bravo = TeamParams {
        display: "Bravo".into(),
        ..def("edgeB")
    };
    team(
        b,
        &op,
        "add edgeB \"Bravo\"",
        "commands.team.add.success",
        vec![
            pkt("edgeB", 0, Some(def("edgeB")), &[]),
            pkt("edgeB", 2, Some(bravo), &[]),
        ],
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `TeamCommand.setNameTagVisibility` / `setCollision` /
///   `setDeathMessageVisibility` (unchanged errors), `Team.Visibility` and
///   `Team.CollisionRule` ids, `Parameters` (death-message visibility not on
///   the wire).
/// EXPECT (per `which`): the default `always` is rejected with the
///   option's `unchanged` error and no packet; every other value sends one
///   method-2 packet with the id in place (`nametag`/`collision`), or the
///   unchanged default parameters (`death`); repeating a value is rejected.
/// DETECTS: wrong enum ids, swapped hideForOwnTeam/hideForOtherTeams or
///   pushOwnTeam/pushOtherTeams ids, missing unchanged checks, a death-message
///   option that leaks into another wire field.
async fn visibility_option(b: &Backend, which: &str) {
    let op = op_join(b, OP).await;
    let t = "edgeV";
    team(
        b,
        &op,
        &format!("add {t}"),
        "commands.team.add.success",
        vec![pkt(t, 0, Some(def(t)), &[]), pkt(t, 2, Some(def(t)), &[])],
    )
    .await;
    let (option, key, values): (&str, &str, &[(&str, i32)]) = match which {
        "nametag" => (
            "nametagVisibility",
            "commands.team.option.nametagVisibility",
            &[
                ("never", 1),
                ("hideForOtherTeams", 2),
                ("hideForOwnTeam", 3),
                ("always", 0),
            ],
        ),
        "collision" => (
            "collisionRule",
            "commands.team.option.collisionRule",
            &[
                ("never", 1),
                ("pushOtherTeams", 2),
                ("pushOwnTeam", 3),
                ("always", 0),
            ],
        ),
        _ => (
            "deathMessageVisibility",
            "commands.team.option.deathMessageVisibility",
            &[
                ("never", 1),
                ("hideForOtherTeams", 2),
                ("hideForOwnTeam", 3),
                ("always", 0),
            ],
        ),
    };
    modify(
        b,
        &op,
        t,
        &format!("{option} always"),
        &format!("{key}.unchanged"),
        None,
    )
    .await;
    for &(value, id) in values {
        let mut p = def(t);
        match which {
            "nametag" => p.nametag = id,
            "collision" => p.collision = id,
            _ => {}
        }
        let opt = format!("{option} {value}");
        modify(b, &op, t, &opt, &format!("{key}.success"), Some(&p)).await;
        modify(b, &op, t, &opt, &format!("{key}.unchanged"), None).await;
    }
    op.assert_healthy();
}

/// VANILLA: `TeamCommand.setFriendlyFire`/`setFriendlySight`,
///   `PlayerTeam.packOptions`.
/// EXPECT: option byte 3 → (friendlyFire false) 2 → (seeFriendlyInvisibles
///   false) 0 → (friendlyFire true) 1 → (seeFriendlyInvisibles true) 3, each
///   one method-2 packet with `commands.team.option.<opt>.<enabled|disabled>`;
///   setting the current value fails with `alreadyEnabled`/`alreadyDisabled`
///   and sends nothing.
/// DETECTS: swapped option bits, wrong error branch, packets on no-ops.
async fn option_bits(b: &Backend) {
    let op = op_join(b, OP).await;
    let t = "edgeO";
    team(
        b,
        &op,
        &format!("add {t}"),
        "commands.team.add.success",
        vec![pkt(t, 0, Some(def(t)), &[]), pkt(t, 2, Some(def(t)), &[])],
    )
    .await;
    let ff = "commands.team.option.friendlyfire";
    let see = "commands.team.option.seeFriendlyInvisibles";
    let p = |options| TeamParams { options, ..def(t) };
    modify(
        b,
        &op,
        t,
        "friendlyFire true",
        &format!("{ff}.alreadyEnabled"),
        None,
    )
    .await;
    modify(
        b,
        &op,
        t,
        "seeFriendlyInvisibles true",
        &format!("{see}.alreadyEnabled"),
        None,
    )
    .await;
    modify(
        b,
        &op,
        t,
        "friendlyFire false",
        &format!("{ff}.disabled"),
        Some(&p(2)),
    )
    .await;
    modify(
        b,
        &op,
        t,
        "friendlyFire false",
        &format!("{ff}.alreadyDisabled"),
        None,
    )
    .await;
    modify(
        b,
        &op,
        t,
        "seeFriendlyInvisibles false",
        &format!("{see}.disabled"),
        Some(&p(0)),
    )
    .await;
    modify(
        b,
        &op,
        t,
        "seeFriendlyInvisibles false",
        &format!("{see}.alreadyDisabled"),
        None,
    )
    .await;
    modify(
        b,
        &op,
        t,
        "friendlyFire true",
        &format!("{ff}.enabled"),
        Some(&p(1)),
    )
    .await;
    modify(
        b,
        &op,
        t,
        "seeFriendlyInvisibles true",
        &format!("{see}.enabled"),
        Some(&p(3)),
    )
    .await;
    op.assert_healthy();
}

const COLORS: [&str; 16] = [
    "black",
    "dark_blue",
    "dark_green",
    "dark_aqua",
    "dark_red",
    "dark_purple",
    "gold",
    "gray",
    "dark_gray",
    "blue",
    "green",
    "aqua",
    "red",
    "light_purple",
    "yellow",
    "white",
];

/// VANILLA: `TeamCommand.setColor`/`clearColor`, `TeamColor` ids,
///   `Parameters.color` (`ByteBufCodecs.optional(TeamColor.STREAM_CODEC)`).
/// EXPECT: `color reset` without a colour fails with
///   `commands.team.option.color.unchanged`; each of the 16 colours in
///   declaration order sends method 2 with `Some(id)` (0..=15) and
///   `commands.team.option.color.success`; repeating `white` fails
///   unchanged; `color reset` then sends method 2 with no colour and
///   `commands.team.option.color.clear.success`.
/// DETECTS: legacy ChatFormatting ids, "reset" encoded as a colour id,
///   missing unchanged checks.
async fn colors(b: &Backend) {
    let op = op_join(b, OP).await;
    let t = "edgeC";
    team(
        b,
        &op,
        &format!("add {t}"),
        "commands.team.add.success",
        vec![pkt(t, 0, Some(def(t)), &[]), pkt(t, 2, Some(def(t)), &[])],
    )
    .await;
    let key = "commands.team.option.color";
    modify(b, &op, t, "color reset", &format!("{key}.unchanged"), None).await;
    for (id, name) in COLORS.iter().enumerate() {
        let p = TeamParams {
            color: Some(id as i32),
            ..def(t)
        };
        modify(
            b,
            &op,
            t,
            &format!("color {name}"),
            &format!("{key}.success"),
            Some(&p),
        )
        .await;
    }
    modify(b, &op, t, "color white", &format!("{key}.unchanged"), None).await;
    modify(
        b,
        &op,
        t,
        "color reset",
        &format!("{key}.clear.success"),
        Some(&def(t)),
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `TeamCommand.setPrefix`/`setSuffix` (no unchanged check,
///   `sendSuccess` with the component), `setDisplayName` (unchanged when
///   equal), `PlayerTeam.setPlayerPrefix`.
/// EXPECT: prefix "[P] " → method 2 with prefix "[P] "; the same prefix
///   again → another identical method 2 and success; suffix " [S]" → method 2
///   with both; displayName "edgeP" (equal to the default literal) fails
///   `commands.team.option.name.unchanged`; displayName "Papa" → method 2
///   with display "Papa" and `commands.team.option.name.success`.
/// DETECTS: suppressing repeated prefix packets, prefix/suffix swap, a
///   display-name change that resets prefix or suffix.
async fn prefix_suffix_display(b: &Backend) {
    let op = op_join(b, OP).await;
    let t = "edgeP";
    team(
        b,
        &op,
        &format!("add {t}"),
        "commands.team.add.success",
        vec![pkt(t, 0, Some(def(t)), &[]), pkt(t, 2, Some(def(t)), &[])],
    )
    .await;
    let mut p = TeamParams {
        prefix: "[P] ".into(),
        ..def(t)
    };
    for _ in 0..2 {
        modify(
            b,
            &op,
            t,
            "prefix \"[P] \"",
            "commands.team.option.prefix.success",
            Some(&p),
        )
        .await;
    }
    p.suffix = " [S]".into();
    modify(
        b,
        &op,
        t,
        "suffix \" [S]\"",
        "commands.team.option.suffix.success",
        Some(&p),
    )
    .await;
    modify(
        b,
        &op,
        t,
        "displayName \"edgeP\"",
        "commands.team.option.name.unchanged",
        None,
    )
    .await;
    p.display = "Papa".into();
    modify(
        b,
        &op,
        t,
        "displayName \"Papa\"",
        "commands.team.option.name.success",
        Some(&p),
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `TeamCommand.joinTeam`/`leaveTeam`, `Scoreboard.addPlayerToTeam`
///   312-319 (remove from the current team first, the same team included),
///   `ServerScoreboard.addPlayerToTeam`/`removePlayerFromTeam`,
///   `ScoreHolderArgument` (online name → the player; `#name` → name only).
/// EXPECT: `join tj1` (no members: the source) → [3 tj1 SocialOp];
///   `join tj1 SocialOp` again → [4 tj1, 3 tj1]; `join tj2 SocialOp` → [4 tj1,
///   3 tj2]; `join tj2 #fake` → [3 tj2 #fake]; `leave SocialOp` → [4 tj2]
///   with `commands.team.leave.success.single`; `leave SocialOp` again → no
///   packet and `commands.team.leave.success.multiple[0]`.
/// DETECTS: treating a re-join as a no-op, skipping the leave packet on a
///   move, rejecting fake holders, erroring on leave without a team.
async fn join_leave(b: &Backend) {
    let op = op_join(b, OP).await;
    for t in ["tj1", "tj2"] {
        team(
            b,
            &op,
            &format!("add {t}"),
            "commands.team.add.success",
            vec![pkt(t, 0, Some(def(t)), &[]), pkt(t, 2, Some(def(t)), &[])],
        )
        .await;
    }
    let j = "commands.team.join.success.single";
    team(b, &op, "join tj1", j, vec![pkt("tj1", 3, None, &[OP])]).await;
    team(
        b,
        &op,
        "join tj1 SocialOp",
        j,
        vec![pkt("tj1", 4, None, &[OP]), pkt("tj1", 3, None, &[OP])],
    )
    .await;
    team(
        b,
        &op,
        "join tj2 SocialOp",
        j,
        vec![pkt("tj1", 4, None, &[OP]), pkt("tj2", 3, None, &[OP])],
    )
    .await;
    team(
        b,
        &op,
        "join tj2 #fake",
        j,
        vec![pkt("tj2", 3, None, &["#fake"])],
    )
    .await;
    team(
        b,
        &op,
        "leave SocialOp",
        "commands.team.leave.success.single",
        vec![pkt("tj2", 4, None, &[OP])],
    )
    .await;
    let ev = team(
        b,
        &op,
        "leave SocialOp",
        "commands.team.leave.success.multiple",
        vec![],
    )
    .await;
    assert_eq!(
        int_arg(&feedback(&ev, "commands.team.leave.success.multiple"), 0),
        0
    );
    op.assert_healthy();
}

/// VANILLA: `TeamCommand.emptyTeam`/`deleteTeam`, `Scoreboard.
///   removePlayerTeam` (no per-member events), `TeamArgument` (`team.notFound`).
/// EXPECT: emptying a team with SocialOp and #x sends two method-4 packets
///   (one per member, in any order) and `commands.team.empty.success` with 2;
///   emptying again fails `commands.team.empty.unchanged`; removing a team
///   with two members sends only method 1; removing it again fails
///   `team.notFound[te]`.
/// DETECTS: a single bulk leave, leave packets on team removal, removing
///   an unknown team silently.
async fn empty_remove(b: &Backend) {
    let op = op_join(b, OP).await;
    let t = "te";
    team(
        b,
        &op,
        &format!("add {t}"),
        "commands.team.add.success",
        vec![pkt(t, 0, Some(def(t)), &[]), pkt(t, 2, Some(def(t)), &[])],
    )
    .await;
    for m in [OP, "#x"] {
        team(
            b,
            &op,
            &format!("join {t} {m}"),
            "commands.team.join.success.single",
            vec![pkt(t, 3, None, &[m])],
        )
        .await;
    }
    let ev = cmd(
        b,
        &op,
        &format!("team empty {t}"),
        "commands.team.empty.success",
    )
    .await;
    let mut got = teams(&ev);
    got.sort_by(|a, b| a.players.cmp(&b.players));
    assert_eq!(got, vec![pkt(t, 4, None, &["#x"]), pkt(t, 4, None, &[OP])]);
    assert_eq!(int_arg(&feedback(&ev, "commands.team.empty.success"), 0), 2);
    team(
        b,
        &op,
        &format!("empty {t}"),
        "commands.team.empty.unchanged",
        vec![],
    )
    .await;
    for m in [OP, "#x"] {
        team(
            b,
            &op,
            &format!("join {t} {m}"),
            "commands.team.join.success.single",
            vec![pkt(t, 3, None, &[m])],
        )
        .await;
    }
    team(
        b,
        &op,
        &format!("remove {t}"),
        "commands.team.remove.success",
        vec![pkt(t, 1, None, &[])],
    )
    .await;
    team(b, &op, &format!("remove {t}"), "team.notFound", vec![]).await;
    op.assert_healthy();
}

/// VANILLA: `TeamCommand.listTeams`/`listMembers`.
/// EXPECT: no teams → `commands.team.list.teams.empty`; two teams →
///   `commands.team.list.teams.success` with count 2; an empty team →
///   `commands.team.list.members.empty`; two members →
///   `commands.team.list.members.success` with count 2.
/// DETECTS: wrong list branches or counts.
async fn list(b: &Backend) {
    let op = op_join(b, OP).await;
    team(b, &op, "list", "commands.team.list.teams.empty", vec![]).await;
    for t in ["tl1", "tl2"] {
        team(
            b,
            &op,
            &format!("add {t}"),
            "commands.team.add.success",
            vec![pkt(t, 0, Some(def(t)), &[]), pkt(t, 2, Some(def(t)), &[])],
        )
        .await;
    }
    let ev = team(b, &op, "list", "commands.team.list.teams.success", vec![]).await;
    assert_eq!(
        int_arg(&feedback(&ev, "commands.team.list.teams.success"), 0),
        2
    );
    team(
        b,
        &op,
        "list tl1",
        "commands.team.list.members.empty",
        vec![],
    )
    .await;
    for m in [OP, "#m"] {
        team(
            b,
            &op,
            &format!("join tl1 {m}"),
            "commands.team.join.success.single",
            vec![pkt("tl1", 3, None, &[m])],
        )
        .await;
    }
    let ev = team(
        b,
        &op,
        "list tl1",
        "commands.team.list.members.success",
        vec![],
    )
    .await;
    assert_eq!(
        int_arg(&feedback(&ev, "commands.team.list.members.success"), 1),
        2
    );
    op.assert_healthy();
}

/// VANILLA: `PlayerList.updateEntireScoreboard` 207-215,
///   `createAddOrModifyPacket(team, true)`.
/// EXPECT: a player joining after team `ts` was configured (red, prefix
///   "P", friendly fire off, name tags never, collision never; members
///   SocialOp and #s) receives exactly one SetPlayerTeam for `ts`: method 0
///   with display "ts", prefix "P", suffix "", nametag 1, collision 1, colour
///   12, options 2 and both members.
/// DETECTS: missing team sync on join, syncing as method 2, stale defaults,
///   missing fake members.
async fn joiner_sync(b: &Backend) {
    let op = op_join(b, OP).await;
    let t = "ts";
    cmd(
        b,
        &op,
        &format!("team add {t}"),
        "commands.team.add.success",
    )
    .await;
    for (o, k) in [
        ("color red", "commands.team.option.color.success"),
        ("prefix \"P\"", "commands.team.option.prefix.success"),
        (
            "friendlyFire false",
            "commands.team.option.friendlyfire.disabled",
        ),
        (
            "nametagVisibility never",
            "commands.team.option.nametagVisibility.success",
        ),
        (
            "collisionRule never",
            "commands.team.option.collisionRule.success",
        ),
    ] {
        cmd(b, &op, &format!("team modify {t} {o}"), k).await;
    }
    for m in [OP, "#s"] {
        cmd(
            b,
            &op,
            &format!("team join {t} {m}"),
            "commands.team.join.success.single",
        )
        .await;
    }
    let late = plain_join(b, "LateJoiner").await;
    let mut got: Vec<TeamPkt> = teams(&late.events_since(0))
        .into_iter()
        .filter(|p| p.name == t)
        .collect();
    assert_eq!(got.len(), 1, "one SetPlayerTeam for {t} on join: {got:#?}");
    got[0].players.sort();
    assert_eq!(
        got[0],
        pkt(
            t,
            0,
            Some(TeamParams {
                display: t.into(),
                prefix: "P".into(),
                suffix: String::new(),
                nametag: 1,
                collision: 1,
                color: Some(12),
                options: 2,
            }),
            &["#s", OP],
        )
    );
    op.assert_healthy();
    late.assert_healthy();
}

#[derive(Clone, Copy, Debug)]
enum CowTeam {
    None,
    Same,
    Other(&'static str),
}

/// True if `ev` shows the cow `id` pushed toward +x: a SetEntityMotion
/// with vx > 0, a relative move with dx > 0, or an absolute position with
/// x > `x0`.
fn pushed(ev: &[Event], id: i32, x0: f64) -> bool {
    ev.iter().any(|e| match &e.pkt {
        Cb::EntityMotion { id: i, vel } => *i == id && vel[0] > 1e-4,
        Cb::MoveEntity {
            id: i,
            delta: Some(d),
            ..
        } => *i == id && d[0] > 0,
        Cb::EntityPositionSync { id: i, pos, .. } | Cb::TeleportEntity { id: i, pos, .. } => {
            *i == id && pos[0] > x0 + 1e-3
        }
        _ => false,
    })
}

/// VANILLA: `EntitySelector.pushableBy` 53-87: no push if either side's
///   rule is NEVER; otherwise, with `sameTeam = own != null &&
///   own.isAlliedTo(their)`, the result is `false` when either rule is
///   PUSH_OWN_TEAM and the two share a team, else `(own != PUSH_OTHER_TEAMS &&
///   their != PUSH_OTHER_TEAMS) || sameTeam`. (As written, PUSH_OTHER_TEAMS
///   only allows pushing within the same team.) A team-less entity counts as
///   ALWAYS. `LivingEntity.pushEntities` on the server player →
///   `Entity.push` → `needsSync` → SetEntityMotion for the cow.
/// EXPECT: a NoAI cow overlapping SocialOp (player x = 5.1, cow x = 5.5) is
///   pushed toward +x within 10 ticks iff `expect`.
/// DETECTS: ignoring team collision rules on the server, honouring only one
///   side's rule, "fixing" the PUSH_OTHER_TEAMS/PUSH_OWN_TEAM evaluation.
/// LIMITS: only the cow's motion is observed (the player's own client
///   decides its movement).
async fn push_rule(b: &Backend, player_rule: Option<&str>, cow: CowTeam, expect: bool) {
    let op = op_join(b, OP).await;
    if let Some(rule) = player_rule {
        cmd(b, &op, "team add pp", "commands.team.add.success").await;
        if rule != "always" {
            cmd(
                b,
                &op,
                &format!("team modify pp collisionRule {rule}"),
                "commands.team.option.collisionRule.success",
            )
            .await;
        }
        cmd(b, &op, "team join pp", "commands.team.join.success.single").await;
    }
    let cow_pos = [5.5, 64.0, 0.5];
    let id = b.summon_mob(&op, "cow", cow_pos).await;
    match cow {
        CowTeam::None => {}
        CowTeam::Same => {
            cmd(
                b,
                &op,
                "team join pp @e[type=minecraft:cow]",
                "commands.team.join.success.single",
            )
            .await;
        }
        CowTeam::Other(rule) => {
            cmd(b, &op, "team add pc", "commands.team.add.success").await;
            if rule != "always" {
                cmd(
                    b,
                    &op,
                    &format!("team modify pc collisionRule {rule}"),
                    "commands.team.option.collisionRule.success",
                )
                .await;
            }
            cmd(
                b,
                &op,
                "team join pc @e[type=minecraft:cow]",
                "commands.team.join.success.single",
            )
            .await;
        }
    }
    b.tick(2).await;
    let m = op.mark();
    place(b, &op, OP, [5.1, 64.0, 0.5], true).await;
    b.tick(10).await;
    let ev = op.events_since(m);
    assert_eq!(
        pushed(&ev, id, cow_pos[0]),
        expect,
        "player rule {player_rule:?}, cow {cow:?}: cow pushed?\n{}",
        fmt_events(&ev)
    );
    op.assert_healthy();
}

social_cases! {
    team_add_sends_add_then_change_and_rejects_duplicate: team_add();
    team_nametag_visibility_every_value: visibility_option("nametag");
    team_collision_rule_every_value: visibility_option("collision");
    team_death_message_visibility_every_value_off_wire: visibility_option("death");
    team_friendly_fire_and_see_invisibles_option_bits: option_bits();
    team_every_color_id_and_reset: colors();
    team_prefix_suffix_display_name: prefix_suffix_display();
    team_join_rejoin_move_fake_and_leave: join_leave();
    team_empty_and_remove_packets: empty_remove();
    team_list_teams_and_members: list();
    team_state_synced_to_late_joiner: joiner_sync();
    push_no_teams_pushes: push_rule(None, CowTeam::None, true);
    push_player_never_blocks: push_rule(Some("never"), CowTeam::None, false);
    push_cow_never_blocks: push_rule(None, CowTeam::Other("never"), false);
    push_player_always_same_team_pushes: push_rule(Some("always"), CowTeam::Same, true);
    push_own_team_rule_pushes_teamless: push_rule(Some("pushOwnTeam"), CowTeam::None, true);
    push_own_team_rule_spares_teammate: push_rule(Some("pushOwnTeam"), CowTeam::Same, false);
    push_other_teams_rule_spares_teamless: push_rule(Some("pushOtherTeams"), CowTeam::None, false);
    push_other_teams_rule_spares_other_team: push_rule(Some("pushOtherTeams"), CowTeam::Other("always"), false);
    push_other_teams_rule_pushes_teammate: push_rule(Some("pushOtherTeams"), CowTeam::Same, true);
}
