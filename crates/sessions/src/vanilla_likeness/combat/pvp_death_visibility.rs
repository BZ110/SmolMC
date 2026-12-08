//! Team and world-rule routing for real player kills.

use super::pvp_layers::{hit, prepare};
use super::pvp_teams::{command, create_teams, join_team};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

#[derive(Clone, Copy)]
enum Visibility {
    Always,
    OwnTeam,
    OtherTeams,
    Never,
    GameruleOff,
}

/// VANILLA: ServerPlayer.die, CombatTracker.getDeathMessage, DamageSource
/// .getLocalizedDeathMessage, PlayerList.broadcastSystemToTeam and
/// broadcastSystemToAllExceptTeam, and Team.Visibility.
/// PATH: join both teams (with a third unteamed observer), change the
/// victim team's option or the world rule, then kill with a real sword.
/// EXPECT: all modes send the victim a CombatKill packet. That packet's
/// text is empty only when show_death_messages is false. System chat is
/// routed separately to the exact player set, excluding the victim when
/// either team filter is active.
/// DETECTS: applying team filters to CombatKill or to the killer's team,
/// routing to the wrong recipients, and failing to suppress broadcast
/// when the world rule is disabled.
/// LIMITS: unmodified diamond sword with no custom name, no other combat.
async fn death_visibility(b: &Backend, mode: Visibility) {
    let (attacker, victim) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "diamond_sword", 1)], &[]).await;
    let ally = b.join("DeathAlly").await;
    let unteamed = b.join("DeathObserver").await;
    create_teams(b, &attacker).await;
    join_team(b, &attacker, "PvpDefender", "Red").await;
    join_team(b, &attacker, "DeathAlly", "Red").await;
    join_team(b, &attacker, "PvpAttacker", "Blue").await;
    match mode {
        Visibility::Always => {} // Team.java defaults to ALWAYS.
        Visibility::GameruleOff => {
            command(
                b,
                &attacker,
                "gamerule show_death_messages false",
                "show_death_messages",
                "commands.gamerule.set[",
            )
            .await;
        }
        _ => {
            let option = match mode {
                Visibility::OwnTeam => "hideForOtherTeams",
                Visibility::OtherTeams => "hideForOwnTeam",
                Visibility::Never => "never",
                _ => unreachable!(),
            };
            command(
                b,
                &attacker,
                &format!("team modify Red deathMessageVisibility {option}"),
                "Death message visibility for team",
                "commands.team.option.deathMessageVisibility.success[",
            )
            .await;
        }
    }

    for hp in [13.0, 6.0] {
        hit(b, &attacker, &victim).await;
        assert_health(&victim, hp, "nonlethal duel hit");
        b.move_player(&victim, "PvpDefender", B_POS, Some((YAW_NEG_X, 0.0)))
            .await;
        victim.send_all(vec![
            out::move_pos_rot(B_POS, YAW_NEG_X, 0.0, true),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick_bulk(20).await;
    }
    let actors = [&attacker, &victim, &ally, &unteamed];
    let marks = actors.map(Client::mark);
    hit(b, &attacker, &victim).await;
    assert_health(&victim, 0.0, "lethal duel hit");
    let recipients = match mode {
        Visibility::Always => [true; 4],
        Visibility::OwnTeam => [false, false, true, false],
        Visibility::OtherTeams => [true, false, false, true],
        Visibility::Never | Visibility::GameruleOff => [false; 4],
    };
    let message = "death.attack.player[PvpDefender,PvpAttacker]";
    let victim_id = victim.entity();
    for (index, actor) in actors.into_iter().enumerate() {
        let events = actor.events_since(marks[index]);
        let kill: Vec<_> = events
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::PlayerCombatKill { id, message } => Some((*id, message.plain())),
                _ => None,
            })
            .collect();
        let expected = if index == 1 {
            vec![(
                victim_id,
                if matches!(mode, Visibility::GameruleOff) {
                    String::new()
                } else {
                    message.into()
                },
            )]
        } else {
            vec![]
        };
        assert_eq!(kill, expected, "CombatKill recipient {index}");
        let chat: Vec<_> = events
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::SystemChat { text, overlay }
                    if text.translate_key() == Some("death.attack.player") =>
                {
                    Some((text.plain(), *overlay))
                }
                _ => None,
            })
            .collect();
        let expected = if recipients[index] {
            vec![(message.to_owned(), false)]
        } else {
            vec![]
        };
        assert_eq!(
            chat,
            expected,
            "death system chat recipient {index}:
{}",
            quiet(&events)
        );
        actor.assert_healthy();
    }
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $mode:ident)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            death_visibility(&Backend::smolmc(Spec::survival()).await, Visibility::$mode).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            death_visibility(&Backend::stock("smolmc-flat").await, Visibility::$mode).await;
        }
    )*};
}

cases! {
    (default_team_visibility, stock_default_team_visibility, Always),
    (only_victims_team, stock_only_victims_team, OwnTeam),
    (except_victims_team, stock_except_victims_team, OtherTeams),
    (no_team_broadcast, stock_no_team_broadcast, Never),
    (rule_off_sends_empty_combat_kill, stock_rule_off_sends_empty_combat_kill, GameruleOff),
}
