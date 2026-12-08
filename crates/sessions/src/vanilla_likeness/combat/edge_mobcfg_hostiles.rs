//! Special hostile attacks on players: wither skeleton, husk, drowned
//! trident, blaze small fireball, evoker fangs, guardian spikes and beam,
//! iron golem, tamed wolf, and the wither-rose drop (awaiting independent
//! validation).
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`) is cited per
//! scenario. Shared: `world/entity/player/Player.java` `hurtServer`
//! (difficulty scaling for `when_caused_by_living_non_player` damage with a
//! living non-player cause: EASY `min(d/2 + 1, d)`, HARD `d·3/2`);
//! `world/entity/LivingEntity.java` `hurtServer` (window: while
//! `damageCooldownTime > 10` a hit must exceed `lastHurt`, deals only the
//! difference and sends no DamageEvent); `world/damagesource/DamageSources.java`
//! (`source(key, direct, causing)`).
//!
//! STOCK TIMING: players are not frozen by `tick freeze`, so effect and
//! fire ticks of the victim run in real time on stock; scenarios assert
//! counts and ordered health sequences for those, never tick offsets.
use super::edge_mobcfg_support::*;
use super::edge_mobs_support::*;
use super::formulas::lp_vec3_roundtrip;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

fn effect_updates(ev: &[Event], id: i32, effect: &str) -> Vec<(u64, i32, i32)> {
    let want = vanilla::mob_effect(effect);
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::UpdateMobEffect {
                id: i,
                effect,
                amplifier,
                duration,
                ..
            } if i == id && effect == want => Some((e.tick, amplifier, duration)),
            _ => None,
        })
        .collect()
}
fn effect_removed(ev: &[Event], id: i32, effect: &str) -> Vec<u64> {
    let want = vanilla::mob_effect(effect);
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::RemoveMobEffect { id: i, effect } if i == id && effect == want => Some(e.tick),
            _ => None,
        })
        .collect()
}

// ---- Wither skeleton ----------------------------------------------------

/// VANILLA: `world/entity/monster/skeleton/WitherSkeleton.java`
///   `doHurtTarget`: after a successful `Mob.doHurtTarget` it adds
///   `MobEffectInstance(WITHER, 200)` (amplifier 0) whatever the difficulty.
///   Attack damage: `AbstractSkeleton.createAttributes` →
///   `Monster.createMonsterAttributes` adds ATTACK_DAMAGE with its default
///   2.0 (`Attributes.ATTACK_DAMAGE`); summoned without `finalizeSpawn` it
///   holds no sword → 2.0 scaled: EASY min(2, 2) = 2, NORMAL 2, HARD 3.
///   `WitherMobEffect.shouldApplyEffectTickThisTick`: duration % 40 == 0;
///   `applyEffectTick` → `hurtServer(wither, 1.0F)` (no entity, unscaled).
///   `MobEffectInstance.tickServer` applies at durations 200 (in the same
///   server tick as the hit: rejected, 1 ≤ lastHurt), 160, 120, 80, 40 (each
///   ≥ 40 player ticks later: accepted), never at 0.
/// EXPECT: DamageEvent(mob_attack, skeleton, skeleton); UpdateMobEffect
///   (wither, amp 0, duration 200); health 18 (EASY, NORMAL) / 17 (HARD);
///   after the skeleton is removed: exactly 4 `wither` DamageEvents, then
///   RemoveMobEffect(wither), and the SetHealth sequence h, h−1, …, h−4.
/// DETECTS: per-difficulty wither durations, wither ticks inside the window
///   of the hit that applied it, a 5th tick at duration 0.
/// LIMITS: SmolMC: no wither skeleton (MISSING fixture), no `/kill`.
async fn wither_skeleton(b: &Backend, diff: Diff) {
    let v = arena(b, diff, &[]).await;
    let me = v.entity();
    let m = v.mark();
    let ws = summon(b, &v, "wither_skeleton", MOB_POS, PLAIN).await;
    assert_eq!(
        mainhand(&v, ws),
        "air",
        "PRECONDITION: unarmed wither skeleton"
    );
    first_hit(b, &v, m, 200, "wither skeleton hit").await;
    let ev = v.events_since(m);
    assert_eq!(
        hits(&ev, me)
            .iter()
            .map(|h| (h.1, h.2, h.3))
            .collect::<Vec<_>>(),
        vec![(dmg_type(&v, "mob_attack"), ws, ws)],
        "first hit:\n{}",
        quiet(&ev)
    );
    let h = health_after(20.0, scaled(2.0, diff));
    assert_eq!(
        health_sequence(&ev).first().copied(),
        Some(h),
        "wither skeleton hit on {}",
        diff.name()
    );
    assert_eq!(
        effect_updates(&ev, me, "wither")
            .first()
            .map(|x| (x.1, x.2)),
        Some((0, 200)),
        "wither effect (amp, duration) on {}:\n{}",
        diff.name(),
        quiet(&ev)
    );
    kill_all(b, "wither_skeleton").await;
    b.until(&v, 4000, "wither effect removed", move |st| {
        !effect_removed(&st.events[m..], me, "wither").is_empty()
    })
    .await;
    b.tick(5).await;
    let ev = v.events_since(m);
    assert_eq!(
        hits_of(&v, &ev, me, "wither").len(),
        4,
        "accepted wither ticks:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        health_sequence(&ev),
        (0..=4).map(|i| h - i as f32).collect::<Vec<_>>(),
        "SetHealth sequence"
    );
    v.assert_healthy();
}

// ---- Husk ----------------------------------------------------------------

/// VANILLA: `world/entity/monster/zombie/Husk.java` `doHurtTarget`: with an
///   empty main hand, `addEffect(HUNGER, 140 · (int) effectiveDifficulty)`.
///   `world/DifficultyInstance.java` `calculateDifficulty`: while the game
///   time is below 72000 and the chunk's inhabited time is small,
///   effective = id · (0.75 + local), local = inhabited/3.6e6 · (HARD ? 1 :
///   0.75) (· 0.5 on EASY): EASY 0.375… → 0, NORMAL 1.5… → 1, HARD 2.25… → 2.
///   `LivingEntity.addEffect` adds even a 0-tick instance
///   (`ServerPlayer.onEffectAdded` sends it); the next `tickEffects`
///   (`tickServer`: no remaining duration → false) removes it
///   (`onEffectsRemoved` → RemoveMobEffect). Husk damage = zombie 3.0.
/// EXPECT: DamageEvent(mob_attack, husk, husk), health 20 − scaled(3);
///   first UpdateMobEffect(hunger, amp 0) duration 0 (EASY, followed by
///   RemoveMobEffect(hunger)), 140 (NORMAL), 280 (HARD).
/// DETECTS: a fixed 140-tick hunger, hunger skipped on EASY instead of the
///   vanilla add-and-remove, wrong rounding of the effective difficulty.
/// LIMITS: assumes a fresh stock world (game time < 72000). SmolMC: no husk
///   (MISSING fixture) and no `/difficulty` (operator gate).
async fn husk(b: &Backend, diff: Diff) {
    let v = arena(b, diff, &[]).await;
    let me = v.entity();
    let m = v.mark();
    let h = summon(b, &v, "husk", MOB_POS, PLAIN).await;
    first_hit(b, &v, m, 200, "husk hit").await;
    b.tick(2).await;
    let ev = v.events_since(m);
    assert_eq!(
        hits(&ev, me)
            .iter()
            .map(|x| (x.1, x.2, x.3))
            .take(1)
            .collect::<Vec<_>>(),
        vec![(dmg_type(&v, "mob_attack"), h, h)],
        "first hit:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        health_sequence(&ev).first().copied(),
        Some(health_after(20.0, scaled(3.0, diff))),
        "husk hit on {}",
        diff.name()
    );
    let want = match diff {
        Diff::Easy => 0,
        Diff::Normal => 140,
        Diff::Hard => 280,
        Diff::Peaceful => unreachable!(),
    };
    let up = effect_updates(&ev, me, "hunger");
    assert_eq!(
        up.first().map(|x| (x.1, x.2)),
        Some((0, want)),
        "husk hunger (amp, duration) on {}:\n{}",
        diff.name(),
        quiet(&ev)
    );
    if diff == Diff::Easy {
        let rm = effect_removed(&ev, me, "hunger");
        assert!(
            rm.first().is_some_and(|r| *r >= up[0].0),
            "EASY: the 0-tick hunger must be removed again (updates {up:?}, removals {rm:?})"
        );
        assert!(
            !v.st().effects.contains_key(&vanilla::mob_effect("hunger")),
            "EASY: no hunger left active"
        );
    }
    v.assert_healthy();
}

// ---- Drowned trident -----------------------------------------------------

/// VANILLA: `world/entity/monster/zombie/Drowned.java`: `DrownedTridentAttackGoal`
///   (priority 2, before the melee goal, `RangedAttackGoal(1.0, 40, 10)`)
///   while holding a trident; `okTarget` at night; `performRangedAttack`
///   spawns a `ThrownTrident` owned by the drowned.
///   `world/entity/projectile/arrow/ThrownTrident.java` `onHitEntity`: damage
///   8.0 (no enchantment), `trident(this, owner)`
///   (`data/minecraft/damage_type/trident.json`:
///   `when_caused_by_living_non_player`) → EASY 5, NORMAL 8, HARD 12.
/// EXPECT: the first DamageEvent is (trident, drowned, a trident entity) and
///   health is 15 / 12 / 8.
/// DETECTS: drowned without ranged attacks, trident damage not scaled or not
///   8, wrong attribution.
/// LIMITS: misses are possible (inaccuracy `14 − 4·difficulty`); the test
///   waits for the first hit. SmolMC: no drowned (MISSING fixture).
async fn drowned_trident(b: &Backend, diff: Diff) {
    let v = arena(b, diff, &[]).await;
    let me = v.entity();
    let m = v.mark();
    let d = summon_configured(
        b,
        &v,
        "drowned",
        [6.5, 64.0, 0.5],
        "{PersistenceRequired:1b,equipment:{mainhand:{id:\"minecraft:trident\",count:1}}}",
    )
    .await;
    first_hit(b, &v, m, 1200, "drowned trident hit").await;
    b.tick(1).await;
    let ev = v.events_since(m);
    let tridents: Vec<i32> = adds(&ev, "trident").iter().map(|a| a.1).collect();
    let h = hits(&ev, me)[0];
    assert!(
        h.1 == dmg_type(&v, "trident") && h.2 == d && tridents.contains(&h.3),
        "first DamageEvent (type, cause, direct) {:?}; want trident type, cause {d}, direct one of {tridents:?}:\n{}",
        (h.1, h.2, h.3),
        quiet(&ev)
    );
    assert_eq!(
        health_sequence(&ev).first().copied(),
        Some(health_after(20.0, scaled(8.0, diff))),
        "trident hit on {}",
        diff.name()
    );
    v.assert_healthy();
}

// ---- Blaze small fireball -----------------------------------------------

/// VANILLA: `world/entity/projectile/hurtingprojectile/SmallFireball.java`
///   `onHitEntity`: `igniteForSeconds(5)` (100 ticks) first, then
///   `hurtServer(fireball(this, owner), 5.0F)` (restoring the old fire ticks
///   if that fails). `DamageSources.fireball`: owner present → `fireball`
///   (direct fireball, cause owner; scaled when the owner is a mob: EASY 3.5);
///   no owner → `unattributed_fireball` with cause = direct = the fireball
///   (not living → unscaled 5.0). The victim's fire: checks at 100 (same
///   server tick, rejected by the window), 80, 60, 40, 20 → 4 × 1.0.
///   The fireball is summoned with `Motion` towards the victim and
///   `acceleration_power` 0 (`AbstractHurtingProjectile`) next to a NoAI blaze
///   owner (`Owner` = the blaze's fixed `UUID`).
/// EXPECT: one DamageEvent of the fireball type (attribution as above);
///   SetHealth sequence: owned 16.5, 15.5, 14.5, 13.5, 12.5; unowned 15, 14,
///   13, 12, 11; the victim's on-fire bit is sent set.
/// DETECTS: unscaled blaze fireballs, scaled unattributed ones, fireball
///   without ignition, fire damage inside the fireball's window.
/// LIMITS: SmolMC: NBT summons MISSING.
async fn small_fireball(b: &Backend, owned: bool) {
    let v = arena(b, Diff::Easy, &[]).await;
    let me = v.entity();
    let m = v.mark();
    let owner = if owned {
        Some(
            summon_configured(
                b,
                &v,
                "blaze",
                [-6.5, 64.0, 6.5],
                &format!("{{NoAI:1b,PersistenceRequired:1b,UUID:{OWNER_UUID}}}"),
            )
            .await,
        )
    } else {
        None
    };
    let own = if owned {
        format!(",Owner:{OWNER_UUID}")
    } else {
        String::new()
    };
    let fb = summon_configured(
        b,
        &v,
        "small_fireball",
        [3.5, 64.6, 0.5],
        &format!("{{Motion:[-1.0d,0.0d,0.0d],acceleration_power:0.0d{own}}}"),
    )
    .await;
    first_hit(b, &v, m, 20, "fireball hit").await;
    b.until(&v, 4000, "victim's fire extinguished", move |st| {
        fire_window(&st.events[m..], me).1.is_some()
    })
    .await;
    b.tick(25).await;
    let ev = v.events_since(m);
    let (ty, cause) = match owner {
        Some(o) => ("fireball", o),
        None => ("unattributed_fireball", fb),
    };
    let first = hits(&ev, me)[0];
    assert_eq!(
        (first.1, first.2, first.3),
        (dmg_type(&v, ty), cause, fb),
        "fireball DamageEvent (type, cause, direct):\n{}",
        quiet(&ev)
    );
    let h0 = health_after(20.0, if owned { scaled(5.0, Diff::Easy) } else { 5.0 });
    assert_eq!(
        health_sequence(&ev),
        (0..=4).map(|i| h0 - i as f32).collect::<Vec<_>>(),
        "SetHealth sequence (fireball, then 4 fire ticks)"
    );
    assert_eq!(
        hits_of(&v, &ev, me, "on_fire").len(),
        4,
        "accepted fire ticks:\n{}",
        quiet(&ev)
    );
    v.assert_healthy();
}

// ---- Evoker fangs ---------------------------------------------------------

/// VANILLA: `world/entity/projectile/EvokerFangs.java` `tick` (server): every
///   tick `--warmupDelayTicks`; once negative it broadcasts EntityEvent 4
///   once, and at exactly −8 damages every LivingEntity in its box inflated
///   by (0.2, 0, 0.2) (`dealDamageTo`): no owner → `magic`, 6.0 (no entity:
///   unscaled); owner (`Owner` = an evoker's UUID) → `indirect_magic`
///   (direct fangs, cause evoker; scaled: EASY 4, NORMAL 6, HARD 9).
///   `Warmup:0` → EntityEvent 4 in the first tick, damage 7 ticks later.
/// EXPECT: DamageEvent exactly 7 ticks after the fangs' EntityEvent 4;
///   unowned (magic, no cause, no direct) health 14 on any difficulty;
///   owned (indirect_magic, evoker, fangs) health 16 / 14 / 11.
/// DETECTS: fangs damage at the wrong tick, owner-less fangs scaled, owned
///   fangs not scaled or misattributed.
/// LIMITS: SmolMC: NBT summons MISSING (and `/difficulty`).
async fn fangs(b: &Backend, diff: Diff, owned: bool) {
    let v = arena(b, diff, &[]).await;
    let me = v.entity();
    let m = v.mark();
    let owner = if owned {
        Some(
            summon_configured(
                b,
                &v,
                "evoker",
                [-6.5, 64.0, 6.5],
                &format!("{{NoAI:1b,PersistenceRequired:1b,UUID:{OWNER_UUID}}}"),
            )
            .await,
        )
    } else {
        None
    };
    let own = if owned {
        format!(",Owner:{OWNER_UUID}")
    } else {
        String::new()
    };
    let f = summon_configured(b, &v, "evoker_fangs", A_POS, &format!("{{Warmup:0{own}}}")).await;
    first_hit(b, &v, m, 20, "fangs damage").await;
    b.tick(2).await;
    let ev = v.events_since(m);
    let spike = entity_events_at(&ev, f)
        .iter()
        .find(|e| e.1 == 4)
        .map(|e| e.0)
        .unwrap_or_else(|| panic!("no EntityEvent 4 for the fangs:\n{}", quiet(&ev)));
    let h = hits(&ev, me);
    assert_eq!(
        h[0].0 - spike,
        7,
        "ticks from the fangs' EntityEvent 4 to the damage:\n{}",
        quiet(&ev)
    );
    let (want, health) = match owner {
        Some(o) => (
            (dmg_type(&v, "indirect_magic"), o, f),
            health_after(20.0, scaled(6.0, diff)),
        ),
        None => ((dmg_type(&v, "magic"), -1, -1), 14.0),
    };
    assert_eq!(
        h.iter().map(|x| (x.1, x.2, x.3)).collect::<Vec<_>>(),
        vec![want],
        "fangs DamageEvent (type, cause, direct):\n{}",
        quiet(&ev)
    );
    assert_health(
        &v,
        health,
        &format!("fangs (owned {owned}) on {}", diff.name()),
    );
    v.assert_healthy();
}

// ---- Guardian ---------------------------------------------------------------

/// VANILLA: `world/entity/monster/Guardian.java` `hurtServer`: when the
///   guardian is not moving (`DATA_ID_MOVING` false: a NoAI guardian on land)
///   and the source is neither `#avoids_guardian_thorns` (magic, thorns,
///   explosions) nor thorns, a LivingEntity *direct* attacker first takes
///   `thorns(this)` 2.0 (cause = direct = guardian; `thorns.json`
///   `when_caused_by_living_non_player`): EASY min(2, 2) = 2, NORMAL 2,
///   HARD 3.
/// EXPECT: after the victim punches the guardian: exactly one DamageEvent on
///   the victim, (thorns, guardian, guardian); health 18 / 18 / 17.
/// DETECTS: missing guardian spikes, spikes treated as player damage
///   (unscaled) or as `thorns` from the player's own armour.
/// LIMITS: SmolMC: NoAI guardian summon MISSING.
async fn guardian_spikes(b: &Backend, diff: Diff) {
    let v = arena(b, diff, &[]).await;
    let me = v.entity();
    let g = summon_configured(b, &v, "guardian", B_POS, "{NoAI:1b,PersistenceRequired:1b}").await;
    b.tick_bulk(10).await;
    let m = v.mark();
    v.send_all(vec![out::attack(g), out::client_tick_end()]);
    b.quiet().await;
    b.tick(3).await;
    let ev = v.events_since(m);
    assert_eq!(
        hits(&ev, me)
            .iter()
            .map(|x| (x.1, x.2, x.3))
            .collect::<Vec<_>>(),
        vec![(dmg_type(&v, "thorns"), g, g)],
        "guardian spikes on the attacker:\n{}",
        quiet(&ev)
    );
    assert_health(
        &v,
        health_after(20.0, scaled(2.0, diff)),
        &format!("guardian spikes on {}", diff.name()),
    );
    assert!(
        tracked_health(&v, g).is_some_and(|x| x < 30.0),
        "PRECONDITION: the punch hurt the guardian ({:?})",
        tracked_health(&v, g)
    );
    v.assert_healthy();
}

