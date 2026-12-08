//! Kill and death scoreboard criteria with team colors, combat advancement
//! announcements, and persistence across reconnects and dimensions.
//! Awaiting independent validation.

use std::collections::BTreeMap;

use super::pvp_layers::{hit, prepare};
use super::pvp_support::{chat_with_key, equip, op_command};
use super::pvp_teams::{create_teams, join_team};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;

/// Custom stat ids as decoded in pvp_statistics.rs (Stats.java order).
const CUSTOM: i32 = 8;
const DEATHS: (i32, i32) = (CUSTOM, 32);
const PLAYER_KILLS: (i32, i32) = (CUSTOM, 35);

/// (objective, criterion, display slot).
const OBJECTIVES: [(&str, &str, &str); 7] = [
    ("PlayerKills", "playerKillCount", "list"),
    ("Total", "totalKillCount", "sidebar"),
    ("Deaths", "deathCount", "below_name"),
    ("TeamKillBlue", "teamkill.blue", "sidebar.team.red"),
    ("TeamKillRed", "teamkill.red", "sidebar.team.blue"),
    ("KilledByRed", "killedByTeam.red", "sidebar.team.green"),
    ("KilledByBlue", "killedByTeam.blue", "sidebar.team.yellow"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Teams {
    /// Attacker on Red (red), defender on Blue (blue).
    Opposed,
    /// Both on Red (red); friendly fire is on by default.
    Same,
    /// Opposed teams with no color.
    Uncolored,
}

fn scores(events: &[Event]) -> BTreeMap<(String, String), i32> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SetScore {
                owner,
                objective,
                score,
            } => Some(((owner.clone(), objective.clone()), *score)),
            _ => None,
        })
        .collect()
}

async fn stats(b: &Backend, client: &Client) -> BTreeMap<(i32, i32), i32> {
    let mark = client.mark();
    client.send(out::client_command(1));
    b.until(client, 5, "AwardStats after RequestStats", |state| {
        state.events[mark..]
            .iter()
            .any(|event| event.id == vanilla::play_cb::AWARD_STATS)
    })
    .await;
    let events = client.events_since(mark);
    let packet = events
        .iter()
        .find(|event| event.id == vanilla::play_cb::AWARD_STATS)
        .expect("AwardStats");
    let mut r = Rd::new(&packet.raw);
    let count = r.varint().unwrap();
    let mut values = BTreeMap::new();
    for _ in 0..count {
        let key = (r.varint().unwrap(), r.varint().unwrap());
        values.insert(key, r.varint().unwrap());
    }
    r.finish().unwrap();
    values
}

async fn setup_scoreboard(b: &Backend, a: &Client, teams: Teams) {
    create_teams(b, a).await;
    if teams != Teams::Uncolored {
        op_command(
            b,
            a,
            "team modify Red color red",
            "Updated the color",
            "commands.team.option.color.success[",
        )
        .await;
        op_command(
            b,
            a,
            "team modify Blue color blue",
            "Updated the color",
            "commands.team.option.color.success[",
        )
        .await;
    }
    join_team(b, a, "PvpAttacker", "Red").await;
    join_team(
        b,
        a,
        "PvpDefender",
        if teams == Teams::Same { "Red" } else { "Blue" },
    )
    .await;
    for (name, criterion, slot) in OBJECTIVES {
        op_command(
            b,
            a,
            &format!("scoreboard objectives add {name} {criterion}"),
            "Created new objective",
            "commands.scoreboard.objectives.add.success[",
        )
        .await;
        op_command(
            b,
            a,
            &format!("scoreboard objectives setdisplay {slot} {name}"),
            "Set display slot",
            "commands.scoreboard.objectives.display.set[",
        )
        .await;
    }
    b.tick_bulk(2).await;
}

/// Leaves the defender at 5 health with no kill credit, then kills it with
/// one fully charged diamond sword strike (7 damage).
async fn kill(b: &Backend, a: &Client, d: &Client) -> (Vec<Event>, Vec<Event>) {
    match b {
        Backend::Stock(s) => {
            s.run("damage PvpDefender 15 minecraft:generic", "Applied")
                .await;
        }
        Backend::SmolMc(s) => s.fixture_vitals(d, 5.0, 17, 0.0, 0.0).await,
    }
    b.tick_bulk(25).await;
    assert_health(d, 5.0, "PRECONDITION weakened defender");
    let (ae, de) = hit(b, a, d).await;
    assert_health(d, 0.0, "lethal strike");
    (ae, de)
}

