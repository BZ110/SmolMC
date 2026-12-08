//! AI-only damage-type tags and the `universal_anger` rule, observed through
//! the attacks a wolf makes. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`, data under
//! `unz/data/minecraft/`):
//! - `world/entity/LivingEntity.java` `resolveMobResponsibleForDamage`:
//!   `setLastHurtByMob(source entity)` unless the type is in
//!   `#no_anger` (`data/tags/damage_type/no_anger.json`:
//!   `mob_attack_no_aggro`). `hurtServer` records the last damage source.
//! - `world/entity/ai/goal/target/OwnerHurtByTargetGoal.java` `canUse`: a
//!   tame, not sitting wolf targets `owner.getLastHurtByMob()` only when
//!   the owner's last damage source is not in `#no_wolf_retaliation`
//!   (`sulfur_cube_hot`), and `canAttack` rejects a null target.
//! - `world/entity/animal/wolf/Wolf.java` goals: OwnerHurtByTarget (1),
//!   HurtByTarget with alert (3), NearestAttackableTarget<Player>
//!   (`isAngryAt`) (4), ResetUniversalAngerTarget (8); MeleeAttackGoal.
//!   `createAttributes`: ATTACK_DAMAGE 4.
//! - `world/entity/ai/goal/target/HurtByTargetGoal.java` `canUse`: false
//!   for a player attacker when `universal_anger` is on.
//!   `ResetUniversalAngerTargetGoal.start` (rule on, hurt by a player):
//!   `forgetCurrentTargetAndRefreshUniversalAnger` (angry, no persistent
//!   target). `world/entity/NeutralMob.java` `isAngryAt`: any valid player
//!   when `isAngryAtAllPlayers` (rule on, angry, no persistent target),
//!   else only the persistent target.
//! - `server/commands/DamageCommand.java` `damage ... by <e>`:
//!   `new DamageSource(type, e)` (causing = direct = e).
//! - `/summon wolf ... {Owner:<uuid>}` (`TamableAnimal.readAdditionalSaveData`)
//!   makes a tame, standing wolf.
use super::edge_audit_support::summon_cmd;
use super::edge_mobs_support::{Diff, VICTIM, arena, dual, scaled};
use super::edge_residual_support::*;
use super::pvp_support::op_command;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: module docs. Setup: NORMAL; the victim owns a wolf summoned
///   at (0.5, 64, 2.5); a NoAI zombie stands at (4.5, 64, 0.5). Then
///   `/damage Victim 1 minecraft:<ty> by <zombie>`.
/// EXPECT: `mob_attack`: the wolf bites the zombie within 100 ticks (a
///   `mob_attack` DamageEvent on the zombie caused by the wolf);
///   `sulfur_cube_hot` (`#no_wolf_retaliation`) and `mob_attack_no_aggro`
///   (`#no_anger`, so no last-hurt-by mob): no DamageEvent on the zombie
///   in 100 ticks. The victim takes the 1.0 in every row (health 19).
/// DETECTS: wolves retaliating for tagged sources, or not at all.
async fn owner_hurt(b: &Backend, ty: &str, retaliates: bool) {
    let v = arena(b, Diff::Normal, &[]).await;
    let zombie = summon_cmd(
        b,
        &v,
        &v,
        "zombie",
        [4.5, 64.0, 0.5],
        Some("{NoAI:1b,PersistenceRequired:1b}"),
    )
    .await;
    let wolf = summon_cmd(
        b,
        &v,
        &v,
        "wolf",
        [0.5, 64.0, 2.5],
        Some(&format!(
            "{{Owner:{},PersistenceRequired:1b}}",
            uuid_nbt(&v)
        )),
    )
    .await;
    b.tick_bulk(5).await;
    let m = v.mark();
    op_command(
        b,
        &v,
        &format!("damage {VICTIM} 1 minecraft:{ty} by @e[type=minecraft:zombie,limit=1]"),
        "Applied ",
        "commands.damage.success[",
    )
    .await;
    b.tick_bulk(2).await;
    assert_health(
        &v,
        20.0 - scaled(1.0, Diff::Normal),
        "PRECONDITION: the owner took the tagged hit",
    );
    if retaliates {
        wait_bulk(b, &v, 100, 5, "wolf bites the zombie", move |st| {
            st.events[m..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == zombie))
        })
        .await;
        let ev = v.events_since(m);
        assert_eq!(
            typed(&v, &ev, zombie)
                .into_iter()
                .take(1)
                .collect::<Vec<_>>(),
            vec![("minecraft:mob_attack".to_string(), wolf, wolf)],
            "wolf retaliation for {ty}:\n{}",
            quiet(&ev)
        );
    } else {
        b.tick_bulk(100).await;
        let ev = v.events_since(m);
        assert_eq!(
            typed(&v, &ev, zombie),
            vec![],
            "no wolf retaliation for {ty}:\n{}",
            quiet(&ev)
        );
    }
    v.assert_healthy();
}
async fn owner_mob_attack(b: &Backend) {
    owner_hurt(b, "mob_attack", true).await;
}
async fn owner_sulfur_cube_hot(b: &Backend) {
    owner_hurt(b, "sulfur_cube_hot", false).await;
}
async fn owner_no_aggro(b: &Backend) {
    owner_hurt(b, "mob_attack_no_aggro", false).await;
}

