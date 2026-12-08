//! Combat and death game rules, each with its default and toggled value:
//! show_death_messages (environmental death), immediate_respawn,
//! fall/fire/drowning/freeze damage and pvp (every tag member),
//! ender_pearls_vanish_on_death, forgive_dead_players.
//! Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/level/gamerules/GameRules.java`: SHOW_DEATH_MESSAGES true,
//!   IMMEDIATE_RESPAWN false, FALL_DAMAGE/FIRE_DAMAGE/DROWNING_DAMAGE/
//!   FREEZE_DAMAGE true, PVP true, ENDER_PEARLS_VANISH_ON_DEATH true,
//!   FORGIVE_DEAD_PLAYERS true.
//! - `server/level/ServerPlayer.java` `die`: rule off → CombatKill with
//!   `CommonComponents.EMPTY` and no broadcast; FORGIVE_DEAD_PLAYERS →
//!   `tellNeutralMobsThatIDied` (neutral mobs within 32/10/32 →
//!   `NeutralMob.playerDied` → `stopBeingAngry` → anger end time -1).
//!   `hurtServer`: a player causing entity with `!canHarmPlayer` (pvp
//!   off) → false.
//! - `world/entity/player/Player.java` `isInvulnerableTo`: IS_DROWNING /
//!   IS_FALL / IS_FIRE / IS_FREEZING sources are ignored while the matching
//!   rule is false. Tags: `data/minecraft/tags/damage_type/is_fall.json`
//!   (fall, ender_pearl, stalagmite), `is_fire.json` (in_fire, campfire,
//!   on_fire, lava, hot_floor, sulfur_cube_hot, unattributed_fireball,
//!   fireball), `is_drowning.json` (drown), `is_freezing.json` (freeze).
//! - `server/commands/DamageCommand.java`: `hurtServer` false →
//!   `commands.damage.invulnerable` failure.
//! - `server/MinecraftServer.java` `onGameRuleChanged`: IMMEDIATE_RESPAWN →
//!   `ClientboundGameEventPacket(IMMEDIATE_RESPAWN = 11, value ? 1 : 0)` to
//!   every player. Nothing on the server respawns a dead player.
//! - `world/entity/projectile/throwableitemprojectile/ThrownEnderpearl.java`
//!   `tick`: owner (found even when dead) not alive and
//!   ENDER_PEARLS_VANISH_ON_DEATH → `discard()`.
//! - `world/entity/animal/wolf/Wolf.java` `DATA_ANGER_END_TIME` (Long,
//!   default -1; entity data index 22: Entity 0-7, LivingEntity 8-14, Mob
//!   15, AgeableMob 16-17, TamableAnimal 18-19, Wolf 20 interested, 21
//!   collar, 22 anger end time), `startPersistentAngerTimer`;
//!   `world/entity/NeutralMob.java` `playerDied`, `stopBeingAngry`.

use super::edge_death_common::*;
use super::pvp_layers::hit;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: `die` with SHOW_DEATH_MESSAGES true → CombatKill
///   `death.attack.lava[PvpDefender]` and chat to both; after `gamerule
///   show_death_messages false` → CombatKill with an empty component and no
///   death chat anywhere.
/// EXPECT: first death: the lava message; second death: CombatKill text ""
///   and no `death.*` SystemChat at A or D.
/// DETECTS: rule ignored for non-PvP deaths, CombatKill omitted instead of
///   sent empty.
async fn show_death_messages(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let (am, dm) = (a.mark(), d.mark());
    damage(b, &a, DEFENDER, 1000.0, "lava", None).await;
    b.tick_bulk(2).await;
    assert_eq!(
        kill_messages(&d.events_since(dm)),
        vec![(
            Some("death.attack.lava".into()),
            "death.attack.lava[PvpDefender]".into()
        )]
    );
    assert_eq!(
        death_chat(&a.events_since(am)),
        vec!["death.attack.lava[PvpDefender]".to_string()]
    );
    respawn(b, &d).await;
    gamerule(b, &a, "show_death_messages", "false").await;
    let (am, dm) = (a.mark(), d.mark());
    damage(b, &a, DEFENDER, 1000.0, "lava", None).await;
    b.tick_bulk(2).await;
    let dev = d.events_since(dm);
    assert_eq!(
        kill_messages(&dev)
            .into_iter()
            .map(|(_, p)| p)
            .collect::<Vec<_>>(),
        vec![String::new()],
        "empty CombatKill:\n{}",
        quiet(&dev)
    );
    assert_eq!(death_chat(&dev), Vec::<String>::new(), "victim death chat");
    assert_eq!(
        death_chat(&a.events_since(am)),
        Vec::<String>::new(),
        "observer death chat"
    );
    a.assert_healthy();
    d.assert_healthy();
}