fn expected_scores(teams: Teams) -> BTreeMap<(String, String), i32> {
    let mut want = vec![
        ("PvpAttacker", "PlayerKills"),
        ("PvpAttacker", "Total"),
        ("PvpDefender", "Deaths"),
    ];
    match teams {
        Teams::Opposed => want.extend([
            ("PvpAttacker", "TeamKillBlue"),
            ("PvpDefender", "KilledByRed"),
        ]),
        Teams::Same => want.extend([
            ("PvpAttacker", "TeamKillRed"),
            ("PvpDefender", "KilledByRed"),
        ]),
        Teams::Uncolored => {}
    }
    want.into_iter()
        .map(|(o, n)| ((o.to_owned(), n.to_owned()), 1))
        .collect()
}

/// VANILLA: ServerPlayer.awardKillScore/handleTeamKill/die,
/// LivingEntity.die (kill credit), ObjectiveCriteria (KILL_COUNT_ALL,
/// KILL_COUNT_PLAYERS, DEATH_COUNT, TEAM_KILL, KILLED_BY_TEAM),
/// ServerScoreboard.onScoreChanged (SetScore only for displayed
/// objectives), PlayerTeam color, TeamCommand, ScoreboardCommand.
/// PATH: create teams and seven displayed objectives, weaken the defender
/// with sourceless damage, then kill it with a real sword strike.
/// EXPECT: one SetScore of 1 for the killer's playerKillCount and
/// totalKillCount, the victim's deathCount, the killer's
/// teamkill.<victim team color> and the victim's killedByTeam.<killer team
/// color>, and nothing for other colors or uncolored teams.
/// WHY: handleTeamKill reads the color of the other player's team, and a
/// team without a color awards neither team criterion.
/// DETECTS: crediting the killer's own color, awarding team criteria for
/// uncolored teams, and missing kill or death counts.
/// LIMITS: one kill, default friendly fire, no mobs.
async fn kill_criteria(b: &Backend, teams: Teams) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "diamond_sword", 1)], &[]).await;
    setup_scoreboard(b, &a, teams).await;
    let (ae, de) = kill(b, &a, &d).await;
    b.tick_bulk(2).await;
    let want = expected_scores(teams);
    assert_eq!(
        scores(&ae),
        want,
        "killer's scoreboard updates:\n{}",
        quiet(&ae)
    );
    assert_eq!(scores(&de), want, "victim's scoreboard updates");
    a.assert_healthy();
    d.assert_healthy();
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shot {
    Hit,
    Shielded,
}