/// VANILLA: `Guardian.GuardianAttackGoal.tick` (every tick while it keeps
///   line of sight): `attackTime` starts at −10; at 0 it sets the beam target
///   and broadcasts EntityEvent 21; at `getAttackDuration()` = 80 it calls
///   `target.hurtServer(indirectMagic(guardian, guardian), 1 + (HARD ? 2 :
///   0))` and then `doHurtTarget` (`Mob.doHurtTarget`, ATTACK_DAMAGE 6,
///   `mob_attack`) in the same tick. Both are scaled; the second lands inside
///   the window of the first, so it deals only the difference and sends no
///   DamageEvent: total = scaled(6) (EASY 1 then +3 = 4; NORMAL 1 + 5 = 6;
///   HARD 4.5 + 4.5 = 9). Targets must be > 3 blocks away
///   (`GuardianAttackSelector`).
/// EXPECT: one DamageEvent (indirect_magic, guardian, guardian) exactly 80
///   ticks after the guardian's EntityEvent 21; health 16 / 14 / 11.
/// DETECTS: beam timing, magic part not scaled, both parts dealt in full,
///   two DamageEvents.
/// LIMITS: the guardian is on land 7 blocks away (it may hop but keeps
///   line of sight on the flat arena). SmolMC: no guardian (MISSING).
async fn guardian_beam(b: &Backend, diff: Diff) {
    beam(b, diff, "guardian", 80, 6.0).await;
}