fn game_events(ev: &[Event], kind: u8) -> Vec<f32> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::GameEvent { event, param } if event == kind => Some(param),
            _ => None,
        })
        .collect()
}

/// VANILLA: setting immediate_respawn true then false broadcasts
///   GameEvent(11, 1.0) then GameEvent(11, 0.0) to every player.
/// EXPECT: A and D each receive exactly [1.0, 0.0] for event 11.
/// DETECTS: no broadcast when the rule is turned off, broadcast only to the
///   command source.
async fn immediate_respawn_toggle(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let (am, dm) = (a.mark(), d.mark());
    gamerule(b, &a, "immediate_respawn", "true").await;
    gamerule(b, &a, "immediate_respawn", "false").await;
    b.tick_bulk(2).await;
    assert_eq!(game_events(&a.events_since(am), 11), vec![1.0, 0.0], "A");
    assert_eq!(game_events(&d.events_since(dm), 11), vec![1.0, 0.0], "D");
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: immediate_respawn only tells the client to skip the death
///   screen; the server still waits for PERFORM_RESPAWN.
/// EXPECT: with the rule true, a dead D receives no Respawn within 40 ticks.
/// DETECTS: server-side automatic respawn.
async fn immediate_respawn_still_waits(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    gamerule(b, &a, "immediate_respawn", "true").await;
    let dm = d.mark();
    damage(b, &a, DEFENDER, 1000.0, "generic", None).await;
    b.tick_bulk(40).await;
    assert_health(&d, 0.0, "dead");
    assert_eq!(
        d.events_since(dm)
            .iter()
            .filter(|e| e.id == vanilla::play_cb::RESPAWN)
            .count(),
        0
    );
    d.assert_healthy();
}

/// Applies 1 damage of `ty` (`by` A or no entity). `blocked` → vanilla
/// rejects it (`commands.damage.invulnerable`) and health is unchanged;
/// otherwise health drops by exactly 1. Waits 12 ticks afterwards so the
/// next hit is outside the damage-cooldown window.
async fn one_damage(
    b: &Backend,
    a: &Client,
    d: &Client,
    ty: &str,
    by: Option<&str>,
    blocked: bool,
    errors: &mut Vec<String>,
) {
    let before = health(d);
    let by_s = by.map(|e| format!(" by {e}")).unwrap_or_default();
    let cmd = format!("damage {DEFENDER} 1 minecraft:{ty}{by_s}");
    if blocked {
        admin(b, a, &cmd, "invulnerable", "commands.damage.invulnerable").await;
    } else {
        admin(b, a, &cmd, "Applied ", "commands.damage.success[").await;
    }
    b.tick_bulk(12).await;
    let after = health(d);
    let want = if blocked { before } else { before - 1.0 };
    if after != want {
        errors.push(format!("{cmd}: vanilla health {want}, got {after}"));
    }
}

/// VANILLA: `Player.isInvulnerableTo` per rule and tag; PvP via
///   `canHarmPlayer`.
/// EXPECT: with the rule false every member of the tag is rejected and
///   health is unchanged, while `generic` (no tag) still deals 1; after
///   setting the rule back to true every member deals exactly 1.
/// DETECTS: rules that only cover the obvious type (e.g. fire_damage
///   ignoring campfire/hot_floor/fireball, fall_damage ignoring ender_pearl
///   and stalagmite), rules that block unrelated damage, rules that cannot
///   be turned back on.
async fn damage_rule(b: &Backend, rule: &str, types: &[&str]) {
    let (a, d) = duelists(b, &[], &[]).await;
    let mut errors = Vec::new();
    gamerule(b, &a, rule, "false").await;
    for ty in types {
        one_damage(b, &a, &d, ty, None, true, &mut errors).await;
    }
    one_damage(b, &a, &d, "generic", None, false, &mut errors).await;
    gamerule(b, &a, rule, "true").await;
    for ty in types {
        one_damage(b, &a, &d, ty, None, false, &mut errors).await;
    }
    assert!(errors.is_empty(), "{rule}:\n{}", errors.join("\n"));
    a.assert_healthy();
    d.assert_healthy();
}
async fn fall_damage_rule(b: &Backend) {
    damage_rule(b, "fall_damage", &["fall", "ender_pearl", "stalagmite"]).await;
}
async fn fire_damage_rule(b: &Backend) {
    damage_rule(
        b,
        "fire_damage",
        &[
            "in_fire",
            "campfire",
            "on_fire",
            "lava",
            "hot_floor",
            "sulfur_cube_hot",
            "unattributed_fireball",
            "fireball",
        ],
    )
    .await;
}
async fn drowning_damage_rule(b: &Backend) {
    damage_rule(b, "drowning_damage", &["drown"]).await;
}
async fn freeze_damage_rule(b: &Backend) {
    damage_rule(b, "freeze_damage", &["freeze"]).await;
}

/// VANILLA: `ServerPlayer.hurtServer` rejects any source whose causing
///   entity is a player while pvp is false, including command damage
///   `by` a player; sourceless damage is unaffected.
/// EXPECT: pvp false: `generic by A` rejected, `generic` applies; pvp true:
///   `generic by A` applies.
/// DETECTS: pvp checked only for melee/projectiles.
async fn pvp_rule(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let mut errors = Vec::new();
    gamerule(b, &a, "pvp", "false").await;
    one_damage(b, &a, &d, "generic", Some(ATTACKER), true, &mut errors).await;
    one_damage(b, &a, &d, "generic", None, false, &mut errors).await;
    gamerule(b, &a, "pvp", "true").await;
    one_damage(b, &a, &d, "generic", Some(ATTACKER), false, &mut errors).await;
    assert!(errors.is_empty(), "pvp:\n{}", errors.join("\n"));
    a.assert_healthy();
    d.assert_healthy();
}

/// D (1 HP) throws an ender pearl straight up, then A kills D.
/// VANILLA: the pearl's next tick finds its dead owner: rule true →
///   `discard()` (RemoveEntities); rule false → the pearl keeps flying.
/// EXPECT: true (default): A receives RemoveEntities for the pearl within
///   3 ticks of the death; false: no removal and the pearl is still tracked.
/// DETECTS: pearls teleporting dead players, the rule being ignored.
/// LIMITS: the pearl is observed for 3 ticks only (it is still rising).
async fn pearl_owner_death(b: &Backend, vanish: bool) {
    let (a, d) = duelists(b, &[], &[(HOTBAR0, "ender_pearl", 1)]).await;
    if !vanish {
        gamerule(b, &a, "ender_pearls_vanish_on_death", "false").await;
    }
    weaken(b, &a, &d, DEFENDER, 1.0).await;
    // Look straight up first (a real client sends its rotation before
    // using an item), then throw with the same rotation in the packet
    // (`handleUseItem` snaps to the packet's rotation).
    d.send_all(vec![
        out::move_rot(YAW_NEG_X, -90.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(1).await;
    let am = a.mark();
    d.send_all(vec![
        out::use_item(0, 1, YAW_NEG_X, -90.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(2).await;
    let pearl = vanilla::entity_type("ender_pearl");
    let pid = a.events_since(am).iter().find_map(|e| match e.pkt {
        Cb::AddEntity { id, kind, .. } if kind == pearl => Some(id),
        _ => None,
    });
    let pid = pid.unwrap_or_else(|| {
        panic!(
            "PRECONDITION thrown pearl seen by A:\n{}",
            quiet(&a.events_since(am))
        )
    });
    assert!(
        a.st().entities.contains_key(&pid),
        "PRECONDITION pearl still in flight before the death:\n{}",
        quiet(&a.events_since(am))
    );
    let km = a.mark();
    hit(b, &a, &d).await;
    assert_health(&d, 0.0, "PRECONDITION owner killed");
    b.tick_bulk(3).await;
    let removed = a
        .events_since(km)
        .iter()
        .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&pid)));
    let tracked = a.st().entities.contains_key(&pid);
    assert_eq!(
        (removed, tracked),
        (vanish, !vanish),
        "pearl (removed, still tracked) after owner death:\n{}",
        quiet(&a.events_since(km))
    );
    a.assert_healthy();
}
async fn pearl_vanishes_default(b: &Backend) {
    pearl_owner_death(b, true).await;
}
async fn pearl_survives_rule_off(b: &Backend) {
    pearl_owner_death(b, false).await;
}

/// `Wolf.DATA_ANGER_END_TIME` of `wolf` as seen by `obs`.
fn anger_end(obs: &Client, wolf: i32) -> Option<i64> {
    match obs.st().entities.get(&wolf)?.meta.get(&22)? {
        MetaValue::Long(v) => Some(*v),
        other => panic!("wolf data 22 is not a Long: {other:?}"),
    }
}

/// A angers a wild wolf (punch → HurtByTargetGoal → persistent anger, end
/// time > 0), then A dies (`/kill`).
/// VANILLA: forgive_dead_players true (default) → `playerDied` →
///   `stopBeingAngry` → anger end time -1 synced to observers; false → the
///   wolf stays angry (end time unchanged, > 0).
/// EXPECT: D observes the end time become -1 within 3 ticks (true), or stay
///   positive (false).
/// DETECTS: neutral mobs holding grudges against dead players by default,
///   or forgiving although the rule is off.
async fn forgive(b: &Backend, rule: bool) {
    let (a, d) = duelists(b, &[], &[]).await;
    if !rule {
        gamerule(b, &a, "forgive_dead_players", "false").await;
    }
    let pos = [2.0, 64.0, 2.5];
    let wolf = match b {
        Backend::SmolMc(s) => s.fixture_mob("wolf", pos).await,
        Backend::Stock(s) => {
            let m = d.mark();
            s.summon("minecraft:wolf", pos, None).await;
            b.tick_bulk(1).await;
            let kind = vanilla::entity_type("wolf");
            d.events_since(m)
                .iter()
                .find_map(|e| match e.pkt {
                    Cb::AddEntity { id, kind: k, .. } if k == kind => Some(id),
                    _ => None,
                })
                .expect("wolf AddEntity")
        }
    };
    b.until(&a, 10, "wolf tracked by A", |st| {
        st.entities.contains_key(&wolf)
    })
    .await;
    a.send_all(vec![out::attack(wolf), out::client_tick_end()]);
    b.quiet().await;
    b.until(&d, 40, "PRECONDITION wolf angry (anger end time > 0)", |st| {
        matches!(st.entities.get(&wolf).and_then(|e| e.meta.get(&22)), Some(MetaValue::Long(v)) if *v > 0)
    })
    .await;
    let before = anger_end(&d, wolf);
    admin(
        b,
        &d,
        &format!("kill {ATTACKER}"),
        "Killed",
        "commands.kill.success.single[",
    )
    .await;
    b.tick_bulk(3).await;
    let after = anger_end(&d, wolf);
    if rule {
        assert_eq!(
            after,
            Some(-1),
            "anger end time after the target died (before {before:?})"
        );
    } else {
        assert_eq!(after, before, "anger kept with forgive_dead_players false");
    }
    d.assert_healthy();
}
async fn forgive_default(b: &Backend) {
    forgive(b, true).await;
}
async fn forgive_off(b: &Backend) {
    forgive(b, false).await;
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $f:ident)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec::survival()).await;
            $f(&b).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            $f(&b).await;
        }
    )*};
}

