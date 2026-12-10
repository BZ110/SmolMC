//! Growth and age-lock end to end (slice `edge_breed`, wave 2): the exact
//! per-feed acceleration formula of `AgeableMob.ageUp`, the sub-200-tick
//! no-acceleration branch, the forced-age particle timer (no reset on a
//! second feed), the `AgeLocked` growth halt and the golden-dandelion lock
//! window (40-tick particle cooldown) with its USE/UNUSE sounds and
//! PAUSE/RESET particle bursts.
//!
//! Already covered elsewhere and not repeated here: natural growth 24000
//! ticks and the 10 HAPPY_VILLAGER particles of a single feed on a -24000
//! calf (`lifecycle_deep::baby_cow_grows_to_adult_after_24000_ticks`,
//! `lifecycle_deep::feeding_baby_cow_wheat_emits_10_happy_villager_particles_
//! and_accelerates_growth`), the age-lock toggle and its 20 PAUSE particles
//! (`lifecycle_deep::golden_dandelion_on_baby_cow_locks_age_and_emits_20_pause_
//! particles`), the Age/-AgeLocked/IsBaby summon tags (`edge_spawn_nbt`).
//! These scenarios use smaller ages so the growth boundary is reachable in
//! a bounded window on BOTH backends (the -24000 cases cost ~21600-24000
//! virtual ticks and stay SmolMC-only in `lifecycle_deep`).
//!
//! Timing anchors: every scenario anchors on `t0`, the calf's AddEntity
//! tick (exact). The first interaction after `summon_calf` (which steps 2
//! ticks) is processed at `t0+2` or `t0+3` (packet phase vs entity-tick
//! order), so windows carry that ±1 plus the ±1 sendChanges convention
//! (lifecycle_deep uses ±2 around the same ambiguity).
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`):
//! - `world/entity/AgeableMob.java`: `ageUp` 116-139 (`age += seconds*20`,
//!   clamp `> 0` to 0, `delta` into `forcedAge` when forced, `forcedAgeTimer
//!   = 40` only when the timer is 0); `getSpeedUpSecondsWhenFeeding`
//!   277-279 (`(int)((float)(ticksUntilAdult / 20) * 0.1F)`, integer
//!   division first); `aiStep` 196-223 (`canAgeUp()` → `++age` per tick;
//!   HAPPY_VILLAGER while `forcedAgeTimer % 4 == 0` then decrement);
//!   `canAgeUp` 225-227 (`isBaby() && !isAgeLocked()`); `setAge` 145-154
//!   (DATA_BABY_ID flips only on a sign change); `readAdditionalSaveData`
//!   176-184 (`Age`, `ForcedAge`, `AgeLocked` tags);
//!   `canUseGoldenDandelion` 79-81 (GOLDEN_DANDELION + isBaby +
//!   `ageLockParticleTimer == 0` + not `#minecraft:cannot_be_age_locked`);
//!   `setAgeLockedData` 83-87 (toggle AGE_LOCKED, reset age to -24000,
//!   `ageLockParticleTimer = 40`); `setAgeLocked` static 89-99 (consume 1,
//!   persistence when locking, GOLDEN_DANDELION_USE/UNUSE sound at
//!   SoundSource.PLAYERS, volume 1.0, pitch 1.0);
//!   `makeAgeLockedParticle` 229-243 (PAUSE_MOB_GROWTH when locked,
//!   RESET_MOB_GROWTH when unlocked, at `% 2 == 0`, one per burst, timer
//!   40 → 20 particles).
//! - `unz/data/minecraft/tags/entity_type/cannot_be_age_locked.json`
//!   (zombie_horse, skeleton_horse, villager — a cow qualifies).
//! - `sounds/SoundEvents.java:753-754` (`item.golden_dandelion.use` /
//!   `.unuse`), `sounds/SoundSource.java:5` (PLAYERS ordinal 7).
use super::edge_breed_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};

const OP: &str = "GrowOp";

