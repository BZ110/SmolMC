//! Team-friendly-fire and sweep alliance gates. Awaiting independent validation.
use super::pvp_layers::{expect_slot, hit, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

pub(super) async fn command(
    b: &Backend,
    operator: &Client,
    cmd: &str,
    stock_feedback: &str,
    key: &str,
) {
    match b {
        Backend::Stock(s) => {
            s.run(cmd, stock_feedback).await;
        }
        Backend::SmolMc(s) => {
            s.command_feedback(operator, cmd, key, 10).await;
        }
    }
}
pub(super) async fn create_teams(b: &Backend, a: &Client) {
    if let Backend::SmolMc(s) = b {
        s.grant_operator(a).await;
    }
    command(
        b,
        a,
        "team add Red",
        "Created team",
        "commands.team.add.success[",
    )
    .await;
    command(
        b,
        a,
        "team add Blue",
        "Created team",
        "commands.team.add.success[",
    )
    .await;
}
pub(super) async fn join_team(b: &Backend, a: &Client, name: &str, team: &str) {
    command(
        b,
        a,
        &format!("team join {team} {name}"),
        &format!("Added {name} to team"),
        "commands.team.join.success.single[",
    )
    .await;
}
pub(super) async fn friendly(b: &Backend, a: &Client, team: &str, value: bool) {
    command(
        b,
        a,
        &format!("team modify {team} friendlyFire {value}"),
        if value {
            "Enabled friendly fire"
        } else {
            "Disabled friendly fire"
        },
        if value {
            "commands.team.option.friendlyfire.enabled["
        } else {
            "commands.team.option.friendlyfire.disabled["
        },
    )
    .await;
}
async fn attack_outcome(b: &Backend, a: &Client, d: &Client, allow: bool, old: f32, old_wear: i32) {
    let (ae, de) = hit(b, a, d).await;
    assert_health(d, old - if allow { 7.0 } else { 0.0 }, "team damage gate");
    if allow {
        assert_eq!(
            damage_events(&de, d.entity()),
            vec![(player_attack_type(d), a.entity(), a.entity(), None)],
            "allowed attack source"
        );
    } else {
        assert!(
            damage_events(&de, d.entity()).is_empty(),
            "rejected team attack no damage event"
        );
        assert!(
            has_sound(&ae, "entity.player.attack.nodamage"),
            "positive feedback on rejected attack"
        );
    }
    b.refresh_inventory(a).await;
    expect_slot(
        a,
        36,
        "diamond_sword",
        old_wear + i32::from(allow),
        "team gate weapon wear",
    );
}
#[derive(Clone, Copy)]
enum Relation {
    SameDisabled,
    SameEnabled,
    Different,
    AttackerUnteamed,
    VictimUnteamed,
    Toggle,
    Leave,
}
/// VANILLA: Entity.doTeamsAllowDamage, Player.canHarmPlayer, ServerPlayer.hurtServer
/// and canHarmPlayer; TeamCommand; Player.attack/itemAttackInteraction. Same-team
/// friendlyFire=false rejects; different/no-team permits; change option or membership
/// then repeat exact same attack as a positive control. No fixture injects health or
/// damage. Team setup uses confirmed commands; missing operator is a prerequisite.
async fn melee(b: &Backend, rel: Relation) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(36, "diamond_sword", 1)], &[]).await;
    create_teams(b, &a).await;
    if !matches!(rel, Relation::AttackerUnteamed) {
        join_team(b, &a, "PvpAttacker", "Red").await;
    }
    if !matches!(rel, Relation::VictimUnteamed) {
        join_team(
            b,
            &a,
            "PvpDefender",
            if matches!(rel, Relation::Different) {
                "Blue"
            } else {
                "Red"
            },
        )
        .await;
    }
    if !matches!(rel, Relation::SameEnabled) {
        friendly(b, &a, "Red", false).await;
        friendly(b, &a, "Blue", false).await;
    }
    b.tick_bulk(CHARGE).await;
    let allow = matches!(
        rel,
        Relation::SameEnabled
            | Relation::Different
            | Relation::AttackerUnteamed
            | Relation::VictimUnteamed
    );
    attack_outcome(b, &a, &d, allow, 20.0, 0).await;
    if matches!(
        rel,
        Relation::SameDisabled | Relation::Toggle | Relation::Leave
    ) {
        if matches!(rel, Relation::Leave) {
            command(
                b,
                &a,
                "team leave PvpDefender",
                "Removed PvpDefender from any team",
                "commands.team.leave.success.single[",
            )
            .await;
        } else {
            friendly(b, &a, "Red", true).await;
        }
        b.tick_bulk(CHARGE).await;
        attack_outcome(b, &a, &d, true, 20.0, 0).await;
    }
    a.assert_healthy();
    d.assert_healthy();
}
/// VANILLA: Player.doSweepAttack excludes isAlliedTo even with friendlyFire=true.
/// The same ally can be directly attacked, but is not collateral damaged. Removing
/// the alliance enables the identical nearby-target sweep as a positive control.
async fn sweep_ally(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(36, "diamond_sword", 1)], &[]).await;
    let c = b.join("PvpSweepAlly").await;
    let p = [2.5, 64.0, 1.4];
    b.move_player(&c, "PvpSweepAlly", p, Some((YAW_NEG_X, 0.0)))
        .await;
    c.send_all(vec![
        out::move_pos_rot(p, YAW_NEG_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.tick_bulk(2).await;
    let observed = a
        .st()
        .entities
        .get(&c.entity())
        .expect("PRECONDITION ally tracked")
        .pos;
    assert!(
        (observed[0] - p[0]).abs() < 0.05 && (observed[2] - p[2]).abs() < 0.05,
        "PRECONDITION ally inside sweep box: {observed:?}"
    );
    create_teams(b, &a).await;
    join_team(b, &a, "PvpAttacker", "Red").await;
    join_team(b, &a, "PvpSweepAlly", "Red").await;
    b.tick_bulk(CHARGE).await;
    let cm = c.mark();
    let (ae, _) = hit(b, &a, &d).await;
    assert_health(&d, 13.0, "primary sword hit");
    assert!(
        has_sound(&ae, "entity.player.attack.sweep"),
        "PRECONDITION real sweep"
    );
    assert_health(
        &c,
        20.0,
        "allied player excluded even with friendlyFire enabled",
    );
    assert!(damage_events(&c.events_since(cm), c.entity()).is_empty());
    command(
        b,
        &a,
        "team leave PvpSweepAlly",
        "Removed PvpSweepAlly from any team",
        "commands.team.leave.success.single[",
    )
    .await;
    b.move_player(&d, "PvpDefender", B_POS, Some((YAW_NEG_X, 0.0)))
        .await;
    d.send_all(vec![
        out::move_pos_rot(B_POS, YAW_NEG_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.tick_bulk(CHARGE).await;
    let cm = c.mark();
    let (ae, _) = hit(b, &a, &d).await;
    assert_health(&d, 6.0, "second primary hit");
    assert!(has_sound(&ae, "entity.player.attack.sweep"));
    assert_health(&c, 19.0, "non-allied collateral damage");
    assert_eq!(
        damage_events(&c.events_since(cm), c.entity()),
        vec![(player_attack_type(&c), a.entity(), a.entity(), None)],
        "collateral damage typed source"
    );
    a.assert_healthy();
    d.assert_healthy();
    c.assert_healthy();
}
macro_rules! rows{($(($id:ident,$rel:ident)),*$(,)?)=>{$(
#[tokio::test(start_paused=true)]async fn $id(){let b=Backend::smolmc(Spec::survival()).await;melee(&b,Relation::$rel).await;}
)*};}
rows! {(same_disabled,SameDisabled),(same_enabled,SameEnabled),(different,Different),(attacker_unteamed,AttackerUnteamed),(victim_unteamed,VictimUnteamed),(leave,Leave)}
#[tokio::test(start_paused = true)]
async fn sweep_ally_then_leave() {
    let b = Backend::smolmc(Spec::survival()).await;
    sweep_ally(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_toggle() {
    let b = Backend::stock("smolmc-flat").await;
    melee(&b, Relation::Toggle).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_different() {
    let b = Backend::stock("smolmc-flat").await;
    melee(&b, Relation::Different).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_sweep_ally() {
    let b = Backend::stock("smolmc-flat").await;
    sweep_ally(&b).await;
}