cases! {
    (show_death_messages_default_then_off_environment, stock_show_death_messages_default_then_off_environment, show_death_messages),
    (immediate_respawn_on_then_off_game_events, stock_immediate_respawn_on_then_off_game_events, immediate_respawn_toggle),
    (immediate_respawn_server_still_waits, stock_immediate_respawn_server_still_waits, immediate_respawn_still_waits),
    (fall_damage_rule_all_fall_tag_types, stock_fall_damage_rule_all_fall_tag_types, fall_damage_rule),
    (fire_damage_rule_all_fire_tag_types, stock_fire_damage_rule_all_fire_tag_types, fire_damage_rule),
    (drowning_damage_rule_toggle, stock_drowning_damage_rule_toggle, drowning_damage_rule),
    (freeze_damage_rule_toggle, stock_freeze_damage_rule_toggle, freeze_damage_rule),
    (pvp_rule_blocks_command_damage_by_player, stock_pvp_rule_blocks_command_damage_by_player, pvp_rule),
    (ender_pearl_vanishes_when_owner_dies, stock_ender_pearl_vanishes_when_owner_dies, pearl_vanishes_default),
    (ender_pearl_kept_when_rule_off, stock_ender_pearl_kept_when_rule_off, pearl_survives_rule_off),
    (forgive_dead_players_default_calms_wolf, stock_forgive_dead_players_default_calms_wolf, forgive_default),
    (forgive_dead_players_off_wolf_stays_angry, stock_forgive_dead_players_off_wolf_stays_angry, forgive_off),
}