/// VANILLA: as `guardian_beam`, for `world/entity/monster/ElderGuardian.java`:
///   `getAttackDuration()` = 60; `GuardianAttackGoal` sets `elder`, so the
///   magic part is 1 + 2 (+2 more on HARD) and `canContinueToUse` drops the
///   > 3 blocks condition; `createAttributes` ATTACK_DAMAGE 8.0. Both parts
///   scaled: EASY magic min(2.5, 3) = 2.5, then 5 > 2.5 adds 2.5 (total 5);
///   NORMAL 3 then 8 (total 8); HARD 7.5 then 12 (total 12). The total is
///   therefore always scaled(8) with one DamageEvent (indirect_magic).
/// EXPECT: one DamageEvent (indirect_magic, elder, elder) exactly 60 ticks
///   after the elder's EntityEvent 21; health 15 / 12 / 8.
/// DETECTS: the elder using the 80-tick guardian beam, the elder bonus
///   missing from the magic part (only visible when it exceeds the melee
///   part: never here, so the totals pin the melee 8), both parts in full.
/// LIMITS: on land 7 blocks away, as the guardian rows. SmolMC: no elder
///   guardian (MISSING fixture).
async fn elder_guardian_beam(b: &Backend, diff: Diff) {
    beam(b, diff, "elder_guardian", 60, 8.0).await;
}

