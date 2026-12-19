//! `edge_tax_bat` PROBE (ROUND 2) — the Q1 index-chain probe-gating
//! witnesses for the bat slice. ROUND-1 RESULT (archived
//! `.agent-state/agent/runs/bat-gates/witnesses/probe-round1-*`): ALL FOUR
//! probes paired idx-16 `Byte(0)` single-row where the memo derived
//! resting-1 — the probe did its job:
//!
//! **D-ledger B-D1 (probe-red re-derivation)**: `SummonCommand` ALWAYS
//! loads through `EntityType.loadEntityRecursive` with a copied tag (the
//! no-NBT overloads pass `new CompoundTag()` — `SummonCommand.java:42/:44`
//! add only `id`), so `readAdditionalSaveData` (`Bat.java:211-214`) runs
//! for EVERY summon: `entityData.set(DATA_ID_FLAGS, getByteOr("BatFlags",
//! 0))` — `set` semantics OVERWRITE the constructor's `setResting(true)`
//! (`Bat.java:45-47`) even when the tag is absent. The memo's "absent tag
//! = resting 1" (B-L2) is FALSE: absent/`0b` = AWAKE at spawn; only
//! `BatFlags:1b` rests. Stock round-1 confirms: the `{BatFlags:1b}` bat
//! paired `[1,1,0]` + one 1025 (the loop's passing leg), while absent/0b/
//! NoAI-plain bats paired a single `Byte(0)`.
//!
//! **Row-shape law (round-1 observed)**: the pairing snapshot carries
//! NON-DEFAULT values only (`ServerEntity.java:97` `getNonDefaultValues`;
//! `:331-341` `sendPairingData` does NOT clear dirty); the first
//! `sendChanges` re-sends every still-dirty index via `packDirty`
//! (`:410-417`) — including values EQUAL to the default (the ctor's 1 →
//! load's 0 leaves idx 16 dirty at value 0 → ONE `Byte(0)` row, while the
//! pairing itself omits 16). Health 6.0 pairs twice (pairing + dirty
//! resend — the `edge_phys_support::healths` double-send law).
//!
//! Index chain (binding ruling 2 — declaration order of `defineId`):
//! `AmbientCreature extends Mob` (`ambient/AmbientCreature.java:7` — the
//! WHOLE class: ctor + `canBeLeashed() = false`; defines NO synched data)
//! — the bat does NOT pass through AgeableMob/Animal, so 16/17 are NOT
//! consumed. Entity 0-7 (`Entity.java:257/:265-271`), LivingEntity 8-14
//! (`LivingEntity.java:184-190`; HEALTH 9 FLOAT default 1.0F `:331`), Mob
//! 15 MOB_FLAGS (`Mob.java:103/:310`, NoAI bit 0 `:104`), Bat DATA_ID_FLAGS
//! = **16** BYTE default 0 (`Bat.java:35/:59`; FLAG_RESTING bit 0 `:36`).
//! ROUND-1 PROVES 16 IS THE BAT FLAGS INDEX: the 1b bat's Byte(1)/Byte(0)
//! rows track the wake transition exactly (bit-0 value law).
//!
//! Round-2 scenes: P-A' plain open air (awake-at-spawn law), P-B' 1b open
//! air (resting → wake), P-C' 1b under a ceiling with a far player
//! (resting HELD), P-D' NoAI+1b (frozen resting + idx 15 byte).
//! Status: AWAITING VALIDATION.

use super::edge_ai_goals2_support::level_events_full;
use super::edge_phys_support::{GROUND, setblock};
use super::edge_tax_bat_support::require_bat_surface;
use super::edge_tax_equine_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::MetaValue;
use crate::vanilla_likeness::harness::{Event, fmt_events};

/// Wire indices (see the module doc for the re-derivation).
const BAT_FLAGS: u8 = 16;
const LE_HEALTH: u8 = 9;
const MOB_FLAGS: u8 = 15;
/// `LevelEvent.java:27` `SOUND_BAT_LIFTOFF` (the wake level event,
/// `Bat.java:147/:153`).
const LIFTOFF: i32 = 1025;

/// The probe mask — delegates to the UNIFORM ENT-edge_bat-01 mask so every
/// bat row (probe + shipped) carries the identical mask token on SmolMC.
fn probe_mask(b: &Backend, what: &str) {
    require_bat_surface(b, what);
}

/// The idx-16 rows of a probe window as (tick, value) pairs.
fn rows16(ev: &[Event], id: i32) -> Vec<(u64, MetaValue)> {
    meta_reports(ev, id, BAT_FLAGS)
}