async fn rig(b: &Backend) -> Client {
    // Inside the 2x2 pen (see pen2): SmolMC's mob-interact gate requires a
    // clear line of sight that vanilla lacks.
    let a = op_player(b, OP, [1.5, 64.0, 0.5]).await;
    b.freeze().await;
    a
}

/// Summons a calf with an explicit `Age` (and optional `AgeLocked`) and
/// asserts the baby flag reached the wire, so a later "still baby" reading
/// cannot be vacuous. Returns (id, AddEntity tick t0); the server is then
/// at ~t0+2.
async fn summon_calf(b: &Backend, a: &Client, pos: [f64; 3], nbt: &str) -> (i32, u64) {
    let (t0, id, _, _) = summon_wait(b, a, "cow", pos, nbt).await;
    b.tick(2).await;
    assert_eq!(
        meta_bool(a, id, IDX_BABY),
        Some(true),
        "PRECONDITION: vanilla `/summon cow {{Age:...}}` loads Age via \
         `AgeableMob.readAdditionalSaveData` (AgeableMob.java:179) and \
         `setAge` flips DATA_BABY_ID (index 16) true (AgeableMob.java:149-151); \
         a summon that ignores the Age tag cannot run this growth scenario \
         (recorded defect class ENT-edge_phys-01/LXM-05)"
    );
    (id, t0)
}

// ---------------------------------------------------------------------------

/// VANILLA: `AgeableMob.java:277-279` + 116-139 + 196-214: feeding wheat
///   calls `ageUp(getSpeedUpSecondsWhenFeeding(-age), true)` where
///   `getSpeedUpSecondsWhenFeeding = (int)((float)(ticks / 20) * 0.1F)`
///   (integer division first) → seconds × 20 ticks. The calf is summoned at
///   Age **-408**, NOT -400: the feed lands 1-6 ticks after the AddEntity,
///   and `-age / 20` must stay in the 20-seconds bucket — at age -398/-399
///   the integer division yields 19 → +20, not +40. With -408 the feed-tick
///   drift cancels: the acceleration is exactly +40 for any feed tick in
///   t0+1..t0+6, and the flip lands at t0+367 (AgeableMob.java:206-209
///   increments once per tick from the feed tick; 149-151 flips
///   DATA_BABY_ID at the 0 crossing).
/// PATH: `/summon cow {Age:-408}` → feed wheat → wait for the index-16 flip.
/// EXPECT: exactly 1 wheat consumed, no EntityEvent 18 on the calf (babies
///   take the `canAgeUp` branch, Animal.java:161-166), no flip at ~t0+355
///   (age ~-12) and the flip at t0+365..370 — 40 ticks EARLIER than the
///   unfed boundary (t0+407), which is the acceleration proof.
/// WHY: `-age/20 = 20` → `(int)(20 * 0.1F)` = 2 seconds = +40 ticks. The
///   window excludes the unfed boundary (407) and the sub-200
///   no-acceleration behaviour; the truncation proof lives in the -180 case
///   below.
/// DETECTS: missing feeding acceleration, wrong formula (fixed vs 10%),
///   integer-division bucket errors, love mode on a baby, wheat not consumed.
/// LIMITS: the calf is penned; ±1 packet-ordering + ±1 sendChanges on the
///   flip tick (see the module timing note); the feed-tick drift (1-6) is
///   absorbed by the Age choice above.
async fn sc_feeding_a_calf_with_400_ticks_left_advances_exactly_40(b: &Backend) {
    let a = rig(b).await;
    pen2(b, 1, 0).await;
    inventory(b, &a, OP, &[(0, "wheat", 8)]).await;
    let (calf, t0) = summon_calf(b, &a, [2.5, 64.0, 1.5], "{Age:-408}").await;

    let m1 = a.mark();
    poke(b, &a, calf).await;
    steps(b, 4).await;
    assert_eq!(
        slot(&a, 36).count,
        7,
        "vanilla: `Animal.mobInteract` consumes the food via `usePlayerItem` (Animal.java:162)"
    );
    assert!(
        !has_event(&a.events_since(m1), calf, 18),
        "vanilla: a baby takes the `canAgeUp` growth branch, never `setInLove` (Animal.java:147-166)"
    );

    // Still baby well before the flip (t0+367): at ~t0+355 the accelerated
    // calf sits at age ~-12 whatever the feed-tick drift (it cancels).
    steps(b, 351).await; // ~t0+355
    assert_eq!(
        meta_bool(&a, calf, IDX_BABY),
        Some(true),
        "vanilla: at ~t0+355 the accelerated calf is at age ~-12, still baby \
         (AgeableMob.java:206-209 increments once per tick from -368+d)"
    );

    let m2 = a.mark();
    // 25 = the 367-tick flip minus the ~355 mid-check plus ±1 sendChanges
    // and packet-ordering slack; the unfed boundary (407) stays outside.
    let flip_ev = await_event(b, &a, m2, 25, "the DATA_BABY_ID flip to false", |_ev| {
        meta_bool(&a, calf, IDX_BABY) == Some(false)
    })
    .await;
    let t_flip = flip_ev
        .iter()
        .rev()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id, values }
                if *id == calf
                    && values
                        .iter()
                        .any(|(k, v)| *k == IDX_BABY && matches!(v, MetaValue::Bool(false))) =>
            {
                Some(e.tick)
            }
            _ => None,
        })
        .expect("the flip EntityData packet");
    assert!(
        (365..=370).contains(&(t_flip as i64 - t0 as i64)),
        "vanilla: the feed added exactly 40 ticks (AgeableMob.java:277-279: \
         -(-408+d)/20 = 20 for any feed tick t0+d, d <= 6 -> (int)(20*0.1F)=2s), \
         so the flip lands at t0+367 ±1 (feed at t0+1..6, ±1 sendChanges); \
         observed t_flip-t0 = {}",
        t_flip as i64 - t0 as i64
    );
    a.assert_healthy();
}

