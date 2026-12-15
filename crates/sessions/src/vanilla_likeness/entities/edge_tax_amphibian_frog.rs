//! `edge_tax_amphibian` FROG rows — the tongue attack sequence (pose +
//! tongue-target wire + sounds + damage + kill, F1), the food-tag gate
//! negative with the in-scenario positive (F2), the cube-size gate
//! negative/positive pair (F3) and the fall-damage −5 override with the
//! cow control pair (F4). Status: AWAITING VALIDATION.
//!
//! Dedup citations:
//! - the tongue is NOT an entity in 26.3 (physics/scout ledger:
//!   `COVERAGE_ENTITIES.md` — "Frog tongue is NOT an entity (AI behavior
//!   ShootTongue.java)"; no FrogTongue class in `unz/`) — `edge_proj3`
//!   (J-family projectile rows) does NOT own it; this slice owns it.
//! - frog VARIANT NBT/registry sync (index 18, temperate default):
//!   `edge_spawn_nbt::registry_variant_tags` — CITED (the biome-SELECTION
//!   path for the converted frog is pinned by T1 instead).
//! - frog attributes (max_health 10, attack_damage 10, speed 1, step 1):
//!   `attr_base_rows` — CITED.
//! - frog loot table `entities/frog` (empty) + the magma_cube froglight
//!   pool: `edge_loot2_rows` — CITED.
//! - the BASE fall-damage formula (3.9→0 / 4→1 / 12→9, the immune tag,
//!   the water reset) + the `living_fall`/`living_fall_damage` ports:
//!   `edge_phys` (`motion::cow_falling_*`) — CITED; F4 pins only the
//!   SUBCLASS OVERRIDE delta (frog = super − 5) and the pair.
//! - the slime-size wire observation pattern (index 18, absent = 1):
//!   `ai_deep::slime_size_greater_than_one_splits_...` — CITED (that row
//!   pins the SPLIT contract; the size GATE and the explicit-size
//!   fixture law are new here — module doc).
//! - frog in the natural-spawn exclusions: `edge_natspawn_support`
//!   (frog/tadpole are in the "no deterministic witness" list) — CITED.

use super::edge_tax_amphibian_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};

const OP_TONGUE: &str = "TaxAmTong";
const OP_GATE: &str = "TaxAmGate";
const OP_SIZE: &str = "TaxAmSize";
const OP_FALL: &str = "TaxAmFall";

/// The tongue-await window: sensor start delay ≤ 19 + scan cadence 20 +
/// croak delay ≤ 61 (`Brain.getRunningBehaviors` does not filter by
/// activity — a croak in flight keeps ticking across the TONGUE switch) +
/// approach — 130 ticks is a bounded observation window; all assertions are
/// anchored at the first wire event, never at the summon.
const TONGUE_WINDOW: u64 = 130;

/// Phase-2 tongue-await window (F3 only): reusing the AI-on frog after the
/// Phase-1 negative window means an active `RandomStroll` `WALK_TARGET`
/// (`MoveToTargetSink`, max duration 250 ticks) can persist across `/tp` and
/// block `ShootTongue` (`ShootTongue.java:37` requires `WALK_TARGET`
/// `VALUE_ABSENT`) until the walk finishes, plus sensor cadence (20) and
/// croak (≤ 61). All post-tongue assertions remain exact relative to T.
const TONGUE_WINDOW_PHASE2: u64 = 300;

/// SummonCommand.java:45-46,70-74 skips finalizeSpawn for explicit NBT.
/// AbstractCubeMob.java:75-86,110-112 reads Size+1. A unit cube uses the
/// omitted default. Verify its HP as well so an absent pairing cannot pass.
async fn prepare_slime(b: &Backend, c: &Client, pos: [f64; 3], size: i32) -> i32 {
    let mark = c.mark();
    let nbt = format!(
        "{{Size:{},Health:{}f,NoAI:1b,PersistenceRequired:1b}}",
        size - 1,
        size * size
    );
    let (_, id, _, _) = summon_wait_trim(b, c, "slime", pos, &nbt).await;
    // LivingEntity.java:331 defines HP 1.0 as the default. NoAI bit 0
    // (Mob.java:1422-1425) guarantees a real pairing even if HP and
    // ID_SIZE are both omitted. Dirty updates are not pairing data.
    let ev = await_event(b, c, mark, 6, "slime NoAI pairing", |ev| {
        super::edge_spawn_support::pairing_value(ev, id, 15).is_some()
    })
    .await;
    let field = |index| super::edge_spawn_support::pairing_value(&ev, id, index);
    assert_eq!(field(15), Some(MetaValue::Byte(1)), "slime #{id} NoAI");
    assert_eq!(
        field(IDX_HEALTH),
        (size != 1).then_some(MetaValue::Float((size * size) as f32)),
        "slime #{id} pairing health"
    );
    assert_eq!(
        field(CUBE_IDX_SIZE),
        (size != 1).then_some(MetaValue::Int(size)),
        "slime #{id} pairing size"
    );
    id
}