async fn beam(b: &Backend, diff: Diff, kind: &str, duration: u64, melee: f32) {
    let v = arena(b, diff, &[]).await;
    let me = v.entity();
    let m = v.mark();
    let g = summon(b, &v, kind, [7.5, 64.0, 0.5], PLAIN).await;
    first_hit(b, &v, m, 600, "guardian beam damage").await;
    b.tick(2).await;
    let ev = v.events_since(m);
    let h = hits(&ev, me);
    let start = entity_events_at(&ev, g)
        .iter()
        .filter(|e| e.1 == 21 && e.0 <= h[0].0)
        .map(|e| e.0)
        .last();
    assert_eq!(
        start.map(|s| h[0].0 - s),
        Some(duration),
        "{kind}: ticks from EntityEvent 21 to the beam damage:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        h.iter().map(|x| (x.1, x.2, x.3)).collect::<Vec<_>>(),
        vec![(dmg_type(&v, "indirect_magic"), g, g)],
        "{kind} beam DamageEvents:\n{}",
        quiet(&ev)
    );
    assert_health(
        &v,
        health_after(20.0, scaled(melee, diff)),
        &format!("{kind} beam on {}", diff.name()),
    );
    v.assert_healthy();
}

// ---- Wither skull on a player ------------------------------------------------

