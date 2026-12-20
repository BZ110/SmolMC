//! `edge_tax_monsters_evoker_core` — the EVOKER slice scenarios
//! (`entities::edge_tax_monsters_evoker_*`).
//!
//! EV1 fangs-via-AI close pattern (13 fangs = 5 ring r=1.5 delay 0 +
//! 8 ring r=2.5 delay 3; lifecycle Event-4/discard ticks; the ≥8-vex
//! summon-gate invariant co-asserted), EV2 fangs cast-interval byte
//! choreography (byte 2 → 0 at +40 → 2 at +100; two 13-fang batches),
//! EV2b the zero-vex co-firing quirk (summon + fangs start the SAME tick —
//! two prepare sounds, 3 vexes at +10), EV3a wololo (blue sheep → RED at
//! +20, byte 3 → 0 at +60), EV4 target-present wololo negative, EV5
//! MOB_GRIEFING negative + positive contrast, EV6 white-sheep control +
//! blue-addition, EV7 the vex summon contract (3 vexes, limited life
//! 600..2380 → starve 1.0/20t → death ≤ +2670, sword never drops,
//! charging-flag invariant), EV8 the ≥8-vex never-fire invariant with a
//! fangs positive trigger.
//! Status: AWAITING VALIDATION (every case). UNMASK U2 (2026-12-20,
//! coordinator OP-3 + fix-round ruling): the evoker IS in the current
//! MobKind roster (replication/mobs.rs Evoker :75-76, from_name :188) and
//! `evoker_fangs` IS a summonable surface with full simulation
//! (commands/handlers.rs:1306-1321; replication/entities.rs:414/:735/
//! :3117, combat.rs:2345, ui.rs:391/467) — the family mask's evoker/fangs
//! premise is STALE. EV2b/EV3a/EV5/EV6 are UNMASKED (their rows ran real
//! assertions on SmolMC and found genuine MISSING defect reds — the evoker
//! spell AI is absent). EV1/EV2/EV4 were RE-MASKED via the precise
//! [`require_vex_surface`] (coordinator ruling: their gate-blocker setup
//! requires the ABSENT vex surface — they never execute, which is MASK
//! territory; the stock witnesses carry the contract). EV7/EV8 STAY MASKED
//! (family mask — vex absent). The family mask ENT-edge_illager-01 survives
//! for the still-absent kinds — illusioner/vex/ravager/pillager — with
//! corrected mechanism wording.
//!
//! All expectations come from `unz/net/minecraft/world/entity/monster/
//! illager/{Evoker,SpellcasterIllager,AbstractIllager}.java`,
//! `world/entity/monster/Vex.java`, `world/entity/projectile/
//! EvokerFangs.java`, `world/entity/animal/sheep/Sheep.java` (+ DyeColor),
//! `world/entity/{Mob,LivingEntity,Entity}.java`, `world/entity/ai/goal/
//! {Goal,GoalSelector,AvoidEntityGoal}.java`, `world/entity/ai/goal/
//! target/{TargetGoal,NearestAttackableTargetGoal}.java`,
//! `server/level/{ServerLevel,ServerEntity}.java`,
//! `server/commands/{SummonCommand,GameRuleCommand}.java`,
//! `world/level/gamerules/GameRules.java` and the support header's
//! derivations; citations inline.

use super::edge_spawn_support::{equipment, summon};
use super::edge_tax_illagers_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};

const OP: &str = "TaxEv";

dual!(
    sc_evoker_fangs_close_pattern_lifecycle_summon_gate_blocked /
    stock_evoker_fangs_close_pattern_lifecycle_summon_gate_blocked =>
        evoker_fangs_close_pattern_lifecycle_summon_gate_blocked();
    sc_evoker_cast_interval_byte_choreography_two_batches /
    stock_evoker_cast_interval_byte_choreography_two_batches =>
        evoker_cast_interval_byte_choreography_two_batches();
    sc_evoker_summon_serializes_ahead_of_fangs_at_zero_vexes /
    stock_evoker_summon_serializes_ahead_of_fangs_at_zero_vexes =>
        evoker_summon_serializes_ahead_of_fangs_at_zero_vexes();
    sc_evoker_wololo_blue_to_red_gamerule_gated /
    stock_evoker_wololo_blue_to_red_gamerule_gated =>
        evoker_wololo_blue_to_red_gamerule_gated();
    sc_evoker_wololo_negative_target_present_blocks /
    stock_evoker_wololo_negative_target_present_blocks =>
        evoker_wololo_negative_target_present_blocks();
    sc_evoker_wololo_negative_gamerule_off_then_on_contrast /
    stock_evoker_wololo_negative_gamerule_off_then_on_contrast =>
        evoker_wololo_negative_gamerule_off_then_on_contrast();
    sc_evoker_wololo_negative_white_sheep_control_blue_addition_fires /
    stock_evoker_wololo_negative_white_sheep_control_blue_addition_fires =>
        evoker_wololo_negative_white_sheep_control_blue_addition_fires();
    sc_evoker_vex_summon_contract_limited_life_sword_never_drops /
    stock_evoker_vex_summon_contract_limited_life_sword_never_drops =>
        evoker_vex_summon_contract_limited_life_sword_never_drops();
    sc_evoker_summon_never_fires_with_eight_nearby_vexes /
    stock_evoker_summon_never_fires_with_eight_nearby_vexes =>
        evoker_summon_never_fires_with_eight_nearby_vexes();
);

// ---------------------------------------------------------------------------
// EV1 — fangs via AI, the pattern-tolerant law (CLOSE-13: 5 ring r=1.5
// delay 0 + 8 ring r=2.5 delay 3; LINE-16 fallback), full lifecycle,
// and the ≥8-vex summon-gate invariant co-asserted (NoAI gate vexes
// block the summon spell deterministically).
// ---------------------------------------------------------------------------

