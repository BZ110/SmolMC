//! `entities::edge_ai_goals2_gates` — the GATE rows of `BreakDoorGoal`:
//! difficulty (EASY/NORMAL no-progress, HARD->EASY mid-break abort),
//! `mobGriefing` (false blocks; re-enabling while the trigger state is live
//! starts the SAME zombie's break), the wooden-door type gate (iron door:
//! no path, no crossing, no break; swapping the scene to oak lets a fresh
//! identically-flagged zombie break) and the missing `CanBreakDoors` NBT
//! row. End to end (Awaiting validation).
//!
//! Scenarios run once on SmolMC and once as an ignored stock witness through
//! `edge_spawn_support::dual!`. All expectations come from `unz/net/minecraft/`
//! (cited per test; derived constants in `edge_ai_goals2_support`). The
//! trigger mechanism (open-door acquisition -> close -> re-path through the
//! closed door -> pressed) and the scene geometry are derived in the support
//! module doc. The positive full-sequence contract lives in
//! `edge_ai_goals2_break.rs` and doubles as the cross-row control: the SAME
//! scene, NBT and difficulty produce the break there, so the zeros below are
//! gate results and not mobility/setup failures.
use super::edge_ai_goals2_support::*;
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{fmt_events, last_difficulty};
use crate::vanilla_likeness::vanilla;
use crate::vanilla_likeness::vanilla::play_cb as cb;