/// VANILLA: `AgeableMob.java:277-279`: with 180 (then ~170) ticks left,
///   `(int)((float)(180/20) * 0.1F) = (int)0.9F = 0` — a feed below 200
///   remaining ticks accelerates nothing (AgeableMob.java:116-127: `age +=
///   0*20`), and `aiStep` 201-207 only resets `forcedAgeTimer` when it is
///   already 0, so a second feed 10 ticks later adds no particle burst.
/// PATH: `/summon cow {Age:-180}` → feed → feed again +10 → watch the
///   HAPPY_VILLAGER total and the growth flip.
/// EXPECT: 2 wheat consumed; exactly 10 `happy_villager` particles in
///   [t0, t0+50] despite the two feeds (a timer-reset bug would give 13+);
///   no flip at t0+170 and the flip at t0+180..187 (the unfed boundary —
///   a round-instead-of-truncate formula (+20) would flip at ~160 and be
///   caught by the t0+170 sample).
/// WHY: timer 40 emits at 40,36,...,4 → 10 particles over the next 37
///   entity ticks; the second feed finds timer ~31 ≠ 0 and does not reset.
/// DETECTS: feeding acceleration below the 200-tick floor, round-vs-
///   truncate, particle-timer reset on repeat feeds.
/// LIMITS: penned calf; same ±1/±1 timing conventions as the case above.
async fn sc_feeding_below_200_ticks_left_adds_nothing_and_the_timer_does_not_reset(b: &Backend) {
    let a = rig(b).await;
    pen2(b, 1, 0).await;
    inventory(b, &a, OP, &[(0, "wheat", 8)]).await;
    let (calf, t0) = summon_calf(b, &a, [2.5, 64.0, 1.5], "{Age:-180}").await;

    let m1 = a.mark();
    poke(b, &a, calf).await;
    steps(b, 4).await;
    assert_eq!(slot(&a, 36).count, 7, "feed 1 consumes 1 wheat");
    steps(b, 5).await; // ~t0+11
    poke(b, &a, calf).await; // feed 2 inside the 40-tick timer window
    steps(b, 4).await;
    assert_eq!(slot(&a, 36).count, 6, "feed 2 consumes 1 wheat too");

    // Wait past both possible bursts: feed 1's timer emits until ~t0+42;
    // a reset-on-feed-2 bug would emit until ~t0+52.
    steps(b, 40).await; // ~t0+55
    let happy = count_particles(&a.events_since(m1), "happy_villager");
    assert_eq!(
        happy,
        10,
        "vanilla: `forcedAgeTimer` is only (re)set at 0 (AgeableMob.java:130-132); \
         feed 1's timer 40 emits at 40,36,...,4 → exactly 10 HAPPY_VILLAGER \
         particles; a reset on feed 2 would emit 13+; got {happy} in [t0, t0+55]:\n{}",
        fmt_events(&a.events_since(m1))
    );

    steps(b, 115).await; // ~t0+170
    assert_eq!(
        meta_bool(&a, calf, IDX_BABY),
        Some(true),
        "vanilla: both feeds added 0 ticks ((int)((float)(180/20)*0.1F) = 0, \
         AgeableMob.java:277-279), so at ~t0+170 the calf is at age ~-10, \
         still baby; a +20 (rounded) misfeed would have flipped at ~160"
    );
    let m2 = a.mark();
    let _ = await_event(b, &a, m2, 20, "the DATA_BABY_ID flip to false", |_ev| {
        meta_bool(&a, calf, IDX_BABY) == Some(false)
    })
    .await;
    let t_flip = a
        .events_since(m2)
        .iter()
        .rev()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id, values }
                if *id == calf
                    && values
                        .iter()
                        .any(|(k, v)| *k == IDX_BABY && matches!(v, MetaValue::Bool(false))) =>
            {
                Some(e.tick)
            }
            _ => None,
        })
        .expect("the flip EntityData packet");
    assert!(
        (180..=190).contains(&(t_flip as i64 - t0 as i64)),
        "vanilla: with no acceleration the flip lands at the natural 180-tick \
         boundary (AgeableMob.java:212-214, feed at t0+2..5 plus ±1); \
         observed t_flip-t0 = {}",
        t_flip as i64 - t0 as i64
    );
    a.assert_healthy();
}