/// VANILLA: `world/entity/projectile/hurtingprojectile/WitherSkull.java`
///   `onHitEntity`: owner a LivingEntity → `witherSkull(this, owner)` 8.0
///   (`damage_type/wither_skull.json` `when_caused_by_living_non_player`:
///   scaled for a mob owner: EASY 5, NORMAL 8, HARD 12); no owner →
///   `magic()` 5.0 (no causing entity: unscaled). If the hit was accepted,
///   `addEffect(MobEffectInstance(WITHER, 20·s, 1))` with s = 0 (EASY: no
///   effect), 10 (NORMAL), 40 (HARD). `onHit` then explodes at the skull
///   (radius 1, `explosion`/`player_explosion`, scaled `always`) in the same
///   tick; that hit lands inside the window the skull opened, so it adds at
///   most a difference and no DamageEvent (its amount depends on the exact
///   hit point, so only an upper bound on the health is asserted).
///   The skull is summoned with `Motion` towards the victim and
///   `acceleration_power` 0 next to a NoAI zombie owner (`Owner` = its
///   fixed `UUID`).
/// EXPECT: the first DamageEvent and the only one not of type `wither`:
///   owned (wither_skull, zombie, skull), unowned (magic, none, none); first SetHealth ≤ 20 − 5 / 8 / 12 (owned)
///   or 20 − 5 (unowned) and > 0; UpdateMobEffect(wither) amplifier 1
///   duration 200 (NORMAL) / 800 (HARD), none at all on EASY within 5 ticks.
/// DETECTS: wither applied on EASY, wrong duration or amplifier per
///   difficulty, unscaled owned skulls or scaled unowned ones, misattribution.
/// LIMITS: SmolMC: NBT summons (and `/difficulty`) MISSING.
async fn wither_skull_on_player(b: &Backend, diff: Diff, owned: bool) {
    let v = arena(b, diff, &[]).await;
    let me = v.entity();
    let m = v.mark();
    let owner = if owned {
        Some(
            summon_configured(
                b,
                &v,
                "zombie",
                [-6.5, 64.0, 6.5],
                &format!("{{NoAI:1b,PersistenceRequired:1b,UUID:{OWNER_UUID}}}"),
            )
            .await,
        )
    } else {
        None
    };
    let own = if owned {
        format!(",Owner:{OWNER_UUID}")
    } else {
        String::new()
    };
    let sk = summon_configured(
        b,
        &v,
        "wither_skull",
        [3.5, 64.6, 0.5],
        &format!("{{Motion:[-1.0d,0.0d,0.0d],acceleration_power:0.0d{own}}}"),
    )
    .await;
    first_hit(b, &v, m, 20, "wither skull hit").await;
    b.tick(5).await;
    let ev = v.events_since(m);
    let (want, d) = match owner {
        Some(o) => ((dmg_type(&v, "wither_skull"), o, sk), scaled(8.0, diff)),
        None => ((dmg_type(&v, "magic"), -1, -1), 5.0),
    };
    // The victim's own wither ticks (type `wither`) run in real time on
    // stock (players are not frozen) and may already appear; they are not
    // part of this assertion.
    let wither_t = dmg_type(&v, "wither");
    let skull: Vec<_> = hits(&ev, me)
        .iter()
        .filter(|x| x.1 != wither_t)
        .map(|x| (x.1, x.2, x.3))
        .collect();
    assert_eq!(
        skull,
        vec![want],
        "wither skull DamageEvents (owned {owned}) on {}:\n{}",
        diff.name(),
        quiet(&ev)
    );
    assert_eq!(
        hits(&ev, me).first().map(|x| (x.1, x.2, x.3)),
        Some(want),
        "the skull's DamageEvent comes first:\n{}",
        quiet(&ev)
    );
    let h = health_sequence(&ev)
        .first()
        .copied()
        .expect("SetHealth after the skull hit");
    assert!(
        h <= health_after(20.0, d) && h > 0.0,
        "health {h} after the skull (+ its explosion) on {}: vanilla at most {}",
        diff.name(),
        health_after(20.0, d)
    );
    let up = effect_updates(&ev, me, "wither");
    let want_up = match diff {
        Diff::Easy => None,
        Diff::Normal => Some((1, 200)),
        Diff::Hard => Some((1, 800)),
        Diff::Peaceful => unreachable!(),
    };
    assert_eq!(
        up.first().map(|x| (x.1, x.2)),
        want_up,
        "wither effect (amp, duration) from the skull on {}:\n{}",
        diff.name(),
        quiet(&ev)
    );
    v.assert_healthy();
}

// ---- Iron golem ---------------------------------------------------------------