/// VANILLA: `world/entity/ai/goal/BreakDoorGoal.java:34-37` — `canUse`
///   requires `isValidDifficulty(mob.level().getDifficulty())`;
///   `Zombie.java:91-93` — the predicate is `dx == Difficulty.HARD` only;
///   `world/Difficulty.java:14` — EASY id 1. The goal IS registered
///   (`Zombie.java:155-170` via the `CanBreakDoors:true` NBT,
///   `Zombie.java:378-383`) and `navigation.setCanOpenDoors(true)` IS set,
///   so the zombie paths THROUGH the closed door and stands at it — only
///   the break itself is gated.
/// PATH: pocket scene, door OPEN -> EASY (the dedicated-server default;
///   `DedicatedServerProperties.java:125`; on stock the join-time
///   ChangeDifficulty(1) (`PlayerList.java:168`) is the precondition proof
///   — `/difficulty easy` itself FAILS as a same-value set
///   (`DifficultyCommand`), and per the `edge_mobs_support` pattern the
///   SmolMC side is NOT gated on the packet) -> HARD-gate zombie summon ->
///   acquisition over the open doorway (aggressive flag) -> close the door
///   -> zombie re-paths through the closed door (WALKABLE_DOOR
///   `world/level/pathfinder/WalkNodeEvaluator.java:425`) -> reached-doorway evidence -> 200-tick
///   hold.
/// EXPECT: zero BlockDestruction from the zombie, zero 1019/1021/2001, zero
///   swings for it, zero block-state observations at either door position,
///   both halves mirrored closed oak, zombie tracked and still at the
///   doorway, player never damaged (pressed >= 2.8 blocks away + LOS blocked
///   by the closed door, `MeleeAttackGoal.java:141`).
/// WHY: the difficulty predicate is the ONLY extra gate beyond the shared
///   door gates; the reached-doorway evidence proves the trigger state was
///   live in this very scenario (not vacuous), and the HARD row in
///   `edge_ai_goals2_break.rs` is the cross-row control proving this exact
///   scene+flag produces the break.
/// DETECTS: a backend that breaks doors below HARD (gate inverted or
///   missing); a backend whose zombie cannot reach the door at all would
///   fail the reached-doorway precondition instead (mobility defect).
/// LIMITS: acquisition window 150 ticks (P(miss) ~ 5.4e-8); the hold is 200
///   ticks — a wrongly-started break would show stage 0 within ~8 ticks of
///   the close; the SmolMC EASY difficulty state itself is not wire-witnessed
///   (fresh-world default EASY, `gamerules.rs` DEFAULT_DIFFICULTY — the
///   stock witness carries the packet proof); a stroll could drag the zombie
///   around during the hold — irrelevant to the zeros and the door-intact
///   claims.
async fn scenario_easy_no_progress(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let ds = door_states();
    if b.is_stock() {
        assert_eq!(
            c.observed_difficulty(),
            Some(DIFFICULTY_EASY),
            "PRECONDITION (stock): a joining player receives \
             ChangeDifficulty(EASY = 1) (PlayerList.java:168)"
        );
    }
    build_scene(b, &c, "oak_door", true).await;
    let z = summon_zombie(b, &c, ZOMBIE_NBT).await;
    let me = c.entity();
    wait_aggressive(b, &c, z.id, 150).await;
    set_door(b, &c, "oak_door", false).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_closed),
        "PRECONDITION: the closed lower half mirrored"
    );
    assert_eq!(
        mirrored_block(&c, DOOR_UPPER),
        Some(ds.oak_upper_closed),
        "PRECONDITION: the closed upper half mirrored"
    );
    let m = c.mark();
    wait_reached_door(b, &c, z.id, 300).await;
    b.tick_bulk(200).await;
    let ev = c.events_since(m);
    assert!(
        block_destructions(&ev, z.id).is_empty(),
        "an EASY zombie with CanBreakDoors must make NO break progress \
         (BreakDoorGoal.java:36 HARD-only predicate) even standing at the \
         closed door:\n{}",
        fmt_events(&ev)
    );
    for kind in [
        LEVEL_EVENT_ZOMBIE_WOODEN_DOOR,
        LEVEL_EVENT_ZOMBIE_DOOR_CRASH,
        LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK,
    ] {
        assert!(
            level_events_full(&ev, kind).is_empty(),
            "no LevelEvent {kind} on EASY:\n{}",
            fmt_events(&ev)
        );
    }
    let swings: Vec<_> = swing_animations(&ev)
        .into_iter()
        .filter(|(_, _, e, _, _, _)| *e == z.id)
        .collect();
    assert!(swings.is_empty(), "no swings on EASY:\n{}", fmt_events(&ev));
    assert!(
        block_updates_at(&ev, DOOR_LOWER).is_empty()
            && block_updates_at(&ev, DOOR_UPPER).is_empty(),
        "the door is untouched on EASY:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(mirrored_block(&c, DOOR_LOWER), Some(ds.oak_lower_closed));
    assert_eq!(mirrored_block(&c, DOOR_UPPER), Some(ds.oak_upper_closed));
    assert!(c.st().entities.contains_key(&z.id), "zombie still tracked");
    assert!(
        damage_ticks(&ev, me).is_empty(),
        "the unreachable-by-melee player is never damaged:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: same as the EASY row with `Difficulty.NORMAL` (id 2,
///   `world/Difficulty.java:14`) — the predicate `dx == HARD` excludes it
///   too. `/difficulty normal` must succeed and the client must receive
///   `ChangeDifficulty(2)` before the summon (`MinecraftServer.setDifficulty`
///   -> `sendDifficultyUpdate`; SmolMC mirrors both,
///   `commands/gamerule.rs:165-184`).
/// PATH: pocket scene, door OPEN -> `/difficulty normal` +
///   ChangeDifficulty(2) precondition -> HARD-gate zombie -> acquisition ->
///   close -> reached-doorway evidence -> 200-tick hold.
/// EXPECT: identical zeros to the EASY row; both halves mirrored closed.
/// WHY: NORMAL is the boundary row directly below HARD — the exact
///   threshold of the predicate.
/// DETECTS: an off-by-one difficulty gate (NORMAL breaking doors).
/// LIMITS: same as the EASY row.
async fn scenario_normal_no_progress(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let ds = door_states();
    build_scene(b, &c, "oak_door", true).await;
    set_difficulty(b, &c, "normal", DIFFICULTY_NORMAL).await;
    let z = summon_zombie(b, &c, ZOMBIE_NBT).await;
    let me = c.entity();
    wait_aggressive(b, &c, z.id, 150).await;
    set_door(b, &c, "oak_door", false).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_closed),
        "PRECONDITION: the closed lower half mirrored"
    );
    assert_eq!(
        mirrored_block(&c, DOOR_UPPER),
        Some(ds.oak_upper_closed),
        "PRECONDITION: the closed upper half mirrored"
    );
    let m = c.mark();
    wait_reached_door(b, &c, z.id, 300).await;
    b.tick_bulk(200).await;
    let ev = c.events_since(m);
    assert!(
        block_destructions(&ev, z.id).is_empty(),
        "a NORMAL zombie with CanBreakDoors must make NO break progress \
         (the predicate is HARD-only):\n{}",
        fmt_events(&ev)
    );
    for kind in [
        LEVEL_EVENT_ZOMBIE_WOODEN_DOOR,
        LEVEL_EVENT_ZOMBIE_DOOR_CRASH,
        LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK,
    ] {
        assert!(
            level_events_full(&ev, kind).is_empty(),
            "no LevelEvent {kind} on NORMAL:\n{}",
            fmt_events(&ev)
        );
    }
    let swings: Vec<_> = swing_animations(&ev)
        .into_iter()
        .filter(|(_, _, e, _, _, _)| *e == z.id)
        .collect();
    assert!(
        swings.is_empty(),
        "no swings on NORMAL:\n{}",
        fmt_events(&ev)
    );
    assert!(
        block_updates_at(&ev, DOOR_LOWER).is_empty()
            && block_updates_at(&ev, DOOR_UPPER).is_empty(),
        "the door is untouched on NORMAL:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(mirrored_block(&c, DOOR_LOWER), Some(ds.oak_lower_closed));
    assert_eq!(mirrored_block(&c, DOOR_UPPER), Some(ds.oak_upper_closed));
    assert!(c.st().entities.contains_key(&z.id), "zombie still tracked");
    assert!(
        damage_ticks(&ev, me).is_empty(),
        "the player is never damaged:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `BreakDoorGoal.canContinueToUse` (`BreakDoorGoal.java:45-48`)
///   re-checks `isValidDifficulty` on the FULL-pass cleanup
///   (`GoalSelector.java:90-102`, every 2 server ticks, `Mob.java:791-807`),
///   and `stop()` sends `destroyBlockProgress(id, doorPos, -1)`
///   (`BreakDoorGoal.java:50-53`). `/difficulty easy` mid-break therefore
///   aborts a running break: stage -1, door intact, no further stages
///   (`canUse` re-fails on difficulty, `:36`).
/// PATH: HARD pocket scene, door OPEN -> zombie acquires (aggressive flag)
///   -> close the door -> the break runs to stage 4 at S+95 (exact tick
///   proven) -> `/difficulty easy` + ChangeDifficulty(1) -> 8 settle ticks.
/// EXPECT: stage 4 exactly at S+95; a stage -1 packet within [t_change,
///   t_change+3] of the ChangeDifficulty tick (the command lands in a tick's
///   command phase; the first failing cleanup is that tick or the next full
///   pass); NO block-state observation, 1021 or 2001 at the door and both
///   halves still mirrored closed; no destruction packet after the -1.
/// WHY: the abort proves the continue-gate branch independently of the
///   start gate; the [t_change, t_change+3] bound covers the 2-tick parity
///   of the cleanup pass plus command-ordering slack.
/// DETECTS: a backend that lets a running break continue after the
///   difficulty drops (continue-gate missing); a backend that removes the
///   door anyway; a backend that never sends the stop stage.
/// LIMITS: the abort is issued right after stage 4 (S+95 + <=3 polling
///   ticks), far below the S+239 removal — no race with completion; the
///   start itself needs the acquisition window (150) and the close-the-door
///   race margins (support self-check §3); residual west-drift flake over
///   the S..S+95 exposure: a passing stroll roll (1/60 per tick, ungated
///   in-scene — noActionTime resets within 32 blocks, and BreakDoorGoal/
///   DoorInteractGoal set no control flags) with ANY westward target past
///   the 2.0 radius aborts the break early; observed 2/5 over the full
///   S..S+242 window, none before S+95 (area-doc flake table; self-check §5).
async fn scenario_difficulty_drop_aborts_the_break(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let ds = door_states();
    build_scene(b, &c, "oak_door", true).await;
    set_difficulty(b, &c, "hard", DIFFICULTY_HARD).await;
    let z = summon_zombie(b, &c, ZOMBIE_NBT).await;
    let me = c.entity();
    wait_aggressive(b, &c, z.id, 150).await;
    set_door(b, &c, "oak_door", false).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_closed),
        "PRECONDITION: the closed lower half mirrored"
    );
    let m = c.mark();

    // Wait until the break is demonstrably in progress: stage 4 at S+95.
    step_until(
        b,
        &c,
        m,
        1320,
        "the break reaches stage 4 (S+95) before the difficulty drop",
        |ev| {
            block_destructions(ev, z.id)
                .iter()
                .any(|(_, _, _, p)| *p == 4)
        },
    )
    .await;
    let ev1 = c.events_since(m);
    let destr = block_destructions(&ev1, z.id);
    let s = destr
        .iter()
        .find(|(_, _, _, p)| *p == 0)
        .expect("stage 0")
        .0;
    let t4 = destr
        .iter()
        .find(|(_, _, _, p)| *p == 4)
        .expect("stage 4")
        .0;
    assert_eq!(
        t4,
        s + STAGE_INTERVAL as u64 * 4 - 1,
        "stage 4 must land exactly at S+95 (float progression flips at \
         breakTime 96 = S+95)"
    );

    // Abort: drop to EASY mid-break.
    let md = c.mark();
    ok(b, &c, "difficulty easy", "commands.difficulty.success").await;
    wait_events(
        b,
        &c,
        md,
        10,
        "ChangeDifficulty(EASY = 1) after /difficulty easy",
        |ev| last_difficulty(ev) == Some(DIFFICULTY_EASY),
    )
    .await;
    let t_change = c
        .events_since(md)
        .iter()
        .rev()
        .find(|e| e.id == cb::CHANGE_DIFFICULTY)
        .expect("ChangeDifficulty packet")
        .tick;
    b.tick(8).await;

    let ev = c.events_since(m);
    let destr = block_destructions(&ev, z.id);
    let stop = destr
        .iter()
        .find(|(_, _, _, p)| *p == -1)
        .expect("the aborted break must send the stop stage -1 (BreakDoorGoal.stop)");
    assert!(
        stop.0 >= t_change && stop.0 <= t_change + 3,
        "stage -1 at {} must follow the ChangeDifficulty at {t_change} within \
         the cleanup-parity bound [0,3]",
        stop.0
    );
    assert_eq!(
        destr.last().expect("non-empty").3,
        -1,
        "no destruction packet may follow the stop stage"
    );
    assert!(
        block_updates_at(&ev, DOOR_LOWER).is_empty()
            && block_updates_at(&ev, DOOR_UPPER).is_empty(),
        "an aborted break never removes the door:\n{}",
        fmt_events(&ev)
    );
    assert!(
        level_events_full(&ev, LEVEL_EVENT_ZOMBIE_DOOR_CRASH).is_empty()
            && level_events_full(&ev, LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK).is_empty(),
        "no 1021/2001 for an aborted break:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(mirrored_block(&c, DOOR_LOWER), Some(ds.oak_lower_closed));
    assert_eq!(mirrored_block(&c, DOOR_UPPER), Some(ds.oak_upper_closed));
    assert!(
        damage_ticks(&ev, me).is_empty(),
        "the player is never damaged:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `BreakDoorGoal.canUse` (`BreakDoorGoal.java:36`) ANDs
///   `getGameRules().get(GameRules.MOB_GRIEFING)`; `GameRules.java:56` —
///   `mob_griefing` defaults true. With the rule false the goal can never
///   start. Re-enabling the rule WHILE the trigger state is still live (the
///   zombie pressed at the door with the attack path unfinished and the
///   target inside its ~60-tick LOS memory, `TargetGoal.java:62-66` +
///   `Mob.java:791-807` full-pass counting) makes `canUse` pass on the next
///   full pass (`GoalSelector.java:104-130`) — the SAME zombie starts the
///   break.
/// PATH: HARD pocket scene, door OPEN, `gamerule mob_griefing false` before
///   the summon -> zombie acquires (aggressive flag) -> close the door ->
///   reached-doorway evidence -> phase-1 zeros (the gated window) -> 12-tick
///   hold (inside the LOS-memory window: close+~16 < close+~62) ->
///   `gamerule mob_griefing true` -> bounded wait for stage 0 (<=30).
/// EXPECT: during the false phase: zero BlockDestruction/1019/1021/2001/
///   swings for the zombie, zero block-state observations at the door, both
///   halves mirrored closed — while the zombie provably stands in the
///   door-approach band; after the flip: a stage-0 packet for the SAME
///   zombie at the UPPER half within 30 ticks and the door still intact
///   (no block-state observation) at that point.
/// WHY: the flip isolates the gamerule as the ONLY changed variable — the
///   same zombie, position, door, path and difficulty go from silent to
///   breaking.
/// DETECTS: a backend that ignores mobGriefing for door breaking; a backend
///   that breaks anyway; a backend where the trigger never goes live (the
///   reached-doorway precondition fails first); a backend where the flip
///   cannot restart a gated break.
/// LIMITS: the phase-2 window (30 ticks) relies on the target still being
///   held (LOS memory ~60 ticks from the close — support self-check and
///   `TargetGoal.java:62-66` counted on full passes); a delay past the
///   memory would leave the zombie idle-pressed with a null path, and
///   `canUse` needs a live path — the row would then fail loudly (investigate,
///   never widen silently); acquisition window 150 (P(miss) ~ 5.4e-8).
async fn scenario_griefing_gate_and_flip(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let ds = door_states();
    build_scene(b, &c, "oak_door", true).await;
    set_difficulty(b, &c, "hard", DIFFICULTY_HARD).await;
    set_griefing(b, &c, "false").await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_open),
        "PRECONDITION: lower half mirrored as open oak_door"
    );
    let z = summon_zombie(b, &c, ZOMBIE_NBT).await;
    let me = c.entity();
    wait_aggressive(b, &c, z.id, 150).await;
    set_door(b, &c, "oak_door", false).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_closed),
        "PRECONDITION: the closed lower half mirrored"
    );

    // Phase 1: gated — the zombie reaches the door and nothing happens.
    let m1 = c.mark();
    wait_reached_door(b, &c, z.id, 300).await;
    b.tick_bulk(12).await;
    let ev_p1 = c.events_since(m1);
    assert!(
        block_destructions(&ev_p1, z.id).is_empty(),
        "mobGriefing false must block the break entirely \
         (BreakDoorGoal.java:36) even with the zombie at the door:\n{}",
        fmt_events(&ev_p1)
    );
    for kind in [
        LEVEL_EVENT_ZOMBIE_WOODEN_DOOR,
        LEVEL_EVENT_ZOMBIE_DOOR_CRASH,
        LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK,
    ] {
        assert!(
            level_events_full(&ev_p1, kind).is_empty(),
            "no LevelEvent {kind} while mobGriefing is false:\n{}",
            fmt_events(&ev_p1)
        );
    }
    let swings: Vec<_> = swing_animations(&ev_p1)
        .into_iter()
        .filter(|(_, _, e, _, _, _)| *e == z.id)
        .collect();
    assert!(
        swings.is_empty(),
        "no swings while gated:\n{}",
        fmt_events(&ev_p1)
    );
    assert!(
        block_updates_at(&ev_p1, DOOR_LOWER).is_empty()
            && block_updates_at(&ev_p1, DOOR_UPPER).is_empty(),
        "the door is untouched while gated:\n{}",
        fmt_events(&ev_p1)
    );
    assert_eq!(mirrored_block(&c, DOOR_LOWER), Some(ds.oak_lower_closed));
    assert_eq!(mirrored_block(&c, DOOR_UPPER), Some(ds.oak_upper_closed));

    // Phase 2: the flip — the same zombie must start breaking while the
    // trigger state (path + collision + held target) is still live.
    let mf = c.mark();
    set_griefing(b, &c, "true").await;
    step_until(
        b,
        &c,
        mf,
        30,
        "the break starts after re-enabling mobGriefing (same zombie)",
        |ev| {
            block_destructions(ev, z.id)
                .iter()
                .any(|(_, _, _, p)| *p == 0)
        },
    )
    .await;
    let ev2 = c.events_since(mf);
    let d0 = block_destructions(&ev2, z.id)
        .into_iter()
        .find(|(_, _, _, p)| *p == 0)
        .expect("stage 0 after the flip");
    assert_eq!(
        d0.2, DOOR_UPPER,
        "the restarted break keys on the upper half again"
    );
    assert!(
        block_updates_at(&ev2, DOOR_LOWER).is_empty()
            && block_updates_at(&ev2, DOOR_UPPER).is_empty(),
        "the door is still intact when the restarted break begins:\n{}",
        fmt_events(&ev2)
    );
    assert!(
        damage_ticks(&ev_p1, me).is_empty(),
        "the player is never damaged:\n{}",
        fmt_events(&ev_p1)
    );
    c.assert_healthy();
}

