//! Death message routing for named weapons, projectiles, a thrown trident
//! and sourceless damage with and without kill credit.
//! Awaiting independent validation.

use super::pvp_layers::{hit, prepare};
use super::pvp_support::{chat_with_key, combat_kills, equip, op_command};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const BLADE: &str = "diamond_sword[custom_name=\"Blade\"]";
const LONGBOW: &str = "bow[custom_name=\"Longbow\"]";
const SPIKE: &str = "trident[custom_name=\"Spike\"]";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Case {
    NamedSword,
    PlainBow,
    NamedBow,
    /// Named bow, then select an empty hotbar slot before the arrow lands.
    NamedBowThenEmptyHand,
    /// Unnamed bow, then select a named sword before the arrow lands.
    PlainBowThenNamedSword,
    /// The thrown trident leaves the hand empty.
    NamedTrident,
    /// Sourceless damage after a player hit (kill credit).
    GenericWithCredit,
    GenericWithoutCredit,
}

impl Case {
    fn items(self) -> Vec<(usize, &'static str, i32)> {
        match self {
            Case::NamedSword => vec![(HOTBAR0, BLADE, 1)],
            Case::PlainBow => vec![(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 4)],
            Case::NamedBow | Case::NamedBowThenEmptyHand => {
                vec![(HOTBAR0, LONGBOW, 1), (OFFHAND, "arrow", 4)]
            }
            Case::PlainBowThenNamedSword => vec![
                (HOTBAR0, "bow", 1),
                (HOTBAR0 + 1, BLADE, 1),
                (OFFHAND, "arrow", 4),
            ],
            Case::NamedTrident => vec![(HOTBAR0, SPIKE, 1)],
            Case::GenericWithCredit | Case::GenericWithoutCredit => {
                vec![(HOTBAR0, "diamond_sword", 1)]
            }
        }
    }

    fn message(self) -> (&'static str, &'static str) {
        match self {
            Case::NamedSword => (
                "death.attack.player.item",
                "death.attack.player.item[PvpDefender,PvpAttacker,chat.square_brackets[Blade]]",
            ),
            Case::PlainBow | Case::NamedBowThenEmptyHand => (
                "death.attack.arrow",
                "death.attack.arrow[PvpDefender,PvpAttacker]",
            ),
            Case::NamedBow => (
                "death.attack.arrow.item",
                "death.attack.arrow.item[PvpDefender,PvpAttacker,chat.square_brackets[Longbow]]",
            ),
            Case::PlainBowThenNamedSword => (
                "death.attack.arrow.item",
                "death.attack.arrow.item[PvpDefender,PvpAttacker,chat.square_brackets[Blade]]",
            ),
            Case::NamedTrident => (
                "death.attack.trident",
                "death.attack.trident[PvpDefender,PvpAttacker]",
            ),
            Case::GenericWithCredit => (
                "death.attack.generic.player",
                "death.attack.generic.player[PvpDefender,PvpAttacker]",
            ),
            Case::GenericWithoutCredit => {
                ("death.attack.generic", "death.attack.generic[PvpDefender]")
            }
        }
    }
}

/// Leaves the defender at 5 health with no kill credit.
async fn weaken(b: &Backend, d: &Client) {
    match b {
        Backend::Stock(s) => {
            s.run("damage PvpDefender 15 minecraft:generic", "Applied")
                .await;
        }
        Backend::SmolMc(s) => s.fixture_vitals(d, 5.0, 17, 0.0, 0.0).await,
    }
    // Wait out the 20-tick hurt cooldown so a weaker blow still lands.
    b.tick_bulk(25).await;
    assert_health(d, 5.0, "PRECONDITION weakened defender");
}