/// VANILLA: `world/entity/animal/golem/IronGolem.java`: a summoned golem is
///   not player-made; `HurtByTargetGoal` makes it target the player who
///   punched it. `doHurtTarget`: EntityEvent 4, damage
///   `15/2 + nextInt(15)` ∈ {7.5, …, 21.5} as `mob_attack` (scaled: EASY
///   `d/2 + 1` ∈ {4.75, …, 11.75}), then on success
///   `setDeltaMovement(+0.4000000059604645·(1 − kbResistance))` vertically;
///   no extra knockback. The default knockback (0.4 horizontal away from the
///   golem, y min(0.4, −0.0392 + 0.4)) comes first, then the victim's travel
///   step before the motion is sent (`edge_mobcfg_support`).
/// EXPECT: DamageEvent(mob_attack, golem, golem) with the golem's EntityEvent
///   4 in the same tick; health ∈ {15.25, 14.75, …, 8.25} (step 0.5); the
///   first motion after the hit has y = LpVec3((0.3608… + 0.4 − 0.08)·0.98F)
///   and horizontal length 0.4·0.546… (± one LpVec3 quantum each).
/// DETECTS: golem damage outside the vanilla range or unscaled, the missing
///   knock-up, extra horizontal knockback.
/// LIMITS: the damage roll is random, so only the vanilla lattice is
///   asserted. SmolMC: no iron golem (MISSING fixture).
async fn iron_golem(b: &Backend) {
    let v = arena(b, Diff::Easy, &[]).await;
    let me = v.entity();
    let g = summon(b, &v, "iron_golem", B_POS, PLAIN).await;
    b.tick_bulk(10).await;
    let m = v.mark();
    v.send_all(vec![out::attack(g), out::client_tick_end()]);
    b.quiet().await;
    let t = first_hit(b, &v, m, 200, "golem retaliation").await;
    b.tick(3).await;
    let ev = v.events_since(m);
    assert_eq!(
        hits(&ev, me)
            .iter()
            .map(|x| (x.1, x.2, x.3))
            .take(1)
            .collect::<Vec<_>>(),
        vec![(dmg_type(&v, "mob_attack"), g, g)],
        "golem DamageEvent:\n{}",
        quiet(&ev)
    );
    assert!(
        entity_events_at(&ev, g).contains(&(t, 4)),
        "golem EntityEvent 4 in the hit tick {t}: {:?}",
        entity_events_at(&ev, g)
    );
    let hp = health_sequence(&ev)
        .first()
        .copied()
        .expect("SetHealth after the golem hit");
    let lattice: Vec<f32> = (0..15)
        .map(|k| health_after(20.0, scaled(15.0f32 / 2.0 + k as f32, Diff::Easy)))
        .collect();
    assert!(
        lattice.contains(&hp),
        "golem hit left {hp}; vanilla EASY outcomes {lattice:?}"
    );
    let mo = motions_at(&ev, me)
        .into_iter()
        .find(|x| x.0 >= t)
        .map(|x| x.1)
        .unwrap_or_else(|| panic!("no SetEntityMotion after the golem hit:\n{}", quiet(&ev)));
    let full = mob_hit_motion(0.0, 0.0, 0.4000000059604645);
    let want_y = lp_vec3_roundtrip(full)[1];
    let want_h = full[0].abs();
    let q = 2.0 / 32766.0;
    assert!(
        (mo[1] - want_y).abs() <= q,
        "golem knock-up: vanilla y {want_y}, got {mo:?}"
    );
    let got_h = (mo[0] * mo[0] + mo[2] * mo[2]).sqrt();
    assert!(
        (got_h - want_h).abs() <= 2.0 * q,
        "golem horizontal knockback length: vanilla {want_h}, got {got_h} ({mo:?})"
    );
    v.assert_healthy();
}

// ---- Tamed wolf ---------------------------------------------------------------