/// VANILLA: `BreakDoorGoal.canContinueToUse` (`BreakDoorGoal.java:45-48`)
///   re-checks on the FULL-pass cleanup (`GoalSelector.java:90-102`, every
///   2 server ticks, `Mob.java:791-807`): `breakTime <= getDoorBreakTime()
///   && !isOpen() && doorPos.closerToCenterThan(mob.position(), 2.0) &&
///   isValidDifficulty(...)` — **no `MOB_GRIEFING` predicate** (contrast
///   `canUse` `:36`, which ANDs `getGameRules().get(GameRules.MOB_GRIEFING)`;
///   `GameRules.java:56` — default true). The rule gates STARTING a break,
///   not CONTINUING one: flipping `mob_griefing false` mid-break must NOT
///   stop it — stages 5..10 keep the exact cadence and the removal cascade
///   still runs at R=S+239. The removal's DROP is not gated either: the
///   `BreakDoorGoal.tick` destroy/pop path has no griefing check (the
///   MOB_GRIEFING consumers are explosion/fireball block destruction,
///   wither roses, armor-stand damage and loot pickup — none on this path).
/// PATH: HARD pocket scene, door OPEN -> zombie acquires (aggressive flag)
///   -> close the door -> the break runs to stage 4 at S+95 (exact tick
///   proven) -> `gamerule mob_griefing false` (mid-break flip; console
///   commands process while the stock server is frozen) -> wait for the
///   removal marker (2001@upper data air) -> the stop stage (-1) -> 2-tick
///   settle.
/// EXPECT: stage 4 exactly at S+95; the FULL destruction sequence is exactly
///   stages 0..10 at S+24k-1 plus ONE -1 at S+242 and nothing else — in
///   particular NO -1 before R=S+239 (the flip did not abort); the removal
///   cascade at R: exactly one 1021 (upper, data 0), exactly two 2001
///   (lower data=oak_lower_closed, upper data=air), direct-packet order
///   stage10 < 2001@lower < 1021 < 2001@upper, exactly one drop (oak_door
///   x1, bounded pop, AddEntity within [R,R+2]), one air observation per
///   half within [R,R+2]; the player is never damaged.
/// WHY: the continue-side asymmetry is the contract. A backend that
///   re-checks MOB_GRIEFING in canContinueToUse (a natural implementation
///   mistake) passes the start-side griefing row but aborts HERE — the
///   difficulty-abort row covers the continue-gate SHAPE for difficulty;
///   this row covers griefing's ABSENCE from the same line.
/// DETECTS: a backend that aborts the break on the griefing flip (wrong
///   continue-gate); a backend that gates the removal drop on griefing; a
///   backend that never completes the break after the flip.
/// LIMITS: the 1019/swing suites are owned by the main exact-sequence row —
///   not re-asserted here; the flip lands right after stage 4 (S+95 + <=3
///   polling ticks), far below R=S+239 — no race with completion; the
///   acquisition window (150, P(miss) ~ 5.4e-8) and the close-race margins
///   are the support self-check §3; residual west-drift flake (same
///   ungated-roll mechanism, ANY tick in S..S+242 — this row itself
///   observed one drift @S+136, `goals2_mutM4.log`, recorded INCONCLUSIVE
///   for the M4 control; area-doc flake table); after the removal the
///   zombie may
///   re-acquire through the broken doorway — the 2-tick settle ends ~S+244,
///   below the first possible attack ~S+257+ (main-row LIMITS).
async fn scenario_griefing_flip_mid_break_continues(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let ds = door_states();
    build_scene(b, &c, "oak_door", true).await;
    set_difficulty(b, &c, "hard", DIFFICULTY_HARD).await;
    let z = summon_zombie(b, &c, ZOMBIE_NBT).await;
    let me = c.entity();
    wait_aggressive(b, &c, z.id, 150).await;
    set_door(b, &c, "oak_door", false).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_closed),
        "PRECONDITION: the closed lower half mirrored"
    );
    let m = c.mark();

    // The break is demonstrably in progress: stage 4 at S+95 (exact).
    step_until(
        b,
        &c,
        m,
        1320,
        "the break reaches stage 4 (S+95) before the griefing flip",
        |ev| {
            block_destructions(ev, z.id)
                .iter()
                .any(|(_, _, _, p)| *p == 4)
        },
    )
    .await;
    let ev1 = c.events_since(m);
    let destr1 = block_destructions(&ev1, z.id);
    let s = destr1
        .iter()
        .find(|(_, _, _, p)| *p == 0)
        .expect("stage 0")
        .0;
    let t4 = destr1
        .iter()
        .find(|(_, _, _, p)| *p == 4)
        .expect("stage 4")
        .0;
    assert_eq!(
        t4,
        s + STAGE_INTERVAL as u64 * 4 - 1,
        "stage 4 must land exactly at S+95 before the flip"
    );

    // Flip the rule MID-BREAK: canContinueToUse has no griefing predicate.
    set_griefing(b, &c, "false").await;

    // The break must run to completion despite the flip: the removal marker
    // (2001@upper data air) then the stop stage (-1 at S+242).
    step_until(
        b,
        &c,
        m,
        300,
        "the break completes despite the griefing flip (LevelEvent 2001 \
         data 0 at the upper half)",
        |ev| {
            level_events_full(ev, LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK)
                .iter()
                .any(|(_, _, pos, data, _)| *pos == DOOR_UPPER && *data == ds.air)
        },
    )
    .await;
    step_until(
        b,
        &c,
        m,
        10,
        "the completed break sends the clearing stage -1 (S+242)",
        |ev| {
            block_destructions(ev, z.id)
                .iter()
                .any(|(_, _, _, p)| *p == -1)
        },
    )
    .await;
    b.tick(2).await;

    let ev = c.events_since(m);
    let r = s + REMOVAL_OFFSET as u64;

    // (a) The EXACT destruction sequence across the flip: stages 0..10 at
    //     S+24k-1 + ONE -1 at S+242, nothing else — no -1 before R, no
    //     missing or extra packet.
    let mut expected: Vec<(u64, [i32; 3], i8)> = vec![(s, DOOR_UPPER, 0)];
    for k in 1..=10i32 {
        expected.push((
            s + STAGE_INTERVAL as u64 * k as u64 - 1,
            DOOR_UPPER,
            k as i8,
        ));
    }
    expected.push((s + STOP_OFFSET as u64, DOOR_UPPER, -1));
    let destr = block_destructions(&ev, z.id);
    let got: Vec<(u64, [i32; 3], i8)> = destr.iter().map(|(t, _, pos, p)| (*t, *pos, *p)).collect();
    assert_eq!(
        got,
        expected,
        "the griefing flip must NOT perturb the break — full sequence from \
         zombie {} (S={s}, flip right after S+95, R={r}):\n{}",
        z.id,
        fmt_events(&ev)
    );
    assert!(
        !destr.iter().any(|(t, _, _, p)| *p == -1 && *t < r),
        "no stop stage -1 before the removal tick R={r}: a running break \
         ignores the griefing rule (canContinueToUse has no MOB_GRIEFING \
         predicate, BreakDoorGoal.java:45-48)"
    );

    // (b) The removal cascade at R is unconditional (the tick destroy/pop
    //     path has no griefing check).
    let e1021 = level_events_full(&ev, LEVEL_EVENT_ZOMBIE_DOOR_CRASH);
    assert_eq!(
        e1021.len(),
        1,
        "exactly one 1021 despite the flip:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (e1021[0].0, e1021[0].2, e1021[0].3, e1021[0].4),
        (r, DOOR_UPPER, 0, false),
        "1021 at the removal tick, upper half, data 0, non-global"
    );
    let e2001 = level_events_full(&ev, LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK);
    assert_eq!(
        e2001.len(),
        2,
        "exactly two 2001 despite the flip:\n{}",
        fmt_events(&ev)
    );
    let lower_2001 = e2001
        .iter()
        .find(|(_, _, pos, _, _)| *pos == DOOR_LOWER)
        .expect("2001@lower");
    let upper_2001 = e2001
        .iter()
        .find(|(_, _, pos, _, _)| *pos == DOOR_UPPER)
        .expect("2001@upper");
    assert_eq!(
        (lower_2001.0, lower_2001.3, lower_2001.4),
        (r, ds.oak_lower_closed, false),
        "2001@lower data = the PRE-removal oak_lower_closed id"
    );
    assert_eq!(
        (upper_2001.0, upper_2001.3, upper_2001.4),
        (r, ds.air, false),
        "2001@upper data = air id 0 (post-removal read, BreakDoorGoal.java:77)"
    );
    let d10 = destr
        .iter()
        .find(|(_, _, _, p)| *p == 10)
        .expect("stage 10");
    let items = adds_of(&ev, "item");
    assert_eq!(
        items.len(),
        1,
        "exactly one item AddEntity despite the flip:\n{}",
        fmt_events(&ev)
    );
    assert!(
        items[0].0 >= r && items[0].0 <= r + 2,
        "the drop lands within [R, R+2]: tick {}",
        items[0].0
    );
    assert!(
        d10.1 < lower_2001.1 && lower_2001.1 < e1021[0].1 && e1021[0].1 < upper_2001.1,
        "removal-tick direct order stage10 < 2001@lower < 1021 < 2001@upper \
         by seq: d10={} 2001lo={} 1021={} 2001up={}",
        d10.1,
        lower_2001.1,
        e1021[0].1,
        upper_2001.1
    );
    let drops = dropped_items(&ev);
    assert_eq!(
        drops.len(),
        1,
        "exactly one dropped item despite the flip (the pop path is not \
         griefing-gated):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        drops[0].2.item,
        vanilla::item_id("oak_door"),
        "dropped item is oak_door"
    );
    assert_eq!(drops[0].2.count, 1, "exactly one oak_door drops");
    assert!(
        (drops[0].1[0] - 0.5).abs() <= 0.3 && (drops[0].1[2] - 0.5).abs() <= 0.3,
        "drop pops within the lower-half cell (+-0.25 randomised): {:?}",
        drops[0].1
    );

    // (c) Both halves -> air: exactly one observation each within [R, R+2]
    //     (stock batches the two same-section changes into one SectionBlocks;
    //     SmolMC may emit per-block updates — the unified reader covers both).
    let up = block_updates_at(&ev, DOOR_UPPER);
    let lo = block_updates_at(&ev, DOOR_LOWER);
    assert_eq!(
        up.len(),
        1,
        "exactly one block-state observation at the upper half:\n{}",
        fmt_events(&ev)
    );
    assert!(
        up[0].0 >= r && up[0].0 <= r + 2 && up[0].1 == ds.air,
        "upper-half state observation is air within [R, R+2]: {:?}",
        up[0]
    );
    assert_eq!(
        lo.len(),
        1,
        "exactly one block-state observation at the lower half (no orphan \
         half):\n{}",
        fmt_events(&ev)
    );
    assert!(
        lo[0].0 >= r && lo[0].0 <= r + 2 && lo[0].1 == ds.air,
        "lower-half state observation is air within [R, R+2]: {:?}",
        lo[0]
    );

    // (d) The player is never damaged (the window ends ~S+244; the first
    //     possible post-break attack is ~S+257+ — main-row LIMITS).
    assert!(
        damage_ticks(&ev, me).is_empty(),
        "the player is never damaged:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `canContinueToUse` (`BreakDoorGoal.java:45-48`) ANDs
///   `!this.isOpen()` — `DoorInteractGoal.isOpen` (`:28-41`) reads the OPEN
///   property of the block at `doorPos`. Opening the door mid-break (a
///   player opening it; stock `/setblock` places regardless of entity
///   presence — `BlockInput.place:77-84` -> setBlock, no collision check)
///   makes the next FULL-pass cleanup (`GoalSelector.java:90-102`) fail the
///   continue gate -> `stop()` (`BreakDoorGoal.java:51-53`) sends
///   `destroyBlockProgress(id, doorPos, -1)`. `canUse`'s own `!isOpen`
///   (`:36`) additionally prevents a restart while the door stays open.
/// PATH: HARD pocket scene, door OPEN -> zombie acquires (aggressive flag)
///   -> close the door -> the break runs to stage 4 at S+95 (exact tick
///   proven) -> `set_door` OAK OPEN (the mid-break fixture flip) -> 6
///   settle ticks.
/// EXPECT: stage 4 exactly at S+95; a stage -1 packet within [t_open,
///   t_open+3] of the first client-visible open flip (the 2-tick cleanup
///   parity plus slack — the difficulty-abort row's bound); the destruction
///   list ends at that -1 (no stage 5+ and nothing after it); both halves
///   stay mirrored OPEN (a zombie never setOpen — `OpenDoorGoal` is raid-gated
///   and never registered for zombies); every block-state observation at
///   the halves inside the window carries the OPEN state id — never air (no
///   removal); zero 1021/2001 level events; zero item AddEntity; the player
///   is never damaged.
/// WHY: the `!isOpen` continue branch is an independent predicate on the
///   same `canContinueToUse` line as the difficulty check. A backend that
///   drops it would break through a player-opened door — and would pass all
///   eight earlier rows (the difficulty-abort row covers the OTHER
///   continue-gate predicate).
/// DETECTS: a backend that keeps breaking through an opened door (missing
///   `!isOpen` continue branch); a backend that removes the door anyway; a
///   backend whose zombie could open/close doors itself (mirrored-open
///   anchor); a backend that never sends the stop stage.
/// LIMITS: the open flip is a fixture (`set_door`), not player input — the
///   wire contract under test (continue gate + stop stage) is identical;
///   after -1 the zombie may re-acquire through the open doorway, but the
///   6-tick settle ends ~t_open+9 — the zombie (pressed at -0.3, chase
///   speed 0.23) cannot reach melee contact (~1.9) within it; the
///   acquisition window (150) + close-race margins are the support
///   self-check §3; residual west-drift flake (same ungated-roll mechanism,
///   ANY tick in S..S+242 — area-doc flake table; no drift observed in its
///   two stock runs D2/M5).
async fn scenario_open_door_mid_break_aborts(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let ds = door_states();
    build_scene(b, &c, "oak_door", true).await;
    set_difficulty(b, &c, "hard", DIFFICULTY_HARD).await;
    let z = summon_zombie(b, &c, ZOMBIE_NBT).await;
    let me = c.entity();
    wait_aggressive(b, &c, z.id, 150).await;
    set_door(b, &c, "oak_door", false).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_closed),
        "PRECONDITION: the closed lower half mirrored"
    );
    let m = c.mark();

    // The break is demonstrably in progress: stage 4 at S+95 (exact).
    step_until(
        b,
        &c,
        m,
        1320,
        "the break reaches stage 4 (S+95) before the door is opened",
        |ev| {
            block_destructions(ev, z.id)
                .iter()
                .any(|(_, _, _, p)| *p == 4)
        },
    )
    .await;
    let ev1 = c.events_since(m);
    let destr1 = block_destructions(&ev1, z.id);
    let s = destr1
        .iter()
        .find(|(_, _, _, p)| *p == 0)
        .expect("stage 0")
        .0;
    let t4 = destr1
        .iter()
        .find(|(_, _, _, p)| *p == 4)
        .expect("stage 4")
        .0;
    assert_eq!(
        t4,
        s + STAGE_INTERVAL as u64 * 4 - 1,
        "stage 4 must land exactly at S+95 before the open"
    );

    // Open the door MID-BREAK (fixture flip — the player-open wire contract
    // is the same continue-gate evaluation).
    let md = c.mark();
    set_door(b, &c, "oak_door", true).await;
    let t_open = block_updates_at(&c.events_since(md), DOOR_LOWER)
        .first()
        .expect("the open flip must produce a lower-half block update")
        .0;
    b.tick(6).await;

    let ev = c.events_since(m);
    let destr = block_destructions(&ev, z.id);

    // (a) The stop stage -1 within the cleanup-parity bound of the flip.
    let stop = destr.iter().find(|(_, _, _, p)| *p == -1).expect(
        "the opened door must abort the break with the stop stage -1 \
                  (canContinueToUse's !isOpen branch, BreakDoorGoal.java:45-48 \
                  -> stop() :51-53)",
    );
    assert!(
        stop.0 >= t_open && stop.0 <= t_open + 3,
        "stage -1 at {} must follow the open flip at {t_open} within the \
         cleanup-parity bound [0,3]",
        stop.0
    );
    assert_eq!(
        destr.last().expect("non-empty").3,
        -1,
        "no destruction packet may follow the stop stage"
    );
    assert!(
        !destr[..destr.len() - 1].iter().any(|(_, _, _, p)| *p > 4),
        "no stage beyond 4 may follow the abort:\n{}",
        fmt_events(&ev)
    );

    // (b) The door is NOT removed: both halves stay mirrored OPEN, and every
    //     in-window block-state observation carries the OPEN state id.
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_open),
        "the lower half stays mirrored OPEN (a zombie never setOpen)"
    );
    assert_eq!(
        mirrored_block(&c, DOOR_UPPER),
        Some(ds.oak_upper_open),
        "the upper half stays mirrored OPEN"
    );
    let lo = block_updates_at(&c.events_since(md), DOOR_LOWER);
    let up = block_updates_at(&c.events_since(md), DOOR_UPPER);
    assert!(
        !lo.is_empty() && lo.iter().all(|(_, d)| *d == ds.oak_lower_open),
        "the only lower-half observations in the window are the OPEN flip \
         (never air):\n{:?}",
        lo
    );
    assert!(
        !up.is_empty() && up.iter().all(|(_, d)| *d == ds.oak_upper_open),
        "the only upper-half observations in the window are the OPEN flip \
         (never air):\n{:?}",
        up
    );

    // (c) No removal side-effects: zero 1021/2001, zero item AddEntity.
    assert!(
        level_events_full(&ev, LEVEL_EVENT_ZOMBIE_DOOR_CRASH).is_empty()
            && level_events_full(&ev, LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK).is_empty(),
        "no 1021/2001 for an aborted break:\n{}",
        fmt_events(&ev)
    );
    assert!(
        adds_of(&ev, "item").is_empty(),
        "no drop for an aborted break:\n{}",
        fmt_events(&ev)
    );

    // (d) The player is never damaged (settle ends ~t_open+9; melee contact
    //     is unreachable — LIMITS).
    assert!(
        damage_ticks(&ev, me).is_empty(),
        "the player is never damaged:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `DoorInteractGoal.canUse` (`DoorInteractGoal.java:63-70`)
///   requires `DoorBlock.isWoodenDoor(level, doorPos)`; `DoorBlock.java:241-
///   250` — wooden iff `type().canOpenByHand()` (oak yes, iron no).
///   Independently, the pathfinder never routes through a closed IRON door
///   (`world/level/pathfinder/WalkNodeEvaluator.java`, cited below as
///   `:NNN`): `:552` maps a closed non-wooden door to `DOOR_IRON_CLOSED`,
///   `PathType.java:11` gives it malus -1, the `DOOR_WOOD_CLOSED`->
///   `WALKABLE_DOOR` conversion (`:425`) applies ONLY to wooden doors, and
///   `isNeighborValid` (`:170-172`) rejects a negative-malus neighbour
///   from a walkable node — so even a `CanBreakDoors:true` zombie (whose
///   `canOpenDoors` IS set) cannot path to or through an iron door, let
///   alone break it.
/// PATH (phase 1): pocket scene with the closed-able IRON door OPEN ->
///   HARD -> zombie A summon `{CanBreakDoors:true}` -> acquisition over the
///   open iron doorway (aggressive flag) -> close the iron door -> A's
///   recomputePath FAILS (iron impassable) -> A stops west of the door ->
///   600-tick window.
/// EXPECT (phase 1): zero BlockDestruction/1019/1021/2001/swings for A,
///   zero block-state observations at the door cells, A's synced x stays
///   < -0.25 (the door column was never entered), both halves mirrored iron
///   closed, A tracked.
/// PATH (phase 2 control): clear both halves to air (stock's
///   `BlockInput.place:77-84` neighbour-shape transform would otherwise
///   make a direct iron->oak setblock settle as iron-with-open — support
///   `set_door` doc, `goals2_diag4.log`), then swap the SAME cells to a
///   closed-able OAK door (open) -> summon zombie B with the identical NBT
///   at the identical spawn -> B acquires -> close the oak door -> B's
///   re-path succeeds (WALKABLE_DOOR) -> B's break starts.
/// EXPECT (phase 2): the swap mirrors as open oak (precondition), and B
///   then produces a stage-0 packet at the UPPER half within 120 ticks.
/// WHY: the control proves the phase-1 negative was the door TYPE, not the
///   setup — same scene, same gamerules, same difficulty, same NBT; only the
///   block changes. A FRESH zombie drives the control because phase-1 zombie
///   A's navigation path died with the target memory (idle-pressed zombies
///   have no live path, and `canUse` requires one) — documented, and A's
///   packets are id-filtered out of every control assertion.
/// DETECTS: a backend that breaks iron doors (isWoodenDoor gate missing); a
///   backend whose zombie paths through iron (pathfinder gate missing); a
///   backend that would never break even oak (the control fails first).
/// LIMITS: phase-1 zombie A is REMOVED before the swap (stock-only
/// `/kill @e[type=minecraft:zombie]` — SmolMC's selector layer resolves
/// players only) so it cannot re-engage the swapped door: D2 showed A
/// attacking the player the moment the oak door opened
/// (`goals2_stockD2.log`, DamageEvent cause/direct = A's id) and D6 showed
/// A's body blocking B at x ≈ −1.0 while A itself broke the door
/// (`goals2_stockD6.log`). Consequence: the phase-2 window carries NO
/// player-damage anchor (B cannot acquire through the closed oak door in
/// 120 ticks; the control needs no damage proof); the phase-1 anchor stands
/// (A provably harmless behind the closed iron door). The phase-2 window
/// relies on the same acquisition + close-the-door race margins as the main
/// row (support self-check §3, §5). SmolMC side note: the kill is
/// STOCK-ONLY, so on the SmolMC twin A remains in the scene and HOSTILE
/// through phase 2 — `goals2_smol6.log` shows A attacking the player during
/// the phase-2 window (DamageEvent cause/direct = A's entity id at
/// t624/t644/t664). That does NOT mask the row's first failure: B's
/// stage-0 wait is the intended RED point (ENT-01 holds regardless of A).
async fn scenario_iron_door_control_swap(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let me = c.entity();
    let ds = door_states();
    build_scene(b, &c, "iron_door", true).await;
    set_difficulty(b, &c, "hard", DIFFICULTY_HARD).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.iron_lower_open),
        "PRECONDITION: lower half mirrored as open iron_door"
    );
    assert_eq!(
        mirrored_block(&c, DOOR_UPPER),
        Some(ds.iron_upper_open),
        "PRECONDITION: upper half mirrored as open iron_door"
    );
    let a = summon_zombie(b, &c, ZOMBIE_NBT).await;
    wait_aggressive(b, &c, a.id, 150).await;
    set_door(b, &c, "iron_door", false).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.iron_lower_closed),
        "PRECONDITION: lower half mirrored as closed iron_door"
    );
    assert_eq!(
        mirrored_block(&c, DOOR_UPPER),
        Some(ds.iron_upper_closed),
        "PRECONDITION: upper half mirrored as closed iron_door"
    );

    // Phase 1: the iron door is impassable — A stops west of it, silently.
    let m = c.mark();
    let p0 = synced_pos(&c, a.id).expect("zombie position synced");
    b.tick_bulk(600).await;
    let ev = c.events_since(m);
    let p1 = synced_pos(&c, a.id).expect("zombie still tracked");
    assert!(
        (p1[0] - p0[0]).abs() <= 3.0 && p1[0] < NEVER_PAST_X,
        "the zombie must never reach the iron door (DOOR_IRON_CLOSED is \
         impassable even with canOpenDoors): close-time {p0:?} vs end {p1:?}"
    );
    assert!(
        block_destructions(&ev, a.id).is_empty(),
        "an iron door is never broken (isWoodenDoor gate):\n{}",
        fmt_events(&ev)
    );
    for kind in [
        LEVEL_EVENT_ZOMBIE_WOODEN_DOOR,
        LEVEL_EVENT_ZOMBIE_DOOR_CRASH,
        LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK,
    ] {
        assert!(
            level_events_full(&ev, kind).is_empty(),
            "no LevelEvent {kind} against an iron door:\n{}",
            fmt_events(&ev)
        );
    }
    let swings: Vec<_> = swing_animations(&ev)
        .into_iter()
        .filter(|(_, _, e, _, _, _)| *e == a.id)
        .collect();
    assert!(
        swings.is_empty(),
        "no swings against an iron door:\n{}",
        fmt_events(&ev)
    );
    assert!(
        block_updates_at(&ev, DOOR_LOWER).is_empty()
            && block_updates_at(&ev, DOOR_UPPER).is_empty(),
        "the iron door is untouched:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(mirrored_block(&c, DOOR_LOWER), Some(ds.iron_lower_closed));
    assert_eq!(mirrored_block(&c, DOOR_UPPER), Some(ds.iron_upper_closed));
    assert!(
        c.st().entities.contains_key(&a.id),
        "zombie A still tracked"
    );
    assert!(
        damage_ticks(&ev, me).is_empty(),
        "the player is never damaged in the phase-1 window:\n{}",
        fmt_events(&ev)
    );

    // Scene hygiene before the swap — STOCK ONLY. Phase-1 zombie A stays
    // in the scene and re-engages the swapped door the instant it lands:
    // D2 (`goals2_stockD2.log`) A re-acquired through the opened oak
    // doorway and attacked the player (DamageEvent cause/direct = A's id);
    // D6 (`goals2_stockD6.log`) A's body parked at the door face
    // (x ≈ −0.3, AABB x ∈ [−0.6, 0]) BLOCKED B — B crawled to x ≈ −1.0
    // (zero-delta MoveEntity tail t824..t846) and never started its break
    // inside the window, while A itself ran stages 0-4 on the same door
    // (id-filtered out of the control assertions). Removing A isolates B.
    // SmolMC's command-target layer resolves PLAYERS ONLY (`commands/mod.rs`
    // `entities()` doc; `commands/handlers.rs:112` `Filter::Type(ty)` ≡
    // `ty == "player"`), so the selector would fail there with
    // `argument.entity.notfound.entity` — it is skipped on SmolMC, where no
    // door-break AI exists to contend (the ENT-01 defect this row reports)
    // and the twin needs no hygiene.
    if let Backend::Stock(s) = b {
        let m = s.mark();
        s.command("kill @e[type=minecraft:zombie]");
        s.wait_line(
            m,
            |l| l.contains("Killed"),
            std::time::Duration::from_secs(30),
            "kill phase-1 zombie A before the oak swap",
        )
        .await;
    }

    // Phase 2: the control — swap the same cells to oak and let a fresh
    // identically-flagged zombie run the identical trigger sequence. The
    // swap MUST clear to air first: stock's `BlockInput.place:77-84` runs
    // the requested state through `updateFromNeighbourShapes` against the
    // existing iron pair, so a direct iron->oak setblock settles as
    // iron-with-open (state 8522; `goals2_diag4.log`, support `set_door`
    // doc). Air placement is clean (`place:80-82` air fallback).
    clear_door(b).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.air),
        "PRECONDITION: the swap cleared the lower half to air"
    );
    set_door(b, &c, "oak_door", true).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_open),
        "PRECONDITION: the swap mirrored the lower half as open oak"
    );
    assert_eq!(
        mirrored_block(&c, DOOR_UPPER),
        Some(ds.oak_upper_open),
        "PRECONDITION: the swap mirrored the upper half as open oak"
    );
    let zb = summon_zombie(b, &c, ZOMBIE_NBT).await;
    wait_aggressive(b, &c, zb.id, 150).await;
    set_door(b, &c, "oak_door", false).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_closed),
        "PRECONDITION: the control door mirrored closed"
    );
    let mc = c.mark();
    step_until(
        b,
        &c,
        mc,
        120,
        "the SAME scene with oak instead of iron starts a fresh zombie's break",
        |ev| {
            block_destructions(ev, zb.id)
                .iter()
                .any(|(_, _, _, p)| *p == 0)
        },
    )
    .await;
    let ev2 = c.events_since(mc);
    let d0 = block_destructions(&ev2, zb.id)
        .into_iter()
        .find(|(_, _, _, p)| *p == 0)
        .expect("stage 0 after the oak swap");
    assert_eq!(d0.2, DOOR_UPPER, "the control break keys on the upper half");
    // NOTE: no player-damage anchor in phase 2 — A is removed above (stock
    // hygiene) and B cannot acquire the player through the CLOSED oak door
    // inside the window (LOS blocked by the door block; the break needs
    // ≥240 ticks from stage 0 while the window is 120). The phase-1 damage
    // anchor above is the row's harmlessness proof for the iron phase.
    c.assert_healthy();
}

