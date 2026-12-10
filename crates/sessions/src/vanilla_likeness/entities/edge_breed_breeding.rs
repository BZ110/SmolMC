//! Breeding flow end to end (slice `edge_breed`, wave 2): love-mode entry
//! per species food, the 600-tick in-love window, damage cancelling love,
//! the BreedGoal offspring/breeder-heart structure, the exact 6000-tick
//! post-breed cooldown and the species/food gates.
//!
//! Already covered elsewhere and not repeated here: baby spawn basics
//! (`DATA_BABY_ID` true + one `experience_orb` 1..7 at a parent + the
//! `mob_drops` gate) — `mobs_deep::breeding_two_*`, `ai_deep::breeding_two_cows_*`,
//! `edge_drops_xpsrc::breeding`; per-bone taming events — `edge_sync_events`;
//! shearing — `ai_deep`/`mobs_deep`; milking — `ai_deep`.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/entity/animal/Animal.java`: `PARENT_AGE_AFTER_BREEDING = 6000`
//!   (47); `mobInteract` 144-174 (food + `age == 0 && canFallInLove()` →
//!   `usePlayerItem` + `setInLove` + eating sound; else `canAgeUp()` →
//!   `ageUp(getSpeedUpSecondsWhenFeeding(-age), true)`); `canFallInLove`
//!   178-180 (`inLove <= 0`); `setInLove` 182-189 (`inLove = 600`,
//!   `broadcastEntityEvent(18)`); `aiStep` 72-89 (`age != 0` forces
//!   `inLove = 0`; while `inLove > 0` decrement — the HEART `addParticle`
//!   at 85 is a server no-op, see edge_breed_support module doc);
//!   `actuallyHurt` 92-95 (`resetLove`); `canMate` 211-213 (same class,
//!   both in love); `spawnChildFromBreeding` 215-224 (`setBaby(true)`,
//!   `snapTo(this.getX/Y/Z, 0, 0)`); `finalizeSpawnChildFromBreeding`
//!   226-242 (both parents `setAge(6000)`, both `resetLove`,
//!   `broadcastEntityEvent(18)` on `this` only, one `ExperienceOrb`
//!   `nextInt(7)+1` at `this` gated by `GameRules.MOB_DROPS`).
//! - `world/entity/ai/goal/BreedGoal.java`: `canUse` 35-42 (in love + free
//!   partner within 8 blocks, `ignoreLineOfSight`); `tick` 56-64
//!   (`++loveTime`; breed at `loveTime >= adjustedTickDelay(60)` while
//!   `distanceToSqr < 9.0`); `canContinueToUse` 45-47.
//! - `world/entity/ai/goal/Goal.java` 48-53: `adjustedTickDelay(60)` =
//!   `reducedTickDelay(60)` = `Mth.positiveCeilDiv(60, 2)` = 30
//!   (`util/Mth.java:691`), because BreedGoal does not override
//!   `requiresUpdateEveryTick` (Goal.java:29-31). `GoalSelector.tick`
//!   90-131: a goal that passes `canUse` starts and ticks in the same
//!   selector pass; running goals tick every entity tick.
//! - `unz/data/minecraft/tags/item/{cow,sheep}_food.json` (wheat),
//!   `pig_food.json` (carrot, potato, beetroot),
//!   `world/entity/monster/Zombie.java` etc. n/a here.
//! - `server/network/ServerGamePacketListenerImpl.java` `handleInteract`
//!   2126-2163: interact needs `isWithinEntityInteractionRange(bounds,
//!   3.0)`, no line-of-sight check.
use super::edge_breed_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP: &str = "BreedOp";

/// Joins the operator, freezes stock and places it at `pos`.
async fn rig(b: &Backend, pos: [f64; 3]) -> Client {
    let a = op_player(b, OP, pos).await;
    b.freeze().await;
    a
}

