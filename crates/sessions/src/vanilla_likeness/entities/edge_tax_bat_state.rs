//! `edge_tax_bat` STATE laws — the spawn-rest ladder (B-D1), the
//! ceiling-hold + NoAI freeze pair, and the peaceful gating contrast
//! (the bat IS peaceful-allowed). Every row is a stock-only witness under
//! the uniform ENT-edge_bat-01 mask (`edge_tax_bat_support::require_bat_surface`).
//! Status: AWAITING VALIDATION.
//!
//! Wire-index inventory, D-ledger (B-D1/B-D2/B-D3) and the exclusion
//! mechanism wording live in `edge_tax_bat_support.rs`.

use super::edge_ai_goals2_support::level_events_full;
use super::edge_breed_support::set_difficulty;
use super::edge_phys_support::{GROUND, setblock};
use super::edge_tax_bat_support::*;
use super::edge_tax_equine_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::MetaValue;

/// VANILLA: the spawn-rest ladder (D-ledger B-D1). `/summon` ALWAYS loads
/// through `EntityType.loadEntityRecursive` with a copied tag (the no-NBT
/// overloads pass `new CompoundTag()` — `SummonCommand.java:42/:44`), so
/// `readAdditionalSaveData` (`Bat.java:211-214`) `set`s the raw `BatFlags`
/// byte (`getByteOr` default 0) AFTER the ctor rested the bat
/// (`Bat.java:45-47`) → absent/`0b` = AWAKE at spawn; ONLY `BatFlags:1b`
/// rests. An awake bat in open air runs the flight branch (`Bat.java:156-
/// 180`) — NO wake, NO 1025, in ANY geometry; a resting bat in open air
/// wakes unconditionally on its FIRST server tick (`Bat.java:150-155` →
/// `levelEvent(null, 1025, pos, 0)` = `SOUND_BAT_LIFTOFF`,
/// `LevelEvent.java:27`, broadcast radius 64 `ServerLevel.java:1173-1184`).
/// Wire shape (B-D2/B-D3): the pairing omits default values and the first
/// `sendChanges` re-sends the dirty ones (`ServerEntity.java:97/:331-341/
/// :410-417`); an entity added between ticks first ticks the NEXT tick
/// (round-2 stock trace: pairing t75 / wake t76).
/// PATH: three bats ≥8 blocks apart — plain / `BatFlags:1b` / `BatFlags:0b`
/// (all `PersistenceRequired:1b`), player far at [8.5,64,8.5]; window 8
/// ticks (round-2 probe P-A'/P-B' law, probe-nt58l5n0).
/// EXPECT: per bat (1025 attributed by block pos): plain + 0b → idx-16 ==
///   [(T, Byte(0))] EXACTLY (the single dirty resend; pairing omits the
///   default 0) + ZERO 1025 at their block; 1b → idx-16 == [Byte(1),
///   Byte(1), Byte(0)] with the transition at T+1 + exactly one 1025 at
///   [18,64,18] at T+1; the WHOLE window carries exactly one 1025. All:
///   idx-9 rows all 6.0 (MAX_HEALTH `Bat.java:98-100` — pairing + dirty
///   resend, no damage).
/// WHY: the 0b/absent equivalence is the B-D1 probe-red law — the memo's
///   "absent = resting" was wrong; shipping both pins the `set` semantics
///   (the `getByteOr` overwrite) against a future default change.
/// DETECTS: a summon that skips `readAdditionalSaveData` (the ctor rest
///   leaks → a 1025 for plain/0b), a wrong `BatFlags` default, a missing
///   wake 1025, a lost dirty-resend row, a wrong index.
/// LIMITS: the awake-at-spawn law is geometry-independent (open air has no
///   conductor — the unconditional-wake branch `Bat.java:150-155` runs
///   only while resting); the 1025 pos is the bat block pos
///   (`Bat.java:147/:153` blockPosition).
async fn sc_bat_spawn_state_ladder(b: &Backend) {
    require_bat_surface(b, "spawn-state ladder");
    let c = rig(b, "BatStateA", [8.5, GROUND, 8.5]).await;
    let m = c.mark();
    let (_, id_plain, _, _) = summon_wait_trim(
        b,
        &c,
        "bat",
        [10.5, GROUND, 10.5],
        "{PersistenceRequired:1b}",
    )
    .await;
    let (_, id_1b, _, _) = summon_wait_trim(
        b,
        &c,
        "bat",
        [18.5, GROUND, 18.5],
        "{BatFlags:1b,PersistenceRequired:1b}",
    )
    .await;
    let (_, id_0b, _, _) = summon_wait_trim(
        b,
        &c,
        "bat",
        [26.5, GROUND, 26.5],
        "{BatFlags:0b,PersistenceRequired:1b}",
    )
    .await;
    steps(b, 8).await;
    b.quiet().await;
    let ev = c.events_since(m);
    // The awake pair (plain + 0b): ONE dirty-resend Byte(0), zero 1025.
    for (id, pos) in [(id_plain, [10, 64, 10]), (id_0b, [26, 64, 26])] {
        let r = bat_flags_rows(&ev, id);
        assert_eq!(
            r.len(),
            1,
            "vanilla: an awake-at-spawn bat (plain/0b BatFlags — B-D1: the \
             load overwrites the ctor rest) pairs the single dirty-resend \
             row only (pairing omits the default 0 — ServerEntity.java:97/\
             :412), bat #{id} got {r:?}:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            r[0].1,
            MetaValue::Byte(0),
            "vanilla: the dirty-resend row is Byte(0) (the loaded value — \
             DATA_ID_FLAGS is a BYTE accessor):\n{}",
            fmt_events(&ev)
        );
        let all_lift = level_events_full(&ev, LIFTOFF);
        let mine: Vec<_> = all_lift
            .iter()
            .filter(|(_, _, p, _, _)| *p == pos)
            .collect();
        assert!(
            mine.is_empty(),
            "vanilla: an awake-at-spawn bat NEVER emits the wake 1025 (the \
             wake branch Bat.java:136-155 runs only while resting):\n{}",
            fmt_events(&ev)
        );
        let h = bat_health_rows(&ev, id);
        assert!(
            !h.is_empty() && h.iter().all(|(_, v)| *v == BAT_MAX_HEALTH),
            "vanilla: idx-9 pairs 6.0 (MAX_HEALTH Bat.java:98-100 — \
             pairing + dirty resend, B-D2), bat #{id} got {h:?}:\n{}",
            fmt_events(&ev)
        );
    }
    // The 1b bat: [1,1] at T, the transition + the 1025 BOTH at T+1.
    let r = bat_flags_rows(&ev, id_1b);
    assert_eq!(
        r.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Byte(1), MetaValue::Byte(1), MetaValue::Byte(0)],
        "vanilla: BatFlags:1b open air pairs [1,1] (pairing + dirty \
         resend) then transitions 1→0 on the wake tick (Bat.java:150-155):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (r[1].0, r[2].0),
        (r[0].0, r[0].0 + 1),
        "vanilla: pairing/resend at T, the transition at T+1 (B-D3 — an \
         entity added between ticks first ticks the NEXT tick), got {r:?}"
    );
    let lift = level_events_full(&ev, LIFTOFF);
    let mine: Vec<_> = lift
        .iter()
        .filter(|(_, _, p, _, _)| *p == [18, 64, 18])
        .collect();
    assert_eq!(
        mine.len(),
        1,
        "vanilla: the 1b bat emits exactly one wake 1025 at its block pos:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        mine[0].0,
        r[0].0 + 1,
        "vanilla: the wake 1025 rides the SAME tick as the 1→0 transition \
         (B-D3):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        lift.len(),
        1,
        "vanilla: the whole window carries exactly ONE 1025 — the two \
         awake-at-spawn bats never wake:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the ceiling-hold + NoAI freeze pair. (a) A resting bat under
/// a redstone conductor (stone above — `BlockBehaviour.java:462` default
/// `isCollisionShapeFullBlock`) wakes ONLY via the ≤4-block non-combat
/// proximity (`Bat.java:139-149`; `TargetingConditions.forNonCombat().
/// range(4.0)`); the player at ~14 blocks fails the range → the bat holds
/// resting forever. (b) `NoAI:1b` sets MOB_FLAG_NO_AI (idx 15 bit 0 —
/// `Mob.java:104`/`:1423-1425`); the AI gate `isEffectiveAi() ∧
/// !isClientSide()` (`LivingEntity.java:3261-3263`) skips `serverAiStep`
/// → `customServerAiStep` → the load-set resting 1 is FROZEN (open air —
/// the NoAI twin also has NO gravity: the travel/gravity step is gated by
/// `isEffectiveAi`, `LivingEntity.java:3317`).
/// PATH: ceiling stone [10,65,10]; bat A `{BatFlags:1b}` at [10.5,64,10.5]
/// (player ~14 blocks at [20.5,64,20.5]); bat B `{NoAI:1b,BatFlags:1b}` at
/// [18.5,64,18.5]; window 8 ticks (round-2 probe P-C'/P-D' law).
/// EXPECT: bat A idx-16 == [Byte(1), Byte(1)] (NO transition); bat B idx-15
///   all Byte(1) + idx-16 == [Byte(1), Byte(1)]; ZERO 1025 window-wide;
///   both idx-9 flat 6.0.
/// WHY: the pair separates the two wake-gate branches (conductor +
///   proximity vs the AI gate) with ONE scene; the probe evidence
///   (probe-nt58l5n0) pins both row shapes.
/// DETECTS: a proximity range that ignores the 4.0 bound, a conductor check
///   that never fires, a NoAI that still runs `customServerAiStep`, a
///   missing idx-15 byte.
/// LIMITS: the proximity branch's LOS side is exercised implicitly (flat
///   open air between player and bat); the re-hang 1/100 cadence
///   (`Bat.java:177-179`) needs an awake flying bat under a conductor and
///   is RNG-bound — excluded (see the B9-style mechanism note in
///   `edge_tax_bat_support.rs`).
async fn sc_bat_ceiling_held_and_noai(b: &Backend) {
    require_bat_surface(b, "ceiling-hold + NoAI");
    let c = rig(b, "BatStateB", [20.5, GROUND, 20.5]).await;
    setblock(b, &c, [10, 65, 10], "stone").await;
    steps(b, 2).await; // the admin reply must not race into the window
    let m = c.mark();
    let (_, id_ceil, _, _) = summon_wait_trim(
        b,
        &c,
        "bat",
        [10.5, GROUND, 10.5],
        "{BatFlags:1b,PersistenceRequired:1b}",
    )
    .await;
    let (_, id_noai, _, _) = summon_wait_trim(
        b,
        &c,
        "bat",
        [18.5, GROUND, 18.5],
        "{NoAI:1b,BatFlags:1b,PersistenceRequired:1b}",
    )
    .await;
    steps(b, 8).await;
    b.quiet().await;
    let ev = c.events_since(m);
    // (a) the ceiling bat: holds resting [1,1] — out of proximity range.
    let r = bat_flags_rows(&ev, id_ceil);
    assert_eq!(
        r.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Byte(1), MetaValue::Byte(1)],
        "vanilla: a ceiling-resting bat out of proximity range holds idx-16 \
         = 1 with NO transition (Bat.java:139-149 — the proximity wake is \
         the ONLY branch under a conductor), got {r:?}:\n{}",
        fmt_events(&ev)
    );
    // (b) the NoAI twin: idx-15 Byte(1) + the frozen resting [1,1].
    let r15 = meta_reports(&ev, id_noai, MOB_FLAGS);
    assert!(
        !r15.is_empty() && r15.iter().all(|(_, v)| *v == MetaValue::Byte(1)),
        "vanilla: idx-15 pairs Byte(1) (NoAI bit 0 — Mob.java:104/:1423-1425), \
         got {r15:?}:\n{}",
        fmt_events(&ev)
    );
    let r16 = bat_flags_rows(&ev, id_noai);
    assert_eq!(
        r16.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Byte(1), MetaValue::Byte(1)],
        "vanilla: NoAI blocks customServerAiStep (LivingEntity.java:3261-3263) \
         → idx-16 holds Byte(1) forever, got {r16:?}:\n{}",
        fmt_events(&ev)
    );
    assert!(
        level_events_full(&ev, LIFTOFF).is_empty(),
        "vanilla: neither bat wakes → ZERO 1025 window-wide:\n{}",
        fmt_events(&ev)
    );
    for id in [id_ceil, id_noai] {
        let h = bat_health_rows(&ev, id);
        assert!(
            !h.is_empty() && h.iter().all(|(_, v)| *v == BAT_MAX_HEALTH),
            "vanilla: idx-9 flat 6.0 for bat #{id}, got {h:?}:\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

/// VANILLA: the peaceful gating contrast. `SummonCommand` refuses only
/// `PEACEFUL ∧ !isAllowedInPeaceful` (`SummonCommand.java:55`); the bat's
/// builder chain (`EntityTypes.java:169`) NEVER calls `.notInPeaceful()`
/// (`EntityType.java:528` — `Builder.of` defaults `allowedInPeaceful =
/// true`; `:657-660` is the opt-out) → `/summon bat` SUCCEEDS on peaceful
/// (contrast the cube family, which is refused). The summoned bat then
/// follows the ordinary 1b wake law.
/// PATH: console `difficulty peaceful` (settled), then a `{BatFlags:1b}`
/// summon; window 8 ticks.
/// EXPECT: the summon success reply (summon_wait_trim returns ONLY on it —
/// the failure branch would time out) + the 1b wake law: idx-16 ==
/// [1,1,0] + exactly one 1025 at the bat block.
/// WHY: the peaceful contrast is a roster-level law worth pinning (the bat
///   is AMBIENT-category and peaceful-allowed — a future `.notInPeaceful()`
///   addition would flip this row).
/// DETECTS: a peaceful gate that refuses ambient mobs, a missing summon
///   success, a wake law that differs on peaceful.
/// LIMITS: the difficulty is world-wide for the scene (no restore — the rig
///   is per-scene); the peaceful refusal POSITIVE (a refused entity) is
///   carried by the cube family, not re-proven here.
async fn sc_bat_peaceful_allowed(b: &Backend) {
    require_bat_surface(b, "peaceful gating");
    let c = rig(b, "BatStateC", [8.5, GROUND, 8.5]).await;
    // 0 = Difficulty.PEACEFUL ordinal; the stock branch uses the NAME only
    // (edge_breed_support:323-327 — `Stock::difficulty`).
    set_difficulty(b, &c, "peaceful", 0).await;
    steps(b, 2).await; // the admin reply must not race into the window
    let m = c.mark();
    let (_, id, _, _) = summon_wait_trim(
        b,
        &c,
        "bat",
        [10.5, GROUND, 10.5],
        "{BatFlags:1b,PersistenceRequired:1b}",
    )
    .await;
    steps(b, 8).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let r = bat_flags_rows(&ev, id);
    assert_eq!(
        r.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Byte(1), MetaValue::Byte(1), MetaValue::Byte(0)],
        "vanilla: on peaceful the bat summons fine (allowedInPeaceful — \
         EntityTypes.java:169 + EntityType.java:528; the SummonCommand.java:\
         55 gate does not fire) and follows the 1b wake law:\n{}",
        fmt_events(&ev)
    );
    let lift = level_events_full(&ev, LIFTOFF);
    assert_eq!(
        lift.len(),
        1,
        "vanilla: exactly one wake 1025 on peaceful too:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        lift[0].2,
        [10, 64, 10],
        "vanilla: the 1025 rides the bat block pos:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    bat_state_spawn_ladder / stock_bat_state_spawn_ladder => sc_bat_spawn_state_ladder();
    bat_state_ceiling_held_and_noai / stock_bat_state_ceiling_held_and_noai => sc_bat_ceiling_held_and_noai();
    bat_state_peaceful_allowed / stock_bat_state_peaceful_allowed => sc_bat_peaceful_allowed();
}