/// VANILLA: without the `CanBreakDoors` NBT the goal is never registered
///   (`Zombie.java:155-170` only runs via `setCanBreakDoors`, fed by
///   `readAdditionalSaveData` `Zombie.java:378-383` — `input.getBooleanOr
///   ("CanBreakDoors", false)` — or the finalizeSpawn rolls
///   `Zombie.java:458,509-516`, which never run for a `/summon` with NBT:
///   `SummonCommand.java:46,66-71` passes finalize=false) AND
///   `navigation.setCanOpenDoors(true)` never happens, so
///   `world/level/pathfinder/WalkNodeEvaluator.java:425` does NOT convert `DOOR_WOOD_CLOSED`: with
///   malus -1 (`PathType.java:11`) the closed door cell is impassable
///   (`isNeighborValid`, `world/level/pathfinder/WalkNodeEvaluator.java:170-172`) and the zombie
///   cannot reach or break the door at all — even on HARD.
/// PATH: pocket scene, closed oak door from the start -> HARD -> summon
///   `{}` (no CanBreakDoors) -> 600-tick window.
/// EXPECT: zero break packets, ZERO aggressive-flag updates for the zombie
///   (the closed door blocks LOS — no acquisition, no attack goal), the
///   zombie's synced x stays < -0.25 (the door column was never entered),
///   zero block-state observations at the door cells, both halves mirrored
///   closed, zombie tracked.
/// WHY: this row isolates the NBT/pathfinding gate: even on HARD with a
///   reachable player five blocks away, a zombie without the flag neither
///   paths through the closed door nor breaks it. The positive control (same
///   scene WITH the flag breaking) is the HARD row in
///   `edge_ai_goals2_break.rs`.
/// DETECTS: a backend that breaks doors without the flag; a backend whose
///   zombie paths through a closed wooden door without canOpenDoors.
/// LIMITS: the trigger evidence here is negative by nature (no flag, no
///   crossing, no packets) — the cross-row control carries the positive
///   proof; the window is 600 ticks (stroll rolls inside the pocket/mid
///   cells are legitimate and cannot cross the impassable door).
async fn scenario_without_nbt_no_progress(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let ds = door_states();
    build_scene(b, &c, "oak_door", false).await;
    set_difficulty(b, &c, "hard", DIFFICULTY_HARD).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_closed),
        "PRECONDITION: lower half mirrored as closed oak_door"
    );
    let z = summon_zombie(b, &c, BARE_NBT).await;
    let p0 = synced_pos(&c, z.id).expect("zombie position synced with AddEntity");
    let m = c.mark();
    b.tick_bulk(600).await;
    let ev = c.events_since(m);
    let p1 = synced_pos(&c, z.id).expect("zombie still tracked");
    assert!(
        (p1[0] - p0[0]).abs() <= 3.0 && p1[0] < NEVER_PAST_X,
        "a zombie WITHOUT CanBreakDoors cannot path through the closed door \
         (DOOR_WOOD_CLOSED stays malus -1): spawn {p0:?} vs {p1:?}"
    );
    assert!(
        block_destructions(&ev, z.id).is_empty(),
        "no break progress without the flag:\n{}",
        fmt_events(&ev)
    );
    for kind in [
        LEVEL_EVENT_ZOMBIE_WOODEN_DOOR,
        LEVEL_EVENT_ZOMBIE_DOOR_CRASH,
        LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK,
    ] {
        assert!(
            level_events_full(&ev, kind).is_empty(),
            "no LevelEvent {kind} without the flag:\n{}",
            fmt_events(&ev)
        );
    }
    let swings: Vec<_> = swing_animations(&ev)
        .into_iter()
        .filter(|(_, _, e, _, _, _)| *e == z.id)
        .collect();
    assert!(
        swings.is_empty(),
        "no swings without the flag:\n{}",
        fmt_events(&ev)
    );
    assert!(
        !aggressive_seen(&ev, z.id),
        "no acquisition/attack goal without LOS through the closed door \
         (the door blocks the collider raycast):\n{}",
        fmt_events(&ev)
    );
    assert!(
        block_updates_at(&ev, DOOR_LOWER).is_empty()
            && block_updates_at(&ev, DOOR_UPPER).is_empty(),
        "the door is untouched:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(mirrored_block(&c, DOOR_LOWER), Some(ds.oak_lower_closed));
    assert_eq!(mirrored_block(&c, DOOR_UPPER), Some(ds.oak_upper_closed));
    assert!(c.st().entities.contains_key(&z.id), "zombie still tracked");
    c.assert_healthy();
}

dual! {
    easy_zombie_with_can_break_doors_makes_no_progress_at_a_closed_door => scenario_easy_no_progress();
    normal_zombie_with_can_break_doors_makes_no_progress_at_a_closed_door => scenario_normal_no_progress();
    hard_zombie_aborts_a_running_door_break_when_difficulty_drops_below_hard => scenario_difficulty_drop_aborts_the_break();
    mob_griefing_false_blocks_the_break_and_re_enabling_it_starts_the_same_zombie => scenario_griefing_gate_and_flip();
    hard_zombie_door_break_continues_through_a_mid_break_mob_griefing_flip => scenario_griefing_flip_mid_break_continues();
    hard_zombie_door_break_aborts_with_stop_stage_when_the_door_is_opened_mid_break => scenario_open_door_mid_break_aborts();
    iron_door_is_never_broken_and_swapping_the_same_scene_to_oak_starts_a_fresh_flagged_zombie => scenario_iron_door_control_swap();
    zombie_without_the_can_break_doors_nbt_never_reaches_or_breaks_a_closed_door_on_hard => scenario_without_nbt_no_progress();
}