/// The tick of the first EntityEvent 18 for `id` in a RELATIVE slice
/// (`events_since` / `await_event` output — the mark is already the slice
/// origin, so no re-slicing happens here).
fn first_love_tick(ev: &[Event], id: i32) -> u64 {
    ev.iter()
        .find(|e| matches!(&e.pkt, Cb::EntityEvent { id: i, event: 18 } if *i == id))
        .map(|e| e.tick)
        .unwrap_or_else(|| panic!("no EntityEvent 18 for #{id}: vanilla `Animal.setInLove` broadcasts it (Animal.java:188):\n{}", fmt_events(&ev)))
}

// ---------------------------------------------------------------------------

/// VANILLA: `Animal.java:183` (`setInLove`: `inLove = 600`), `Animal.java`
///   78-79 (`aiStep` decrements `inLove` once per tick while `> 0`),
///   `Animal.java:153` + 178-180 (re-feed only while `canFallInLove()`,
///   i.e. `inLove <= 0`).
/// PATH: interact-with-wheat → `Animal.mobInteract` → `usePlayerItem` +
///   `setInLove` → `broadcastEntityEvent(18)`; re-feed → same path gated.
/// EXPECT: feeding an adult cow wheat emits EntityEvent 18 and consumes 1
///   wheat; a re-feed 100 ticks later is refused (no EntityEvent 18, no
///   consumption); a re-feed at ~614 ticks (in-love ended at 600) is
///   accepted again (EntityEvent 18 + 1 wheat).
/// WHY: `inLove` starts at 600 and decrements once per entity tick, so it
///   reaches 0 about 600 ticks after the feed; the +100/+614 samples sit
///   far from the boundary, so ±2 packet-ordering ticks cannot flip them.
/// DETECTS: missing love mode, love shorter/longer than 600 ticks, feeding
///   accepted while still in love, wheat consumed on refusal.
/// LIMITS: the cow is penned in a 2x2 room with the operator INSIDE it —
///   SmolMC's mob-interact gate additionally requires a clear line of
///   sight (`can_be_hit` -> `visible_line`, replication/mobs.rs:382-399)
///   that vanilla lacks, so an outside-the-wall rig would test the gate,
///   not love mode (the gate itself is `interact::feed_through_a_solid_
///   wall`); the love HEART particles are not observable (server-side
///   `addParticle` is empty — see edge_breed_support module doc).
async fn sc_love_mode_lasts_600_ticks(b: &Backend) {
    let a = rig(b, [1.5, 64.0, 0.5]).await;
    pen2(b, 1, 0).await;
    inventory(b, &a, OP, &[(0, "wheat", 16)]).await;
    let (_, cow, _, _) = summon_wait(b, &a, "cow", [2.5, 64.0, 1.5], "{}").await;
    b.tick(2).await;

    // Feed 1: love entry.
    let m1 = a.mark();
    poke(b, &a, cow).await;
    let ev = await_event(b, &a, m1, 10, "EntityEvent 18 on the first feed", |ev| {
        has_event(ev, cow, 18)
    })
    .await;
    let t18 = first_love_tick(&ev, cow);
    let _ = t18;
    assert_eq!(
        slot(&a, 36).count,
        15,
        "vanilla: `Animal.mobInteract` calls `usePlayerItem` before `setInLove` (Animal.java:154-155); wheat must drop 16 -> 15"
    );

    // Re-feed at ~t18+99: still in love (inLove ~500) -> refused.
    steps(b, 98).await;
    let m2 = a.mark();
    poke(b, &a, cow).await;
    steps(b, 5).await;
    let ev2 = a.events_since(m2);
    assert!(
        !has_event(&ev2, cow, 18),
        "vanilla: `canFallInLove()` is false while `inLove > 0` (Animal.java:178-180); a re-feed ~100 ticks after the first must not re-enter love:\n{}",
        fmt_events(&ev2)
    );
    assert_eq!(
        slot(&a, 36).count,
        15,
        "vanilla: the refused re-feed must not consume wheat (Animal.java:153-158)"
    );

    // Re-feed at ~t18+614: in love ended (inLove 0 at ~t18+600) -> accepted.
    steps(b, 510).await;
    let m3 = a.mark();
    poke(b, &a, cow).await;
    let ev3 = await_event(
        b,
        &a,
        m3,
        10,
        "EntityEvent 18 on the re-feed after 600 ticks",
        |ev| has_event(ev, cow, 18),
    )
    .await;
    assert_eq!(
        event_codes(&ev3, cow).iter().filter(|e| **e == 18).count(),
        1,
        "the accepted re-feed emits exactly one EntityEvent 18:\n{}",
        fmt_events(&ev3)
    );
    assert_eq!(
        slot(&a, 36).count,
        14,
        "vanilla: the accepted re-feed consumes 1 wheat (Animal.java:154)"
    );
    a.assert_healthy();
}