/// VANILLA: `world/entity/TamableAnimal.java` `readAdditionalSaveData`: an
///   `Owner` makes the wolf tame. `world/entity/ai/goal/target/
///   OwnerHurtByTargetGoal.java`: a tame, standing wolf targets the owner's
///   `getLastHurtByMob()` when `Wolf.wantsToAttack(target, owner)` (players
///   only if `owner.canHarmPlayer(target)`: no teams → true). Wolf
///   ATTACK_DAMAGE 4.0 (`Wolf.createAttributes`), `mob_attack` with cause
///   the wolf → scaled for the struck player: EASY 3.
/// EXPECT: no wolf DamageEvent on the striker during 40 ticks before it
///   punches the owner; after the punch the striker receives
///   DamageEvent(mob_attack, wolf, wolf) and health 17.
/// DETECTS: tamed wolves ignoring attacks on their owner or attacking
///   unprovoked, wolf damage unscaled.
/// LIMITS: SmolMC: an owned wolf summon is MISSING.
async fn wolf_defends_owner(b: &Backend) {
    let owner = arena(b, Diff::Easy, &[]).await;
    let s = b.join("Striker").await;
    b.move_player(&s, "Striker", [2.5, 64.0, 0.5], Some((YAW_NEG_X, 0.0)))
        .await;
    s.send_all(vec![
        out::move_pos_rot([2.5, 64.0, 0.5], YAW_NEG_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    if let Backend::SmolMc(sv) = b {
        sv.fixture_vitals(&s, 20.0, 17, 0.0, 0.0).await;
    }
    b.tick_bulk(2).await;
    assert_health(&s, 20.0, "PRECONDITION: striker at full health");
    let ms = s.mark();
    let w = summon_configured(
        b,
        &owner,
        "wolf",
        [-1.5, 64.0, 0.5],
        &format!(
            "{{PersistenceRequired:1b,Owner:{}}}",
            uuid_nbt(owner.uuid())
        ),
    )
    .await;
    b.tick(40).await;
    assert!(
        hits(&s.events_since(ms), s.entity()).is_empty(),
        "wolf attacked the striker unprovoked:\n{}",
        quiet(&s.events_since(ms))
    );
    let m = s.mark();
    s.send_all(vec![out::attack(owner.entity()), out::client_tick_end()]);
    b.quiet().await;
    let se = s.entity();
    b.until(&s, 300, "wolf bites the striker", move |st| {
        !hits(&st.events[m..], se).is_empty()
    })
    .await;
    b.tick(2).await;
    let ev = s.events_since(m);
    assert_eq!(
        hits(&ev, se)
            .iter()
            .map(|x| (x.1, x.2, x.3))
            .take(1)
            .collect::<Vec<_>>(),
        vec![(dmg_type(&s, "mob_attack"), w, w)],
        "wolf DamageEvent on the striker:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        health_sequence(&ev).first().copied(),
        Some(health_after(20.0, scaled(4.0, Diff::Easy))),
        "wolf bite on EASY"
    );
    s.assert_healthy();
    owner.assert_healthy();
}

// ---- Wither rose ------------------------------------------------------------

/// VANILLA: `world/entity/LivingEntity.java` `die` → `createWitherRose(
///   getKillCredit())`: only when the killer is a `WitherBoss`; with
///   `mob_griefing` (default true) and air at the victim's block that can
///   hold a wither rose (grass below) the block is set to wither_rose, else
///   an ItemEntity(wither_rose) is spawned at the victim.
///   `getKillCredit` = `lastHurtByMob` (no player), set in `hurtServer` by
///   `resolveMobResponsibleForDamage` (the source's causing entity) before
///   `die`. Two kill paths:
///   - skull: `WitherSkull.onHitEntity`, owner present → `witherSkull(this,
///     owner)` 8.0 (non-player target: unscaled) kills a 1-health NoAI
///     chicken; `onHit` then explodes (radius 1) at the skull in the same
///     tick. With griefing that explosion breaks a freshly planted rose
///     before any packet shows it (stock: only the final air BlockUpdate
///     and a block-drop item), so the planted row uses the second path.
///   - `/damage <chicken> 5 minecraft:wither_skull by <wither>`
///     (`server/commands/DamageCommand.java`: `new DamageSource(type,
///     entity)` → direct = cause = the wither), no explosion.
/// EXPECT: the chicken's DamageEvent (wither_skull, owner, skull | owner)
///   and death (EntityEvent 3); owner = wither: BlockUpdate wither_rose at
///   the chicken's block (or, with `mob_griefing false`, exactly one item
///   entity holding wither_rose); owner = zombie: neither.
/// DETECTS: roses from non-wither kills, missing roses, roses ignoring the
///   griefing rule.
/// LIMITS: SmolMC: NBT summons (wither, skull with owner) and console
///   `/damage`, `/gamerule` MISSING.
async fn wither_rose(b: &Backend, owner_kind: &str, griefing: bool, rose: bool, via_skull: bool) {
    let v = arena(b, Diff::Easy, &[]).await;
    if !griefing {
        console(b, "gamerule mob_griefing false", "mob_griefing").await;
    }
    let m = v.mark();
    let o = summon_configured(
        b,
        &v,
        owner_kind,
        [-8.5, 64.0, 8.5],
        &format!("{{NoAI:1b,PersistenceRequired:1b,UUID:{OWNER_UUID}}}"),
    )
    .await;
    let c = summon_configured(
        b,
        &v,
        "chicken",
        [5.5, 64.0, 4.5],
        "{NoAI:1b,PersistenceRequired:1b,Health:1.0f}",
    )
    .await;
    let direct = if via_skull {
        summon_configured(
            b,
            &v,
            "wither_skull",
            [3.5, 64.2, 4.5],
            &format!("{{Motion:[1.0d,0.0d,0.0d],acceleration_power:0.0d,Owner:{OWNER_UUID}}}"),
        )
        .await
    } else {
        console(b, &format!("damage @e[type=minecraft:chicken,limit=1] 5 minecraft:wither_skull by @e[type=minecraft:{owner_kind},limit=1]"), "Applied").await;
        o
    };
    b.until(&v, 20, "chicken killed", move |st| {
        entity_events_at(&st.events[m..], c)
            .iter()
            .any(|e| e.1 == 3)
    })
    .await;
    b.tick(3).await;
    let ev = v.events_since(m);
    assert_eq!(
        hits(&ev, c)
            .iter()
            .map(|x| (x.1, x.2, x.3))
            .collect::<Vec<_>>(),
        vec![(dmg_type(&v, "wither_skull"), o, direct)],
        "wither_skull DamageEvent on the chicken:\n{}",
        quiet(&ev)
    );
    let rose_state = vanilla::state("wither_rose", &[]);
    let planted = ev.iter().filter(|e| matches!(e.pkt, Cb::BlockUpdate { pos, state } if pos == [5, 64, 4] && state == rose_state)).count().min(1);
    // Distinct item entities carrying a wither_rose stack (the item data is
    // re-sent with later updates, so packets are not counted).
    let mut rose_items: Vec<i32> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id, values }
                if values.iter().any(|(k, v)| {
                    *k == 8 && matches!(v, MetaValue::Stack(s) if s.name() == "wither_rose")
                }) =>
            {
                Some(*id)
            }
            _ => None,
        })
        .collect();
    rose_items.sort_unstable();
    rose_items.dedup();
    let dropped = rose_items.len();
    let want = match (rose, griefing) {
        (false, _) => (0, 0),
        (true, true) => (1, 0),
        (true, false) => (0, 1),
    };
    assert_eq!(
        (planted, dropped),
        want,
        "(planted rose block, rose item entities) for owner {owner_kind}, griefing {griefing}:\n{}",
        quiet(&ev)
    );
    v.assert_healthy();
}