/// The tongue-sequence assertions shared by F1 and the F3 positive phase:
/// anchored at the first `USING_TONGUE` pose tick T. `Behavior.tryStart` →
/// `start()` sets the tongue-target, and `start()` + the first `tick()` run
/// in the SAME brain-tick pass (`Brain.tick` = sensors →
/// `startEachNonRunningBehavior` → `tickEachRunningBehavior`,
/// Brain.java:455-459) — so the target set COINCIDES with T when the prey
/// is already within 1.75 at start (F1/F2 geometry), while MOVE_TO_TARGET
/// walks the frog in first when it is not (F3 phase 2: the frog wandered
/// during phase 1) → the target set lands earlier (T0 < T). The full wire
/// structure follows `ShootTongue.java` (derivation in the support module
/// doc).
async fn assert_tongue_sequence(
    b: &Backend,
    c: &Client,
    mark: usize,
    frog: i32,
    prey: i32,
    window: u64,
    label: &str,
) {
    let mob_attack = damage_type_id(c, "minecraft:mob_attack");
    let want_target = prey + 1; // OPTIONAL_UNSIGNED_INT: encode = orElse(-1)+1.

    // Anchor: the first pose USING_TONGUE (index 6 == 9) within the window.
    let ev = await_event(
        b,
        c,
        mark,
        window,
        &format!("the {label} tongue tick (pose USING_TONGUE)"),
        |ev| poses(ev, frog).iter().any(|(_, v)| *v == POSE_USING_TONGUE),
    )
    .await;
    let t_tongue = poses(&ev, frog)
        .iter()
        .find(|(_, v)| *v == POSE_USING_TONGUE)
        .map(|(t, _)| *t)
        .unwrap_or_else(|| {
            panic!(
                "vanilla: the {label} must reach Pose.USING_TONGUE (9) within {window} \
                 ticks (ShootTongue.java tick case 0; sensor→StartAttacking→TONGUE \
                 activity→tryStart): {:#?}",
                fmt_events(&ev)
            )
        });

    // Wait for the kill (RemoveEntities of the prey) — bounded past T+7.
    let kill_ev = await_event(
        b,
        c,
        mark,
        window + 20,
        &format!("the {label} prey removal (eaten)"),
        |ev| removed_at(ev, prey).is_some(),
    )
    .await;
    let t_kill = removed_at(&kill_ev, prey).expect("the predicate just saw it");
    assert_eq!(
        t_kill,
        t_tongue + TONGUE_TO_EAT_TICKS,
        "vanilla: the {label} prey is eaten exactly 7 ticks after the tongue \
         tick (eatAnimationTimer++ >= 6 from 0, ShootTongue.java case 1); \
         doHurtTarget 10.0 ≥ the size-1 prey health 1.0 (AbstractCubeMob \
         size²): {t_kill} vs {}",
        t_tongue + TONGUE_TO_EAT_TICKS
    );

    // The stop() phase: the prey DIED at T+7 (eatEntity), so on T+8 the
    // TONGUE activity's FIRST behavior StopAttackingIfTargetInvalid erases
    // ATTACK_TARGET (`target.isAlive()` false) BEFORE ShootTongue's
    // canStillUse is consulted → hasMemoryValue(ATTACK_TARGET) false →
    // stop() runs on the SAME tick: tongue target cleared (wire 0) + pose
    // STANDING. (The DONE path — T+11 → stop T+12 — requires a SURVIVING
    // prey and is unreachable here: 1.0 HP prey vs one 10.0 hit.)
    let stop_ev = await_event(
        b,
        c,
        mark,
        window + 30,
        &format!("the {label} tongue stop (pose STANDING at T+8)"),
        |ev| {
            poses(ev, frog)
                .iter()
                .any(|(t, v)| *v == POSE_STANDING && *t > t_tongue)
        },
    )
    .await;
    let t_stop = poses(&stop_ev, frog)
        .iter()
        .find(|(t, v)| *v == POSE_STANDING && *t > t_tongue)
        .map(|(t, _)| *t)
        .expect("the predicate just saw it");
    assert_eq!(
        t_stop,
        t_tongue + TONGUE_TO_STOP_AFTER_EAT_TICKS,
        "vanilla: stop() runs on T+8 — the prey died at T+7 (eatEntity), \
         StopAttackingIfTargetInvalid (FIRST in the TONGUE activity) \
         erases ATTACK_TARGET on the next brain tick → canStillUse false \
         → stop() the SAME tick: {t_stop} vs {}:\n{}",
        t_tongue + TONGUE_TO_STOP_AFTER_EAT_TICKS,
        fmt_events(&c.events_since(mark))
    );

    steps(b, 4).await;
    b.quiet().await;
    let all = c.events_since(mark);

    // Tongue-target wire: exactly one set (prey id + 1) — at the start()
    // tick T0, which is <= t_tongue: EQUAL when the prey is already within
    // 1.75 on the first tick (F1/F2 geometry — start() + the first case-0
    // tick run in the SAME brain pass, Brain.java:455-459), STRICTLY
    // earlier when the frog APPROACHES (F3 phase 2: the frog wandered
    // during phase 1, so start() fired out of range and MOVE_TO_TARGET
    // walked it in — pose stays STANDING until case 0 sees dist < 1.75).
    // Exactly one clear (0) at stop() = t_stop. `tick()` re-sets the same
    // OptionalInt every tick (:95), which the not-dirty-on-equal semantics
    // suppress (SynchedEntityData.java:68-74).
    let targets = opt_uints(&all, frog, FROG_IDX_TONGUE_TARGET);
    assert_eq!(
        targets.len(),
        2,
        "vanilla: the {label} tongue-target (index 19, OPTIONAL_UNSIGNED_INT \
         wire = id+1, empty = 0 — EntityDataSerializers.java:100-110) must \
         show exactly one set + one clear: {targets:?}\n{}",
        fmt_events(&all)
    );
    assert_eq!(
        targets[0].1, want_target,
        "vanilla: the set carries the prey id + 1 (OPTIONAL_UNSIGNED_INT \
         encode orElse(-1)+1 — Frog.java:126): {targets:?}"
    );
    assert!(
        targets[0].0 <= t_tongue,
        "vanilla: start() sets the tongue-target on the SAME or an EARLIER \
         brain tick than the first in-range case-0 pose tick (approach \
         phase): {targets:?} vs t_tongue {t_tongue}"
    );
    assert_eq!(
        (targets[1].0, targets[1].1),
        (t_stop, 0),
        "vanilla: stop() clears the tongue-target (wire 0) on the stop \
         tick: {targets:?} vs t_stop {t_stop}"
    );

    // Pose wire: 9 at T, 0 at T+8, nothing else in between.
    let ps = poses(&all, frog);
    let relevant: Vec<&(u64, i32)> = ps
        .iter()
        .filter(|(t, _)| *t >= t_tongue && *t <= t_stop)
        .collect();
    assert!(
        relevant.len() >= 2,
        "vanilla: the {label} pose must carry both transitions: {relevant:?}"
    );
    assert_eq!(
        relevant[0].1, POSE_USING_TONGUE,
        "vanilla: the first pose update in the episode is USING_TONGUE (9): {:?}",
        relevant[0]
    );
    assert_eq!(
        relevant.last().unwrap().1,
        POSE_STANDING,
        "vanilla: the episode ends at STANDING (0): {:?}",
        relevant.last().unwrap()
    );
    for (t, v) in relevant.iter() {
        assert!(
            *t == t_tongue || *t == t_stop,
            "vanilla: no pose update between the tongue tick and stop(): \
             ({t}, {v})\n{}",
            fmt_events(&all)
        );
    }

    // Sounds: tongue at T, eat at T+7 — NEUTRAL(6), volume 2.0, pitch 1.0
    // EXACT (level.playSound(null, body, …) — ShootTongue.java cases 0/1).
    for (name, at) in [
        ("entity.frog.tongue", t_tongue),
        ("entity.frog.eat", t_tongue + TONGUE_TO_EAT_TICKS),
    ] {
        let s = sounds_named(&all, name);
        assert_eq!(
            s.len(),
            1,
            "vanilla: exactly one `{name}` in the {label} episode:\n{}",
            fmt_events(&all)
        );
        assert_eq!(
            s[0].0, at,
            "vanilla: `{name}` lands at tick {at} (got {}): {:#?}",
            s[0].0, s[0].1
        );
        // r9 (mutation-round finding, m25): the shape law is VARIANT-AGNOSTIC.
        // `sounds_named` matches BOTH `Cb::Sound` and `Cb::SoundEntity`
        // (edge_breed_support.rs:153-166), and the tongue/eat sounds take
        // the ENTITY-POSITION path — ShootTongue.java:76/:99
        // `level.playSound((Entity) null, (Entity) body, …)` → the
        // sourceEntity overload (Level.java:388/392) →
        // ServerLevel.playSeededSound(except, sourceEntity, …)
        // (:1131-1143) → ClientboundSoundEntityPacket = `Cb::SoundEntity`
        // (wire: sound, source, id, volume, pitch, seed — NO x/y/z; the
        // position resolves from the entity id, ClientboundSoundEntityPacket
        // STREAM_CODEC :32-37). The old `if let Cb::Sound` silently skipped
        // the check on EVERY tongue/eat sound — m25's volume 2.0→1.0 mutant
        // SURVIVED on the re-run (the check never fired). The law is
        // unchanged and now enforced: NEUTRAL(6), volume 2.0, pitch 1.0 EXACT
        // (ShootTongue.java:76/:99 — fixed, not the (0.8,1.2) voice jitter).
        let (volume, pitch, source) = match &s[0].1 {
            Cb::Sound {
                volume,
                pitch,
                source,
                ..
            }
            | Cb::SoundEntity {
                volume,
                pitch,
                source,
                ..
            } => (*volume, *pitch, *source),
            other => panic!("vanilla: `{name}` is not a sound packet: {other:?}"),
        };
        assert!(
            (volume - 2.0).abs() < 1e-6 && (pitch - 1.0).abs() < 1e-6 && source == 6,
            "vanilla: `{name}` is NEUTRAL(6) 2.0/1.0 EXACT (fixed pitch, \
             not the (0.8,1.2) voice jitter — ShootTongue.java:76/:99): \
             v{volume} p{pitch} s{source}"
        );
    }

    // Damage: exactly one mob_attack DamageEvent on the prey at T+7 with
    // cause == direct == the frog (empty hand → mob_attack source;
    // Mob.doHurtTarget:1494-1520 has NO range gate; the frog's
    // playAttackSound is the LivingEntity no-op).
    let dmg = damage_events_of(&all, prey);
    let tongue_hits: Vec<&(u64, i32, i32, i32)> = dmg
        .iter()
        .filter(|(t, ty, _, _)| *ty == mob_attack && *t >= t_tongue)
        .collect();
    assert_eq!(
        tongue_hits.len(),
        1,
        "vanilla: exactly one mob_attack DamageEvent on the {label} prey, \
         all: {dmg:?}\n{}",
        fmt_events(&all)
    );
    assert_eq!(
        (tongue_hits[0].0, tongue_hits[0].2, tongue_hits[0].3),
        (t_tongue + TONGUE_TO_EAT_TICKS, frog, frog),
        "vanilla: the hit lands at T+7 attributed to the frog (cause == \
         direct == frog): {:?}",
        tongue_hits[0]
    );

    // The frog survived (health 10 — attr_base CITED).
    let fh = healths(&all, frog);
    assert!(
        fh.last().map(|(_, h)| *h > 0.0).unwrap_or(true),
        "vanilla: the {label} frog survives its meal: {fh:?}"
    );
}