/// VANILLA: `AgeableMob.java:176-184` (`AgeLocked` tag) + 225-227
///   (`canAgeUp() = isBaby() && !isAgeLocked()`) + 209-219 (the increment
///   only runs under `canAgeUp()`).
/// PATH: `/summon cow {Age:-100, AgeLocked:1b}` → 300 ticks.
/// EXPECT: the pairing carries index 16 true AND index 17 true, and the
///   baby flag has NOT flipped 300 ticks later — an unlocked -100 calf
///   would have flipped at ~t0+100.
/// WHY: `canAgeUp()` is false while AGE_LOCKED, so neither the growth
///   increment nor the adult decay runs (AgeableMob.java:212-218).
/// DETECTS: growth continuing while age-locked, missing AgeLocked sync.
/// LIMITS: the age reset semantics on a later unlock are covered by the
///   dandelion case below; this case only pins the halt.
async fn sc_age_locked_calf_does_not_grow(b: &Backend) {
    let a = rig(b).await;
    pen2(b, 1, 0).await;
    let (calf, _t0) = summon_calf(b, &a, [2.5, 64.0, 1.5], "{Age:-100, AgeLocked:1b}").await;
    assert_eq!(
        meta_bool(&a, calf, IDX_AGE_LOCKED),
        Some(true),
        "vanilla: the AgeLocked tag sets AGE_LOCKED (index 17) via \
         `readAdditionalSaveData` (AgeableMob.java:181); the non-default \
         value must pair (AgeableMob.java:156-158)"
    );

    steps(b, 148).await; // ~t0+150
    assert_eq!(
        meta_bool(&a, calf, IDX_BABY),
        Some(true),
        "vanilla: an unlocked -100 calf flips at ~t0+100; the locked calf \
         must still be baby at ~t0+150 (AgeableMob.java:225-227)"
    );
    steps(b, 150).await; // ~t0+300
    assert_eq!(
        meta_bool(&a, calf, IDX_BABY),
        Some(true),
        "vanilla: AGE_LOCKED halts growth entirely (AgeableMob.java:212-218)"
    );
    assert_eq!(
        meta_bool(&a, calf, IDX_AGE_LOCKED),
        Some(true),
        "the lock flag must still be set at ~t0+300"
    );
    a.assert_healthy();
}

