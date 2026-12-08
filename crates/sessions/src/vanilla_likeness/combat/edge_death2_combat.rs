//! Combat-status packets with mob and non-living damage sources, and a
//! stock witness for the combat-end extension by a second hit.
//! Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/damagesource/CombatTracker.java` `recordDamage`: enters combat
//!   (`onEnterCombat` → `ClientboundPlayerCombatEnterPacket`) when not in
//!   combat, alive, and `shouldEnterCombat`: `source.getEntity() instanceof
//!   LivingEntity` (any living entity, players, mobs and armor stands
//!   alike). `recheckStatus`: in combat the reset time is 300 ticks;
//!   leaving sends `ClientboundPlayerCombatEndPacket(combatEndTime -
//!   combatStartTime)`. Checked every 20 ticks of `tickCount` from
//!   `LivingEntity.tick`, and at death from `ServerPlayer.die` (after
//!   CombatKill).
//! - `server/commands/DamageCommand.java`: `by <e>` → causing = direct = e.
//! - `world/damagesource/DamageSource.java` `getLocalizedDeathMessage`:
//!   entity attacker, no named item → `death.attack.<msgId>[victim, name]`
//!   (`mob_attack` msgId `mob`).
//! - Stock timing (`server/MinecraftServer.java` `tickServer`,
//!   `server/dedicated/DedicatedServer.java` `handleConsoleInputs`,
//!   `server/level/ServerLevel.java` `tickTime`): while the game runs
//!   normally every server tick increments the level game time once and
//!   ticks every player connection once, and console replies are printed
//!   at the end of the tick; client packets sent right after a reply are
//!   handled before the next tick (see `pvp_support`). The number of player
//!   ticks between two such packets is therefore the difference of the two
//!   game times read at those replies.

use super::edge_death_common::*;
use super::edge_mobs_support::summon;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::stock::{Stock, parse_game_time};
use std::time::{Duration, Instant};

fn status(c: &Client, mark: usize) -> Vec<(Combat, u64)> {
    combat_status(&c.events_since(mark))
}
fn kinds(v: &[(Combat, u64)]) -> Vec<Combat> {
    v.iter().map(|(k, _)| k.clone()).collect()
}

const MOB_NBT: &str = "{NoAI:1b,PersistenceRequired:1b,Silent:1b,NoGravity:1b}";
const MOB_POS: [f64; 3] = [6.5, 64.0, 4.5];

/// `/damage PvpDefender <amount> minecraft:mob_attack by @e[type=<kind>]`.
async fn damage_by(b: &Backend, a: &Client, kind: &str, amount: f32) {
    damage(
        b,
        a,
        DEFENDER,
        amount,
        "mob_attack",
        Some(&format!("@e[type=minecraft:{kind},limit=1]")),
    )
    .await;
}