/// VANILLA: module docs. Setup: NORMAL; Bystander at (0.5, 64, 0.5),
///   Aggressor at (8.5, 64, 0.5), an untamed wolf at (2.5, 64, 0.5)
///   (Bystander 2 blocks away, Aggressor 6); `/gamerule universal_anger`
///   on or off; then `/damage <wolf> 1 minecraft:player_attack by
///   Aggressor`.
/// EXPECT: on: the wolf, angry at every player, attacks the nearest one:
///   the Bystander's first DamageEvent is `mob_attack` caused by the wolf
///   (health 16) within 300 ticks; off: the wolf targets the Aggressor
///   only: the Aggressor is bitten within 300 ticks and the Bystander has
///   no DamageEvent by then.
/// DETECTS: universal anger ignored, or neutral mobs attacking bystanders
///   without it.
async fn universal(b: &Backend, on: bool) {
    let cs = crowd(
        b,
        Diff::Normal,
        &[
            ("Bystander", [0.5, 64.0, 0.5], YAW_POS_X),
            ("Aggressor", [8.5, 64.0, 0.5], YAW_NEG_X),
        ],
    )
    .await;
    let (by, ag) = (&cs[0], &cs[1]);
    if on {
        rule(b, ag, "universal_anger", "true").await;
    } else {
        // Default false (`GameRules.UNIVERSAL_ANGER`); setting a rule to its
        // current value fails (`GameRuleCommand.setRule`
        // ERROR_GAME_RULE_NOT_SET), so the default is queried instead.
        op_command(
            b,
            ag,
            "gamerule universal_anger",
            "currently set to",
            "commands.gamerule.query[universal_anger,false]",
        )
        .await;
    }
    let wolf = summon_cmd(
        b,
        ag,
        by,
        "wolf",
        [2.5, 64.0, 0.5],
        Some("{PersistenceRequired:1b}"),
    )
    .await;
    b.tick_bulk(5).await;
    let (bm, am) = (by.mark(), ag.mark());
    op_command(
        b,
        ag,
        "damage @e[type=minecraft:wolf,limit=1] 1 minecraft:player_attack by Aggressor",
        "Applied ",
        "commands.damage.success[",
    )
    .await;
    let (bid, aid) = (by.entity(), ag.entity());
    if on {
        wait_bulk(b, by, 300, 5, "the wolf bites the bystander", move |st| {
            st.events[bm..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == bid))
        })
        .await;
        b.tick_bulk(2).await;
        let ev = by.events_since(bm);
        assert_eq!(
            typed(by, &ev, bid).into_iter().take(1).collect::<Vec<_>>(),
            vec![("minecraft:mob_attack".to_string(), wolf, wolf)],
            "universal anger bite:\n{}",
            quiet(&ev)
        );
        assert_eq!(
            health_after_first_hit(&ev, bid),
            Some(20.0 - scaled(4.0, Diff::Normal)),
            "wolf bite on NORMAL"
        );
    } else {
        wait_bulk(b, ag, 300, 5, "the wolf bites the aggressor", move |st| {
            st.events[am..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == aid))
        })
        .await;
        let ev = by.events_since(bm);
        assert_eq!(
            typed(by, &ev, bid),
            vec![],
            "without universal anger the bystander is left alone:\n{}",
            quiet(&ev)
        );
    }
    by.assert_healthy();
    ag.assert_healthy();
}
async fn universal_on(b: &Backend) {
    universal(b, true).await;
}
async fn universal_off(b: &Backend) {
    universal(b, false).await;
}

dual! {
    tamed_wolf_retaliates_for_mob_attack_on_owner / stock_tamed_wolf_retaliates_for_mob_attack_on_owner => owner_mob_attack();
    tamed_wolf_ignores_sulfur_cube_hot_on_owner / stock_tamed_wolf_ignores_sulfur_cube_hot_on_owner => owner_sulfur_cube_hot();
    tamed_wolf_ignores_no_aggro_attack_on_owner / stock_tamed_wolf_ignores_no_aggro_attack_on_owner => owner_no_aggro();
    universal_anger_wolf_attacks_bystander / stock_universal_anger_wolf_attacks_bystander => universal_on();
    without_universal_anger_wolf_spares_bystander / stock_without_universal_anger_wolf_spares_bystander => universal_off();
}