/// VANILLA: `AgeableMob.java:66-99` (golden dandelion on a baby: toggle
///   AGE_LOCKED, reset age, `ageLockParticleTimer = 40`, consume 1,
///   GOLDEN_DANDELION_USE/UNUSE at PLAYERS/1.0/1.0) + 229-243 (PAUSE when
///   locked / RESET when unlocked at `% 2 == 0`; timer 40 → 20 particles) +
///   79-81 (`ageLockParticleTimer == 0` gates a second dandelion).
/// PATH: `/summon cow {Age:-24000}` → dandelion → dandelion +~28 →
///   dandelion +~46.
/// EXPECT: lock at ~t0+2: 1 consumed, index 17 true, USE sound at the
///   calf's block position (source 7, 1.0, 1.0), 20 PAUSE_MOB_GROWTH in
///   [t0, t0+44]; the in-cooldown dandelion (~t0+30, timer ~12-15) is
///   fully refused (no consumption, no lock change, no RESET particles);
///   the post-cooldown dandelion (~t0+48) unlocks: 1 consumed, index 17
///   false, UNUSE sound, 20 RESET_MOB_GROWTH in the following 46 ticks,
///   and the calf is still baby (age reset to -24000, AgeableMob.java:85).
/// WHY: timer 40 emits PAUSE at odd offsets 1..39 (20 particles); it
///   reaches 0 only at lock+40, which is why the ~+30 sample is refused
///   and the ~+48 sample works.
/// DETECTS: missing lock window, dandelion accepted inside the cooldown,
///   wrong particle type/count, missing USE/UNUSE sounds, unlock not
///   clearing AGE_LOCKED.
/// LIMITS: the age reset to -24000 is not directly on the wire (age is
///   server-side); "still baby" only proves the reset kept it negative.
async fn sc_golden_dandelion_lock_window_and_unlock(b: &Backend) {
    let a = rig(b).await;
    pen2(b, 1, 0).await;
    inventory(b, &a, OP, &[(0, "golden_dandelion", 4)]).await;
    let (calf, _t0) = summon_calf(b, &a, [2.5, 64.0, 1.5], "{Age:-24000}").await;

    // Lock.
    let m1 = a.mark();
    poke(b, &a, calf).await;
    steps(b, 4).await;
    assert_eq!(
        slot(&a, 36).count,
        3,
        "vanilla: locking consumes 1 dandelion (AgeableMob.java:91)"
    );
    assert_eq!(
        meta_bool(&a, calf, IDX_AGE_LOCKED),
        Some(true),
        "vanilla: `setAgeLockedData` toggles AGE_LOCKED to true (AgeableMob.java:84,156-158)"
    );
    let ev1 = a.events_since(m1);
    let uses = sounds_named(&ev1, "item.golden_dandelion.use");
    assert_eq!(
        uses.len(),
        1,
        "vanilla: exactly one GOLDEN_DANDELION_USE sound (AgeableMob.java:98):\n{}",
        fmt_events(&ev1)
    );
    match uses[0].1 {
        Cb::Sound {
            source,
            pos,
            volume,
            pitch,
            ..
        } => {
            assert_eq!(
                source, SRC_PLAYERS,
                "the USE sound travels at SoundSource.PLAYERS (7)"
            );
            assert_eq!(
                (volume, pitch),
                (1.0, 1.0),
                "volume 1.0, pitch 1.0 (AgeableMob.java:98)"
            );
            // `playSound(null, mob.blockPosition(), ...)` sends the block
            // CENTRE (Level.java:364-365) and `ClientboundSoundPacket`
            // encodes `(int)(v * 8)` fixed point — the calf's block (2, 64,
            // 1) centre (2.5, 64.5, 1.5) encodes as (20, 516, 12).
            assert_eq!(
                pos,
                [20, 516, 12],
                "the sound is at the calf's block position (AgeableMob.java:98)"
            );
        }
        _ => unreachable!(),
    }

    // Refused re-dye inside the 40-tick cooldown (~t0+30, timer ~12-15 ≠ 0).
    steps(b, 24).await;
    let m2 = a.mark();
    poke(b, &a, calf).await;
    steps(b, 4).await;
    assert_eq!(
        slot(&a, 36).count,
        3,
        "vanilla: `canUseGoldenDandelion` requires `ageLockParticleTimer == 0` (AgeableMob.java:80); the in-cooldown dandelion must not be consumed"
    );
    assert_eq!(
        meta_bool(&a, calf, IDX_AGE_LOCKED),
        Some(true),
        "the refused dandelion must not toggle the lock"
    );
    assert_eq!(
        count_particles(&a.events_since(m2), "reset_mob_growth"),
        0,
        "the refused dandelion emits no RESET particles"
    );

    // PAUSE burst complete: 20 particles by ~t0+43 (lock+40).
    steps(b, 10).await; // ~t0+44
    let pause = count_particles(&a.events_since(m1), "pause_mob_growth");
    assert_eq!(
        pause, 20,
        "vanilla: timer 40 emits PAUSE_MOB_GROWTH at %2==0 → timers 40,38,...,2 \
         = 20 particles (AgeableMob.java:229-243); got {pause}"
    );

    // Unlock after the cooldown (timer 0 since ~t0+42).
    steps(b, 4).await; // ~t0+48
    let m3 = a.mark();
    poke(b, &a, calf).await;
    steps(b, 4).await;
    assert_eq!(
        slot(&a, 36).count,
        2,
        "vanilla: the post-cooldown dandelion is consumed (AgeableMob.java:91)"
    );
    assert_eq!(
        meta_bool(&a, calf, IDX_AGE_LOCKED),
        Some(false),
        "vanilla: the toggle flips AGE_LOCKED back to false (AgeableMob.java:84)"
    );
    assert_eq!(
        meta_bool(&a, calf, IDX_BABY),
        Some(true),
        "vanilla: unlocking resets the age to -24000 (AgeableMob.java:85); the calf stays baby"
    );
    let ev3 = a.events_since(m3);
    let unuses = sounds_named(&ev3, "item.golden_dandelion.unuse");
    assert_eq!(
        unuses.len(),
        1,
        "vanilla: exactly one GOLDEN_DANDELION_UNUSE sound (AgeableMob.java:98):\n{}",
        fmt_events(&ev3)
    );
    match unuses[0].1 {
        Cb::Sound {
            source,
            volume,
            pitch,
            ..
        } => {
            assert_eq!(source, SRC_PLAYERS);
            assert_eq!((volume, pitch), (1.0, 1.0));
        }
        _ => unreachable!(),
    }
    steps(b, 42).await; // RESET burst window (unlock+1 .. unlock+39)
    let reset = count_particles(&a.events_since(m3), "reset_mob_growth");
    assert_eq!(
        reset, 20,
        "vanilla: the unlocked burst is RESET_MOB_GROWTH at %2==0 → 20 particles \
         (AgeableMob.java:231-236); got {reset}"
    );
    a.assert_healthy();
}

dual! {
    feeding_a_calf_with_400_ticks_left_advances_exactly_40 / stock_feeding_a_calf_with_400_ticks_left_advances_exactly_40 => sc_feeding_a_calf_with_400_ticks_left_advances_exactly_40();
    feeding_below_200_ticks_left_adds_nothing_and_the_timer_does_not_reset / stock_feeding_below_200_ticks_left_adds_nothing_and_the_timer_does_not_reset => sc_feeding_below_200_ticks_left_adds_nothing_and_the_timer_does_not_reset();
    age_locked_calf_does_not_grow / stock_age_locked_calf_does_not_grow => sc_age_locked_calf_does_not_grow();
    golden_dandelion_lock_window_and_unlock / stock_golden_dandelion_lock_window_and_unlock => sc_golden_dandelion_lock_window_and_unlock();
}