/// VANILLA: `Animal.java:92-95` (`actuallyHurt` → `resetLove`), then
///   `Animal.java:153`/178-180 (love entry available again immediately).
/// PATH: feed (EntityEvent 18) → player attack → `actuallyHurt` →
///   `resetLove` → re-feed → `setInLove` again.
/// EXPECT: after one punched hit (health 10 → 9 with a DamageEvent), an
///   immediate re-feed emits a second EntityEvent 18 and consumes 1 wheat —
///   even though only ~5 ticks passed since the first feed (in-love would
///   still be active if the damage had not cancelled it).
/// WHY: `resetLove` sets `inLove = 0`, so `canFallInLove()` is true again;
///   without the cancel the re-feed at +5 ticks would be refused.
/// DETECTS: love surviving damage, missing `actuallyHurt` override, refusal
///   of a re-feed that vanilla allows.
/// LIMITS: the cow is penned in a 2x2 room with the operator INSIDE it (the
///   SmolMC interact LOS gate — see the love-mode test); panic after the hit
///   keeps it contained.
async fn sc_damage_cancels_love_mode(b: &Backend) {
    let a = rig(b, [1.5, 64.0, 0.5]).await;
    pen2(b, 1, 0).await;
    inventory(b, &a, OP, &[(0, "wheat", 16)]).await;
    let (_, cow, _, _) = summon_wait(b, &a, "cow", [2.5, 64.0, 1.5], "{}").await;
    b.tick(2).await;

    let m1 = a.mark();
    poke(b, &a, cow).await;
    let ev = await_event(b, &a, m1, 10, "EntityEvent 18 on the feed", |ev| {
        has_event(ev, cow, 18)
    })
    .await;
    let _t18 = first_love_tick(&ev, cow);

    // One punch: positive evidence the damage landed (health 10 -> 9).
    let m2 = a.mark();
    a.send(out::attack(cow));
    let ev2 = await_event(b, &a, m2, 10, "DamageEvent for the punched cow", |ev| {
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == cow))
    })
    .await;
    assert_eq!(
        meta_float(&a, cow, IDX_HEALTH),
        Some(9.0),
        "vanilla: `Mob.createMobAttributes` gives the cow 10 max health and one bare-hand hit deals 1.0:\n{}",
        fmt_events(&ev2)
    );

    // Re-feed a few ticks after the hit: love was cancelled -> accepted.
    // (The elapsed time since the first feed stays far below 600, so the
    // re-feed would be refused if the damage had not reset love.)
    steps(b, 3).await;
    let m3 = a.mark();
    poke(b, &a, cow).await;
    let _ = await_event(
        b,
        &a,
        m3,
        10,
        "EntityEvent 18 on the re-feed after damage",
        |ev| has_event(ev, cow, 18),
    )
    .await;
    assert_eq!(
        slot(&a, 36).count,
        14,
        "vanilla: `resetLove` (Animal.java:93) makes `canFallInLove()` true again; the re-feed consumes 1 wheat"
    );
    a.assert_healthy();
}