/// P-A' — plain open-air summon: AWAKE at spawn (B-D1).
///
/// VANILLA: the load `set`s the absent `BatFlags` to 0 (`Bat.java:213`),
/// overwriting the ctor's resting → the pairing omits 16 (default) and the
/// first `sendChanges` re-sends the dirty 0 (`ServerEntity.java:410-417`);
/// the awake bat runs the flight branch (`Bat.java:156-180`) — NO wake,
/// NO 1025, in ANY geometry (open air: no conductor above).
/// EXPECT: idx-16 rows == [(T, Byte(0))] EXACTLY (one dirty resend);
/// ZERO 1025; idx-9 all 6.0 (pairing + resend, no damage).
async fn sc_probe_open_air_plain(b: &Backend) {
    probe_mask(b, "plain awake-at-spawn");
    let c = rig(b, "BatProbeA", [8.5, GROUND, 8.5]).await;
    let m = c.mark();
    let (_, id, _, _) = summon_wait_trim(b, &c, "bat", [10.5, GROUND, 10.5], "").await;
    steps(b, 8).await;
    let ev = c.events_since(m);
    let r16 = rows16(&ev, id);
    assert_eq!(
        r16.len(),
        1,
        "PROBE P-A': a plain summon is AWAKE at spawn (B-D1 — the load \
         overwrites the ctor rest, Bat.java:213): idx-16 must be the \
         single dirty-resend row Byte(0) (pairing omits the default, \
         ServerEntity.java:97/:412), got {r16:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        r16[0].1,
        MetaValue::Byte(0),
        "PROBE P-A': the dirty-resend row must be Byte(0) (the load set \
         value):\n{}",
        fmt_events(&ev)
    );
    assert!(
        level_events_full(&ev, LIFTOFF).is_empty(),
        "PROBE P-A': an awake-at-spawn bat must NEVER emit 1025 (the wake \
         branch Bat.java:136-155 runs only while resting):\n{}",
        fmt_events(&ev)
    );
    let r9 = meta_reports(&ev, id, LE_HEALTH);
    assert!(
        !r9.is_empty()
            && r9
                .iter()
                .all(|(_, v)| matches!(v, MetaValue::Float(f) if *f == 6.0)),
        "PROBE P-A': idx-9 must pair 6.0 twice (pairing + dirty resend — \
         MAX_HEALTH Bat.java:98-100 + LivingEntity.java:292), got {r9:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// P-B' — `{BatFlags:1b}` open air: resting at spawn → first-tick wake.
///
/// VANILLA: resting + no conductor above → `setResting(false)` +
/// `levelEvent(null, 1025, pos, 0)` on the bat's FIRST server tick
/// (`Bat.java:150-155`). An entity added between ticks first ticks on the
/// NEXT tick (round-2 stock trace: pairing + dirty resend at t75, wake +
/// transition at t76), so the wire: pairing Byte(1) + dirty resend Byte(1)
/// at T, then ONE 1025 + the Byte(0) transition BOTH at T+1
/// (chunkMap.tick ordering `ServerLevel.java:28-29/:406+`).
/// EXPECT: idx-16 == [(T,1),(T,1),(T+1,0)]; exactly one 1025 at
/// [18,64,18] at T+1 (== the transition tick); idx-9 all 6.0.
async fn sc_probe_open_air_1b(b: &Backend) {
    probe_mask(b, "1b open-air wake");
    let c = rig(b, "BatProbeB", [8.5, GROUND, 8.5]).await;
    let m = c.mark();
    let (_, id, _, _) = summon_wait_trim(
        b,
        &c,
        "bat",
        [18.5, GROUND, 18.5],
        "{BatFlags:1b,PersistenceRequired:1b}",
    )
    .await;
    steps(b, 8).await;
    let ev = c.events_since(m);
    let r16 = rows16(&ev, id);
    assert_eq!(
        r16.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Byte(1), MetaValue::Byte(1), MetaValue::Byte(0)],
        "PROBE P-B': BatFlags:1b open air must pair [1,1] then transition \
         1→0 on the wake tick (Bat.java:150-155):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (r16[1].0, r16[2].0),
        (r16[0].0, r16[0].0 + 1),
        "PROBE P-B': pairing/resend at T, transition at T+1, got {r16:?}"
    );
    let lift = level_events_full(&ev, LIFTOFF);
    assert_eq!(
        lift.len(),
        1,
        "PROBE P-B': exactly one wake 1025 (Bat.java:150-155):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        lift[0].2,
        [18, 64, 18],
        "PROBE P-B': 1025 pos = the bat block pos:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (lift[0].0, r16[2].0),
        (r16[0].0 + 1, r16[0].0 + 1),
        "PROBE P-B': the wake 1025 and the 1→0 transition are the SAME \
         tick T+1 — the first entity tick of an between-tick summon \
         (round-2 stock trace t75 pairing / t76 wake):\n{}",
        fmt_events(&ev)
    );
    let r9 = meta_reports(&ev, id, LE_HEALTH);
    assert!(
        r9.iter()
            .all(|(_, v)| matches!(v, MetaValue::Float(f) if *f == 6.0)),
        "PROBE P-B': idx-9 flat 6.0, got {r9:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// P-C' — `{BatFlags:1b}` under a ceiling, far player: resting HELD.
///
/// VANILLA: conductor above (stone — `BlockBehaviour.java:462` default
/// `isCollisionShapeFullBlock`) → the wake needs the ≤4-block non-combat
/// proximity (`Bat.java:139-149`; `TargetingConditions.forNonCombat().
/// range(4.0)` `:37`); the player at ~14 blocks fails the range → the bat
/// stays resting forever.
/// EXPECT: idx-16 == [(T,1),(T,1)] (NO transition); ZERO 1025; idx-9 all
/// 6.0.
async fn sc_probe_ceiling_held(b: &Backend) {
    probe_mask(b, "ceiling held resting");
    let c = rig(b, "BatProbeC", [20.5, GROUND, 20.5]).await;
    setblock(b, &c, [10, 65, 10], "stone").await;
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
    let ev = c.events_since(m);
    let r16 = rows16(&ev, id);
    assert_eq!(
        r16.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Byte(1), MetaValue::Byte(1)],
        "PROBE P-C': a ceiling-resting bat out of proximity range holds \
         idx-16 = 1 with NO transition (Bat.java:139-149), got {r16:?}:\n{}",
        fmt_events(&ev)
    );
    assert!(
        level_events_full(&ev, LIFTOFF).is_empty(),
        "PROBE P-C': no wake → zero 1025:\n{}",
        fmt_events(&ev)
    );
    let r9 = meta_reports(&ev, id, LE_HEALTH);
    assert!(
        r9.iter()
            .all(|(_, v)| matches!(v, MetaValue::Float(f) if *f == 6.0)),
        "PROBE P-C': idx-9 flat 6.0, got {r9:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// P-D' — NoAI + 1b: the frozen resting state + the idx-15 byte.
///
/// VANILLA: `NoAI:1b` sets MOB_FLAG_NO_AI (idx 15 bit 0 — `Mob.java:104`
/// /`:1423-1425`); the AI gate `isEffectiveAi() && !isClientSide()`
/// (`LivingEntity.java:3261-3263`) skips `serverAiStep` →
/// `customServerAiStep` → the load-set resting 1 is FROZEN (open air —
/// the NoAI twin also has NO gravity, trap (h): no fall arc asserted).
/// EXPECT: idx-15 all Byte(1); idx-16 == [(T,1),(T,1)] forever; ZERO 1025;
/// idx-9 all 6.0.
async fn sc_probe_noai_frozen(b: &Backend) {
    probe_mask(b, "NoAI frozen resting");
    let c = rig(b, "BatProbeD", [18.5, GROUND, 18.5]).await;
    let m = c.mark();
    let (_, id, _, _) = summon_wait_trim(
        b,
        &c,
        "bat",
        [10.5, GROUND, 10.5],
        "{NoAI:1b,BatFlags:1b,PersistenceRequired:1b}",
    )
    .await;
    steps(b, 8).await;
    let ev = c.events_since(m);
    let r15 = meta_reports(&ev, id, MOB_FLAGS);
    assert!(
        !r15.is_empty() && r15.iter().all(|(_, v)| matches!(v, MetaValue::Byte(1))),
        "PROBE P-D': idx-15 must pair Byte(1) (NoAI bit 0, Mob.java:104/\
         :1423-1425), got {r15:?}:\n{}",
        fmt_events(&ev)
    );
    let r16 = rows16(&ev, id);
    assert_eq!(
        r16.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Byte(1), MetaValue::Byte(1)],
        "PROBE P-D': NoAI blocks customServerAiStep (LivingEntity.java:\
         3261-3263) → idx-16 holds Byte(1) forever, got {r16:?}:\n{}",
        fmt_events(&ev)
    );
    assert!(
        level_events_full(&ev, LIFTOFF).is_empty(),
        "PROBE P-D': NoAI → no wake → zero 1025:\n{}",
        fmt_events(&ev)
    );
    let r9 = meta_reports(&ev, id, LE_HEALTH);
    assert!(
        r9.iter()
            .all(|(_, v)| matches!(v, MetaValue::Float(f) if *f == 6.0)),
        "PROBE P-D': idx-9 flat 6.0, got {r9:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    bat_probe_open_air_plain / stock_bat_probe_open_air_plain => sc_probe_open_air_plain();
    bat_probe_open_air_1b / stock_bat_probe_open_air_1b => sc_probe_open_air_1b();
    bat_probe_ceiling_held / stock_bat_probe_ceiling_held => sc_probe_ceiling_held();
    bat_probe_noai_frozen / stock_bat_probe_noai_frozen => sc_probe_noai_frozen();
}