/// VANILLA: LivingEntity.hurtServer (ENTITY_HURT_PLAYER and
/// PLAYER_HURT_ENTITY trigger at the end of every hurt, blocked or not),
/// PlayerHurtEntityTrigger, EntityHurtPlayerTrigger,
/// PlayerAdvancements.award, AdvancementType.createAnnouncement,
/// Advancement.decorateName, and data/minecraft/advancement/
/// {adventure/shoot_arrow,story/deflect_arrow}.json.
/// PATH: shoot a fully drawn arrow at the defender twice, optionally while
/// it holds up a shield.
/// EXPECT: the shooter's "Take Aim" task announcement once to both
/// players, even when the shield blocks the arrow. A blocked arrow also
/// announces the defender's "Not Today, Thank You". The second shot
/// announces nothing.
/// WHY: shoot_arrow does not test `blocked`, so a shielded hit still
/// satisfies it.
/// DETECTS: missing combat triggers, triggering only on health loss, and
/// repeating an earned announcement.
/// LIMITS: default show_advancement_messages; parents are not required.
async fn arrow_advancements(b: &Backend, shot: Shot) {
    let shield: &[(usize, &str, i32)] = if shot == Shot::Shielded {
        &[(OFFHAND, "shield", 1)]
    } else {
        &[]
    };
    let (a, d) = prepare(b, YAW_NEG_X, &[], shield).await;
    equip(
        b,
        &a,
        "PvpAttacker",
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 4)],
    )
    .await;
    if shot == Shot::Shielded {
        d.send_all(vec![
            out::use_item(1, 1, YAW_NEG_X, 0.0),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick_bulk(6).await;
        assert_eq!(
            living_flags_of(&a, d.entity()) & 3,
            3,
            "PRECONDITION shield raised"
        );
    }
    let task = "chat.type.advancement.task";
    let take_aim = "chat.type.advancement.task[PvpAttacker,chat.square_brackets[advancements.adventure.shoot_arrow.title]]";
    let deflect = "chat.type.advancement.task[PvpDefender,chat.square_brackets[advancements.story.deflect_arrow.title]]";
    for (round, sequence) in [(0, 2), (1, 4)] {
        let am = a.mark();
        let dm = d.mark();
        a.send_all(vec![
            out::use_item(0, sequence, YAW_POS_X, 0.0),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick_bulk(30).await;
        a.send_all(vec![
            out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, sequence + 1),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick_bulk(12).await;
        let mut want = vec![];
        if round == 0 {
            want.push(take_aim.to_owned());
            if shot == Shot::Shielded {
                want.push(deflect.to_owned());
            }
        }
        let shooter_side = d.st().entities.contains_key(&a.entity());
        assert!(shooter_side, "PRECONDITION shooter tracked");
        let mut seen_a = chat_with_key(&a.events_since(am), task);
        let mut seen_d = chat_with_key(&d.events_since(dm), task);
        seen_a.sort();
        seen_d.sort();
        want.sort();
        assert_eq!(seen_a, want, "shooter sees announcements in round {round}");
        assert_eq!(seen_d, want, "defender sees announcements in round {round}");
        if shot == Shot::Shielded {
            assert_health(&d, 20.0, "shield blocked the arrow");
        }
        b.tick_bulk(20).await;
    }
    a.assert_healthy();
    d.assert_healthy();
}

fn living_flags_of(observer: &Client, id: i32) -> i8 {
    super::pvp_support::living_flags(observer, id)
}

/// VANILLA: PlayerList.placeNewPlayer (updateEntireScoreboard sends
/// displayed objectives and their scores; the stats counter is marked
/// dirty), ServerStatsCounter.markAllDirty/sendStats,
/// ServerGamePacketListenerImpl.handleClientCommand (REQUEST_STATS).
/// PATH: after a scored kill, reconnect both players, then request
/// statistics.
/// EXPECT: each rejoining client receives SetScore 1 for every displayed
/// kill and death score during login. Requested stats show one player
/// kill for the killer and one death for the victim.
/// DETECTS: per-connection scoreboards, scores sent only on change, and
/// statistics lost on reconnect.
/// LIMITS: one kill. A cross-dimension variant is not included: the
/// harness cannot decode Nether chunk packets (play 0x2e).
async fn persistence(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "diamond_sword", 1)], &[]).await;
    setup_scoreboard(b, &a, Teams::Opposed).await;
    kill(b, &a, &d).await;
    b.tick_bulk(2).await;
    a.disconnect().await;
    d.disconnect().await;
    b.tick_bulk(4).await;
    let a = b.join("PvpAttacker").await;
    let d = b.join("PvpDefender").await;
    b.tick_bulk(4).await;
    let want = expected_scores(Teams::Opposed);
    assert_eq!(
        scores(&a.events_since(0)),
        want,
        "scores resent to the rejoined killer"
    );
    assert_eq!(
        scores(&d.events_since(0)),
        want,
        "scores resent to the rejoined victim"
    );
    let killer = stats(b, &a).await;
    assert_eq!(
        killer.get(&PLAYER_KILLS),
        Some(&1),
        "killer's player kills: {killer:?}"
    );
    let victim = stats(b, &d).await;
    assert_eq!(victim.get(&DEATHS), Some(&1), "victim's deaths: {victim:?}");
    a.assert_healthy();
    d.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn opposed_colored_teams_score_kill() {
    kill_criteria(&Backend::smolmc(Spec::survival()).await, Teams::Opposed).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_opposed_colored_teams_score_kill() {
    kill_criteria(&Backend::stock("smolmc-flat").await, Teams::Opposed).await;
}
#[tokio::test(start_paused = true)]
async fn same_team_kill_scores_own_color() {
    kill_criteria(&Backend::smolmc(Spec::survival()).await, Teams::Same).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_same_team_kill_scores_own_color() {
    kill_criteria(&Backend::stock("smolmc-flat").await, Teams::Same).await;
}
#[tokio::test(start_paused = true)]
async fn uncolored_teams_award_no_team_criteria() {
    kill_criteria(&Backend::smolmc(Spec::survival()).await, Teams::Uncolored).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_uncolored_teams_award_no_team_criteria() {
    kill_criteria(&Backend::stock("smolmc-flat").await, Teams::Uncolored).await;
}
#[tokio::test(start_paused = true)]
async fn arrow_hit_announces_take_aim_once() {
    arrow_advancements(&Backend::smolmc(Spec::survival()).await, Shot::Hit).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_arrow_hit_announces_take_aim_once() {
    arrow_advancements(&Backend::stock("smolmc-flat").await, Shot::Hit).await;
}
#[tokio::test(start_paused = true)]
async fn shielded_arrow_announces_both_advancements() {
    arrow_advancements(&Backend::smolmc(Spec::survival()).await, Shot::Shielded).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_shielded_arrow_announces_both_advancements() {
    arrow_advancements(&Backend::stock("smolmc-flat").await, Shot::Shielded).await;
}
#[tokio::test(start_paused = true)]
async fn kill_scores_and_stats_survive_reconnect() {
    persistence(&Backend::smolmc(Spec::survival()).await).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_kill_scores_and_stats_survive_reconnect() {
    persistence(&Backend::stock("smolmc-flat").await).await;
}