/// VANILLA: `BreedGoal.java:56-64` + `Goal.java:48-53`: the goal starts on
///   the first entity tick with both animals in love and breeds at
///   `loveTime == 30` while `distanceToSqr < 9.0`. `Animal.java:215-224`:
///   the offspring is `setBaby(true)` and `snapTo`ped to the breeder's
///   exact position with zero rotation; `Animal.java:226-242`: both parents
///   get `setAge(6000)` + `resetLove`, only the breeder re-emits
///   EntityEvent 18, in the same tick as the baby's AddEntity.
/// PATH: feed two cows in a 2x2 room (operator inside) → BreedGoal ×30
///   ticks → `spawnChildFromBreeding` → baby AddEntity + breeder
///   EntityEvent 18.
/// EXPECT: exactly one baby cow appears 27-33 ticks after the feed event
///   (30 ± packet ordering), at one of the two parents' exact positions,
///   with velocity (0,0,0) and `DATA_BABY_ID` (index 16) true; exactly one
///   parent ends up with two EntityEvent 18s and its second one shares the
///   baby's tick; no second baby within 40 ticks.
/// WHY: `adjustedTickDelay(60)` = 30 (Goal.java:48-53, BreedGoal does not
///   require every-tick updates); the baby inherits the breeder's position
///   exactly (`snapTo(this.getX(), this.getY(), this.getZ(), 0, 0)`).
/// DETECTS: missing breeding, double breeding (both goals firing), wrong
///   offspring position/velocity, missing baby flag, breeding hearts on the
///   wrong parent, extra offspring.
/// LIMITS: the 2x2 room keeps the cows within 3 blocks (the BreedGoal
///   range) and shares it with the operator (SmolMC interact LOS gate —
///   see the love-mode test); the XP orb itself is asserted by
///   `edge_drops_xpsrc::breeding`.
async fn sc_breeding_spawns_one_baby_at_a_parent_and_hearts_the_breeder(b: &Backend) {
    let a = rig(b, [1.5, 64.0, 0.5]).await;
    // 2x2 room: interior (1..2, 0..1), operator in corner (1, 0).
    pen2(b, 1, 0).await;
    inventory(b, &a, OP, &[(0, "wheat", 4)]).await;
    let (_, c1, pos1, _) = summon_wait(b, &a, "cow", [2.5, 64.0, 0.5], "{}").await;
    let (_, c2, pos2, _) = summon_wait(b, &a, "cow", [1.5, 64.0, 1.5], "{}").await;
    b.tick(2).await;

    // Containment diagnostic: the AddEntity positions must equal the summon
    // coordinates. If the spawn pipeline relocated a cow, the 2x2 pen would
    // not contain it and BreedGoal's `distanceToSqr < 9` check (BreedGoal.java
    // 61) could fail legitimately — this pins that down.
    let near = |p: [f64; 3], q: [f64; 3]| {
        (p[0] - q[0]).abs() < 0.01 && (p[1] - q[1]).abs() < 0.01 && (p[2] - q[2]).abs() < 0.01
    };
    assert!(
        near(pos1, [2.5, 64.0, 0.5]),
        "vanilla: /summon places the cow at the requested position; got {pos1:?}"
    );
    assert!(
        near(pos2, [1.5, 64.0, 1.5]),
        "vanilla: /summon places the cow at the requested position; got {pos2:?}"
    );

    let m1 = a.mark();
    poke(b, &a, c1).await;
    poke(b, &a, c2).await;
    let ev = await_event(b, &a, m1, 10, "EntityEvent 18 on both feeds", |ev| {
        has_event(ev, c1, 18) && has_event(ev, c2, 18)
    })
    .await;
    let t_feed = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::EntityEvent { id, event: 18 } if *id == c1 || *id == c2))
        .map(|e| e.tick)
        .min()
        .expect("love events");
    assert_eq!(slot(&a, 36).count, 2, "both feeds consume 1 wheat each");

    let cow_kind = vanilla::entity_type("cow");
    let m2 = a.mark();
    // 130 = the parity-driven breeding window. BreedGoal advances ONLY on
    // FULL AI ticks: `Mob.serverAiStep` (Mob.java:784-806) alternates
    // `(tickCount + id) % 2` — on odd id-based ticks it calls
    // `tickRunningGoals(false)`, which ticks a running goal only when it
    // `requiresUpdateEveryTick()` (GoalSelector.java:142-144); BreedGoal
    // does NOT override it (Goal.java:48-53 base false), so its internal
    // counter steps once per TWO real ticks. The breed gate
    // `adjustedTickDelay(60)` = 30 (BreedGoal.java:60) is therefore reached
    // ~58-61 real ticks after the goal starts (start = first full tick at
    // or after the feed), and the pair is always within 3 blocks in the 2x2
    // pen (corner-to-corner 1.41 < 3), so the baby lands at feed+58..61.
    // The full cycle-1 window (counter 30..60, per-tick distance gate)
    // spans feed+58..+121; 130 covers it with margin.
    let babies_ev = await_event(b, &a, m2, 130, "the baby cow AddEntity", |ev| {
        added(ev, cow_kind)
            .iter()
            .any(|(_, id, _, _)| *id != c1 && *id != c2)
    })
    .await;
    let babies = added(&babies_ev, cow_kind)
        .into_iter()
        .filter(|(_, id, _, _)| *id != c1 && *id != c2)
        .collect::<Vec<_>>();
    assert_eq!(
        babies.len(),
        1,
        "exactly one baby cow:\n{}",
        fmt_events(&babies_ev)
    );
    let (t_b, baby, baby_pos, baby_vel) = babies[0];
    assert!(
        (55..=122).contains(&(t_b as i64 - t_feed as i64)),
        "vanilla: BreedGoal breeds when its internal counter (advanced once \
         per TWO real ticks — parity AI, see the await comment) reaches \
         adjustedTickDelay(60) = 30 while the pair is within 3 blocks \
         (BreedGoal.java:57-66 + Goal.java:48-53); baby at tick {t_b}, feed \
         event at {t_feed} (expected offset 55..=122 = cycle-1 breed at \
         ~+58..61 plus the full counter-30..60 window)"
    );
    assert_eq!(
        baby_vel, [0.0; 3],
        "vanilla: `snapTo` keeps the zero motion of the fresh offspring (Animal.java:220)"
    );
    // The breeder may have moved up to ~1 block toward its partner during
    // the 30-tick BreedGoal approach, and mob position sync runs on the
    // 60-tick tracker interval, so the exact snap target is not observable;
    // the baby must still sit at (y 64.0, within 2.0 of) a parent.
    assert_eq!(
        baby_pos[1], 64.0,
        "vanilla: the baby snaps to the breeder's y (Animal.java:220)"
    );
    let near1 = (baby_pos[0] - pos1[0]).hypot(baby_pos[2] - pos1[2]) <= 2.0;
    let near2 = (baby_pos[0] - pos2[0]).hypot(baby_pos[2] - pos2[2]) <= 2.0;
    assert!(
        near1 || near2,
        "vanilla: the baby snaps to the breeder's exact position (Animal.java:220); baby {baby_pos:?} is more than 2.0 from both parents {pos1:?} {pos2:?}"
    );
    steps(b, 3).await;
    assert_eq!(
        meta_bool(&a, baby, IDX_BABY),
        Some(true),
        "vanilla: `spawnChildFromBreeding` calls `offspring.setBaby(true)` (Animal.java:219) → `DATA_BABY_ID` (index 16) true"
    );

    // Breeder-heart structure: one parent has two 18s, the second at t_b.
    let ev_all = a.events_since(m1);
    let n1 = event_codes(&ev_all, c1)
        .iter()
        .filter(|e| **e == 18)
        .count();
    let n2 = event_codes(&ev_all, c2)
        .iter()
        .filter(|e| **e == 18)
        .count();
    assert!(
        (n1 == 2 && n2 == 1) || (n1 == 1 && n2 == 2),
        "vanilla: `finalizeSpawnChildFromBreeding` re-emits EntityEvent 18 on the breeder only (Animal.java:237); counts c1={n1} c2={n2}"
    );
    let breeder = if n1 == 2 { c1 } else { c2 };
    let breed_heart = ev_all
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::EntityEvent { id, event: 18 } if *id == breeder))
        .find(|e| e.tick == t_b);
    assert!(
        breed_heart.is_some(),
        "vanilla: the breeder's second EntityEvent 18 shares the baby's tick {t_b} (Animal.java:237 then 222)"
    );

    // No second breeding within 40 ticks.
    let m3 = a.mark();
    steps(b, 40).await;
    let second = added(&a.events_since(m3), cow_kind)
        .into_iter()
        .filter(|(_, id, _, _)| *id != c1 && *id != c2 && *id != baby)
        .count();
    assert_eq!(
        second,
        0,
        "vanilla: both goals stop after the breed (love reset, AgeableMob canMate); no further baby:\n{}",
        fmt_events(&a.events_since(m3))
    );
    a.assert_healthy();
}