/// VANILLA: DamageSource.getLocalizedDeathMessage (".item" only when the
/// causing entity's main hand holds a stack with custom_name, read at
/// death), ItemStack.getDisplayName (chat.square_brackets),
/// CombatTracker.getDeathMessage, LivingEntity.getKillCredit,
/// ServerPlayer.die (PlayerCombatKill to the victim, system chat to all),
/// DamageCommand, BowItem.releaseUsing, TridentItem.releaseUsing,
/// ThrownTrident.onHitEntity, and the en_us death.attack.* keys.
/// PATH: weaken the defender to 5 health, then kill it with the case's
/// weapon. Swap cases select another hotbar slot in the same packet batch
/// as the bow release, before the arrow's first tick.
/// EXPECT: the exact translated death message in the victim's CombatKill
/// packet and in both players' system chat.
/// WHY: the message reads the killer's current main hand, so a named bow
/// put away mid-flight yields the plain arrow message and a named sword
/// drawn mid-flight names the sword. Damage with no source entity credits
/// the last player attacker (.player variant) or nobody.
/// DETECTS: naming the projectile's launcher instead of the held item,
/// missing .item variants, dropping kill credit for sourceless damage, and
/// naming a thrown trident that is no longer held.
/// LIMITS: no teams, default show_death_messages, unarmored defender.
async fn death_message(b: &Backend, case: Case) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    equip(b, &a, "PvpAttacker", &case.items()).await;
    b.tick_bulk(CHARGE).await;
    if case != Case::GenericWithCredit && case != Case::GenericWithoutCredit {
        weaken(b, &d).await;
    }
    let (key, message) = case.message();
    let am = a.mark();
    let dm = d.mark();
    match case {
        Case::NamedSword => {
            hit(b, &a, &d).await;
        }
        Case::PlainBow
        | Case::NamedBow
        | Case::NamedBowThenEmptyHand
        | Case::PlainBowThenNamedSword => {
            a.send_all(vec![
                out::use_item(0, 1, YAW_POS_X, 0.0),
                out::client_tick_end(),
            ]);
            b.quiet().await;
            b.tick_bulk(30).await;
            let mut release = vec![out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2)];
            match case {
                Case::NamedBowThenEmptyHand => release.push(out::set_carried_item(2)),
                Case::PlainBowThenNamedSword => release.push(out::set_carried_item(1)),
                _ => {}
            }
            release.push(out::client_tick_end());
            a.send_all(release);
            b.quiet().await;
            b.tick_bulk(10).await;
        }
        Case::NamedTrident => {
            a.send_all(vec![
                out::use_item(0, 1, YAW_POS_X, 0.0),
                out::client_tick_end(),
            ]);
            b.quiet().await;
            b.tick_bulk(12).await;
            a.send_all(vec![
                out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
                out::client_tick_end(),
            ]);
            b.quiet().await;
            b.tick_bulk(10).await;
        }
        Case::GenericWithCredit => {
            hit(b, &a, &d).await;
            assert_health(&d, 13.0, "PRECONDITION credited player hit");
            b.tick_bulk(25).await;
            op_command(
                b,
                &a,
                "damage PvpDefender 30 minecraft:generic",
                "Applied",
                "commands.damage.success[",
            )
            .await;
            b.tick_bulk(2).await;
        }
        Case::GenericWithoutCredit => {
            op_command(
                b,
                &a,
                "damage PvpDefender 30 minecraft:generic",
                "Applied",
                "commands.damage.success[",
            )
            .await;
            b.tick_bulk(2).await;
        }
    }
    assert_health(&d, 0.0, "lethal blow");
    let incoming = d.events_since(dm);
    let outgoing = a.events_since(am);
    assert_eq!(
        combat_kills(&incoming),
        vec![(d.entity(), message.to_owned())],
        "victim CombatKill:\n{}",
        quiet(&incoming)
    );
    assert_eq!(
        chat_with_key(&incoming, key),
        vec![message.to_owned()],
        "victim death chat"
    );
    assert_eq!(
        chat_with_key(&outgoing, key),
        vec![message.to_owned()],
        "killer death chat"
    );
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $case:expr)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            death_message(&Backend::smolmc(Spec::survival()).await, $case).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            death_message(&Backend::stock("smolmc-flat").await, $case).await;
        }
    )*};
}

cases! {
    (named_sword_kill_names_item, stock_named_sword_kill_names_item, Case::NamedSword),
    (plain_bow_kill_is_arrow, stock_plain_bow_kill_is_arrow, Case::PlainBow),
    (named_bow_kill_names_bow, stock_named_bow_kill_names_bow, Case::NamedBow),
    (named_bow_put_away_before_impact_is_plain, stock_named_bow_put_away_before_impact_is_plain, Case::NamedBowThenEmptyHand),
    (named_sword_drawn_before_impact_is_named, stock_named_sword_drawn_before_impact_is_named, Case::PlainBowThenNamedSword),
    (thrown_named_trident_is_plain, stock_thrown_named_trident_is_plain, Case::NamedTrident),
    (sourceless_damage_credits_last_attacker, stock_sourceless_damage_credits_last_attacker, Case::GenericWithCredit),
    (sourceless_damage_without_credit, stock_sourceless_damage_without_credit, Case::GenericWithoutCredit),
}