/// The F2/F3 NEGATIVE leg: in a 200-tick window the frog must show NO
/// tongue contract toward a non-target — zero USING_TONGUE poses (a
/// legitimate CROAKING 8 / STANDING 0 idle wobble is TOLERATED: the Croak
/// behavior runs in IDLE and `getRunningBehaviors` does not filter by
/// activity), zero tongue-target sets, zero tongue/eat sounds, zero
/// damage on the prey.
async fn assert_no_tongue(
    b: &Backend,
    c: &Client,
    cm: usize,
    frog: i32,
    prey: i32,
    prey_label: &str,
) {
    steps(b, 200).await;
    b.quiet().await;
    let ev = c.events_since(cm);

    let ps = poses(&ev, frog);
    assert!(
        ps.iter().all(|(_, v)| *v != POSE_USING_TONGUE),
        "vanilla: a {prey_label} never triggers the tongue contract (no \
         USING_TONGUE pose in 200 ticks — croak/stand wobble tolerated): \
         {ps:?}\n{}",
        fmt_events(&ev)
    );
    let targets = opt_uints(&ev, frog, FROG_IDX_TONGUE_TARGET);
    assert!(
        targets.is_empty(),
        "vanilla: no tongue-target set for a non-food/non-size-1 target: {targets:?}"
    );
    let tongue_sounds = sounds_named(&ev, "entity.frog.tongue");
    let eat_sounds = sounds_named(&ev, "entity.frog.eat");
    assert!(
        tongue_sounds.is_empty() && eat_sounds.is_empty(),
        "vanilla: no tongue/eat sounds without an eligible target: tongue \
         {tongue_sounds:?}, eat {eat_sounds:?}"
    );
    let prey_dmg = damage_events_of(&ev, prey);
    assert!(
        prey_dmg.is_empty(),
        "vanilla: the {prey_label} takes NO damage from the frog: {prey_dmg:?}"
    );
}