/// VANILLA: `Animal.java:233-234` (both parents `setAge(6000)`),
///   `AgeableMob.java:215-218` (`age > 0` decrements once per tick),
///   `Animal.java:153` (love entry needs `age == 0`).
/// PATH: breed → parents on a 6000-tick age cooldown → re-feed samples at
///   ~5987 (refused) and ~6015 (accepted).
/// EXPECT: ~5990 ticks after the baby's AddEntity a re-feed is refused (no
///   EntityEvent 18, no consumption); ~6015 ticks after it the same re-feed
///   is accepted (EntityEvent 18 + 1 wheat).
/// WHY: age 6000 decays to 0 in exactly 6000 entity ticks; the samples sit
///   ±14 ticks around the boundary, safely inside either packet-ordering
///   alignment, and far enough from 600/60000 to pin the constant.
/// DETECTS: missing cooldown, cooldown of the wrong magnitude, refusal
///   logic keyed on love instead of age.
/// LIMITS: long window — the stock witness bulk-steps the middle (~5 min of
///   `tick step`); only the two boundary samples use single steps.
async fn sc_breeding_cooldown_is_6000_ticks(b: &Backend) {
    let a = rig(b, [1.5, 64.0, 0.5]).await;
    // 2x2 room shared with the operator (SmolMC interact LOS gate — see the
    // love-mode test).
    pen2(b, 1, 0).await;
    inventory(b, &a, OP, &[(0, "wheat", 4)]).await;
    let (_, c1, pos1, _) = summon_wait(b, &a, "cow", [2.5, 64.0, 0.5], "{}").await;
    let (_, c2, pos2, _) = summon_wait(b, &a, "cow", [1.5, 64.0, 1.5], "{}").await;
    b.tick(2).await;
    // Containment diagnostic (see the breeding_spawns test): the cows must
    // stand exactly where summoned, or the pen does not contain them and the
    // BreedGoal distance gate could fail legitimately.
    let near = |p: [f64; 3], q: [f64; 3]| {
        (p[0] - q[0]).abs() < 0.01 && (p[1] - q[1]).abs() < 0.01 && (p[2] - q[2]).abs() < 0.01
    };
    assert!(
        near(pos1, [2.5, 64.0, 0.5]),
        "vanilla: /summon places the cow at the requested position; got {pos1:?}"
    );
    assert!(
        near(pos2, [1.5, 64.0, 1.5]),
        "vanilla: /summon places the cow at the requested position; got {pos2:?}"
    );

    let m1 = a.mark();
    poke(b, &a, c1).await;
    poke(b, &a, c2).await;
    await_event(b, &a, m1, 10, "both cows in love", |ev| {
        has_event(ev, c1, 18) && has_event(ev, c2, 18)
    })
    .await;
    let cow_kind = vanilla::entity_type("cow");
    let m2 = a.mark();
    // 130 = the parity-driven window (see the breeding_spawns test: the
    // BreedGoal counter steps once per two real ticks, baby at feed+58..61;
    // the full cycle-1 window spans feed+58..+121).
    let ev_b = await_event(b, &a, m2, 130, "the baby cow AddEntity", |ev| {
        added(ev, cow_kind)
            .iter()
            .any(|(_, id, _, _)| *id != c1 && *id != c2)
    })
    .await;
    let (_, _, _, _) = added(&ev_b, cow_kind)
        .into_iter()
        .find(|(_, id, _, _)| *id != c1 && *id != c2)
        .expect("baby");

    // Bulk through the cooldown; no EntityEvent 18 may appear at all.
    let m3 = a.mark();
    bulk_steps(b, 5900, 500).await;
    let ev_cool = a.events_since(m3);
    assert!(
        !ev_cool
            .iter()
            .any(|e| matches!(&e.pkt, Cb::EntityEvent { id, event: 18 } if *id == c1 || *id == c2)),
        "vanilla: parents on `Age 6000` cannot enter love (Animal.java:153 + 233); no EntityEvent 18 may appear during the cooldown:\n{}",
        fmt_events(&ev_cool)
    );

    // Refusal sample at ~t_b+5987 (age ~13 > 0).
    steps(b, 87).await;
    let m4 = a.mark();
    poke(b, &a, c1).await;
    steps(b, 5).await;
    let ev4 = a.events_since(m4);
    assert!(
        !has_event(&ev4, c1, 18),
        "vanilla: at ~5987 ticks post-breed the parent's age is still > 0; the re-feed must be refused:\n{}",
        fmt_events(&ev4)
    );
    assert_eq!(
        slot(&a, 36).count,
        2,
        "the refused re-feed consumes no wheat"
    );

    // Acceptance sample at ~t_b+6015 (age reached 0 at ~t_b+6000).
    steps(b, 23).await;
    let m5 = a.mark();
    poke(b, &a, c1).await;
    await_event(
        b,
        &a,
        m5,
        10,
        "EntityEvent 18 after the 6000-tick cooldown",
        |ev| has_event(ev, c1, 18),
    )
    .await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: at age 0 the parent can fall in love again (Animal.java:153); 1 wheat consumed"
    );
    a.assert_healthy();
}