dual! {
    /// Wither skeleton EASY: 18, wither 200, 4 wither ticks.
    wither_skeleton_hit_easy / stock_wither_skeleton_hit_easy => wither_skeleton(Diff::Easy);
    /// Wither skeleton NORMAL: 18, wither 200.
    wither_skeleton_hit_normal / stock_wither_skeleton_hit_normal => wither_skeleton(Diff::Normal);
    /// Wither skeleton HARD: 17, wither 200.
    wither_skeleton_hit_hard / stock_wither_skeleton_hit_hard => wither_skeleton(Diff::Hard);
    /// Husk EASY: 0-tick hunger added and removed.
    husk_hunger_easy_zero_ticks / stock_husk_hunger_easy_zero_ticks => husk(Diff::Easy);
    /// Husk NORMAL: 140 ticks.
    husk_hunger_normal_140 / stock_husk_hunger_normal_140 => husk(Diff::Normal);
    /// Husk HARD: 280 ticks.
    husk_hunger_hard_280 / stock_husk_hunger_hard_280 => husk(Diff::Hard);
    /// Drowned trident EASY: 15.
    drowned_trident_easy / stock_drowned_trident_easy => drowned_trident(Diff::Easy);
    /// Drowned trident NORMAL: 12.
    drowned_trident_normal / stock_drowned_trident_normal => drowned_trident(Diff::Normal);
    /// Drowned trident HARD: 8.
    drowned_trident_hard / stock_drowned_trident_hard => drowned_trident(Diff::Hard);
    /// Blaze-owned small fireball: 16.5 then 4 fire ticks.
    blaze_small_fireball_easy / stock_blaze_small_fireball_easy => small_fireball(true);
    /// Owner-less small fireball: unscaled 15 then 4 fire ticks.
    unowned_small_fireball_easy / stock_unowned_small_fireball_easy => small_fireball(false);
    /// Owner-less fangs: magic 6 unscaled.
    unowned_evoker_fangs_easy / stock_unowned_evoker_fangs_easy => fangs(Diff::Easy, false);
    /// Owner-less fangs on HARD: still 6.
    unowned_evoker_fangs_hard / stock_unowned_evoker_fangs_hard => fangs(Diff::Hard, false);
    /// Evoker fangs EASY: 16.
    evoker_fangs_easy / stock_evoker_fangs_easy => fangs(Diff::Easy, true);
    /// Evoker fangs NORMAL: 14.
    evoker_fangs_normal / stock_evoker_fangs_normal => fangs(Diff::Normal, true);
    /// Evoker fangs HARD: 11.
    evoker_fangs_hard / stock_evoker_fangs_hard => fangs(Diff::Hard, true);
    /// Guardian spikes EASY: 18.
    guardian_spikes_easy / stock_guardian_spikes_easy => guardian_spikes(Diff::Easy);
    /// Guardian spikes NORMAL: 18.
    guardian_spikes_normal / stock_guardian_spikes_normal => guardian_spikes(Diff::Normal);
    /// Guardian spikes HARD: 17.
    guardian_spikes_hard / stock_guardian_spikes_hard => guardian_spikes(Diff::Hard);
    /// Guardian beam EASY: 16.
    guardian_beam_easy / stock_guardian_beam_easy => guardian_beam(Diff::Easy);
    /// Guardian beam NORMAL: 14.
    guardian_beam_normal / stock_guardian_beam_normal => guardian_beam(Diff::Normal);
    /// Guardian beam HARD: 11.
    guardian_beam_hard / stock_guardian_beam_hard => guardian_beam(Diff::Hard);
    /// Elder guardian beam EASY: 60 ticks, 15.
    elder_guardian_beam_easy / stock_elder_guardian_beam_easy => elder_guardian_beam(Diff::Easy);
    /// Elder guardian beam NORMAL: 12.
    elder_guardian_beam_normal / stock_elder_guardian_beam_normal => elder_guardian_beam(Diff::Normal);
    /// Elder guardian beam HARD: 8.
    elder_guardian_beam_hard / stock_elder_guardian_beam_hard => elder_guardian_beam(Diff::Hard);
    /// Zombie-owned wither skull on EASY: 5, no wither effect.
    wither_skull_player_easy_no_wither / stock_wither_skull_player_easy_no_wither => wither_skull_on_player(Diff::Easy, true);
    /// Zombie-owned wither skull on NORMAL: 8, wither II for 200 ticks.
    wither_skull_player_normal_wither_200 / stock_wither_skull_player_normal_wither_200 => wither_skull_on_player(Diff::Normal, true);
    /// Zombie-owned wither skull on HARD: 12, wither II for 800 ticks.
    wither_skull_player_hard_wither_800 / stock_wither_skull_player_hard_wither_800 => wither_skull_on_player(Diff::Hard, true);
    /// Owner-less wither skull on NORMAL: magic 5 unscaled, wither II 200.
    unowned_wither_skull_player_normal / stock_unowned_wither_skull_player_normal => wither_skull_on_player(Diff::Normal, false);
    /// Iron golem: damage lattice and knock-up.
    iron_golem_retaliation_damage_and_knockup / stock_iron_golem_retaliation_damage_and_knockup => iron_golem();
    /// Tamed wolf defends its owner.
    tamed_wolf_bites_owners_attacker / stock_tamed_wolf_bites_owners_attacker => wolf_defends_owner();
    /// A wither kill (`/damage … by` the wither) plants a rose.
    wither_kill_plants_wither_rose / stock_wither_kill_plants_wither_rose => wither_rose("wither", true, true, false);
    /// Without mob griefing the rose drops as an item.
    wither_kill_drops_rose_item_without_griefing / stock_wither_kill_drops_rose_item_without_griefing => wither_rose("wither", false, true, true);
    /// A zombie-owned skull kill leaves no rose.
    zombie_owned_skull_kill_no_rose / stock_zombie_owned_skull_kill_no_rose => wither_rose("zombie", true, false, true);
}