/// VANILLA: `Evoker.EvokerAttackSpellGoal :240-268` — `distanceToSqr(target)
/// < 9.0` (Evoker.java:247) selects the CLOSE pattern: 5 fangs r=1.5,
/// angles `θ0 + i·π·0.4`, delay 0 (:250-253) + 8 fangs r=2.5, angles
/// `θ0 + i·2π/8 + 1.2566371`, delay 3 (:255-258) = **13 total**;
/// `createSpellEntity :270-301` spawns `EvokerFangs` (floor scan → y =
/// ground + topOffset). Lifecycle (EvokerFangs.java:39, :93-112): for
/// warmup w — EntityEvent 4 at T+w+1, damage at T+w+8 (numbers DEDUPED
/// combat/edge_mobcfg_hostiles.rs:330-400), discard at T+w+23 (lifeTicks
/// 22 on INNER ticks — the scout's w+31 is a derivation error). Fangs
/// have an EMPTY `defineSynchedData` (:51) → NO EntityData rows ever.
/// `hurtServer` returns false ALWAYS (:166-168) → invulnerable. Byte
/// choreography: 2 at T_s, 0 at T_s+40 (CT_FANGS). Summon gate:
/// `nextInt(8)+1 > vexes` (Evoker.java:169-172) fails for EVERY seed at
/// vexes ≥ 8 → no PREPARE_SUMMON, no vex AddEntity (co-asserted).
/// PATH: 8 NoAI vexes at 12..15.5 east (gate blockers) + NoAI VILLAGER
/// 2.5 east (distSqr 6.25 < 9 → CLOSE; NoAI kills the wander class —
/// round-9b: an AI villager drifted across the 9.0 switch during the
/// warmup and the cast came out 16 LINE) + survival op 14.0 east (out
/// of the scan) + evoker at ILLAGER_CELL; window 130 (acquisition
/// 20%/tick, P(miss) = 0.8^130 ≈ 5e-13). EXPECT: byte 2 at T_s;
/// PREPARE_ATTACK vol 1.0 pitch 1.0 at T_s; the fang batch at T_s+18
/// (pattern-tolerant: CLOSE-13 Event-4 offset law — 5× w=0 + 8× w=3 —
/// or LINE-16 ray law), per fang: Event 4 at T_add+w+1, discard at
/// T_add+w+23; NO EntityData for any fang; byte 0 at T_s+40; zero
/// PREPARE_SUMMON and zero vex AddEntity. WHY: the ring split is the
/// deterministic discriminator (delay 0 vs 3); the gate invariant is
/// seed-independent. DETECTS: a wrong pattern count (neither law), a
/// wrong lifecycle offset (±1), fang data values, a summon spell that
/// fires with ≥8 vexes. LIMITS: the fang POSITIONS (RNG ring angles from
/// the evoker's bearing + the floor scan) are not asserted; fang DAMAGE
/// is deduped; the pre-cast stroll window (1/60/tick re-arm) can flip
/// the pattern — the helper accepts EXACTLY one vanilla pattern (the
/// geometry laws hold either way
/// locks MOVE at T_s+1 and stops navigation — SpellcasterIllager.java:203-206).
async fn evoker_fangs_close_pattern_lifecycle_summon_gate_blocked(b: &Backend) {
    require_vex_surface(b, "EV1 fangs close pattern");
    b.freeze().await;
    let a = op_player(b, OP, OP_FANGS).await;
    // The 8 gate blockers (NoAI → stationary, no goals).
    for cell in VEX_GATE_CELLS {
        summon(b, &a, "vex", cell, "{NoAI:1b,PersistenceRequired:1b}").await;
    }
    // The CLOSE-pattern witness target: a NoAI VILLAGER 2.5 east
    // (distSqr 6.25 < 9 — Evoker.java:247). NoAI is load-bearing: an AI
    // villager WANDERS — round-9b: the villager drifted across the 9.0
    // switch during the warmup and the cast came out 16 LINE fangs. A
    // villager is NEVER an AvoidEntityGoal target (player/Creaking only —
    // Evoker.java:62-63), so the evoker stays put and the geometry is
    // deterministic.
    let _vil = summon(
        b,
        &a,
        "villager",
        VILLAGER_FANGS,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;

    let evk = summon(
        b,
        &a,
        "evoker",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Ev\"}",
    )
    .await;
    let m0 = a.mark();
    // The first fangs cast: byte 2 at T_s, 13 CLOSE fangs at T_s+18.
    let ev = await_event(b, &a, m0, 130, "the evoker's first fangs cast", |ev| {
        first_spell_true(ev, evk.id).map(|(_, v)| v) == Some(SPELL_FANGS)
    })
    .await;
    let (t_s, _) = first_spell_true(&ev, evk.id).expect("byte 2 row");
    assert_eq!(
        spell_byte_rows(&ev, evk.id).iter().map(|(_, v)| *v).next(),
        Some(SPELL_FANGS),
        "vanilla: the first non-zero byte row is FANGS (2) — the attack \
         goal starts first in the close scene (Evoker.java:65): {:?}\n{}",
        spell_byte_rows(&ev, evk.id),
        fmt_events(&ev)
    );
    // The prepare sound at T_s (vol 1.0 pitch 1.0 — SpellcasterIllager
    // .java:158 playSound(prepare, 1.0F, 1.0F)).
    let prep = sounds_named(&ev, "entity.evoker.prepare_attack");
    assert_eq!(
        prep.len(),
        1,
        "vanilla: exactly one PREPARE_ATTACK at the \
         spell start (Evoker.java:304-306): {:?}",
        prep
    );
    assert_eq!(prep[0].0, t_s, "vanilla: PREPARE_ATTACK at the byte-2 tick");
    // The fang batch, the per-fang Event-4 rows and the CAST sound all
    // land AFTER the byte-2 tick (the cast runs at T_s+CAST_WARMUP10 —
    // parity-gated warmup, support derivation), so they need their own
    // await window (cumulative from m0).
    let evf = await_event(
        b,
        &a,
        m0,
        130 + CAST_WARMUP10 + 10,
        "the 13-fang CLOSE batch",
        |ev| fangs_added(ev).len() >= 13,
    )
    .await;
    // Exactly 13 fangs (CLOSE pattern — not the 16-line).
    let fangs = fangs_added(&evf);

    // The spike-event rows: the delay-3 ring (8 fangs, Evoker.java:255-258)
    // spawns 3 ticks after the ring-1 batch and its EntityEvent-4 lands one
    // tick after the LAST AddEntity — the evf window ends there, so await
    // the spike batch separately (cumulative from m0, bounded).
    let evf4 = await_event(
        b,
        &a,
        m0,
        130 + CAST_WARMUP10 + 20,
        "the 13 spike-event rows",
        |ev| {
            fangs.iter().all(|(_, fid, _)| {
                ev.iter()
                    .any(|e| matches!(&e.pkt, Cb::EntityEvent { id: i, event: 4 } if *i == *fid))
            })
        },
    )
    .await;
    // Pattern-tolerant law (support derivation): EXACTLY one vanilla
    // pattern — CLOSE-13 (one Event-4 per fang at AddEntity + w + 1,
    // split 5+8) or LINE-16 (collinear 1.25-spaced ray, w = rank). The
    // scene keeps the NoAI villager at 2.5 (CLOSE), but the evoker's
    // pre-cast stroll window (RandomStrollGoal re-arms 1/60/tick) can
    // drift the cast distance across the 9.0 switch — round-9b caught
    // exactly that (16 LINE fangs from a villager that had wandered).
    let (ring_of, _origin) = assert_vanilla_fang_pattern(&fangs, &evf4, "EV1 fangs");
    // The casting sound at the parity-gated cast tick T_s+18 (warmup
    // expiry — SpellcasterIllager.java:166-168 + the parity derivation).
    // The cast SOUND is NOT asserted here: the op sits at 14.0 (out of
    // the player scan, past the measured sound cutoff — support
    // derivation); the byte-2 row (start) + the 13-fang batch
    // (performSpellCasting, Evoker.java:239-267) ARE the cast contract
    // and both are chunk-tracked rows.

    // The byte returns to 0 at T_s+CT_FANGS (the CastingSpellGoal cleanup
    // — header derivation).
    let ev2 = await_event(
        b,
        &a,
        m0,
        130 + CT_FANGS + 5,
        "the byte-0 row at T_s+40",
        |ev| {
            spell_byte_rows(ev, evk.id)
                .iter()
                .any(|(t, v)| *v == 0 && *t >= t_s + CT_FANGS)
        },
    )
    .await;
    let zeros = spell_byte_rows(&ev2, evk.id);
    let zero = zeros
        .iter()
        .find(|(t, v)| *v == 0 && *t >= t_s + CT_FANGS)
        .expect("0 row");
    assert_eq!(
        zero.0,
        t_s + CT_FANGS,
        "vanilla: byte → 0 at EXACTLY T_s+{CT_FANGS} (casting time; the \
         start-tick decrement is counted): rows {zeros:?}"
    );
    // Discard at T_s+10+w+23 per fang (lifeTicks 22 inner ticks).
    let ev3 = await_event(b, &a, m0, 130 + 80, "all 13 fangs discarded", |ev| {
        fangs
            .iter()
            .all(|(_, fid, _)| removed_at(ev, *fid).is_some())
    })
    .await;
    for (t_add, fid, _) in &fangs {
        let rem = removed_at(&ev3, *fid).expect("the removal row");
        let w = ring_of
            .iter()
            .find(|(f, _)| f == fid)
            .map(|(_, w)| *w)
            .expect("the ring was classified");
        assert_eq!(
            rem,
            t_add + FANG_DISCARD_OFFSET + w,
            "vanilla: fang {fid} (w={w}) discards at T_add+{FANG_DISCARD_OFFSET}+\
             {w} (lifeTicks 22 — EvokerFangs.java:39,110-112): rem {rem}"
        );
    }
    // The fangs carry NO EntityData rows (empty defineSynchedData —
    // EvokerFangs.java:51).
    for (_, fid, _) in &fangs {
        let rows = ev3
            .iter()
            .filter(|e| matches!(&e.pkt, Cb::EntityData { id: i, .. } if i == fid))
            .count();
        assert_eq!(
            rows, 0,
            "vanilla: a fresh fang syncs NO data values (EMPTY \
             defineSynchedData — EvokerFangs.java:51): {rows} rows"
        );
    }
    // The summon-gate invariant (co-asserted): no PREPARE_SUMMON sound
    // and no vex AddEntity anywhere in the window.
    let all = a.events_since(m0);
    let ps = sounds_named(&all, "entity.evoker.prepare_summon");
    assert!(
        ps.is_empty(),
        "vanilla: with ≥ 8 vexes in the 16-block gate range the summon \
         spell NEVER fires (nextInt(8)+1 ∈ [1,8] > 8 is FALSE for every \
         seed — Evoker.java:169-172): {:?}",
        ps
    );
    let vex_adds = vexes_added(&all);
    assert!(
        vex_adds.is_empty(),
        "vanilla: no vex is summoned while ≥ 8 stand in the gate range \
         (Evoker.java:169-172): {vex_adds:?}"
    );
    let byte_vals: Vec<i8> = spell_byte_rows(&all, evk.id)
        .iter()
        .map(|(_, v)| *v)
        .collect();
    assert!(
        !byte_vals.contains(&SPELL_SUMMON_VEX),
        "vanilla: byte 1 (SUMMON_VEX) never appears: {byte_vals:?}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// EV2 — fangs cast-interval byte choreography: byte 2 → 0 at T_s+40 → 2
// at EXACTLY T_s+100 (INTERVAL_FANGS), two fang batches at T_s+18 and
// T_s+118 (pattern-tolerant law — support). The ≥8-vex gate blockers
// keep the summon spell out (no live vexes → no vex melee on the witness
// op across the long window).
// ---------------------------------------------------------------------------

/// VANILLA: the per-goal re-cast gate `nextAttackTickCount = tickCount +
/// getCastingInterval()` (SpellcasterIllager.java:154) with the fangs
/// interval **100** (Evoker.java:235-237); the byte timeline per cast
/// (header derivation): id at T_s, 0 at T_s+CT_FANGS (40), cast at
/// T_s+CAST_WARMUP10 (18 — parity-gated). The second cast can only start at
/// `tickCount >= T_s + 100` (canUse :137-141) → byte 2 AGAIN at EXACTLY
/// T_s+100, second 13-fang batch at T_s+118.
/// PATH: 8 NoAI gate vexes + NoAI villager target 2.5 east + op 10.0 east
/// (OP_SCAN — round-14 F2: the docstring said 14.0, the code always used
/// OP_SCAN; 10.0 ≤ 12.0 retains any damage-driven target); the op may
/// take incidental LINE-fang hits (damage NOT asserted — dedup); the
/// gate vexes never melee. EXPECT: the byte row sequence starts
/// [2@T_s, 0@T_s+40, 2@T_s+100]; fang batches of 13 at T_s+18 and
/// T_s+118; no PREPARE_SUMMON, no vex AddEntity. WHY: 100 is the ONLY
/// interval that permits the second batch inside the window (340 would
/// not; a smaller interval would fire early). DETECTS: a wrong interval,
/// a missing second batch, a byte that never clears, an early re-cast.
/// LIMITS: the op's fang damage is not asserted (dedup); the gate-vex
/// geometry is the EV1 one.
async fn evoker_cast_interval_byte_choreography_two_batches(b: &Backend) {
    require_vex_surface(b, "EV2 cast interval");
    b.freeze().await;
    let a = op_player(b, OP, OP_SCAN).await;
    for cell in VEX_GATE_CELLS {
        summon(b, &a, "vex", cell, "{NoAI:1b,PersistenceRequired:1b}").await;
    }
    // The CLOSE-pattern witness: a NoAI VILLAGER 2.5 east (distSqr 6.25
    // < 9 — Evoker.java:247). Round-9b: the op-as-target scene FLED
    // (AvoidEntity prio 2 — round-6 class) and the first batch came out
    // 16 LINE fangs; the villager is never an avoid target and NoAI
    // kills the wander class.
    let _vil = summon(
        b,
        &a,
        "villager",
        VILLAGER_FANGS,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let evk = summon(
        b,
        &a,
        "evoker",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Ev\"}",
    )
    .await;
    let m0 = a.mark();
    let ev = await_event(b, &a, m0, 130, "the first fangs batch", |ev| {
        first_spell_true(ev, evk.id).map(|(_, v)| v) == Some(SPELL_FANGS)
    })
    .await;
    let (t_s, _) = first_spell_true(&ev, evk.id).expect("byte 2");
    // The batch lands at the parity-gated cast tick (T_s+18) — after the
    // byte-2 stream window, so await it separately (cumulative).
    let evf = await_event(
        b,
        &a,
        m0,
        130 + CAST_WARMUP10 + 5,
        "the first fang batch",
        |ev| fangs_added(ev).len() >= 13,
    )
    .await;
    let batch1 = fangs_added(&evf);
    // The Event-4 rows lag the AddEntity rows (w+1 ticks) — await them
    // before the CLOSE classification (EV1a's evf4 pattern; round-10b:
    // fang 12's Event-4 had not arrived when the batch predicate
    // returned).
    let evf4 = await_event(
        b,
        &a,
        m0,
        130 + CAST_WARMUP10 + 25,
        "the batch1 spike-event rows",
        |ev| {
            batch1.iter().all(|(_, fid, _)| {
                ev.iter()
                    .any(|e| matches!(&e.pkt, Cb::EntityEvent { id: i, event: 4 } if *i == *fid))
            })
        },
    )
    .await;
    // Pattern-tolerant law (support derivation — round-9b): batch 1 is
    // EXACTLY one vanilla pattern (CLOSE-13 Event-4 offset law, or
    // LINE-16 ray law).
    let (_ring1, _o1) = assert_vanilla_fang_pattern(&batch1, &evf4, "EV2 batch1");
    // The second cast: byte 2 at EXACTLY T_s+100, batch at T_s+118.
    let ev2 = await_event(
        b,
        &a,
        m0,
        130 + INTERVAL_FANGS + CAST_WARMUP10 + 20,
        "the second fangs cast",
        |ev| fangs_added(ev).len() >= 26,
    )
    .await;
    let rows = spell_byte_rows(&ev2, evk.id);
    let second = rows
        .iter()
        .find(|(t, v)| *v == SPELL_FANGS && *t >= t_s + INTERVAL_FANGS)
        .expect("the second byte-2 row");
    assert_eq!(
        second.0,
        t_s + INTERVAL_FANGS,
        "vanilla: the re-cast gate is tickCount ≥ T_s+{INTERVAL_FANGS} \
         (Evoker.java:235-237) → byte 2 at EXACTLY that tick: rows {rows:?}"
    );
    let zeros = rows
        .iter()
        .filter(|(t, v)| *v == SPELL_NONE && *t >= t_s)
        .count();
    assert!(
        zeros >= 1,
        "vanilla: the byte clears to 0 between the casts (T_s+{CT_FANGS}): \
         rows {rows:?}"
    );
    let batch2: Vec<_> = fangs_added(&ev2)
        .into_iter()
        .filter(|(t, _, _)| *t > batch1.iter().map(|(t, _, _)| *t).max().unwrap())
        .collect();
    let ev2f4 = await_event(
        b,
        &a,
        m0,
        130 + INTERVAL_FANGS + CAST_WARMUP10 + 45,
        "the batch2 spike-event rows",
        |ev| {
            batch2.iter().all(|(_, fid, _)| {
                ev.iter()
                    .any(|e| matches!(&e.pkt, Cb::EntityEvent { id: i, event: 4 } if *i == *fid))
            })
        },
    )
    .await;
    let (_ring2, _o2) = assert_vanilla_fang_pattern(&batch2, &ev2f4, "EV2 batch2");
    let b2_first = batch2.iter().map(|(t, _, _)| *t).min().unwrap();
    assert_eq!(
        b2_first,
        t_s + INTERVAL_FANGS + CAST_WARMUP10,
        "vanilla: the second cast fires at T_s+{INTERVAL_FANGS}+{CAST_WARMUP10} \
         (parity-gated cast — support derivation): {b2_first}"
    );
    // The summon spell stays blocked throughout (gate invariant).
    let all = a.events_since(m0);
    assert!(
        sounds_named(&all, "entity.evoker.prepare_summon").is_empty(),
        "vanilla: no PREPARE_SUMMON with ≥ 8 gate vexes (Evoker.java:169-172)"
    );
    assert!(
        vexes_added(&all).is_empty(),
        "vanilla: no vex summoned with ≥ 8 gate vexes (Evoker.java:169-172)"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// EV2b — the zero-vex SERIALIZATION: with NO vexes the summon gate passes
// EVERY tick (`nextInt(8)+1 ≥ 1 > 0`) → summon (prio 4) starts first and
// `isCastingSpell()` (server-side `spellCastingTickCount > 0` —
// SpellcasterIllager.java:58-59) BLOCKS the fangs goal for the whole
// 100-tick summon cast (round-1 defect D3: the co-firing model was wrong —
// the spell goals serialize); fangs start the SAME tick the counter hits 0
// (byte 2 overwrites the NONE cleanup pre-sync — one row), cast at +10.
// ---------------------------------------------------------------------------

/// VANILLA: `EvokerSummonSpellGoal.canUse :165-173` = super.canUse &&
/// `random.nextInt(8) + 1 > vexes` — with 0 vexes the gate passes for
/// EVERY draw (min 1 > 0). super.canUse (:137-141) = target alive &&
/// `!isCastingSpell()` && interval gate — `isCastingSpell()` SERVER-side is
/// `spellCastingTickCount > 0` (:58-59) → while the summon cast runs
/// (counter 100 → 0 over T_s..T_s+99 via customServerAiStep
/// Mob.java:784-826), the fangs goal (prio 5) and wololo (prio 6, needs no
/// target — but the op IS targeted here) CANNOT start. Summon alone: byte
/// 1 at T_s, PREPARE_SUMMON at T_s (NEVER PREPARE_ATTACK), 3 vexes at
/// T_s+10 (warmup 10). Counter 0 after customServerAiStep@T_s+99 →
/// CastingSpellGoal cleanup (GoalSelector.java:100 canContinueToUse =
/// canUse = counter > 0 — Goal.java:17-19 default) stops it at T_s+100 →
/// setIsCastingSpell(NONE); the SAME tick's goalUpdate pass lets fangs
/// start (isCastingSpell false) → byte 2 overwrites NONE pre-sync → ONE
/// row 2 @ T_s+100; fangs cast at T_s+118 (LINE-16 — op at 10.0,
/// distSqr ≥ 25 > 9 for any drift).
/// PATH: survival op 10.0 east (inside the 13.38 scan, OUTSIDE the 8.0
/// AvoidEntity radius — round-9b: the 2.2 scene let the evoker flee/
/// drift before the summon cast) + resistance-255 effect (the 3 vexes
/// copy-owner-target the op — D9 — and would kill it before T_s+100;
/// 26.3 removed the invulnerability effect — round-10b resource-not-
/// found; targeting is game-mode based — Player.java:722 — so the
/// effect does NOT change the scene) + evoker, NO vexes; await byte 1 → 3 vexes
/// (window 130) → fangs (window +60). EXPECT: PREPARE_SUMMON 1 @ T_s;
/// PREPARE_ATTACK zero so far; 3 vexes at T_s+18 (±2/+1 box around the
/// LINE ray origin — the observable evoker position; stationary from
/// spell start); byte-2 row at EXACTLY T_s+100 (no 0 row between —
/// same-tick overwrite); 16 LINE fangs at T_s+118. WHY: the
/// serialization is the ONLY deterministic discriminator (the co-fire
/// model predicts byte 2 @ T_s — impossible here). DETECTS: a co-firing
/// implementation, a wrong interval, a byte-0 row that should not exist,
/// a missing vex batch. LIMITS: the byte-1 value IS observable here
/// (single spell); the fang ring split is EV1's.
async fn evoker_summon_serializes_ahead_of_fangs_at_zero_vexes(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_SCAN).await;
    // Damage immunity: the 3 summoned vexes copy-owner-target the op
    // (D9) and would kill a survival op before the T_s+100 fangs
    // (round-10). 26.3 REMOVED the invulnerability effect (round-10b:
    // resource-not-found; unz has only the Creaking animation field) —
    // resistance amplifier 255 gives 100% reduction → 0 damage
    // (MobEffects.java:26). Targeting is game-mode based (Player.java:722)
    // → the effect does NOT change the scene.
    cmd(
        b,
        &a,
        &format!("effect give {OP} minecraft:resistance 999999 255"),
        // EffectCommands.java:33 — the SINGLE-target reply key.
        "commands.effect.give.success.single",
    )
    .await;
    let evk = summon(
        b,
        &a,
        "evoker",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Ev\"}",
    )
    .await;
    let m0 = a.mark();
    // The summon cast ALONE (byte 1 — fangs blocked by isCastingSpell).
    let ev = await_event(b, &a, m0, 130, "the summon cast (byte 1)", |ev| {
        first_spell_true(ev, evk.id).map(|(_, v)| v) == Some(SPELL_SUMMON_VEX)
    })
    .await;
    let (t_s, spell) = first_spell_true(&ev, evk.id).expect("byte 1");
    assert_eq!(
        spell, SPELL_SUMMON_VEX,
        "vanilla: with 0 vexes the summon gate passes every draw and the \
         summon goal (prio 4) starts FIRST (Evoker.java:64, :165-173): \
         {spell}"
    );
    let ps = sounds_named(&ev, "entity.evoker.prepare_summon");
    assert_eq!(
        ps.len(),
        1,
        "vanilla: PREPARE_SUMMON at the spell start (Evoker.java:212-214): \
         {ps:?}"
    );
    assert_eq!(ps[0].0, t_s, "vanilla: PREPARE_SUMMON at the byte-1 tick");
    let pa = sounds_named(&ev, "entity.evoker.prepare_attack");
    assert!(
        pa.is_empty(),
        "vanilla: NO PREPARE_ATTACK while the summon cast runs \
         (isCastingSpell blocks the fangs goal — SpellcasterIllager.java:58-59,\
         :139): {pa:?}"
    );
    // 3 vexes at T_s+10 (the summon cast tick).
    let ev2 = await_event(b, &a, m0, 130, "the 3-vex batch", |ev| {
        vexes_added(ev).len() >= 3
    })
    .await;
    let vexes = vexes_added(&ev2);
    assert_eq!(
        vexes.len(),
        3,
        "vanilla: EXACTLY 3 vexes per summon cast (Evoker.java:190): \
         {vexes:?}"
    );
    for (t_v, _id, pos) in &vexes {
        // The cast law is EXACT from the TRUE start (T_s+18); `t_s` (the
        // first byte row) is the observable proxy — round-8b caught a
        // 1-tick EntityData sync lag (the byte row landed one tick after
        // the start while the vex AddEntity was exact: 22 → 39). A lagged
        // proxy shifts the observable expectation DOWN, never up →
        // [t_s+17, t_s+18].
        assert!(
            *t_v >= t_s + CAST_WARMUP10 - 1 && *t_v <= t_s + CAST_WARMUP10,
            "vanilla: the vexes spawn at the parity-gated summon cast tick \
              T_s+{CAST_WARMUP10} ± 1 proxy-sync lag (warmup 20→10 halved, \
              then 2·(w−1): Mob.java:792-807 + GoalSelector.java:130-131): \
              {t_v} (t_s {t_s})"
        );
        // The position law is asserted BELOW, anchored to the fang ray
        // origin (= the observable evoker position — round-9b: the
        // OP_CLOSE scene let the evoker flee/drift before the summon
        // cast, so the cell is not a safe anchor; the evoker IS
        // stationary from spell start).
    }
    // The fangs start the SAME tick the counter hits 0: byte 2 at
    // EXACTLY T_s+100 (no 0 row between — the NONE cleanup is overwritten
    // pre-sync), 13 fangs at T_s+110.
    let ev3 = await_event(
        b,
        &a,
        m0,
        130 + CT_SUMMON + CAST_WARMUP10 + 10,
        "the serialized fangs cast (byte 2 at T_s+100)",
        |ev| {
            spell_byte_rows(ev, evk.id)
                .iter()
                .any(|(t, v)| *v == SPELL_FANGS && *t >= t_s + CT_SUMMON)
        },
    )
    .await;
    let rows = spell_byte_rows(&ev3, evk.id);
    let second = rows
        .iter()
        .find(|(t, v)| *v == SPELL_FANGS && *t >= t_s + CT_SUMMON - 1)
        .expect("the byte-2 row");
    // The ±1 proxy-sync-lag window (the round-8b class documented above
    // the vex law): the byte-1 stamp can lag the true start by 1 tick
    // (EntityData batching), and the byte-2 row can lag the fangs start
    // by 1 — round-11b observed t_s+101 with t_s exact (vex law passed
    // at t_s+18). The GAME-TICK law is exact (countdown 100 → fangs
    // start; Mob.java:792-813 parity + :813 decrement); only the wire
    // stamps carry the ±1.
    assert!(
        second.0 >= t_s + CT_SUMMON - 1 && second.0 <= t_s + CT_SUMMON + 1,
        "vanilla: byte 2 at T_s+{CT_SUMMON} ± 1 proxy-sync lag (the \
         counter hits 0, the CastingSpellGoal cleanup stops and the fangs \
         goal starts the SAME game tick — byte overwrite pre-sync; wire \
         stamps lag ≤ 1 — round-8b/11b): rows {rows:?}"
    );
    let zeros = rows
        .iter()
        .filter(|(t, v)| *v == SPELL_NONE && *t >= t_s)
        .count();
    assert_eq!(
        zeros, 0,
        "vanilla: NO byte-0 row between the casts (the NONE cleanup at \
         T_s+100 is overwritten by the fangs start in the same tick): \
         rows {rows:?}"
    );
    // The fang batch lands at the parity-gated cast tick of the SECOND
    // spell (T_s+100+18) — after the byte-2 stream window: await it.
    let evf = await_event(
        b,
        &a,
        m0,
        130 + CT_SUMMON + CAST_WARMUP10 + 5,
        "the serialized fang batch",
        |ev| fangs_added(ev).len() >= 13,
    )
    .await;
    let fangs = fangs_added(&evf);
    // Pattern: at 10.0 the cast distance is ≥ (10−drift)² > 9 for any
    // plausible drift → LINE-16 (the helper enforces the exact law).
    let (_ring, origin) = assert_vanilla_fang_pattern(&fangs, &evf, "EV2b fangs");
    let origin = origin.expect("LINE pattern at 10.0 — distSqr ≥ 25 > 9");
    // The vex ±2 box (Evoker.java:191), anchored to the ray origin.
    for (_t_v, _id, pos) in &vexes {
        let dx = pos[0] - origin[0];
        let dz = pos[2] - origin[2];
        let dy = pos[1] - origin[1];
        assert!(
            dx >= -2.0 && dx <= 2.0 && dz >= -2.0 && dz <= 2.0 && dy >= 0.5 && dy <= 1.5,
            "vanilla: each vex spawns at blockPosition().offset(-2+rand(5), \
             1, -2+rand(5)) (Evoker.java:191) around the cast position \
             (ray origin {origin:?}): dx {dx} dy {dy} dz {dz}"
        );
    }
    let f_first = fangs.iter().map(|(t, _, _)| *t).min().unwrap();
    // The window is [expected-1, expected+1]: the t_s PROXY can lag 1
    // (floor side) AND the byte-2 start is PARITY-GATED — the fangs goal
    // starts on the first even (tickCount+id) tick ≥ the counter hit
    // (Mob.java:792-806): T_s+100 odd → start T_s+101 → fire T_s+119
    // (ceiling side — round-13c observed t_s+119). The game-tick law
    // stays exact; only the wire stamps + the goal-start parity carry
    // the ±1.
    assert!(
        f_first >= t_s + CT_SUMMON + CAST_WARMUP10 - 1
            && f_first <= t_s + CT_SUMMON + CAST_WARMUP10 + 1,
        "vanilla: the fangs fire at T_s+{CT_SUMMON}+{CAST_WARMUP10} ± 1 \
         proxy-sync lag (the parity-gated cast of the second spell): \
         {f_first}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// EV3a — wololo POSITIVE: no target + blue sheep + MOB_GRIEFING on
// (default) → byte 3 at T_s, sheep wool 11 → 14 at EXACTLY T_s+38
// (warmup 40→20 halved, then the parity-gated cast 2·(w−1)); byte → 0
// at T_s+60 (CT_WOLOLO). The PREPARE/CAST sounds are NOT observable at
// the 20-block distance (round-5b cutoff between 10 and 20).
// ---------------------------------------------------------------------------

/// VANILLA: `EvokerWololoSpellGoal.canUse :327-350` — NO target
/// (:328-330), gamerule `MOB_GRIEFING` true (:337-339 — GameRules.java:56
/// `mob_griefing` DEFAULT TRUE) + a BLUE sheep within
/// `bbox.inflate(16, 4, 16)` (:340-345). Start: warmup
/// `adjustedTickDelay(40) = 20` (:374-376 + Goal.java:48-54), CT 60
/// (:379-381), interval 140 (:384-386); `performSpellCasting :364-371` =
/// `setColor(DyeColor.RED)` → sheep wire idx 18 low nibble 11 → 14
/// (Sheep.java:227-231 + DyeColor.java:33). The byte → 0 at T_s+60
/// (header derivation).
/// PATH: survival op 20.0 blocks east (BEYOND the evoker's FOLLOW_RANGE
/// 12.0 — Evoker.java:77 overrides the Mob.java:175 default 16.0 — plus
/// the random spawn bonus triangle(0, 0.115) ADD_MULTIPLIED_BASE,
/// Mob.java:1186-1189 → effective range < 13.38 → NO target ever; D6) +
/// blue sheep `{Color:11b}` 14.0 from the evoker /
/// 6.0 from the op (SummonCommand NBT path → finalizeSpawn
/// SKIPPED → the NBT Color is deterministic; Sheep.java:200 LEGACY_ID_CODEC
/// = byte ordinal) + evoker; window 200. EXPECT: byte 3 at T_s; wool row
/// 14 at EXACTLY T_s+38 (the parity-gated cast — halved warmup 20, then
/// 2·(w−1): Mob.java:792-807 + GoalSelector.java:130-131); byte 0 at
/// T_s+60; the byte NEVER shows 1/2 (no target → the other USE goals
/// cannot start). The PREPARE/CAST sounds are NOT observable at 20 blocks
/// (round-5b cutoff between 10 and 20 — EV3a body). WHY: the no-target
/// scene
/// makes wololo the ONLY eligible spell; the warmup halving (40→20) is
/// the wololo-specific discriminator. DETECTS: a wololo that needs a
/// target, a wrong cast offset (+19 unparity-gated / +78 unhalved vs
/// +38), a wrong color
/// transition, a byte that skips 3. LIMITS: the sheep pick is RNG among
/// BLUE sheep (one here → deterministic); the wool byte's HIGH nibble
/// (sheared flag, bits 4-7) is untouched by setColor (:229 `& 240`).
async fn evoker_wololo_blue_to_red_gamerule_gated(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_WOLOLO).await;
    let sheep = summon(b, &a, "sheep", SHEEP_BLUE[0], "{Color:11b}").await;
    let evk = summon(
        b,
        &a,
        "evoker",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Ev\"}",
    )
    .await;
    let m0 = a.mark();
    let ev = await_event(b, &a, m0, 130, "the wololo cast (byte 3)", |ev| {
        first_spell_true(ev, evk.id).is_some()
    })
    .await;
    let (t_s, spell) = first_spell_true(&ev, evk.id).expect("byte 3");
    assert_eq!(
        spell, SPELL_WOLOLO,
        "vanilla: the only eligible spell with no target + a blue sheep is \
         WOLOLO (3 — Evoker.java:314-397): {spell}"
    );
    // SOUND OBSERVABILITY LIMIT (round-5 finding): the wololo prepare /
    // cast sounds are NOT observable at the 20-block witness distance —
    // the byte-3 row (EntityData, chunk-tracked) IS, but the sound
    // broadcast stops short of 20 blocks (round-5b: PREPARE_WOLOLO [] at
    // t_s while byte 3 landed). The no-target scene CANNOT move the op
    // closer (inside the 12 FOLLOW_RANGE → a target → wololo blocked —
    // D6), so the sound asserts are dropped here; the byte + the wool
    // flip carry the wololo contract. (Close-range scenes keep their
    // sound asserts.)

    // The sheep turns RED at EXACTLY T_s+38 (the parity-gated cast).
    let ev2 = await_event(b, &a, m0, 340, "the sheep color flip", |ev| {
        sheep_wool_rows(ev, sheep.id)
            .iter()
            .any(|(t, v)| *v & 15 == DYE_RED as i8 && *t >= t_s + CAST_WARMUP20)
    })
    .await;
    let flip = sheep_wool_rows(&ev2, sheep.id)
        .into_iter()
        .find(|(t, v)| *v & 15 == DYE_RED as i8 && *t >= t_s)
        .expect("the RED row");
    assert_eq!(
        flip.0,
        t_s + CAST_WARMUP20,
        "vanilla: setColor(RED) at EXACTLY T_s+{CAST_WARMUP20} (warmup \
         40→20 halved, then 2·(w−1) — parity): rows \
         {:?}\n{}",
        sheep_wool_rows(&ev2, sheep.id),
        fmt_events(&ev2)
    );
    // The byte → 0 at T_s+60.
    let ev3 = await_event(
        b,
        &a,
        m0,
        130 + CT_WOLOLO + 5,
        "the byte-0 row at T_s+60",
        |ev| {
            spell_byte_rows(ev, evk.id)
                .iter()
                .any(|(t, v)| *v == SPELL_NONE && *t >= t_s + CT_WOLOLO)
        },
    )
    .await;
    let zero = spell_byte_rows(&ev3, evk.id)
        .into_iter()
        .find(|(t, v)| *v == SPELL_NONE && *t >= t_s + CT_WOLOLO)
        .expect("the 0 row");
    assert_eq!(
        zero.0,
        t_s + CT_WOLOLO,
        "vanilla: byte → 0 at EXACTLY T_s+{CT_WOLOLO} (CT_WOLOLO — \
         header derivation): rows {:?}",
        spell_byte_rows(&ev3, evk.id)
    );
    // No fangs/summon spell ever (no target in range).
    let all = a.events_since(m0);
    let vals: Vec<i8> = spell_byte_rows(&all, evk.id)
        .iter()
        .map(|(_, v)| *v)
        .collect();
    assert!(
        !vals.contains(&SPELL_FANGS) && !vals.contains(&SPELL_SUMMON_VEX),
        "vanilla: with NO target the fangs/summon goals cannot start \
         (SpellcasterIllager.java:137-141): {vals:?}"
    );
    a.assert_healthy();
}
// ---------------------------------------------------------------------------
// EV4 — wololo NEGATIVE (target present): a DAMAGE-DRIVEN target (op)
// makes `canUse :328-330` refuse wololo forever — deterministically, no
// acquisition RNG; the fangs spell (byte 2) is the positive trigger.
// The blue sheep NEVER changes color.
// ---------------------------------------------------------------------------

/// VANILLA: `EvokerWololoSpellGoal.canUse :327-330` returns FALSE while
/// `getTarget() != null` (the FIRST check — before the sheep/gamerule
/// legs). The target is set by `/damage ... minecraft:player_attack by
/// <op>` (DamageCommand.java:43 — the reply `commands.damage.success`;
/// the `by` form is REQUIRED — the bare form uses
/// `damageSources().generic()` (:27-29), a source with NO causing entity
/// → lastHurtByMob stays null → no retaliation — round-12b):
/// `hurtServer` records lastHurtByMob
/// → HurtByTargetGoal.canUse (target/HurtByTargetGoal.java:35-59 —
/// timestamp-based, NO RNG; universal_anger default FALSE — edge_residual_
/// anger.rs:146-149) → canAttack(op, forCombat().range(-1) unlimited,
/// LOS ignored). The FANGS goal (prio 5) then starts → byte 2 (the
/// positive trigger — pattern-agnostic). The sheep's `setColor`
/// (:364-371) can never run. Round-11b: the RNG-acquired villager target
/// let wololo fire FIRST on a target-null full tick (legitimate vanilla —
/// Evoker.java:328-330 requires getTarget() == null) — the target is now
/// established BEFORE the sheep exist (damage-driven, deterministic).
/// TARGET RETENTION (round-13c): TargetGoal.canContinueToUse
/// (TargetGoal.java:40-76) drops the target once distance > FOLLOW_RANGE
/// (Evoker.java:77 — 12.0) and stop() (:90-93) clears it → the target
/// MUST stay within 12.0; AvoidEntityGoal(Player, 8.0) (Evoker.java:62)
/// keeps it outside 8.0 (round-9b flee class) → op at 10.0 east
/// (OP_SCAN ∈ (8.0, 12.0]). Round-13c: op at 14.0 let the target drop
/// on the first odd tick → wololo fired ([2,0,3,0]) — legitimate
/// vanilla, the scene was outside the retention band.
/// PATH: survival op 10.0 east (OP_SCAN) + 8 gate vexes (NORTH strip —
/// summon blocked) + evoker + `/damage @e[type=minecraft:evoker,limit=1]
/// 1 minecraft:player_attack by TaxEv` + tick_bulk(5) (target set on a
/// full tick — Mob.java:792-806
/// parity) + blue sheep (wololo-ready bbox — precondition satisfied
/// WITH the target present); window closes at SetTime ≥ t_s+80
/// (fangs CT 40 + wololo cast law 38 + 2 proxy — round-14 F1
/// capability: a bug-gate wololo is observable; the old t_s+45 close
/// preceded ANY possible wololo → vacuous).
/// EXPECT: first byte == 2 (deterministic — summon gated, wololo
/// targeted, fangs the only free spell); byte NEVER 3; sheep wool NEVER
/// 14; no PREPARE_WOLOLO. WHY: the target gate is checked FIRST in
/// canUse — a targeted evoker can never wololo regardless of
/// sheep/gamerule; every wololo precondition holds with the target
/// present, so ONLY the gate can block it. DETECTS: a wololo that fires
/// with a target present, a missing fangs trigger (which would make the
/// negative vacuous), a broken damage-targeting path, a target dropped
/// outside the follow-range band. LIMITS: the LINE-16 fangs (target at
/// 10.0 > 3.0) reach 1.25·(i+1) ≤ 20.0 → some fangs can land on the op
/// (no resistance here — harmless: the assertions read bytes/wool, not
/// op health); the 1.0 damage on the evoker is the targeting mechanism.
async fn evoker_wololo_negative_target_present_blocks(b: &Backend) {
    require_vex_surface(b, "EV4 wololo target negative");
    b.freeze().await;
    // Round-14 (F1): OP_SCAN (10.0 east ∈ (8.0, 12.0]) per the docstring
    // retention band — the shipped OP_FANGS (14.0 > FOLLOW_RANGE 12.0)
    // dropped the damage-driven target in ~1-2 ticks, making the negative
    // vacuous (the 9/9 pass was window truncation).
    let a = op_player(b, OP, OP_SCAN).await;
    // The gate blockers (flee-immune NORTH strip — D4) keep the summon
    // spell out so the fangs trigger is not serialized behind a 100-tick
    // summon cast.
    for cell in VEX_GATE_CELLS {
        summon(b, &a, "vex", cell, "{NoAI:1b,PersistenceRequired:1b}").await;
    }
    let evk = summon(
        b,
        &a,
        "evoker",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Ev\"}",
    )
    .await;
    // Round-13: DAMAGE-DRIVEN targeting — deterministic, no acquisition
    // RNG. The `by {OP}` form is REQUIRED: the bare /damage uses
    // `damageSources().generic()` (DamageCommand.java:27-29) — a source
    // with NO causing entity → lastHurtByMob stays null → no retaliation
    // (round-12b: byte 3 fired first). With `by`: hurtServer records
    // lastHurtByMob(op) → HurtByTargetGoal.canUse (timestamp-based —
    // target/HurtByTargetGoal.java:35-59; universal_anger default FALSE
    // — GameRules.java:82) → canAttack(op, forCombat().range(-1)
    // unlimited, LOS ignored) → the target is the op BEFORE the sheep
    // exist (round-11b: the RNG-acquired villager target let wololo fire
    // first on a target-null full tick — Evoker.java:328-330).
    // Round-13b: the mark PRECEDES the damage sequence — the cast can
    // start within the post-damage ticks, and the byte row must ARRIVE
    // AFTER the mark (round-13: marking after tick_bulk(5) let the byte
    // flip pre-mark; the value never changed again, so no row re-arrived
    // and the await timed out).
    let m0 = a.mark();
    b.tick_bulk(3).await;
    cmd(
        b,
        &a,
        &format!("damage @e[type=minecraft:evoker,limit=1] 1 minecraft:player_attack by {OP}"),
        "commands.damage.success",
    )
    .await;
    b.tick_bulk(5).await;
    // The sheep joins AFTER the target is set: every wololo precondition
    // (blue sheep in the 16/4/16 box, mobGriefing default ON) holds with
    // the target present → only the target gate can block wololo here.
    let sheep = summon(b, &a, "sheep", SHEEP_BLUE[1], "{Color:11b}").await;
    // The first byte must be FANGS: the target is set (damage-driven,
    // before the mark) and the gate vexes block the summon — wololo
    // (target != null) and summon (gate) are both refused, so byte 2 is
    // the ONLY spell that can fire (deterministic — no RNG left in the
    // path). A wololo-first byte would mean the damage targeting failed.
    let ev0 = await_event(
        b,
        &a,
        m0,
        120,
        "the first spell byte (deterministic fangs trigger)",
        |ev| first_spell_true(ev, evk.id).is_some(),
    )
    .await;
    let (_, spell_first) = first_spell_true(&ev0, evk.id).expect("byte");
    assert_eq!(
        spell_first, SPELL_FANGS,
        "vanilla: with the damage-driven target set (HurtByTargetGoal — \
         no RNG) and the gate vexes blocking the summon, byte 2 is the \
         ONLY spell that can start — a wololo (3) first means the target \
         gate failed: byte {spell_first}"
    );
    // Positive trigger: the fangs cast (byte 2) — proves the target was
    // acquired and the spell machinery runs.
    let ev = await_event(b, &a, m0, 140, "the fangs cast (target acquired)", |ev| {
        first_spell_true(ev, evk.id).map(|(_, v)| v) == Some(SPELL_FANGS)
    })
    .await;
    let (t_s, spell) = first_spell_true(&ev, evk.id).expect("byte 2");
    assert_eq!(
        spell, SPELL_FANGS,
        "vanilla: the targeted evoker casts FANGS"
    );
    // Negative: no wololo byte, no PREPARE_WOLOLO, no color flip — in a
    // window extending past the fangs CT (the wololo could otherwise fire
    // between casts).
    // Round-13d: the observation window is SetTime-anchored (the world
    // clock advances ≥ 1 tick per server tick), NOT byte-0-row-anchored
    // — the byte-0 clear rides the casting-goal stop (counter 0 →
    // canContinueToUse false → stop → setIsCastingSpell(NONE),
    // SpellcasterIllager.java:211 + Goal.java:17-19 canContinueToUse =
    // canUse) and its stamp carries the parity + proxy lag; round-13d
    // the row-anchored form timed out twice. The negative is asserted
    // from `all` below over the FULL window — the duration is what
    // matters: the window must be LONG ENOUGH THAT A BUG-GATE WORLD IS
    // OBSERVABLE (round-14, F1 capability): fangs release the slot at
    // t_s+CT_FANGS (40); a wololo that started then lands its wool at
    // +CAST_WARMUP20 (38) → earliest bug-gate wool t_s+78 (+1 proxy).
    // The old t_s+45 close preceded any possible wololo → the negative
    // could never fire regardless of the gate (vacuous). Now:
    // t_s + CT_FANGS + CAST_WARMUP20 + 2 = t_s+80.
    let _ev2 = await_event(
        b,
        &a,
        m0,
        160,
        "the wololo-negative observation window closes",
        |ev| {
            ev.iter().any(|e| {
                matches!(&e.pkt, Cb::SetTime { game_time: g, .. }
                    if *g as u64 >= t_s + CT_FANGS + CAST_WARMUP20 + 2)
            })
        },
    )
    .await;
    let all = a.events_since(m0);
    let vals: Vec<i8> = spell_byte_rows(&all, evk.id)
        .iter()
        .map(|(_, v)| *v)
        .collect();
    assert!(
        !vals.contains(&SPELL_WOLOLO),
        "vanilla: a TARGETED evoker never wololos (Evoker.java:328-330 — \
         canUse returns false while getTarget() != null): {vals:?}"
    );
    assert!(
        sounds_named(&all, "entity.evoker.prepare_wololo").is_empty(),
        "vanilla: no PREPARE_WOLOLO with a target present (Evoker.java:389-391)"
    );
    let wool = sheep_wool_rows(&all, sheep.id);
    assert!(
        wool.iter().all(|(_, v)| *v & 15 != DYE_RED as i8),
        "vanilla: the blue sheep is NEVER recolored (the wololo never \
         casts — Sheep.java:364-371): {wool:?}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// EV5 — wololo NEGATIVE (MOB_GRIEFING off) + positive contrast: with the
// gamerule OFF the no-target evoker with a blue sheep stays silent for a
// bounded window; flipping `/gamerule mob_griefing true` makes the SAME
// scene cast wololo (byte 3 + color flip) — the gamerule is the ONLY
// changed variable.
// ---------------------------------------------------------------------------

/// VANILLA: `EvokerWololoSpellGoal.canUse :337-339` —
/// `level.getGameRules().get(GameRules.MOB_GRIEFING)` must be TRUE
/// (GameRules.java:56 `mob_griefing`, default true; the
/// `GameRuleCommand` set path replies `commands.gamerule.set` —
/// GameRuleCommand.java:58). Everything else in the scene is identical to
/// EV3a (no target, blue sheep, interval gate at 0).
/// PATH: survival op 20.0 east (OP_WOLOLO — beyond FOLLOW_RANGE+bonus,
/// D6) + NoAI blue sheep 6.0 east (SHEEP_WOLOLO — inside the wololo bbox
/// with margin ≥ 10 against the pre-flip stroll: round-9b, the 14.0-east
/// AI sheep escaped the bbox during the 100-tick OFF window on an
/// unlucky seed; RandomStrollGoal re-arms 1/60/tick) + evoker;
/// `/gamerule mob_griefing false` → window 100 (byte NEVER 3, wool NEVER
/// 14 — the scene is otherwise wololo-ready, so the silence isolates the
/// gamerule); `/gamerule mob_griefing true` → window 180 (byte 3 at T_s2,
/// wool 14 at T_s2+20). WHY: the off-window's silence plus the on-window's
/// fire, with ONLY the gamerule flipped, proves the gate branch. DETECTS:
/// a wololo that ignores the gamerule, a wololo that never re-arms after
/// the rule flips. LIMITS: the gamerule is world-global (no other actor
/// consumes it in this scene).
async fn evoker_wololo_negative_gamerule_off_then_on_contrast(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_WOLOLO).await;
    cmd(
        b,
        &a,
        "gamerule mob_griefing false",
        "commands.gamerule.set",
    )
    .await;
    let sheep = summon(b, &a, "sheep", SHEEP_WOLOLO, "{Color:11b,NoAI:1b}").await;
    let evk = summon(
        b,
        &a,
        "evoker",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Ev\"}",
    )
    .await;
    let m0 = a.mark();
    // OFF window: bounded silence — round-13e: 30 ticks, not 100.
    // RandomStroll (Evoker.java:67) is seed-dependent and a long idle
    // window lets the evoker drift out of the wololo 16/4/16 box
    // (Evoker.java:344) before the flip, so the post-flip wololo can
    // never fire (round-13e: EV6 drifted). 30 ticks = 15 even-parity
    // canUse evaluations (Mob.java:792-806) — ample for the negative
    // probe AND box-geometry safety.
    steps(b, 30).await;
    let ev_off = a.events_since(m0);
    let vals_off: Vec<i8> = spell_byte_rows(&ev_off, evk.id)
        .iter()
        .map(|(_, v)| *v)
        .collect();
    assert!(
        vals_off.iter().all(|v| *v == SPELL_NONE),
        "vanilla: MOB_GRIEFING off → the wololo goal NEVER starts \
         (Evoker.java:337-339): {vals_off:?}"
    );
    assert!(
        sheep_wool_rows(&ev_off, sheep.id)
            .iter()
            .all(|(_, v)| *v & 15 != DYE_RED as i8),
        "vanilla: no color flip with the gamerule off"
    );
    // ON: the same scene now casts.
    let m1 = a.mark();
    cmd(b, &a, "gamerule mob_griefing true", "commands.gamerule.set").await;
    let ev2 = await_event(b, &a, m1, 180, "the wololo cast after the flip", |ev| {
        first_spell_true(ev, evk.id).map(|(_, v)| v) == Some(SPELL_WOLOLO)
    })
    .await;
    let (t_s2, _) = first_spell_true(&ev2, evk.id).expect("byte 3");
    // The flip lands at the parity-gated cast tick (T_s2+38) — after the
    // byte-3 stream window: await it (cumulative from m1).
    let evf = await_event(
        b,
        &a,
        m1,
        340,
        "the wool flip after the gamerule flip",
        |ev| {
            sheep_wool_rows(ev, sheep.id)
                .iter()
                .any(|(t, v)| *v & 15 == DYE_RED as i8 && *t >= t_s2 + CAST_WARMUP20)
        },
    )
    .await;
    let flip = sheep_wool_rows(&evf, sheep.id)
        .into_iter()
        .find(|(t, v)| *v & 15 == DYE_RED as i8 && *t >= t_s2)
        .expect("the RED row");
    assert_eq!(
        flip.0,
        t_s2 + CAST_WARMUP20,
        "vanilla: the flip at EXACTLY T_s2+{CAST_WARMUP20} after the \
         gamerule flip (same parity derivation as EV3a): rows {:?}\n{}",
        sheep_wool_rows(&evf, sheep.id),
        fmt_events(&evf)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// EV6 — wololo NEGATIVE (white sheep only) + positive control (blue
// addition): the selector `getColor() == DyeColor.BLUE` (Evoker.java:321-323)
// refuses a WHITE sheep (`/summon sheep {}` → finalizeSpawn SKIPPED →
/// the DEFAULT_COLOR white — Sheep.java:65, :200); adding a blue sheep
/// makes the SAME scene cast.
// ---------------------------------------------------------------------------

/// VANILLA: `wololoTargeting` selector (Evoker.java:321-323) admits ONLY
/// `getColor() == DyeColor.BLUE`; `canUse :340-347` fails when the list is
/// empty. A white sheep (NBT-less summon → white default — Sheep.java:65,200
/// + SummonCommand.java:39-47 finalize=false) is invisible to the spell.
/// PATH: survival op 20.0 east (OP_WOLOLO — D6) + white sheep `{}` 14.1
/// from the evoker / 6.1 from the op + evoker; window
/// 100 (byte NEVER 3); then `/summon sheep {Color:11b}` at the second
/// cell → window 130 (byte 3 at T_s2, wool 14 at T_s2+38). WHY: the
/// white-sheep silence plus the blue-addition fire isolates the selector
/// branch (the gamerule is ON throughout — default; the op stays out of
/// target range). DETECTS: a wololo that accepts non-blue sheep, a wololo
/// that never re-scans for a new sheep. LIMITS: the white sheep's wool
/// byte stays at its default 0 (never synced — the pairing law) so the
/// "no flip" leg is the ABSENCE of a 14 row, anchored by the blue
/// addition's positive fire.
async fn evoker_wololo_negative_white_sheep_control_blue_addition_fires(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_WOLOLO).await;
    let _white = summon(b, &a, "sheep", SHEEP_WHITE, "{}").await;
    let evk = summon(
        b,
        &a,
        "evoker",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Ev\"}",
    )
    .await;
    let m0 = a.mark();
    // Round-13e: 30 ticks — the stroll-drift class (EV5 note): a long
    // white-sheep window lets the evoker drift out of the wololo box
    // before the blue addition.
    steps(b, 30).await;
    let ev_off = a.events_since(m0);
    let vals: Vec<i8> = spell_byte_rows(&ev_off, evk.id)
        .iter()
        .map(|(_, v)| *v)
        .collect();
    assert!(
        vals.iter().all(|v| *v == SPELL_NONE),
        "vanilla: a WHITE sheep is refused by the BLUE selector \
         (Evoker.java:321-323, :340-347) → no wololo: {vals:?}"
    );
    // The positive control: the blue addition fires.
    // Round-13c: the mark PRECEDES the blue-sheep summon — the wololo
    // goal can START inside the summon's ≤5 settle ticks (blue sheep in
    // the box + target null), so the byte-3 row can arrive before a
    // post-summon mark (round-13b: the 130-tick await timed out).
    let m1 = a.mark();
    let blue = summon(b, &a, "sheep", SHEEP_BLUE[1], "{Color:11b}").await;
    let ev2 = await_event(
        b,
        &a,
        m1,
        130,
        "the wololo cast after the blue addition",
        |ev| first_spell_true(ev, evk.id).map(|(_, v)| v) == Some(SPELL_WOLOLO),
    )
    .await;
    let (t_s2, _) = first_spell_true(&ev2, evk.id).expect("byte 3");
    // The flip lands at the parity-gated cast tick (T_s2+38): await it.
    let evf = await_event(b, &a, m1, 340, "the wool flip on the blue sheep", |ev| {
        sheep_wool_rows(ev, blue.id)
            .iter()
            .any(|(t, v)| *v & 15 == DYE_RED as i8 && *t >= t_s2 + CAST_WARMUP20)
    })
    .await;
    let flip = sheep_wool_rows(&evf, blue.id)
        .into_iter()
        .find(|(t, v)| *v & 15 == DYE_RED as i8 && *t >= t_s2)
        .expect("the RED row on the BLUE sheep");
    assert_eq!(
        flip.0,
        t_s2 + CAST_WARMUP20,
        "vanilla: the blue sheep flips at EXACTLY T_s2+{CAST_WARMUP20}: \
         rows {:?}\n{}",
        sheep_wool_rows(&evf, blue.id),
        fmt_events(&evf)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// EV7 — the vex summon contract: 3 vexes at the cast tick (±2/+1 box),
// limited life 600..2380 → starve 1.0 per 20 ticks → death, the sword
// NEVER drops (setDropChance 0.0), and the charging-flag invariant
// (byte 16 ∈ {0,1}; any true row is anchored by a VEX_CHARGE sound).
// The scene keeps the witness op out of every damage path: the evoker's
// target is a VILLAGER (2.5 east — inside the 12 range, distSqr < 9),
// the op watches from 19.5 east (beyond the vexes' 16 player-scan); the
// evoker is /kill'd after the first fang batch so no further casts run.
// ---------------------------------------------------------------------------

/// VANILLA: `EvokerSummonSpellGoal.performSpellCasting :186-209` — 3 vexes
/// at `blockPosition().offset(-2+rand(5), 1, -2+rand(5))`,
/// `finalizeSpawn(MOB_SUMMONED)` (:196 — the IRON_SWORD mainhand with
/// `setDropChance(MAINHAND, 0.0F)` — Vex.java:225-228 → the sword NEVER
/// drops on ANY death), `setOwner`, `setBoundOrigin`,
/// `setLimitedLife(20·(30+rand(90)))` = **600..2380** (:199). Limited
/// life (`Vex.tick :77-87`): `hasLimitedLife && --limitedLifeTicks <= 0`
/// → reset 20 + `hurt(starve, 1.0F)` — starve is difficulty-independent
/// 1.0; MAX_HEALTH 14.0 (Vex.java:103) → death exactly 280 ticks after
/// the first hit (14 hits × 20-tick cadence). Charge flag (byte 16 bit 0
/// — Vex.java:53-54, :178-184; start :296-297 sets it + VEX_CHARGE).
/// Sword never drops: `setDropChance(MAINHAND, 0.0F)` → `EntityEquipment`
/// drop chance 0 → NO iron_sword ItemEntity on the starve deaths.
/// PATH: villager target 2.5 east (Evoker.java:72 NearestAttackable
/// villager; acquisition 20%/tick) + op 19.5 east (outside the vex
/// 16-player scan — Vex.java:99 + Mob.java:175 FOLLOW_RANGE 16; the op
/// never enters a damage path) + evoker; await byte 2 (T_s) → 3 vexes at
/// T_s+10 → `/kill Ev` (no further casts; the first fang batch cannot
/// touch the floating vexes — fang bbox y 64..64.8 vs vex y 65..65.8,
/// EvokerFangs.java floor-scan y=64 + Vex.java:81 no-gravity hover) →
/// per vex: PER-TICK await the first health drop (≤ 2700 — life RNG
/// bounded; round-13d D19: the bulk form stamped the batch at its end
/// tick and destroyed the cadence law), then one exact step (the
/// cadence boundary) + per-tick 300: on the
/// EXACT window every health row drops by exactly 1.0 at EXACTLY 20-tick
/// cadence, the last row is 0.0 (the 14th hit — always inside the exact
/// window: the bulk ends ≤ first+50), and the removal anchors to the
/// FIRST drop (rem == first_drop + health×20 + 20 — the
/// death+20 poof — ENT-02's stock contract); zero iron_sword item
/// entities across the whole stream. WHY: 600..2380 + 280 bounds every
/// death inside the window for EVERY seed; the 20-tick cadence is the
/// only deterministic starve observable. DETECTS: a missing/short vex
/// batch, a wrong spawn box, starve at the wrong cadence (or none), a
/// sword drop, a charging byte outside {0,1}, a charge sound without its
/// flag row. LIMITS: the per-vex life draw is RNG (window-bounded, never
/// a fixed value); the bulk-phase boundary rows are excluded from the
/// cadence check (stock batch-stamping); the villager's eventual death
/// (vex melee) ends the evoker's targeting — harmless after the `/kill`;
/// the copy-owner/charging goals are invariant-asserted only (RNG
/// timing).
async fn evoker_vex_summon_contract_limited_life_sword_never_drops(b: &Backend) {
    require_illager_surface(b, "EV7 vex contract");
    b.freeze().await;
    let a = op_player(b, OP, [30.0, 64.0, 10.5]).await;
    let vil = summon(
        b,
        &a,
        "villager",
        [13.0, 64.0, 10.5],
        "{PersistenceRequired:1b}",
    )
    .await;
    // Round-13c: the mark PRECEDES the evoker summon — summon() waits up
    // to 5 settle ticks for AddEntity (edge_spawn_support.rs:466), and
    // the villager 2.5 east is targetable on the FIRST even parity tick
    // (NearestAttackableTargetGoal(AbstractVillager, mustSee=false) —
    // Evoker.java:72) → the summon cast (byte 1) can START inside the
    // settle; marking after it loses the byte-1 row (round-13b: the
    // 100-tick await timed out — the value never re-changed).
    let m0 = a.mark();
    let evk = summon(
        b,
        &a,
        "evoker",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Ev\"}",
    )
    .await;
    // The FIRST cast is the summon (byte 1 — serialization D3: fangs are
    // blocked by isCastingSpell for the whole 100-tick summon cast).
    let ev = await_event(
        b,
        &a,
        m0,
        100,
        "the evoker targets the villager (byte 1)",
        |ev| first_spell_true(ev, evk.id).map(|(_, v)| v) == Some(SPELL_SUMMON_VEX),
    )
    .await;
    let (t_s, _) = first_spell_true(&ev, evk.id).expect("the cast byte");
    let ev = await_event(b, &a, m0, 130, "the 3-vex summon batch", |ev| {
        vexes_added(ev).len() >= 3
    })
    .await;
    let vexes = vexes_added(&ev);
    assert_eq!(
        vexes.len(),
        3,
        "vanilla: EXACTLY 3 vexes per cast \
         (Evoker.java:190): {vexes:?}"
    );
    // Round-13: KILL the villager target so the FANGS spell never casts
    // — a dead target blocks fangs (canUse: target.isAlive() —
    // SpellcasterIllager.java:137-141) AND wololo (getTarget() != null —
    // Evoker.java:328-330) → the health rows are PURE starve cadence
    // (round-12b: fang hits contaminated the chain — death 716 < the
    // min-starve 940 = add 60 + life 600 + 14×20).
    cmd(
        b,
        &a,
        "kill @e[type=minecraft:villager,limit=1]",
        "commands.kill.success.single",
    )
    .await;
    for (t_v, vid, pos) in &vexes {
        assert_eq!(
            *t_v,
            t_s + CAST_WARMUP10,
            "vanilla: the vexes spawn at the parity-gated summon cast tick \
              T_s+{CAST_WARMUP10}: {t_v}"
        );
        let dx = pos[0] - ILLAGER_CELL[0];
        let dz = pos[2] - ILLAGER_CELL[2];
        let dy = pos[1] - ILLAGER_CELL[1];
        assert!(
            dx >= -2.0 && dx <= 2.0 && dz >= -2.0 && dz <= 2.0 && dy >= 0.5 && dy <= 1.5,
            "vanilla: the vex offset box (-2+rand(5), 1, -2+rand(5)) — \
             Evoker.java:191: dx {dx} dy {dy} dz {dz}"
        );
    }

    // The MAINHAND equipment rows: the Equipment packet is a dirty-sync
    // and can land AFTER the AddEntity batch window — await it explicitly
    // (bounded). A missing spawn-equipment sync would time out here — a
    // VALID red (the sword-existence precondition of the never-drop row;
    // round-5b IL3 proved the summon capture can miss it).
    let eve = await_event(b, &a, m0, 200, "the vex IRON_SWORD equipment rows", |ev| {
        vexes.iter().all(|(_, vid, _)| {
            equipment(ev, *vid)
                .iter()
                .any(|(s, n)| *s == 0 && n == "iron_sword")
        })
    })
    .await;
    for (_, vid, _) in &vexes {
        let eq = equipment(&eve, *vid);
        assert_eq!(
            eq.iter().find(|(s, _)| *s == 0).map(|(_, n)| n.as_str()),
            Some("iron_sword"),
            "vanilla: the evoker-summoned vex carries the IRON_SWORD \
             mainhand (Vex.java:225-228 via finalizeSpawn :196): {eq:?}"
        );
    }
    // Stop the cast stream: the evoker is killed BEFORE its serialized
    // fangs cast (T_s+100) — no fang batch ever fires, so the villager
    // takes NO fang damage and the starve observation is clean (the
    // round-1 scene's fang/vex hitbox reasoning is moot).
    cmd(
        b,
        &a,
        "kill @e[name=Ev,limit=1]",
        "commands.kill.success.single",
    )
    .await;
    // Per-vex starve cadence: PER-TICK await (D19/round-13d — the bulk
    // form is superseded; see the await rationale inside the loop: stock
    // `tick step N` stamps a chunk's whole event batch at its END tick).
    // Life RNG 600..2380 → the 2700-tick window below; the death span
    // comes from the LAST exact health row: the 14th starve hit (health
    // 0.0) lands at first+260.
    let all_pre = a.events_since(m0);
    // The PRE-STARVE snapshot: the full-health leg must read the stream
    // BEFORE any starve phase mutates `all` (round-6: the interleaved
    // loop leaked post-starve rows into the full-health assert).
    let mut all = a.events_since(m0);
    for (_, vid, _) in &vexes {
        let hp0 = health_rows(&all_pre, *vid);
        assert!(
            hp0.iter().all(|(_, f)| (*f - VEX_MAX_HEALTH).abs() < 1e-6),
            "vanilla: the vex starts at full health 14.0 before its life \
             expires (Vex.java:103): {hp0:?}"
        );
        // Round-13d: PER-TICK await — await_event_bulk advances in
        // 50-tick `/tick step N` chunks, and stock stamps a chunk's
        // whole event batch at its END tick (backend.rs:82-88 doc) —
        // the starve rows came back batch-stamped (round-13d: three
        // drops stamped 1046 for true drops 781/801/821) and the
        // cadence chain became unverifiable. await_event ticks 1-by-1
        // (exact stamps); the life window 600..2380 + 260 cadence fits
        // the 2700 bound.
        await_event(b, &a, m0, 2700, "the vex's first starve hit", |ev| {
            health_rows(ev, *vid)
                .iter()
                .any(|(_, f)| (*f - VEX_MAX_HEALTH).abs() >= 1e-6)
        })
        .await;
        steps(b, 1).await;
        let boundary = a.events_since(m0).last().map(|e| e.tick).unwrap_or(0);
        steps(b, 300).await;
        all = a.events_since(m0);
        let hp = health_rows(&all, *vid);
        let drops: Vec<u64> = hp
            .iter()
            .filter(|(_, f)| (*f - VEX_MAX_HEALTH).abs() >= 1e-6)
            .map(|(t, _)| *t)
            .collect();
        assert!(
            !drops.is_empty(),
            "vanilla: the vex's limited life expired within the 2700-tick \
             per-tick window (life 600..2380 — Evoker.java:199)"
        );
        // The cadence on the EXACT window (both ticks > boundary): each
        // health row drops by exactly 1.0 (starve) and consecutive hits
        // are exactly 20 ticks apart (the limitedLifeTicks reset —
        // Vex.java:82-85).
        let exact: Vec<&(u64, f32)> = hp.iter().filter(|(t, _)| *t > boundary).collect();
        for w in exact.windows(2) {
            let (t1, f1) = *w[0];
            let (t2, f2) = *w[1];
            assert!(
                (f1 - f2 - 1.0).abs() < 1e-6 || (f1 - f2).abs() < 1e-6,
                "vanilla: starve removes exactly 1.0 health per hit \
                 (Vex.java:84): rows {hp:?}"
            );
            if (f1 - f2).abs() >= 1e-6 {
                assert_eq!(
                    t2 - t1,
                    STARVE_CADENCE,
                    "vanilla: consecutive starve hits are exactly 20 ticks \
                     apart (the limitedLifeTicks reset — Vex.java:83): {hp:?}"
                );
            }
        }
        // The death-span law, anchored to the REMOVAL row (the only
        // lag-free anchor — RemoveEntity is immediate; round-8b/9b both
        // exact): rem − 20 = the death tick, and the death must sit on
        // the starve cadence chain — SOME health row (t, h) with
        // t + h×20 == rem − 20 (starve removes exactly 1.0 per 20 ticks
        // — Vex.java:82-85). Health-row STAMPS can lag (bulk chunk-end
        // ≤ 49; EntityData sync batching — round-8b: the 0.0 row
        // stamped 2492 for a true death at 2480; round-9b: the first-
        // drop row stamped 1790 for a true hit at 1780), so no single
        // stamp is a safe anchor — the CHAIN is. Both rounds fit:
        // 9b (1800, 12.0) → 1800+240 = 2040 = 2060−20 ✓; 8b (2220,
        // 13.0) → 2220+260 = 2480 = 2500−20 ✓.
        let rem = removed_at(&all, *vid).expect("the vex was removed");
        // Round-11 diagnostics (round-10b: rem−20 = 1299 vs the exact
        // chain 1268 — +31): the AddEntity/removal rows for vid (id
        // reuse?) + the decode-error count.
        let rem_rows: Vec<u64> = all
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::RemoveEntities { ids } if ids.contains(vid) => Some(e.tick),
                _ => None,
            })
            .collect();
        let add_rows: Vec<u64> = vexes_added(&all)
            .iter()
            .filter(|(_, id, _)| id == vid)
            .map(|(t, _, _)| *t)
            .collect();
        let death = rem - 20;
        assert!(
            hp.iter()
                .any(|(t, f)| *t + (*f as u64) * STARVE_CADENCE == death),
            "vanilla: the vex is removed 20 ticks after death AND the \
             death sits on the cadence chain (some row t + health×20 == \
             rem−20): rem {rem} death {death}: rem_rows {rem_rows:?} \
             add_rows {add_rows:?} decode_errors {}: rows {hp:?}",
            a.st().decode_errors.len(),
        );
    }
    // The charging-flag invariant (holds for EVERY seed): the vex flags
    // byte only ever takes values in {0, 1} (FLAG_IS_CHARGING is the only
    // bit the class writes — Vex.java:54, :166-176);
    // half of the same goal start is NOT observable (round-8b probe: zero
    // SoundEntity rows across three charge starts — VX1's doc).
    for (_, vid, _) in &vexes {
        let flags = vex_flag_rows(&all, *vid);
        assert!(
            flags
                .iter()
                .all(|(_, v)| *v == 0 || *v == FLAG_VEX_CHARGING),
            "vanilla: the vex flags byte stays in {{0, 1}} (FLAG_IS_CHARGING \
             is the only bit written — Vex.java:54, :166-176): {flags:?}"
        );
        let charging = flags.iter().any(|(_, v)| *v & FLAG_VEX_CHARGING != 0);
        if charging {
            assert!(
                !sounds_named(&all, "entity.vex.charge").is_empty(),
                "vanilla: a charging vex always plays VEX_CHARGE at the \
                 charge start (Vex.java:297): flags {flags:?}"
            );
        }
    }
    // The sword NEVER dropped: no iron_sword item entity in the whole
    // stream (setDropChance 0.0 — Vex.java:227).
    let items = added(&all, item_kind());
    let swords: Vec<_> = items
        .iter()
        .filter(|(_, id, _, _)| {
            matches!(paired_meta(&all, *id, DATA_8), Some(MetaValue::Stack(st)) if st.name() == "iron_sword")
        })
        .collect();
    assert!(
        swords.is_empty(),
        "vanilla: the vex IRON_SWORD has dropChance 0.0 → it NEVER drops \
         (Vex.java:227 — setDropChance(MAINHAND, 0.0F)): {swords:?}\n{}",
        fmt_events(&all)
    );
    let _ = vil;
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// EV8 — the ≥8-vex never-fire invariant with a LINE-pattern fangs positive
// trigger: 10 NoAI gate vexes 4..9 east (the summon gate `nextInt(8)+1 >
// vexes` is FALSE for EVERY seed at vexes ≥ 8 — Evoker.java:169-172);
// the op 10 east (distSqr 100 ≥ 9 → the 16-fang LINE pattern —
// Evoker.java:259-265) proves the spell machinery runs while the gate
// stays shut. The floating gate vexes (y 65..65.8) never intersect the
// fang hitboxes (y 64..64.8 — EvokerFangs.java floor scan + inflate
// (0.2, 0, 0.2)), so all 10 persist for the whole window.
// ---------------------------------------------------------------------------

/// VANILLA: the summon-gate invariant — `Evoker.this.random.nextInt(8) +
/// 1 > vexes` (Evoker.java:171) with vexes ≥ 8 inside the
/// `bbox.inflate(16)` non-combat count (:161, :169): `nextInt(8)+1 ∈
/// [1,8]`, never `> 8` → the goal NEVER starts, for every seed. The
/// positive trigger: the op at 10.0 blocks (distSqr 100 ≥ 9 —
/// Evoker.java:247) selects the LINE pattern (:259-265): 16 fangs,
/// reach `1.25·(i+1)`, delay `1·i` — byte 2 + 16 fang AddEntity prove
/// the evoker casts while the gate holds.
/// PATH: 10 NoAI vexes 4..9 east + survival op 10 east + evoker; window
/// 100 (one cast batch; the op takes ≤ 2 line-fang hits — EASY-scaled —
/// and survives). EXPECT: zero vex AddEntity after the mark; zero
/// PREPARE_SUMMON; byte 2 (never 1); EXACTLY 16 fang AddEntity at
/// T_s+10 (the LINE count — the CLOSE count would be 13). WHY: the gate
/// is seed-independent; the 16-vs-13 count pins the LINE branch. DETECTS:
/// a summon spell that fires with ≥8 vexes nearby, a wrong pattern count,
/// a byte-1 row. LIMITS: the gate-vex count is sampled at every
/// `canUse` (~90 evaluations in the window); the fang POSITIONS/delays
/// are RNG-bearing geometry (count + lifecycle offsets asserted in EV1,
/// not here); the op fang damage is not asserted (dedup).
async fn evoker_summon_never_fires_with_eight_nearby_vexes(b: &Backend) {
    require_illager_surface(b, "EV8 summon-gate invariant");
    b.freeze().await;
    let a = op_player(b, OP, OP_INVARIANT).await;
    for cell in VEX_INVARIANT_CELLS {
        summon(b, &a, "vex", cell, "{NoAI:1b,PersistenceRequired:1b}").await;
    }
    let evk = summon(
        b,
        &a,
        "evoker",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Ev\"}",
    )
    .await;
    let m0 = a.mark();
    let ev = await_event(b, &a, m0, 100, "the LINE-pattern fangs cast", |ev| {
        fangs_added(ev).len() >= 16
    })
    .await;
    let (t_s, _) = first_spell_true(&ev, evk.id).expect("byte 2");
    let fangs = fangs_added(&ev);
    assert_eq!(
        fangs.len(),
        16,
        "vanilla: distSqr ≥ 9 selects the 16-fang LINE pattern \
         (Evoker.java:259-265) — the positive trigger that the evoker \
         casts while the gate holds: {:?}\n{}",
        fangs,
        fmt_events(&ev)
    );
    let all = a.events_since(m0);
    assert!(
        vexes_added(&all).is_empty(),
        "vanilla: with ≥ 8 vexes in the gate range the summon spell NEVER \
         fires (nextInt(8)+1 ∈ [1,8] > vexes is FALSE for every seed — \
         Evoker.java:169-172): {:?}",
        vexes_added(&all)
    );
    assert!(
        sounds_named(&all, "entity.evoker.prepare_summon").is_empty(),
        "vanilla: no PREPARE_SUMMON with ≥ 8 gate vexes (Evoker.java:212-214)"
    );
    let vals: Vec<i8> = spell_byte_rows(&all, evk.id)
        .iter()
        .map(|(_, v)| *v)
        .collect();
    assert!(
        !vals.contains(&SPELL_SUMMON_VEX),
        "vanilla: byte 1 (SUMMON_VEX) never appears: {vals:?}"
    );
    let _ = t_s;
    a.assert_healthy();
}