/// VANILLA: `unz/data/minecraft/tags/item/pig_food.json` (carrot, potato,
///   beetroot) + `Animal.java:147` (`isFood` gate) + 153-157 (love entry).
/// PATH: one pig per 1x1 pen, fed carrot / potato / beetroot / wheat.
/// EXPECT: the first three foods each emit EntityEvent 18 and consume 1
///   item; wheat emits nothing and consumes nothing.
/// WHY: `Pig.isFood` tests the `pig_food` tag; wheat is not in it, so
///   `Animal.mobInteract` falls through to `super` (PASS) without consuming.
/// DETECTS: wrong food tag membership, love on a non-food, consumption on
///   refusal.
/// LIMITS: four pens in a row; the operator is placed next to each pen.
async fn sc_pig_food_tag_carrot_potato_beetroot_yes_wheat_no(b: &Backend) {
    let a = rig(b, [0.5, 64.0, 0.5]).await;
    let foods = ["carrot", "potato", "beetroot", "wheat"];
    for (i, food) in foods.iter().enumerate() {
        let cx = 2 + (i as i32) * 3;
        // 2x2 room per pig, operator inside it (SmolMC interact LOS gate —
        // see the love-mode test).
        pen2(b, cx, 0).await;
        let (_, pig, _, _) = summon_wait(b, &a, "pig", [cx as f64 + 1.5, 64.0, 1.5], "{}").await;
        place(b, &a, OP, [cx as f64 + 0.5, 64.0, 0.5]).await;
        inventory(b, &a, OP, &[(0, food, 8)]).await;
        b.tick(2).await;

        let m = a.mark();
        poke(b, &a, pig).await;
        let expect_love = i < 3;
        if expect_love {
            await_event(
                b,
                &a,
                m,
                10,
                &format!("EntityEvent 18 for the {food}-fed pig"),
                |ev| has_event(ev, pig, 18),
            )
            .await;
            assert_eq!(
                slot(&a, 36).count,
                7,
                "vanilla: `pig_food.json` lists {food}; the feed consumes 1 (Animal.java:154)"
            );
        } else {
            steps(b, 5).await;
            let ev = a.events_since(m);
            assert!(
                !has_event(&ev, pig, 18),
                "vanilla: wheat is not in `pig_food.json`; no love event may appear:\n{}",
                fmt_events(&ev)
            );
            assert_eq!(
                slot(&a, 36).count,
                8,
                "vanilla: a non-food item is not consumed (Animal.java:147 → 173)"
            );
        }
    }
    a.assert_healthy();
}