// ---------------------------------------------------------------------------
// F1 — the full tongue sequence
// ---------------------------------------------------------------------------

/// VANILLA: the whole `ShootTongue` contract in one episode — see the
/// support module doc ("Frog tongue contract") for the full source chain:
/// sensor (`FrogAttackablesSensor`: scan rate 20, 10-block `closerThan`,
/// `Frog.canEat` = the `minecraft:frog_food` entity tag (slime, magma_cube)
/// AND cube size == 1) → NEAREST_ATTACKABLE → StartAttacking (`canAttack`
/// = !isBreeding, IDLE priority 2) sets ATTACK_TARGET → `FrogAi.
/// updateActivity` (after brain.tick) activates TONGUE (first-valid
/// [TONGUE, LAY_SPAWN, LONG_JUMP, SWIM, IDLE]) → `ShootTongue.tryStart` →
/// `start()` (tongue-target WIRE set) + the SAME-pass first `tick()`:
/// distance 1.0 < 1.75 → tongue tick T (sound 2.0/1.0 NEUTRAL, pose
/// USING_TONGUE = 9, prey PULLED 0.75 toward the frog, tongue-target index
/// 19 = prey id + 1) → eat at T+7 (eat sound 2.0/1.0, `doHurtTarget` 10.0
/// attack_damage — empty hand → `mob_attack` cause == direct == frog — a
/// size-1 slime has 1.0 HP (`AbstractCubeMob.setCubeMobHealth` size²) →
/// dies → `remove(KILLED)` the same tick) → the prey is DEAD, so on T+8
/// `StopAttackingIfTargetInvalid` (FIRST in the TONGUE activity) erases
/// ATTACK_TARGET → `canStillUse` false → `stop()` the SAME tick (ATTACK_TARGET
/// erased, tongue target cleared → wire 0, pose STANDING). The DONE path
/// (T+11 → stop T+12) needs a surviving prey — unreachable: one 10.0 hit
/// always kills the 1.0-HP size-1 prey.
/// PATH: op player on open grass; frog `{PersistenceRequired:1b}` at
/// (10.5, 64, 8.5); the DETERMINISTIC size-1 slime prey
/// (explicit size and health tags, verified at pairing) at
/// (11.5, 64, 8.5) — 1.0 blocks away (< 1.75, so the behavior starts as
/// soon as the sensor/activity legs clear; NoAI pins the prey still).
/// EXPECT: the full `assert_tongue_sequence` structure (anchor T):
/// tongue-target [(T, slime+1), (T+8, 0)]; pose [9 at T, 0 at T+8,
/// nothing between]; one `entity.frog.tongue` at T and one
/// `entity.frog.eat` at T+7 (NEUTRAL 2.0/1.0 exact); one `mob_attack`
/// DamageEvent on the slime at T+7 (cause == direct == frog); RemoveEntities
/// (slime) at T+7; the frog alive.
/// WHY: every offset is the integer state-machine trace in the support doc;
/// explicit NBT selects the non-randomized size path (module doc).
/// DETECTS: a missing tongue-target wire, a wrong timer cadence (eat at
/// T+6/T+8), a missing sound, the wrong damage attribution, a prey that
/// survives (the size/health clamp broken), a pose that never returns to
/// STANDING.
/// LIMITS: the prey pull (`setDeltaMovement` 0.75 toward the frog) is NOT
/// wire-asserted: under NoAI the delta still integrates (physics runs
/// outside the `isEffectiveAi` gate) but the displacement is not separable
/// from the kill on the asserted channels (documented exclusion); the
/// approach phase (sensor delay ≤ 19 + scan 20 + possible CROAKING deferral
/// ≤ 61 + walk) is absorbed by the 130-tick window, not asserted; the
/// slime SPLIT on death does not run (size 1 → `isTiny`, `ai_deep` CITED).
async fn sc_frog_tongue_full_sequence_pose_target_sounds_damage_kill(b: &Backend) {
    let c = rig(b, OP_TONGUE, [8.5, 64.0, 8.5]).await;
    let m = c.mark();
    let (_, frog, _, _) =
        summon_wait_trim(b, &c, "frog", [10.5, 64.0, 8.5], "{PersistenceRequired:1b}").await;
    let slime = prepare_slime(b, &c, [11.5, 64.0, 8.5], 1).await;
    gamerule(b, &c, "spawn_mobs", "false").await;
    gamerule(b, &c, "spawn_monsters", "false").await;

    assert_tongue_sequence(b, &c, m, frog, slime, TONGUE_WINDOW, "tongue").await;
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// F2 — the food-tag gate negative + the in-scenario positive
// ---------------------------------------------------------------------------

/// VANILLA: `FrogAttackablesSensor.isMatchingEntity` requires
/// `Frog.canEat(mob)` — a COW is not in `minecraft:frog_food`
/// (`data/minecraft/tags/entity_type/frog_food.json`: slime + magma_cube
/// only), so it never becomes NEAREST_ATTACKABLE → no ATTACK_TARGET → the
/// TONGUE activity never activates → NO tongue wire, sound or damage, no
/// matter how close (the sensor's 10-block gate is not the discriminator —
/// the FOOD gate is). Positive evidence in the same scenario: the earlier
/// size-1-slime episode (phase 1) proves this frog's tongue machinery
/// fires; the cow's untouched health + the silent window prove the gate.
/// PATH: op player; phase 1: frog + the deterministic size-1 slime 1.0 away
/// → the full kill (`assert_tongue_sequence`); phase 2: a NoAI cow at
/// (12.0, 64, 8.5) (1.5 from the frog's anchor) — `assert_no_tongue`,
/// 200-tick window.
/// EXPECT: phase 1: the tongue sequence fires (kill at T+7); phase 2: zero
/// USING_TONGUE poses (croak wobble tolerated), zero tongue-target sets,
/// zero `entity.frog.tongue`/`entity.frog.eat` sounds, zero DamageEvents on
/// the cow, the cow's health never drops below 10.0.
/// WHY: the negative is only meaningful with the same-scenario positive —
/// the phase-1 episode is it.
/// DETECTS: a sensor that targets anything living (the cow episode would
/// emit the tongue contract), a food gate that only checks the tag without
/// the cube-size branch (phase 1 still passes — F3 covers the size leg).
/// LIMITS: the cow is NoAI (stationary); the phase-2 window (200 ticks)
/// exceeds the sensor scan cadence (20) by 10×; croak/stand pose wobble is
/// tolerated by design (`assert_no_tongue`).
async fn sc_frog_ignores_non_food_target_and_eats_slime_control(b: &Backend) {
    let c = rig(b, OP_GATE, [8.5, 64.0, 8.5]).await;
    let m = c.mark();
    let (_, frog, _, _) =
        summon_wait_trim(b, &c, "frog", [10.5, 64.0, 8.5], "{PersistenceRequired:1b}").await;
    let slime = prepare_slime(b, &c, [11.5, 64.0, 8.5], 1).await;
    gamerule(b, &c, "spawn_mobs", "false").await;
    gamerule(b, &c, "spawn_monsters", "false").await;

    // Phase 1 — the positive: the slime IS eaten.
    assert_tongue_sequence(b, &c, m, frog, slime, TONGUE_WINDOW, "control-slime").await;

    // Phase 2 — the negative: the cow is ignored.
    let cm = c.mark();
    let (_, cow, _, _) = summon_wait_trim(
        b,
        &c,
        "cow",
        [12.0, 64.0, 8.5],
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    assert_no_tongue(b, &c, cm, frog, cow, "cow (not in frog_food)").await;
    let ev = c.events_since(cm);
    let cow_hp = healths(&ev, cow);
    assert!(
        cow_hp.iter().all(|(_, h)| *h == 10.0),
        "vanilla: the cow's health never drops (10.0 — attr_base CITED): {cow_hp:?}"
    );
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// F3 — the cube-size gate (negative + positive in one scenario)
// ---------------------------------------------------------------------------

/// VANILLA: `Frog.canEat` (`Frog.java:317-325`): an `AbstractCubeMob`
/// target is edible ONLY when `getSize() == 1` — a size-2 slime is in the
/// `minecraft:frog_food` TAG but fails the size branch → never
/// NEAREST_ATTACKABLE → no tongue. A size-1 cube passes both gates → the
/// full sequence (health 1.0 = size² → one 10.0 hit kills).
/// PATH: pair a size-2 slime at (11.5,64,8.5) before the frog, then
/// return that same frog to its initial position for the size-1 control.
/// EXPECT: phase 1: zero tongue contract toward the size-≥2 slime; phase 2:
/// the full episode (kill at T+7) AND the size-≥2 slime still untouched
/// (zero DamageEvents in the whole scenario window).
/// WHY: the pair isolates the SIZE branch of `canEat` from the tag branch
/// (F2 covers the tag branch) — same tag, different outcome.
/// DETECTS: a canEat that skips the size check (phase 1 would tongue the
/// big slime), or rejects the positive control.
/// LIMITS: both slimes are NoAI (stationary); the explicit NBT pins
/// the sizes deterministically (module doc); slime split-on-death does not
/// run for the size-1 prey (`ai_deep` CITED).
async fn sc_frog_tongue_size_gate_rejects_large_cube_accepts_small(b: &Backend) {
    let c = rig(b, OP_SIZE, [8.5, 64.0, 8.5]).await;
    let m = c.mark();
    let big = prepare_slime(b, &c, [11.5, 64.0, 8.5], 2).await;
    let (_, frog, _, _) =
        summon_wait_trim(b, &c, "frog", [10.5, 64.0, 8.5], "{PersistenceRequired:1b}").await;
    gamerule(b, &c, "spawn_mobs", "false").await;
    gamerule(b, &c, "spawn_monsters", "false").await;

    // Include the entire interval from pairing, including the setup commands.
    assert_no_tongue(b, &c, m, frog, big, "size-2 slime").await;

    // Retain the same frog and control. Reset position after the long
    // observation so random wandering cannot move the frog out of sensor range.
    let who = uuid_str(uuid_of(&c.events_since(m), frog));
    cmd(
        b,
        &c,
        &format!("tp {who} 10.5 64.0 8.5"),
        "commands.teleport.success.location.single",
    )
    .await;
    let pm = c.mark();
    let small = prepare_slime(b, &c, [11.3, 64.0, 9.3], 1).await;
    assert_tongue_sequence(b, &c, pm, frog, small, TONGUE_WINDOW_PHASE2, "size-1-slime").await;

    // The size-≥2 slime survived the whole scenario, untouched.
    let all = c.events_since(m);
    let big_final = damage_events_of(&all, big);
    assert!(
        big_final.is_empty(),
        "vanilla: the size-≥2 slime is untouched end-to-end: {big_final:?}"
    );
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// F4 — the fall-damage −5 override (pair against the cow control)
// ---------------------------------------------------------------------------

/// VANILLA: `Frog.calculateFallDamage` (`Frog.java:306-308`) =
/// `super.calculateFallDamage(fallDistance, modifier) − 5`
/// (`FROG_FALL_DAMAGE_REDUCTION = 5` :79). Super
/// (`LivingEntity.java:1962-1974`): `floor((fall + 1e-6 − SAFE_FALL) ×
/// modifier × FALL_DAMAGE_MULTIPLIER)`; the landing path
/// `Block.fallOn` (`Block.java:468-471`) passes modifier 1.0 + the `fall()`
/// source and reduces by the block's `fallDistanceReduction` (grass = 0 —
/// only beds/mushroom-shelf override it); `causeFallDamage` hurts ONLY when
/// dmg > 0. Frog NOT in `fall_damage_immune` (18-entry tag, grep-verified).
/// The base formula + the cow 3.9/4/12 rows + the ports are the `edge_phys`
/// contracts (CITED) — this row pins the OVERRIDE delta and the pair at
/// equal heights: 9 blocks → super `floor(9+1e-6−3)` = 6 → frog 1, cow 6;
/// 8 blocks → super 5 → frog 0 (5−5, not > 0 → silent), cow 5.
/// PATH: op player at (0.5, 64, 0.5); four AI-on summons at rest
/// h = 9 (frog x 5.5, cow x 7.5, z 3.5) and h = 8 (frog x 5.5, cow x 7.5,
/// z 5.5) above the grass (y 64 top); 60 bulk ticks (landing ~13 ticks —
/// the `edge_phys` fall_damage window, CITED).
/// EXPECT: per entity: the `fall` DamageEvent count == expected (1 or 0)
/// and the health sequence ends at 10 − dmg (cow 10/4 and 10/5; frog 10/9
/// and 10/10-untouched); the pair delta at 9 blocks == exactly 5.
/// WHY: the expected damage is `living_fall_damage(fd) − 5` on the ported
/// fall distance (the `edge_phys` bit-faithful port, CITED) — 9.0 → 6 → 1;
/// 8.0 → 5 → 0.
/// DETECTS: the override missing (frog takes 6/5), the override applied to
/// the cow too (control fails), an off-by-one at the 5-vs-6 boundary
/// (8-block frog would take damage), damage applied when dmg ≤ 0.
/// LIMITS: the fall-distance float sums ride the `edge_phys` port (the
/// 3.9/4/12 rows prove its exactness for the cow path; the frog shares
/// `travelInAir`); landing drift (AI wander) is irrelevant — only the
/// damage events + health are asserted.
async fn sc_frog_fall_damage_is_five_less_than_control(b: &Backend) {
    let c = rig(b, OP_FALL, [0.5, 64.0, 0.5]).await;
    let m = c.mark();
    let rows = [
        ("frog", 9.0, 5.5, 3.5),
        ("cow", 9.0, 7.5, 3.5),
        ("frog", 8.0, 5.5, 5.5),
        ("cow", 8.0, 7.5, 5.5),
    ];
    let mut ids = Vec::new();
    for (kind, h, x, z) in rows {
        let (_, id, _, _) =
            summon_wait_trim(b, &c, kind, [x, GROUND + h, z], "{PersistenceRequired:1b}").await;
        ids.push(id);
    }
    gamerule(b, &c, "spawn_mobs", "false").await;
    gamerule(b, &c, "spawn_monsters", "false").await;
    steps(b, 60).await;
    b.quiet().await;
    let ev = c.events_since(m);

    let mut frog9 = None;
    let mut cow9 = None;
    for ((kind, h, _, _), id) in rows.iter().zip(ids.iter()) {
        let (_, _, fd) = living_fall(GROUND + h, GROUND, false);
        let super_dmg = living_fall_damage(fd);
        let dmg = if *kind == "frog" {
            let f = super_dmg - FROG_FALL_REDUCTION;
            if f > 0 { f } else { 0 }
        } else {
            super_dmg
        };
        let falls = hit_ticks(&c, &ev, *id, "fall");
        let hp = healths(&ev, *id);
        assert_eq!(
            falls.len(),
            if dmg > 0 { 1 } else { 0 },
            "vanilla: {kind} falling {h} blocks (ported fd {fd}, super \
             damage {super_dmg}, expected {dmg}): fall events {falls:?}\n{}",
            fmt_events(&ev)
        );
        if dmg > 0 {
            assert_eq!(
                hp.last().map(|(_, v)| *v),
                Some(10.0 - dmg as f32),
                "vanilla: {kind} falling {h} blocks ends at health {}",
                10.0 - dmg as f32
            );
        } else {
            assert!(
                hp.iter().all(|(_, v)| *v == 10.0),
                "vanilla: {kind} falling {h} blocks takes NO damage (health \
                 stays 10.0): {hp:?}"
            );
        }
        if *kind == "frog" && *h == 9.0 {
            frog9 = Some(dmg);
        }
        if *kind == "cow" && *h == 9.0 {
            cow9 = Some(dmg);
        }
    }
    let (f9, c9) = (frog9.expect("row 1"), cow9.expect("row 2"));
    assert_eq!(
        c9 - f9,
        FROG_FALL_REDUCTION,
        "vanilla: the pair delta at 9 blocks is exactly the 5-point \
         override (frog {f9}, cow {c9})"
    );
    c.assert_healthy();
}

dual! {
    frog_tongue_full_sequence_pose_target_sounds_damage_kill / stock_frog_tongue_full_sequence_pose_target_sounds_damage_kill => sc_frog_tongue_full_sequence_pose_target_sounds_damage_kill();
    frog_ignores_non_food_target_and_eats_slime_control / stock_frog_ignores_non_food_target_and_eats_slime_control => sc_frog_ignores_non_food_target_and_eats_slime_control();
    frog_tongue_size_gate_rejects_large_cube_accepts_small / stock_frog_tongue_size_gate_rejects_large_cube_accepts_small => sc_frog_tongue_size_gate_rejects_large_cube_accepts_small();
    frog_fall_damage_is_five_less_than_control / stock_frog_fall_damage_is_five_less_than_control => sc_frog_fall_damage_is_five_less_than_control();
}