/// VANILLA: a zombie (LivingEntity) as causing entity enters combat; with
///   no further damage combat ends on the first `tickCount % 20 == 0`
///   more than 300 ticks after the hit.
/// EXPECT: D: [Enter, End(d)] within 330 ticks, d in [301, 320]; on the
///   virtual clock the End arrives d ticks after the Enter. Health 19
///   (1 damage; EASY scaling `min(1/2 + 1, 1)` = 1 on stock's default).
/// DETECTS: combat only for player attackers, mob combat ending on the
///   100-tick non-combat reset.
/// LIMITS: on stock only the duration is checked (real-time player ticks).
async fn zombie_enters_and_ends(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    summon(b, &a, "zombie", MOB_POS, MOB_NBT).await;
    let dm = d.mark();
    damage_by(b, &a, "zombie", 1.0).await;
    // SetHealth is sent by the next player tick (`ServerPlayer.doTick`).
    b.tick_bulk(2).await;
    assert_health(&d, 19.0, "PRECONDITION zombie damage landed");
    b.tick_bulk(330).await;
    let got = status(&d, dm);
    let k = kinds(&got);
    assert_eq!(k.len(), 2, "victim combat packets: {got:?}");
    assert_eq!(k[0], Combat::Enter, "{got:?}");
    let Combat::End(dur) = k[1] else {
        panic!("second combat packet must be End: {got:?}")
    };
    assert!(
        (301..=320).contains(&dur),
        "End duration {dur}, vanilla in [301, 320]: {got:?}"
    );
    if !b.is_stock() {
        assert_eq!(
            (got[1].1 - got[0].1) as i32,
            dur,
            "End must arrive `duration` ticks after Enter: {got:?}"
        );
    }
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: an armor stand is a `LivingEntity` → damage `by` it enters
///   combat like any mob.
/// EXPECT: D: exactly [Enter] within 20 ticks; health 19.
/// DETECTS: combat limited to players and `Mob`s.
async fn armor_stand_enters(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    summon(b, &a, "armor_stand", MOB_POS, MOB_NBT).await;
    let dm = d.mark();
    damage_by(b, &a, "armor_stand", 1.0).await;
    // SetHealth is sent by the next player tick (`ServerPlayer.doTick`).
    b.tick_bulk(2).await;
    assert_health(&d, 19.0, "PRECONDITION armor stand damage landed");
    b.tick_bulk(20).await;
    assert_eq!(
        kinds(&status(&d, dm)),
        vec![Combat::Enter],
        "{}",
        quiet(&d.events_since(dm))
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: a minecart is not a `LivingEntity` → `shouldEnterCombat`
///   false; the 100-tick non-combat reset sends nothing.
/// EXPECT: D: no Enter, no End within 130 ticks; health 19 (a non-living
///   causing entity is not scaled).
/// DETECTS: combat for any entity-caused damage.
async fn minecart_no_combat(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    summon(b, &a, "minecart", MOB_POS, "{}").await;
    let dm = d.mark();
    damage_by(b, &a, "minecart", 1.0).await;
    // SetHealth is sent by the next player tick (`ServerPlayer.doTick`).
    b.tick_bulk(2).await;
    assert_health(&d, 19.0, "PRECONDITION minecart damage landed");
    b.tick_bulk(130).await;
    assert_eq!(
        kinds(&status(&d, dm)),
        vec![],
        "{}",
        quiet(&d.events_since(dm))
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: a lethal first hit by the zombie: `recordDamage` (alive) →
///   Enter; `die` → CombatKill `death.attack.mob[PvpDefender,
///   entity.minecraft.zombie]`, then `recheckStatus` (dead) → End(0).
/// EXPECT: [Enter, Kill, End(0)] in one tick and that message.
/// DETECTS: no combat packets for mob kills, End before Kill.
async fn zombie_one_hit_kill(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    summon(b, &a, "zombie", MOB_POS, MOB_NBT).await;
    let dm = d.mark();
    damage_by(b, &a, "zombie", 1000.0).await;
    b.tick_bulk(2).await;
    assert_health(&d, 0.0, "PRECONDITION lethal zombie damage");
    let got = status(&d, dm);
    assert_eq!(
        kinds(&got),
        vec![Combat::Enter, Combat::Kill, Combat::End(0)],
        "{got:?}"
    );
    assert!(
        got.iter().all(|(_, t)| *t == got[0].1),
        "same tick: {got:?}"
    );
    let kill: Vec<String> = kill_messages(&d.events_since(dm))
        .into_iter()
        .map(|(_, p)| p)
        .collect();
    assert_eq!(
        kill,
        vec!["death.attack.mob[PvpDefender,entity.minecraft.zombie]".to_owned()]
    );
    a.assert_healthy();
    d.assert_healthy();
}

// ---- second hit extends combat: measured-gap stock witness -------------------

/// Tick rate for the measured-gap driver: 100 ms periods.
const TPS: u64 = 10;
const PERIOD: Duration = Duration::from_millis(1000 / TPS);

/// Two consecutive `time query gametime` replies; returns the second game
/// time and the instant it arrived. INFRA guard as in `pvp_support`: the
/// replies must be at least half a period apart (no catch-up tick).
async fn boundary(s: &Stock) -> (u64, Instant) {
    s.run("time query gametime", "The game time is ").await;
    let t1 = Instant::now();
    let line = s.run("time query gametime", "The game time is ").await;
    let t2 = Instant::now();
    assert!(
        t2 - t1 >= PERIOD / 2,
        "INFRA: stock tick boundaries {:?} apart (catch-up tick); the measured window is unreliable",
        t2 - t1
    );
    (parse_game_time(&line).expect("game time"), t2)
}
fn send_in_window(c: &Client, at: Instant, packets: Vec<Vec<u8>>) {
    let late = at.elapsed();
    assert!(
        late < PERIOD * 8 / 10,
        "INFRA: packets sent {late:?} after the tick boundary; the measured window is unreliable"
    );
    c.send_all(packets);
}
async fn wait_game_time(s: &Stock, target: u64) {
    for _ in 0..600 {
        if s.game_time().await >= target {
            return;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("ENV: stock game time did not reach {target}");
}

/// VANILLA: a second living-source hit `gap` player ticks after the first
///   moves `lastDamageTime`; the start stays at the first hit, so End
///   comes on the first `tickCount % 20 == 0` more than 300 ticks after
///   the second hit, with duration `gap` + [301, 320].
/// EXPECT: D: [Enter, End(d)], d - gap in [301, 320], gap >= 200; no
///   second Enter.
/// DETECTS: the combat timer not refreshed by later hits, duration from
///   the last hit, re-entering combat on each hit.
/// LIMITS: SmolMC: gap is exactly 200 virtual ticks. Stock: the game runs
///   (unfrozen, 10 TPS) and the gap is measured from game times read at
///   the tick boundaries before each hit (see the module doc).
async fn second_hit_measured(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let dm = d.mark();
    let attack = || vec![out::attack(d.entity()), out::client_tick_end()];
    let gap = match b {
        Backend::SmolMc(s) => {
            a.send_all(attack());
            s.settle().await;
            s.tick(200).await;
            a.send_all(attack());
            s.settle().await;
            s.tick(340).await;
            200
        }
        Backend::Stock(s) => {
            s.run(&format!("tick rate {TPS}"), "Set the target tick rate to ")
                .await;
            s.run("tick unfreeze", "The game is running normally").await;
            let (g1, t1) = boundary(s).await;
            send_in_window(&a, t1, attack());
            wait_game_time(s, g1 + 200).await;
            let (g2, t2) = boundary(s).await;
            send_in_window(&a, t2, attack());
            wait_game_time(s, g2 + 340).await;
            s.run("tick freeze", "The game is frozen").await;
            s.run("tick rate 20", "Set the target tick rate to ").await;
            s.quiet().await;
            g2 - g1
        }
    };
    assert_health(&d, 18.0, "PRECONDITION both punches landed");
    assert!(gap >= 200, "PRECONDITION gap {gap}");
    let got = status(&d, dm);
    let k = kinds(&got);
    assert_eq!(k.len(), 2, "victim combat packets (gap {gap}): {got:?}");
    assert_eq!(k[0], Combat::Enter);
    let Combat::End(dur) = k[1] else {
        panic!("second combat packet must be End: {got:?}")
    };
    let after_second = i64::from(dur) - gap as i64;
    assert!(
        (301..=320).contains(&after_second),
        "End duration {dur} with hits {gap} ticks apart: {after_second} after the second hit, vanilla 301..320"
    );
    a.assert_healthy();
    d.assert_healthy();
}

super::edge_mobs_support::dual! {
    zombie_damage_enters_combat_then_ends / stock_zombie_damage_enters_combat_then_ends => zombie_enters_and_ends();
    armor_stand_damage_enters_combat / stock_armor_stand_damage_enters_combat => armor_stand_enters();
    minecart_damage_never_enters_combat / stock_minecart_damage_never_enters_combat => minecart_no_combat();
    zombie_one_hit_kill_enter_kill_end_zero / stock_zombie_one_hit_kill_enter_kill_end_zero => zombie_one_hit_kill();
    second_hit_extends_combat_end_measured / stock_second_hit_extends_combat_end_measured => second_hit_measured();
}