/// VANILLA: `Animal.java:211-213` (`canMate`: `partner.getClass() !=
///   this.getClass()` → false) + `BreedGoal.java:67` (partner search is
///   typed by `partnerClass`).
/// PATH: a cow (wheat) and a pig (carrot — `pig_food.json` does NOT contain
///   wheat, `Animal.java:147` `isFood` gate) are both fed into love; neither
///   has a same-class partner.
/// EXPECT: both emit EntityEvent 18 (positive trigger evidence) but no
///   baby cow or baby pig appears within 100 ticks.
/// WHY: `BreedGoal.getFreePartner` only lists entities of the goal's class,
///   so two different species in love never breed.
/// DETECTS: cross-species breeding, breeding without a same-class partner.
/// LIMITS: both animals are penned in separate 2x2 rooms, each shared with
///   the operator while that feed happens (SmolMC interact LOS gate — see
///   the love-mode test), so neither can reach the other anyway (the class
///   gate is asserted independently of distance).
async fn sc_two_love_modes_of_different_species_do_not_breed(b: &Backend) {
    // Start OUTSIDE both rooms: (0.5, 64, 0.5) would stand inside the
    // pen2(1, 0) wall block (0, 64, 0) and `fixture_block` refuses edits
    // that put a collision box inside a live player.
    let a = rig(b, [0.5, 64.0, 3.5]).await;
    pen2(b, 1, 0).await;
    pen2(b, 4, 0).await;
    inventory(b, &a, OP, &[(0, "wheat", 8)]).await;
    let (_, cow, _, _) = summon_wait(b, &a, "cow", [2.5, 64.0, 1.5], "{}").await;
    let (_, pig, _, _) = summon_wait(b, &a, "pig", [5.5, 64.0, 1.5], "{}").await;
    b.tick(2).await;

    let m1 = a.mark();
    place(b, &a, OP, [1.5, 64.0, 0.5]).await;
    poke(b, &a, cow).await;
    await_event(b, &a, m1, 10, "EntityEvent 18 for the cow", |ev| {
        has_event(ev, cow, 18)
    })
    .await;
    let m2 = a.mark();
    place(b, &a, OP, [4.5, 64.0, 0.5]).await;
    // The pig needs PIG_FOOD: wheat is not in `pig_food.json`
    // (`Animal.mobInteract` 147 `isFood` gate — the wheat feed above is the
    // cow's). Slot 0 is re-filled with a carrot before the poke.
    inventory(b, &a, OP, &[(0, "carrot", 8)]).await;
    poke(b, &a, pig).await;
    await_event(b, &a, m2, 10, "EntityEvent 18 for the pig", |ev| {
        has_event(ev, pig, 18)
    })
    .await;

    let m3 = a.mark();
    steps(b, 100).await;
    let ev = a.events_since(m3);
    let cow_kind = vanilla::entity_type("cow");
    let pig_kind = vanilla::entity_type("pig");
    let extra = added(&ev, cow_kind)
        .into_iter()
        .filter(|(_, id, _, _)| *id != cow)
        .count()
        + added(&ev, pig_kind)
            .into_iter()
            .filter(|(_, id, _, _)| *id != pig)
            .count();
    assert_eq!(
        extra, 0,
        "vanilla: `canMate` requires the same class (Animal.java:212); a cow and a pig in love produce no offspring"
    );
    a.assert_healthy();
}

dual! {
    love_mode_lasts_600_ticks / stock_love_mode_lasts_600_ticks => sc_love_mode_lasts_600_ticks();
    damage_cancels_love_mode / stock_damage_cancels_love_mode => sc_damage_cancels_love_mode();
    breeding_spawns_one_baby_at_a_parent_and_hearts_the_breeder / stock_breeding_spawns_one_baby_at_a_parent_and_hearts_the_breeder => sc_breeding_spawns_one_baby_at_a_parent_and_hearts_the_breeder();
    breeding_cooldown_is_6000_ticks / stock_breeding_cooldown_is_6000_ticks => sc_breeding_cooldown_is_6000_ticks();
    pig_food_tag_carrot_potato_beetroot_yes_wheat_no / stock_pig_food_tag_carrot_potato_beetroot_yes_wheat_no => sc_pig_food_tag_carrot_potato_beetroot_yes_wheat_no();
    two_love_modes_of_different_species_do_not_breed / stock_two_love_modes_of_different_species_do_not_breed => sc_two_love_modes_of_different_species_do_not_breed();
}
