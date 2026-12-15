//! `edge_tax_monsters_melee` WARDEN rows — the anger-threshold ladder
//! (S-W1), the projectile-vibration anger branches (S-W2), the darkness
//! aura radius/cadence (S-W3), the melee impact contract (S-W4), the dig
//! lifecycle + digging invulnerability (S-W5) and the sculk-shrieker
//! warning/summon chain (S-W6). Status: AWAITING VALIDATION.
//!
//! Dedup citations (grep-verified 2026-12-13 — cite, never re-pin):
//! - The sonic boom DAMAGE/knockback/200-cooldown contract is pinned by
//!   `combat/edge_residual_mobs.rs::sonic_boom` (stock green). These rows
//!   cover the anger/vibration/darkness/dig/shrieker sides only.
//! - Warden attribute bases (max_health 500, attack_damage 30,
//!   knockback_resistance 1.0, attack_knockback 1.5, follow_range 24,
//!   movement_speed 0.3 — `Warden.createAttributes` `Warden.java:179-181`)
//!   are the `attr_base` matrix rows (`attr_base_rows.rs:14348+`,
//!   grep-verified present — the equine C-1 lesson). Cited.
//! - The full wire-index + constant inventory lives in
//!   `edge_tax_monsters_melee_support` (module doc).

use super::edge_spawn_support::{exec_fail, ok, summon};
use super::edge_tax_monsters_melee_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP_ANGER: &str = "TaxMmW1";
const OP_PROJ: &str = "TaxMmW2";
const OP_DARK: &str = "TaxMmW3";
const OP_MELEE: &str = "TaxMmW4";
const OP_DIG: &str = "TaxMmW5";
const OP_SHRIEK: &str = "TaxMmW6";

/// The undigging fixture NBT (the combat `edge_residual_mobs` pattern):
/// `finalizeSpawn` is SKIPPED by NBT summons (`SummonCommand.java:41-46`),
/// so the memory is set explicitly; `PersistenceRequired` additionally keeps
/// `Warden.tick` (`Warden.java:241-243`) resetting DIG_COOLDOWN every tick.
const UNDIGGING_NBT: &str =
    "{PersistenceRequired:1b,Brain:{memories:{\"minecraft:dig_cooldown\":{value:{},ttl:2400L}}}}";

/// The obsidian cell geometry (copied from the combat sonic-boom fixture):
/// a 3×3×4 obsidian shell with a carved 1×1×3 interior around the warden —
/// vibration events pass (occlusion is wool-only,
/// `VibrationSystem.Listener.isOccluded` `:325-345` +
/// `occludes_vibration_signals.json` = #wool) but the warden cannot path
/// out, and the player never enters sniff-anger range (6 XZ —
/// `Sniffing.java:17,42`).
const CELL: ([i32; 3], [i32; 3]) = ([7, 64, -1], [9, 67, 1]);
const CELL_AIR: ([i32; 3], [i32; 3]) = ([8, 64, 0], [8, 66, 0]);
/// Warden centre inside the cell.
const WARDEN_POS: [f64; 3] = [8.5, 64.0, 0.5];
/// Player standing position 7 blocks west of the warden centre.
const PLAYER_POS: [f64; 3] = [1.5, 64.0, 0.5];
/// The warden's eye-height offset in the vibration position source
/// (2.9 × 0.85 — `EntityDimensions.java:13` + `EntityTypes.java:341`).
const WARDEN_EYE_OFFSET: f32 = 2.465;

// W-2 two-warden fixture (r3): B stands 18.0 blocks from SB-A's position
// (so the phase-1 SHOOT vibration reaches A ONLY) and 4.0 from SB-B's
// landing spot (so the phase 2-4 LAND vibrations reach B — A also hears them
// at 13.05 < 16, which is harmless: A's assertions are snapshot-complete
// before SB-B exists and the B-side sound counts are pos-filtered by z).
/// Warden B (open terrain, z = -16.5).
const WARDEN_B_POS: [f64; 3] = [8.5, 64.0, -16.5];
/// SB-A's summon position (phase 1 — 6.0 from A, 18.0 from B).
const SB_A_POS: [f64; 3] = [2.5, 64.5, 0.5];
/// SB-B's summon position (phases 2-4 — 4.0 from B, 13.05 from A).
const SB_B_POS: [f64; 3] = [8.5, 64.5, -12.5];
/// The player position after phase 1 — r4 RELOCATED (the stock round-2
/// refutation: at the old 2.8-block spot, B's idle SNIFF completions passed
/// the `Sniffing.stop` anger gate `closerThan(entity, 6.0, 20.0)` —
/// `Sniffing.java:41-44` — granting a spurious +35 + LISTENING_ANGRY one
/// tick before SB-B3's accepted landing, breaking the ×1 angry-sound
/// count). The new spot is 10.0 XZ from B — strictly above the 6.0 sniff
/// gate with ≥ 4 blocks of margin for B's idle stroll drift (stock round 2
/// measured ≈ 2.9), still ≤ 30 for the `closerThan(projectileOwner, 30)`
/// anger gate (`Warden.java:653`), and 27.0 from A (> 6 — A's own sniff
/// gate stays closed; A's SB-B2 crosstalk +10 remains harmless and
/// unasserted). B's volume-10.0 listening sounds carry broadcast range 160
/// (`SoundEvent.getRange`) — delivery is trivial at 10.0; the pos filter
/// separates the wardens.
const PLAYER_POS_B: [f64; 3] = [8.5, 64.0, -26.5];

/// Dual-path player teleport (stock: the console `tp`; SmolMC: `/tp @s`).
/// A player teleport emits NO vibration (GameEvent.TELEPORT fires only for
/// endermen/shulkers/chorus fruit — grep-verified) and drives no step.
async fn tp_player(
    b: &Backend,
    a: &crate::vanilla_likeness::harness::Client,
    name: &str,
    pos: [f64; 3],
) {
    match b {
        Backend::Stock(s) => {
            s.tp(name, pos, None).await;
            steps(b, 1).await;
        }
        Backend::SmolMc(_) => {
            cmd(
                b,
                a,
                &format!("tp @s {} {} {}", pos[0], pos[1], pos[2]),
                "commands.teleport.success.location.single",
            )
            .await;
            steps(b, 1).await;
        }
    }
}

/// The B-side sound rows of one name: `Cb::Sound` whose position z decodes
/// below -64 (the harness decodes the sound position ×8 fixed-point — B at
/// z = -16.5 → ≈ -132; A at z = 0.5 → ≈ +4; the midpoint -8 → threshold -64
/// separates them for any stroll drift < 8 blocks).
fn b_side_sounds(
    ev: &[crate::vanilla_likeness::harness::Event],
    name: &str,
) -> Vec<(u64, f32, f32)> {
    let want = crate::vanilla_likeness::vanilla::sound(name);
    let full = format!("minecraft:{name}");
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                sound,
                inline,
                pos,
                volume,
                pitch,
                ..
            } if (*sound == want || inline.as_deref() == Some(full.as_str())) && pos[2] < -64 => {
                Some((e.tick, *volume, *pitch))
            }
            _ => None,
        })
        .collect()
}

/// Asserts one vibration-particle row: destination = the warden's ENTITY
/// position source (id + eye offset 2.465 — `Warden.java:596` +
/// `EntityPositionSource`); when `arrival >= 0` the travel time must equal it
/// EXACTLY (`VibrationSystem.java:133-135` — `Mth.floor(distance)`).
fn assert_vibration_to_warden_eye(
    part: &(
        u64,
        crate::vanilla_likeness::harness::packets::PositionSource,
        i32,
    ),
    warden_id: i32,
    arrival: i32,
) {
    let (tick, dest, arr) = part;
    match dest {
        crate::vanilla_likeness::harness::packets::PositionSource::Entity { id, y_offset } => {
            assert_eq!(
                *id, warden_id,
                "vanilla: the vibration destination is the warden's position source (Warden.java:596)"
            );
            assert!(
                (*y_offset - WARDEN_EYE_OFFSET).abs() < 1e-4,
                "vanilla: the position-source y offset is the warden eye height 2.465 (2.9 × 0.85 — EntityDimensions.java:13), got {y_offset}"
            );
        }
        other => panic!(
            "vanilla: the warden's vibration destination must be an ENTITY position source, got {other:?}"
        ),
    }
    if arrival >= 0 {
        assert_eq!(
            *arr, arrival,
            "vanilla: travel time = Mth.floor(distance) (VibrationSystem.java:133-135), expected {arrival}, got {arr} at {tick}"
        );
    }
}

/// VANILLA: the anger-threshold ladder CALM→AGITATED over the CLIENT_ANGER_LEVEL
/// wire (index 16) — r3 REDESIGN: the STEP vibration is gated by the
/// `moveDist > nextStep` accumulator, NOT by every move: `nextStep` starts
/// at 1.0 (`Entity.java:310`) and each 1-block horizontal step adds
/// `horizontalDistance × 0.6` (`Entity.java:951-955` —
/// `applyMovementEmissionAndPlaySound`), so the FIRST step (0.6) emits NO
/// GameEvent.STEP; the SECOND (1.2 > 1.0) does, and after each firing
/// `nextStep = (int)moveDist + 1` (`Entity.java:967,1356-1358`). Fire pattern
/// for the 1.5↔2.5 oscillation: steps 2, 4, 5, 7, ... (the step-5 float drift
/// 3.0000001 > 3 is absorbed by the bounded loop below).
/// `Warden.java:288-291` syncs `getActiveAnger(getTarget())` (no target →
/// `highestAnger` — `AngerManagement.java:179-181`) at `tickCount % 20 == 0`,
/// AFTER `angerManagement.tick` decremented every suspect with `anger > 1`
/// (`AngerManagement.java:98-120`). Each ACCEPTED step vibration adds
/// `increaseAngerAt(player)` = 35 (`Warden.java:663-665` non-projectile
/// branch); the 40-tick VIBRATION_COOLDOWN gate (`Warden.java:621,644`)
/// rejects firings inside the window — a rejection drops BEFORE scheduling →
/// no click, no particle, no anger (T-4). Travel time = `Mth.floor(distance)`
/// to the warden's eye position source (`VibrationSystem.java:133-135,311-313`;
/// `EntityPositionSource` eye offset 2.465). Geometry: warden (8.5, 64.0, 0.5)
/// in the obsidian cell; fire #1 lands at origin 1.5 (the even step of the
/// oscillation — DETERMINISTIC) → distance sqrt(7² + 2.465²) = 7.42 → travel 7.
/// PATH: summon S; step n=1 (1.5→2.5) → NO click (accumulator negative,
/// exact); step n=2 (→1.5) → fire #1 → reception R1 (anger 35, CALM):
/// boundary → row 34; steps n=3/4/5 paced inside [R1, R1+40] → the n=4/n=5
/// firings are REJECTED (cooldown negative: clicks/particles frozen at 1);
/// cooldown expiry + bounded single-step loop (max 12) → fire #2 accepted at
/// tC2 (anger = decayed + 35); listening sounds: WARDEN_LISTENING at R1
/// (byAnger(35) = CALM — `AngerLevel.java:10,39-52`) and
/// WARDEN_LISTENING_ANGRY at R2 (byAnger ≥ 64 = AGITATED) — `Warden.java:432-437`
/// volume 10.0 EXACT, pitch OPEN (0.8, 1.2).
/// EXPECT: row 34 EXACT anchored to R1 (first boundary ∈ (R1, R1+22]); row 33
/// = 34−1 at EXACTLY +20 (decay cadence); EntityEvent 61 ×2 (`Warden.java:645`);
/// WARDEN_TENDRIL_CLICKS ×2 (5.0 EXACT, pitch OPEN — `Warden.java:646`);
/// WARDEN_LISTENING ×1 then WARDEN_LISTENING_ANGRY ×1 (10.0 EXACT, pitch
/// OPEN); vibration particles ×2 with `PositionSource::Entity { id: warden,
/// y_offset ≈ 2.465 }`, particle #1 arrival_ticks 7 EXACT (deterministic
/// origin 1.5), particle #2 dest-only (its origin landing depends on the
/// step-5 float drift — arrival ∈ {6, 7}, disclosed); the first index-16 row
/// after tC2 ∈ [64, 70] (decay-phase bounded — see LIMITS) followed by v−1 at
/// EXACTLY +20.
/// WHY: 35 < 40 ≤ 64+ pins CALM then AGITATED (`AngerLevel.java:10`); the
/// accumulator negative + the frozen cooldown window prove the two gates that
/// sit BETWEEN the step packet and the anger increment (movement emission →
/// listener acceptance); the +35 composition (decayed + 35, then −1 at the
/// next boundary) is the exact decay rule.
/// DETECTS: a missing/doubled increment, a wrong threshold (39/40 boundary),
/// missing decay, a cooldown gate that never blocks, an accumulator that fires
/// every step, a wrong travel time, a wrong listening-sound identity, a
/// tendril-click volume/pitch error.
/// LIMITS: the fire-#2 tick depends on the step-5 float drift (3.0000001 > 3)
/// and the loop pacing — its anger row carries a bounded window [64, 70] (the
/// decay phase at fire time is 2-3 boundaries for any rig timing within the
/// loop bound); the ANGRY (80) threshold + cap 150 + the Roar transition are
/// source-traced (support module doc) but NOT walked here — a third +35 would
/// cross 80 and trigger SetRoarTarget/Roar (ROAR pose + sonic boom cooldown
/// 200), whose damage side is combat-deduped; the warden's IDLE stroll is
/// irrelevant (cell-bound); S = the AddEntity tick.
async fn sc_warden_anger_ladder_calm_to_agitated(b: &Backend) {
    let a = rig(b, OP_ANGER, PLAYER_POS).await;
    fill(b, CELL.0, CELL.1, "obsidian").await;
    fill(b, CELL_AIR.0, CELL_AIR.1, "air").await;
    let w = summon(b, &a, "warden", WARDEN_POS, UNDIGGING_NBT).await;
    steps(b, SETTLE).await;
    let s = w.tick;

    // Step n=1 (1.5 → 2.5): moveDist 0.6 ≤ nextStep 1.0 → NO GameEvent.STEP
    // (Entity.java:310,958) — the accumulator negative (exact).
    send_step(&a, [2.5, 64.0, 0.5], 0.0, 0.0, true);
    steps(b, 10).await;
    let ev0 = a.events_since(0);
    assert_eq!(
        event_codes(&ev0, w.id).iter().filter(|&&c| c == 61).count(),
        0,
        "vanilla: the FIRST 1-block step emits NO STEP vibration — moveDist 0.6 ≤ nextStep 1.0 (Entity.java:310,958,1356):\n{}",
        fmt_events(&ev0)
    );
    assert_eq!(
        vibration_particles(&ev0).len(),
        0,
        "vanilla: no vibration particle for the accumulator-gated first step:\n{}",
        fmt_events(&ev0)
    );

    // Step n=2 (→ 1.5): moveDist 1.2 > 1.0 → fire #1 — deterministic origin
    // 1.5 → travel floor(sqrt(7² + 2.465²)) = 7.
    send_step(&a, [1.5, 64.0, 0.5], 0.0, 0.0, true);
    let ev = await_event(
        b,
        &a,
        0,
        30,
        "tendril click #1 (anger 35 reception)",
        |ev| event_codes(ev, w.id).iter().filter(|&&c| c == 61).count() >= 1,
    )
    .await;
    let t_r1 = event_codes_tick(&ev, w.id, 61);
    assert_eq!(
        sound_reports(&ev, "entity.warden.tendril_clicks").len(),
        1,
        "vanilla: exactly one WARDEN_TENDRIL_CLICKS at reception 1:\n{}",
        fmt_events(&ev)
    );
    // The CALM listening sound (byAnger(35) = CALM → WARDEN_LISTENING):
    // volume 10.0 EXACT (Warden.java:434), pitch OPEN (0.8, 1.2)
    // (LivingEntity.java:2457-2459).
    assert_one_sound_volume_range(
        &ev,
        "entity.warden.listening",
        10.0,
        0.8,
        1.2,
        "reception 1 (anger 35, CALM — AngerLevel.java:10,31-33 + Warden.java:434)",
    );
    // Particle #1: origin 1.5 → arrival EXACTLY 7, destination = the warden's
    // entity position source (eye 2.465).
    let parts1 = vibration_particles(&ev);
    assert_eq!(
        parts1.len(),
        1,
        "vanilla: one vibration particle per SCHEDULED vibration (fire #1):\n{}",
        fmt_events(&ev)
    );
    assert_vibration_to_warden_eye(&parts1[0], w.id, 7);

    // The cooldown window [R1, R1+40]: steps n=3/4/5 — the n=4 (2.4 > 2) and
    // n=5 (3.0000001 > 3) firings are REJECTED before scheduling (T-4): no
    // click, no particle, no anger. Paced at +5/+10/+15 after R1 — inside the
    // 40-tick cooldown for any observation lag.
    send_step(&a, [2.5, 64.0, 0.5], 0.0, 0.0, true);
    steps(b, 5).await;
    send_step(&a, [1.5, 64.0, 0.5], 0.0, 0.0, true);
    steps(b, 5).await;
    send_step(&a, [2.5, 64.0, 0.5], 0.0, 0.0, true);
    steps(b, 30).await;
    let mid = a.events_since(0);
    assert_eq!(
        event_codes(&mid, w.id).iter().filter(|&&c| c == 61).count(),
        1,
        "vanilla: the firings inside the 40-tick VIBRATION_COOLDOWN (n=4/n=5) must be REJECTED before scheduling — no second EntityEvent 61 (Warden.java:621,644):\n{}",
        fmt_events(&mid)
    );
    assert_eq!(
        vibration_particles(&mid).len(),
        1,
        "vanilla: a cooldown-rejected vibration is dropped BEFORE scheduling — no second vibration particle (VibrationSystem.Listener.handleGameEvent :283-289):\n{}",
        fmt_events(&mid)
    );
    // The anger row BEFORE fire #2: 34 at the first boundary after R1
    // (35 − 1), then 33 at EXACTLY +20 (the decay cadence). Stepping
    // 5 + 5 + 30 = 40 ticks after R1 guarantees two 20-tick boundaries
    // unconditionally.
    let rows_pre: Vec<(u64, i32)> = meta_rows(&mid, w.id, IDX_WARDEN_CLIENT_ANGER)
        .iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Int(i) => Some((*t, *i)),
            _ => None,
        })
        .filter(|(t, _)| *t > t_r1)
        .collect();
    assert!(
        rows_pre.len() >= 2 && rows_pre[0].1 == 34,
        "vanilla: two boundaries must follow reception 1 starting at 34 (35 decays to 34 — Warden.java:288-291 + AngerManagement.java:98-120), got {rows_pre:?}"
    );
    assert!(
        rows_pre[0].0 > t_r1 && rows_pre[0].0 <= t_r1 + 22,
        "vanilla: the 34 row lands at the first 20-tick boundary after the reception (window R1+22 for the observation lag), got {} (R1 = {t_r1})",
        rows_pre[0].0
    );
    assert_eq!(
        rows_pre[1].1,
        rows_pre[0].1 - 1,
        "vanilla: the decay is −1 per 20 warden-ticks, got {rows_pre:?}"
    );
    assert_eq!(
        rows_pre[1].0 - rows_pre[0].0,
        ANGER_TICK_DELAY,
        "vanilla: the decay cadence is exactly 20 warden-ticks (Warden.java:288), got {rows_pre:?}"
    );

    // Fire #2: the cooldown has expired (R1+40 ≤ now); the bounded single-step
    // loop (max 12 moves, alternating 2.5/1.5) guarantees ≥ 4 accumulator
    // firings — the first one AFTER the cooldown is accepted (+35).
    let mut t_c2 = None;
    for i in 0..12 {
        if t_c2.is_some() {
            break;
        }
        let x = if i % 2 == 0 { 2.5 } else { 1.5 };
        send_step(&a, [x, 64.0, 0.5], 0.0, 0.0, true);
        steps(b, 3).await;
        let mid2 = a.events_since(0);
        let n61 = event_codes(&mid2, w.id)
            .iter()
            .filter(|&&c| c == 61)
            .count();
        if n61 >= 2 {
            t_c2 = Some(
                mid2
                    .iter()
                    .filter(|e| matches!(&e.pkt, Cb::EntityEvent { id, event } if *id == w.id && *event == 61))
                    .nth(1)
                    .map(|e| e.tick)
                    .expect("the count gate proves the second click"),
            );
        }
    }
    let t_c2 =
        t_c2.expect("the bounded loop proves a post-cooldown firing (max 12 moves ≥ 4 firings)");

    // r4 FIX: the first anger row AFTER fire #2 arrives at the next 20-tick
    // boundary (up to 20 + lag) — await it before snapshotting (the stock
    // round 2 refutation: the loop snapshot raced the row).
    let ev_post = await_event(b, &a, 0, 30, "the anger row after fire #2", |ev| {
        meta_rows(ev, w.id, IDX_WARDEN_CLIENT_ANGER)
            .iter()
            .filter(|(t, _)| *t > t_c2)
            .any(|(_, v)| matches!(v, MetaValue::Int(_)))
    })
    .await;
    let _ = ev_post;
    // Step 20 ticks after the first post-fire-#2 boundary so the second
    // 20-tick decay boundary (`v3 - 1` at +20) is unconditionally observed.
    steps(b, 20).await;

    let all = a.events_since(0);
    let clicks = event_codes(&all, w.id);
    assert_eq!(
        clicks.iter().filter(|&&c| c == 61).count(),
        2,
        "vanilla: exactly two EntityEvent 61 broadcasts in the window (the rejected firings add none):\n{}",
        fmt_events(&all)
    );
    // The AGITATED listening sound (byAnger(≥64) = AGITATED →
    // WARDEN_LISTENING_ANGRY — the exact threshold discriminator).
    let angry = sound_reports(&all, "entity.warden.listening_angry");
    assert_eq!(
        angry.len(),
        1,
        "vanilla: reception 2 (anger ≥ 64 ≥ 40, AGITATED) must sound WARDEN_LISTENING_ANGRY (AngerLevel.java:10,35-37 + Warden.java:434):\n{}",
        fmt_events(&all)
    );
    assert!(
        (angry[0].1 - 10.0).abs() < 1e-6 && (0.8..=1.2).contains(&angry[0].2),
        "vanilla: listening_angry volume 10.0 EXACT and voicePitch in (0.8, 1.2), got {:?}",
        angry[0]
    );
    // The tendril clicks: ×2 EXACT (5.0, pitch OPEN).
    let tendrils = sound_reports(&all, "entity.warden.tendril_clicks");
    assert_eq!(
        tendrils.len(),
        2,
        "vanilla: exactly two WARDEN_TENDRIL_CLICKS (one per ACCEPTED vibration — Warden.java:646):\n{}",
        fmt_events(&all)
    );
    for (i, (_, v, p)) in tendrils.iter().enumerate() {
        assert!(
            (*v - 5.0).abs() < 1e-6 && (0.8..=1.2).contains(p),
            "vanilla: WARDEN_TENDRIL_CLICKS #{i} is playSound(5.0F, voicePitch) — 5.0 EXACT + pitch OPEN, got ({v}, {p})"
        );
    }
    // The particles: ×2, both dest = the warden eye source; particle #1
    // arrival 7 EXACT (already pinned); particle #2 dest-only (the fire-#2
    // origin landing depends on the step-5 float drift — arrival ∈ {6, 7}).
    let parts = vibration_particles(&all);
    assert_eq!(
        parts.len(),
        2,
        "vanilla: one vibration particle per SCHEDULED vibration (2 accepted, the rejected firings dropped):\n{}",
        fmt_events(&all)
    );
    assert_vibration_to_warden_eye(&parts[1], w.id, -1);
    // The anger matrix: rows before tC2 = [34, 33] (already asserted); the
    // first row AFTER tC2 ∈ [64, 70] (decayed anger + 35, minus the next
    // boundary −1 — the decay phase at fire time is bounded by the loop),
    // followed by v−1 at EXACTLY +20.
    let anger_vals: Vec<(u64, i32)> = meta_rows(&all, w.id, IDX_WARDEN_CLIENT_ANGER)
        .iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Int(i) => Some((*t, *i)),
            _ => None,
        })
        .collect();
    let post: Vec<&(u64, i32)> = anger_vals.iter().filter(|(t, _)| *t > t_c2).collect();
    assert!(
        post.len() >= 2,
        "vanilla: two anger rows must follow fire #2 across +20 ticks (sync cadence 20):\n{post:?} (all {anger_vals:?})"
    );
    let v3 = post[0].1;
    assert!(
        (64..=70).contains(&v3),
        "vanilla: the first row after fire #2 is the decayed anger + 35 (− the next boundary 1) — bounded [64, 70] for the loop's fire timing, got {v3} (full rows {anger_vals:?})"
    );
    assert_eq!(
        post[1].1,
        v3 - 1,
        "vanilla: the decay is −1 per 20 warden-ticks after fire #2, got {post:?}"
    );
    assert_eq!(
        post[1].0 - post[0].0,
        ANGER_TICK_DELAY,
        "vanilla: the post-fire-#2 decay cadence is exactly 20 warden-ticks, got {post:?}"
    );
    let _ = s;
    a.assert_healthy();
}

/// VANILLA: the projectile-vibration anger branches — r3 REDESIGN after the
/// stock refutation of the draft's branch model. The TRUE semantics
/// (`Warden.onReceiveVibration` `Warden.java:642-676`):
/// - A summoned snowball fires `GameEvent.PROJECTILE_SHOOT` on its FIRST tick
///   (`Projectile.tick` `Projectile.java:136-140` — gated by `hasBeenShot`,
///   suppressible via `{HasBeenShot:1b}` NBT) with `context.sourceEntity()` =
///   `this.getOwner()` = the PLAYER (`Entity.gameEvent` `Entity.java:1529-1531`).
///   `VibrationInfo.getProjectileOwner` resolves a projectile owner ONLY when
///   the SOURCE ENTITY is a Projectile with an owner
///   (`VibrationInfo.java:33-45`) — a PLAYER source is not → `projectileOwner`
///   NULL → the ELSE branch `increaseAngerAt(sourceEntity)` = **+35**
///   (`Warden.java:663-665`) and NO RECENT_PROJECTILE memory is set.
/// - The snowball's LANDING fires `GameEvent.PROJECTILE_LAND`
///   (`Projectile.java:344` — `Context.of(this)` = the SNOWBALL) → the
///   vibration's source entity IS the Projectile → `projectileOwner` = the
///   owner player (`VibrationInfo.java:37-45` — the Owner NBT resolves:
///   `Projectile.readAdditionalSaveData` `:119-124`) → the `projectileOwner
///   != null` branch (`Warden.java:648-662`): FIRST landing (RECENT_PROJECTILE
///   unset) = **+10** (`increaseAngerAt(projectileOwner, 10, true)`
///   `:656-659`) + RECENT_PROJECTILE set for 100 ticks (`:662`); a landing
///   inside RECENT_PROJECTILE = **+35** (`:651-655`). Both gates sit behind
///   the 40-tick VIBRATION_COOLDOWN (`:621,644`) and the owner-distance-30
///   gate (`:649`).
/// FIXTURE (two wardens — one vibration reaches every listener within its
/// radius, so the phases need spatial separation): A (8.5, 64.0, 0.5) in the
/// obsidian cell; B (8.5, 64.0, -16.5) in the open, 18.0 blocks from SB-A's
/// position (A-only phase 1) and 4.0 from SB-B's landing spot (B-only
/// phases). The player teleports next to B after phase 1 (B's listening
/// sounds carry volume 10.0 → broadcast range 16.0×10 = 160 —
/// `SoundEvent.getRange` `SoundEvent.java:40-42` + `PlayerList.broadcast`
/// distSq < range² — delivery trivial; the pos filter below separates A's
/// from B's sounds by z).
/// PATH: (1) SB-A = snowball {Owner, zero Motion} at (2.5, 64.5, 0.5) →
/// SHOOT vibration → A ACCEPTS (fresh) → +35 to the player → row 34 at the
/// first boundary; SB-A's landing (~+3-4 ticks) is REJECTED inside A's
/// 40-tick cooldown. (2) tp the player to (10.5, 64.0, -14.5) (2.8 from B);
/// SB-B1 = snowball {HasBeenShot:1b, Owner, zero Motion} at (8.5, 64.5, -12.5)
/// → NO shoot event → lands ~+3-4 → LAND vibration → B ACCEPTS → **+10** →
/// row 9 at the first boundary + RECENT_PROJECTILE set. (3) SB-B2 summoned
/// right after the click resolves (server-side ≈ B-click+2) → lands ≈ +5-6 →
/// REJECTED inside the cooldown (window [t_b1, t_b1+40] — robust for ±3
/// landing variance). (4) SB-B3 summoned ≥ B-click+45 (cooldown expired;
/// RECENT_PROJECTILE alive until ≈ +103) → LAND accepted → **+35** → B's
/// anger ≈ 42-44 → AGITATED → WARDEN_LISTENING_ANGRY.
/// EXPECT: phase 1 — A: EntityEvent 61 ×1, WARDEN_LISTENING ×1 (byAnger(35) =
/// CALM — 10.0 EXACT, pitch OPEN), WARDEN_TENDRIL_CLICKS ×1 (5.0 EXACT, pitch
/// OPEN), vibration particle ×1 (dest A eye 2.465, arrival 6 EXACT — origin
/// (2.5, 64.5, 0.5) → sqrt(6² + 1.965²) = 6.31), first A anger row 34 anchored
/// to the click; clicks/particles STILL 1 after SB-A's landing (the cooldown
/// rejection). Phase 2 — B (pos-filtered z < -8): click ×1, LISTENING ×1
/// (byAnger(10) = CALM), particle ×1 (dest B eye, arrival 4 — landing
/// (8.5, 64, -12.5) → sqrt(2.465² + 4²) = 4.7), first B anger row 9 anchored
/// to the click. Phase 3 — B clicks still 1 (SB-B2 rejected). Phase 4 — B
/// clicks 2, LISTENING_ANGRY ×1 (10.0 EXACT — the +35 identity discriminator;
/// r4: the player sits 10.0 XZ from B — `PLAYER_POS_B` — so B's idle SNIFF
/// completions fail the `closerThan(6, 20)` anger gate (`Sniffing.java:41-44`)
/// and cannot add a spurious angry sound: the stock round-2 refutation),
/// first post-click B anger row ∈ [40, 44] (decayed 8-9 + 35 − next-boundary
/// 1 — bounded, disclosed).
/// WHY: 9 is only reachable via the +10 branch (a +35 branch would show 34);
/// LISTENING_ANGRY at phase 4 is only reachable via +35 (8-9 + 10 would stay
/// ≤ 19 → LISTENING); the phase-1 +35 pins the SHOOT branch's owner-source
/// semantics (the refuted draft expected +10 there); the frozen phase-3 window
/// proves the cooldown gate on the LAND event.
/// DETECTS: a swapped branch order, a missing RECENT_PROJECTILE window, a
/// cooldown gate that admits the second snowball, a wrong owner-distance gate,
/// a wrong travel time, a shoot-event that ignores HasBeenShot, an owner NBT
/// that fails to resolve (the +10 branch would fall back to +35).
/// LIMITS: the landing tick carries projectile-radius/gravity variance (±2-3
/// ticks) — the SB-B2 summon sits at ≈ B-click+2 (landing ≈ +5-6, deep inside
/// the +40 cooldown) and SB-B3 at ≈ B-click+45+ (landing ≈ +48-54, past the
/// cooldown and inside the +100 RECENT_PROJECTILE window) — both robust for
/// the variance; B's idle stroll drifts < 3 blocks in the window (the pos
/// filter uses the 8.5-block midpoint margin); A hears SB-B1/B2/B3 too
/// (13.05 < 16) — A's anger rises, but A's assertions are snapshot-complete
/// before SB-B exists and the pos filter excludes A's sounds from the B-side
/// counts; the RECENT_PROJECTILE EXPIRY branch (> 100 ticks → back to +10) is
/// source-traced but not walked (B's anger would already exceed 40 — the
/// sound identity cannot discriminate).
async fn sc_warden_projectile_vibration_anger_branches(b: &Backend) {
    let a = rig(b, OP_PROJ, PLAYER_POS).await;
    fill(b, CELL.0, CELL.1, "obsidian").await;
    fill(b, CELL_AIR.0, CELL_AIR.1, "air").await;
    let wa = summon(b, &a, "warden", WARDEN_POS, UNDIGGING_NBT).await;
    let wb = summon(b, &a, "warden", WARDEN_B_POS, UNDIGGING_NBT).await;
    steps(b, SETTLE).await;
    // The player's own UUID (offline-mode server UUID — the harness records
    // it from the join sequence) for the snowball `Owner` NBT (the resolution
    // is proven by the phase-1 +35 branch itself: a failed Owner NBT would
    // make the source entity null and `canTargetEntity(null)` false → no
    // anger, no listening sound — `Warden.java:456-457`).
    let owner_uuid = { a.st().uuid };
    let owner_nbt = format!(
        "{{Owner:{},Motion:[0.0d,0.0d,0.0d]}}",
        uuid_nbt_ints(&owner_uuid)
    );
    let shot_nbt = format!(
        "{{HasBeenShot:1b,Owner:{},Motion:[0.0d,0.0d,0.0d]}}",
        uuid_nbt_ints(&owner_uuid)
    );

    // ---- Phase 1: the SHOOT branch (+35, source entity = the owner) ----
    summon(b, &a, "snowball", SB_A_POS, &owner_nbt).await;
    let ev = await_event(
        b,
        &a,
        0,
        45,
        "tendril click #1 (PROJECTILE_SHOOT reception)",
        |ev| event_codes(ev, wa.id).iter().filter(|&&c| c == 61).count() >= 1,
    )
    .await;
    let t_r1 = event_codes_tick(&ev, wa.id, 61);
    assert_eq!(
        sound_reports(&ev, "entity.warden.listening").len(),
        1,
        "vanilla: the SHOOT branch plays the listening sound via increaseAngerAt(player, 35, true) (Warden.java:658-659 → 466-468) and byAnger(35) = CALM → WARDEN_LISTENING:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        sound_reports(&ev, "entity.warden.tendril_clicks").len(),
        1,
        "vanilla: exactly one WARDEN_TENDRIL_CLICKS at the SHOOT reception (Warden.java:646):\n{}",
        fmt_events(&ev)
    );
    let parts1 = vibration_particles(&ev);
    assert_eq!(
        parts1.len(),
        1,
        "vanilla: one vibration particle for the scheduled SHOOT vibration:\n{}",
        fmt_events(&ev)
    );
    assert_vibration_to_warden_eye(&parts1[0], wa.id, 6);
    // The +35 discriminator: the first boundary row after the reception is 34
    // (a +10 branch would show 9 — the refuted draft expectation).
    let ev_rows = await_event(
        b,
        &a,
        0,
        30,
        "the first anger row after the SHOOT +35",
        |ev| {
            meta_rows(ev, wa.id, IDX_WARDEN_CLIENT_ANGER)
                .iter()
                .any(|(_, v)| matches!(v, MetaValue::Int(_)))
        },
    )
    .await;
    let rows_all: Vec<(u64, i32)> = meta_rows(&ev_rows, wa.id, IDX_WARDEN_CLIENT_ANGER)
        .iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Int(i) => Some((*t, *i)),
            _ => None,
        })
        .filter(|(t, _)| *t > t_r1)
        .collect();
    assert!(
        !rows_all.is_empty() && rows_all[0].1 == 34,
        "vanilla: the SHOOT branch adds +35 (Warden.java:663-665 — the source entity is the OWNER player, projectileOwner NULL) — the first decayed row must be 34 (a +10 branch would show 9), got {rows_all:?}\n{}",
        fmt_events(&ev)
    );
    // SB-A's landing (~+3-4 ticks after the shoot) is REJECTED inside the
    // 40-tick cooldown — clicks and particles frozen at 1.
    steps(b, 15).await;
    let mid = a.events_since(0);
    assert_eq!(
        event_codes(&mid, wa.id)
            .iter()
            .filter(|&&c| c == 61)
            .count(),
        1,
        "vanilla: SB-A's PROJECTILE_LAND lands inside A's 40-tick VIBRATION_COOLDOWN (Warden.java:621,644) — REJECTED, still one EntityEvent 61:\n{}",
        fmt_events(&mid)
    );
    assert_eq!(
        vibration_particles(&mid).len(),
        1,
        "vanilla: the rejected landing adds no vibration particle:\n{}",
        fmt_events(&mid)
    );

    // ---- Phase 2: the LAND +10 branch (RECENT_PROJECTILE unset) ----
    // Move the player next to B (delivery is trivial — volume 10.0 → range
    // 160 — but the pos filter needs B's sounds distinct from A's).
    tp_player(b, &a, OP_PROJ, PLAYER_POS_B).await;
    let m2 = a.mark();
    summon(b, &a, "snowball", SB_B_POS, &shot_nbt).await;
    let ev2 = await_event(
        b,
        &a,
        m2,
        45,
        "tendril click #1 (PROJECTILE_LAND reception — +10)",
        |ev| event_codes(ev, wb.id).iter().filter(|&&c| c == 61).count() >= 1,
    )
    .await;
    let t_b1 = event_codes_tick(&ev2, wb.id, 61);
    let all2 = a.events_since(m2);
    assert_eq!(
        event_codes(&all2, wb.id)
            .iter()
            .filter(|&&c| c == 61)
            .count(),
        1,
        "vanilla: B's first click comes from SB-B1's landing (the HasBeenShot NBT suppressed the shoot event — Projectile.java:136-140):\n{}",
        fmt_events(&all2)
    );
    // B-side sounds (pos filter: B's z = -16.5 → decoded ≈ -132; A's z = 0.5
    // → decoded ≈ 4; the midpoint -8 separates them — PlayerList.broadcast
    // carries the sound position; the harness decodes it ×8 fixed-point).
    let b_listening = b_side_sounds(&all2, "entity.warden.listening");
    assert_eq!(
        b_listening.len(),
        1,
        "vanilla: B's first listening is byAnger(10) = CALM → WARDEN_LISTENING (the +10 branch — Warden.java:656-659):\n{}",
        fmt_events(&all2)
    );
    let b_parts: Vec<_> = vibration_particles(&all2)
        .into_iter()
        .filter(|(_, dest, _)| {
            matches!(
                dest,
                crate::vanilla_likeness::harness::packets::PositionSource::Entity { id, .. }
                    if *id == wb.id
            )
        })
        .collect();
    assert_eq!(
        b_parts.len(),
        1,
        "vanilla: one vibration particle for B's accepted landing:\n{}",
        fmt_events(&all2)
    );
    assert_vibration_to_warden_eye(&b_parts[0], wb.id, 4);

    // ---- Phase 3: the cooldown rejection on a landing ----
    // SB-B2 summoned NOW (server-side ≈ B-click+2) → its landing (≈ +5-6)
    // sits deep inside the cooldown [t_b1, t_b1+40] for any variance.
    summon(b, &a, "snowball", SB_B_POS, &shot_nbt).await;
    steps(b, 15).await;
    let mid3 = a.events_since(m2);
    assert_eq!(
        event_codes(&mid3, wb.id)
            .iter()
            .filter(|&&c| c == 61)
            .count(),
        1,
        "vanilla: SB-B2 lands inside B's 40-tick VIBRATION_COOLDOWN — REJECTED, B's click count stays 1 (Warden.java:621,644):\n{}",
        fmt_events(&mid3)
    );
    // The +10-vs-+35 discriminator: B's first boundary row is 9 (10−1).
    let ev_rows2 = await_event(b, &a, 0, 30, "B's first anger row after the +10", |ev| {
        meta_rows(ev, wb.id, IDX_WARDEN_CLIENT_ANGER)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Int(_)))
    })
    .await;
    let rows2: Vec<(u64, i32)> = meta_rows(&ev_rows2, wb.id, IDX_WARDEN_CLIENT_ANGER)
        .iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Int(i) => Some((*t, *i)),
            _ => None,
        })
        .filter(|(t, _)| *t > t_b1)
        .collect();
    assert!(
        !rows2.is_empty() && rows2[0].1 == 9,
        "vanilla: the FIRST-landing branch adds +10 (Warden.java:656-659 — RECENT_PROJECTILE unset) — the first decayed row must be 9 (a +35 branch would show 34), got {rows2:?}\n{}",
        fmt_events(&ev_rows2)
    );

    // ---- Phase 4: the RECENT_PROJECTILE +35 branch ----
    // Wait out the cooldown (≥ B-click+40) while staying inside the
    // RECENT_PROJECTILE window (≈ +103 from the SB-B1 landing).
    steps(b, 25).await; // now ≈ B-click + 45-50.
    summon(b, &a, "snowball", SB_B_POS, &shot_nbt).await;
    let ev4 = await_event(
        b,
        &a,
        0,
        45,
        "tendril click #2 (RECENT_PROJECTILE +35)",
        |ev| event_codes(ev, wb.id).iter().filter(|&&c| c == 61).count() >= 2,
    )
    .await;
    let t_b3 = ev4
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::EntityEvent { id, event } if *id == wb.id && *event == 61))
        .nth(1)
        .map(|e| e.tick)
        .expect("the await gate proves the second B click");
    let all4 = a.events_since(m2);
    assert_eq!(
        event_codes(&all4, wb.id)
            .iter()
            .filter(|&&c| c == 61)
            .count(),
        2,
        "vanilla: B accepts exactly two vibrations (SB-B1 +10, SB-B3 +35 — SB-B2 rejected):\n{}",
        fmt_events(&all4)
    );
    // The +35 identity discriminator: anger 8-9 + 35 = 43-44 → AGITATED →
    // WARDEN_LISTENING_ANGRY (a repeated +10 would stay ≤ 19 → LISTENING).
    let b_angry = b_side_sounds(&all4, "entity.warden.listening_angry");
    assert_eq!(
        b_angry.len(),
        1,
        "vanilla: SB-B3's landing adds +35 (RECENT_PROJECTILE present — Warden.java:651-655) → anger ≥ 40 → AGITATED → WARDEN_LISTENING_ANGRY:\n{}",
        fmt_events(&all4)
    );
    assert!(
        (b_angry[0].1 - 10.0).abs() < 1e-6,
        "vanilla: listening_angry volume 10.0 EXACT, got {}",
        b_angry[0].1
    );
    // Bounded row corroboration: the first B row after SB-B3's click ∈
    // [40, 44] (decayed 8-9 + 35 − the next-boundary 1).
    let ev_rows4 = await_event(b, &a, 0, 30, "B's first anger row after the +35", |ev| {
        meta_rows(ev, wb.id, IDX_WARDEN_CLIENT_ANGER)
            .iter()
            .filter(|(t, _)| *t > t_b3)
            .any(|(_, v)| matches!(v, MetaValue::Int(_)))
    })
    .await;
    let rows4: Vec<(u64, i32)> = meta_rows(&ev_rows4, wb.id, IDX_WARDEN_CLIENT_ANGER)
        .iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Int(i) => Some((*t, *i)),
            _ => None,
        })
        .filter(|(t, _)| *t > t_b3)
        .collect();
    assert!(
        !rows4.is_empty() && (40..=44).contains(&rows4[0].1),
        "vanilla: the first row after SB-B3 is the decayed anger + 35 (bounded [40, 44] for the landing variance), got {rows4:?}\n{}",
        fmt_events(&ev_rows4)
    );
    a.assert_healthy();
}

/// VANILLA: the darkness aura — `Warden.customServerAiStep` (`Warden.java:
/// 284-286`): `(tickCount + getId()) % 120 == 0` → `applyDarknessAround(
/// level, position, this, 20)`; `applyDarknessAround` (`Warden.java:409-413`)
/// builds `MobEffectInstance(DARKNESS, 260, 0, false, false)` (ambient=false,
/// visible=false, showIcon=false). ServerPlayer.java:1851-1877 uses
/// FLAG_BLEND on addition only. Players continue ticking in a frozen world
/// (TickRateManager.java:72-73), so track removal packets to distinguish
/// addition and refresh (ClientboundUpdateMobEffectPacket.java:14-47).
/// PATH: MobEffectUtil.java:56-66 selects survival players that are not
/// allied, strictly closer than 20 and have absent/weaker/expiring darkness.
/// EXPECT: ≥ 2 applications in 250 ticks, first in [S+1, S+121], every gap
/// exactly 120. Then none for 260 ticks outside. No damage.
/// WHY: 260−120 = 140 ≤ 199 (MobEffectUtil.java:59). LivingEntity.java:
/// 869-886,1061-1075 distinguishes expiry, addition and refresh. The
/// obsidian cell keeps the source in place. The 16 in EntityTypes.java:341
/// is a chunk count (ChunkMap.java:1281), not the effect radius.
/// DETECTS: missing or damaging aura, wrong payload, cadence or exclusion.
/// LIMITS: samples inside and outside the radius, not its exact boundary.
/// The AddEntity id is the server id (ClientboundAddEntityPacket.java:37)
/// but its arrival is not an entity tick counter. Allow one pairing tick.
async fn sc_warden_darkness_aura_radius_and_cadence(b: &Backend) {
    let a = rig(b, OP_DARK, PLAYER_POS).await;
    let health0 = health_now(&a).expect("initial player vitals");
    fill(b, CELL.0, CELL.1, "obsidian").await;
    fill(b, CELL_AIR.0, CELL_AIR.1, "air").await;
    let w = summon(b, &a, "warden", WARDEN_POS, UNDIGGING_NBT).await;
    let s = w.tick;
    let darkness = vanilla::mob_effect("darkness");
    let player_id = { a.st().entity };
    steps(b, 250).await;
    let ev = a.events_since(0);
    let rows = effect_rows(&ev, player_id, darkness);
    assert!(
        rows.len() >= 2,
        "vanilla: the warden's aura must apply darkness at least twice in 250 ticks (interval 120 — Warden.java:92,284-286), got {rows:?}"
    );
    assert!(
        rows[0].0 >= s + 1 && rows[0].0 <= s + 121,
        "vanilla: the first aura application lands within [S+1, S+121] ((tickCount + id) % 120 == 0 — Warden.java:284), got {} (S = {s})",
        rows[0].0
    );
    let mut active = false;
    for e in &ev {
        match &e.pkt {
            Cb::RemoveMobEffect { id, effect } if *id == player_id && *effect == darkness => {
                assert!(
                    active,
                    "vanilla: unexpected darkness removal at tick {}",
                    e.tick
                );
                active = false;
            }
            Cb::UpdateMobEffect {
                id,
                effect,
                amplifier,
                duration,
                flags,
            } if *id == player_id && *effect == darkness => {
                let blend = if active { 0 } else { 0x08 };
                assert_eq!(
                    (*amplifier, *duration, *flags),
                    (0, DARKNESS_DURATION, blend),
                    "vanilla: darkness 260 ticks, blend only on fresh application, tick {}",
                    e.tick
                );
                active = true;
            }
            _ => {}
        }
    }
    for pair in rows.windows(2) {
        assert_eq!(
            pair[1].0 - pair[0].0,
            DARKNESS_INTERVAL,
            "vanilla: consecutive aura applications are EXACTLY 120 warden-ticks apart (Warden.java:284), got {rows:?}"
        );
    }
    cmd(
        b,
        &a,
        "tp @s 41.5 64.0 0.5",
        "commands.teleport.success.location.single",
    )
    .await;
    // r4 FIX: the stock round-2 refutation — the negative window must start
    // AFTER the teleport feedback (`events_since(0)` re-collected phase A's
    // still-active darkness rows, so `is_empty()` could never pass; the
    // assertion had never been stock-validated because the draft failed
    // earlier on the flags byte).
    let m_neg = a.mark();
    b.tick_bulk(260).await;
    let ev2 = a.events_since(m_neg);
    let rows2 = effect_rows(&ev2, player_id, darkness);
    assert!(
        rows2.is_empty(),
        "vanilla: a player 33 blocks from the warden is OUTSIDE the darkness radius 20 (Warden.java:91,284-286,412 + MobEffectUtil.java:59 closerThan) — phase A proved the aura fires with the SAME warden, so the empty set here is the radius gate, not a dead warden:\n{}",
        fmt_events(&ev2)
    );
    let health1 = health_now(&a).expect("fresh vitals");
    assert!(
        (health1 - health0).abs() < f32::EPSILON,
        "vanilla: the darkness aura deals no damage (health {health0} → {health1})"
    );
    a.assert_healthy();
}

/// VANILLA: the warden melee contract — `Warden.doHurtTarget` (`Warden.java:
/// 214-219`): EntityEvent **4** broadcast + WARDEN_ATTACK_IMPACT
/// `playSound(10.0F, getVoicePitch())` (10.0 EXACT, pitch OPEN (0.8, 1.2) —
/// `LivingEntity.java:2457-2459`) + `SonicBoom.setCooldown(this, 40)` +
/// `super.doHurtTarget` → `Mob.doHurtTarget` (`Mob.java:1494-1514`): dmg =
/// ATTACK_DAMAGE attribute 30 (attr_base CITED), weapon empty →
/// `createDamageSource` → `damageSources().mobAttack(this)`
/// (`LivingEntity.java:4394-4396`) → the zombie takes 30 `minecraft:
/// mob_attack` (cause = direct = warden) through NORMAL difficulty (no
/// scaling — `mob_attack.json` scaling `when_caused_by_living_non_player`…
/// the warden IS a living non-player → ×1 on NORMAL). Targeting:
/// `/damage <warden> 1 minecraft:player_attack by <zombie>` sets
/// directEntity = zombie (`DamageCommand.java:33-34` +
/// `DamageSource.java:49-51`) → `Warden.hurtServer` (`Warden.java:500-517`):
/// +100 anger (80+20) + ATTACK_TARGET empty + direct LivingEntity →
/// `setAttackTarget(zombie)` (`Warden.java:519-524`: SonicBoom cooldown 200
/// — the boom cannot fire inside the window; combat-deduped) → FIGHT →
/// `MeleeAttack.create(18)` (`WardenAi.java:110`): zombie adjacent →
/// within reach → the hit lands within a few brain ticks. The zombie (20
/// health) dies from 30: health row 0 + `tickDeath` ≥ 20 → EntityEvent 60 +
/// RemoveEntities (`LivingEntity.java:579-586`).
/// PATH: midnight (`time_set(18000)` prevents daytime sunburn `on_fire` on
/// the bare zombie); undigging warden (8.5, 64.0, 0.5) + zombie
/// (9.5, 64.0, 0.5) in the open; player observer 6 blocks west (never
/// targeted — the warden's ATTACK_TARGET is the zombie); /damage by the
/// zombie.
/// EXPECT: EntityEvent 4 for the warden within 30 ticks; WARDEN_ATTACK_
/// IMPACT ×1 (10.0 EXACT, pitch OPEN); the zombie's DamageEvent tuple
/// ("minecraft:mob_attack", warden, warden); the zombie's index-9 health
/// row reaching 0.0; RemoveEntities [zombie] within [hit+1, hit+30] with
/// the zombie's EntityEvent 60; the player takes NO damage (no player
/// DamageEvent + health fresh-unchanged).
/// WHY: 30 ≥ 20 is the one-shot kill arithmetic; the event-4/impact pairing
/// is the literal `doHurtTarget` override; the cooldown-200 side effect is
/// what keeps the sonic boom out of the window (its damage contract is
/// combat-deduped).
/// DETECTS: a missing impact sound/event, a wrong volume/pitch, a wrong
/// damage type or attribution, a missing kill, damage leaking to the
/// observer player.
/// LIMITS: the `doHurtTarget`-side `SonicBoom.setCooldown(40)`
/// (`Warden.java:217`) has no observable surface here (the zombie dies
/// before any cooldown-40 boom could matter and the 200 from
/// `setAttackTarget` dominates) — recorded, not asserted; the zombie's
/// idle shamble may drift it a few cm in the settle (the warden re-paths
/// via `SetWalkTargetFromAttackTargetIfTargetOutOfReach`, `WardenAi.java:
/// 110`); the warden's post-kill anger clear (`WardenAi.java:119-125` →
/// index-16 row 0) is source-traced, not asserted (boundary phase).
async fn sc_warden_melee_impact_zombie_kill(b: &Backend) {
    let a = rig(b, OP_MELEE, PLAYER_POS).await;
    b.time_set(18000).await;
    let w = summon(b, &a, "warden", WARDEN_POS, UNDIGGING_NBT).await;
    let z = summon(b, &a, "zombie", [9.5, 64.0, 0.5], "{}").await;
    steps(b, SETTLE).await;
    let health0 = health_now(&a).expect("the joined player carries the initial vitals");
    // Anger the warden ONTO the zombie: directEntity = zombie →
    // setAttackTarget(zombie) (Warden.java:507-513).
    let zsel = format!("@e[type=minecraft:zombie,limit=1,sort=nearest]");
    cmd(
        b,
        &a,
        &format!("damage @e[type=minecraft:warden,limit=1] 1 minecraft:player_attack by {zsel}"),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(
        b,
        &a,
        0,
        30,
        "the warden's EntityEvent 4 (melee impact)",
        |ev| has_event(ev, w.id, 4),
    )
    .await;
    // The impact sound: volume 10.0 EXACT (Warden.java:216), pitch is the
    // warden voice pitch — OPEN (0.8, 1.2) (LivingEntity.java:2457-2459).
    assert_one_sound_volume_range(
        &ev,
        "entity.warden.attack_impact",
        10.0,
        0.8,
        1.2,
        "the warden's melee impact (Warden.java:216)",
    );
    // The zombie's damage + death (the synced damage_type registry resolves
    // the type name; cause/direct are the warden — Mob.java:1497 +
    // LivingEntity.java:4394-4396).
    let dmg = damage_hits(&ev, &a, z.id)
        .into_iter()
        .next()
        .unwrap_or_else(|| {
            panic!(
                "vanilla: the zombie must take a DamageEvent:\n{}",
                fmt_events(&ev)
            )
        });
    assert_eq!(
        dmg,
        ("minecraft:mob_attack".to_string(), w.id, w.id),
        "vanilla: the warden's melee is a mob_attack source attributed to the warden (Mob.java:1497 + LivingEntity.java:4394-4396), got {dmg:?}"
    );
    let zrows = meta_rows(&ev, z.id, IDX_HEALTH);
    assert!(
        zrows
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Float(f) if (*f - 0.0).abs() < 1e-6)),
        "vanilla: 30 damage kills the 20-health zombie — a 0.0 health row must sync (attr_base CITED: zombie max_health 20):\n{}",
        fmt_events(&ev)
    );
    let gone = await_event(
        b,
        &a,
        0,
        30,
        "the zombie's removal (tickDeath ≥ 20 — LivingEntity.java:579-586)",
        |ev| removed_ids(ev).contains(&z.id),
    )
    .await;
    assert!(
        has_event(&gone, z.id, 60),
        "vanilla: the dying zombie broadcasts EntityEvent 60 before removal (LivingEntity.java:581-583):\n{}",
        fmt_events(&gone)
    );
    // The observer player is untouched.
    let player_id = { a.st().entity };
    let all = a.events_since(0);
    let player_dmg: Vec<&Event> = all
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == player_id))
        .collect();
    assert!(
        player_dmg.is_empty(),
        "vanilla: the warden's FIGHT target is the zombie — the observer must take no damage:\n{}",
        fmt_events(&all)
    );
    let health1 = health_now(&a).expect("fresh vitals");
    assert!(
        (health1 - health0).abs() < f32::EPSILON,
        "vanilla: the observer's health is unchanged ({health0} → {health1})"
    );
    a.assert_healthy();
}

/// VANILLA: the dig lifecycle + digging invulnerability — `WardenAi.java:49`
/// DIGGING_DURATION = ceil(100) = 100; `Digging.java:27-43`: start onGround
/// → Pose.DIGGING (index 6 = ordinal 14 — `Pose.java:13`) + WARDEN_DIG
/// `playSound(5.0F, 1.0F)` EXACT; stop → `remove(DISCARDED)` (the warden
/// sinks away — RemoveEntities). `Warden.isInvulnerableTo` (`Warden.java:
/// 156-162`): DIGGING → invulnerable unless BYPASSES_INVULNERABILITY
/// (`bypasses_invulnerability.json`: out_of_world + generic_kill ONLY) →
/// `/damage` throws `commands.damage.invulnerable` (`DamageCommand.java:
/// 22,40-48`). The NBT/no-NBT split: `{}`-NBT summons SKIP `finalizeSpawn`
/// (`SummonCommand.java:41-46`) → no DIG_COOLDOWN → immediate dig; a no-NBT
/// summon runs `finalizeSpawn(COMMAND)` → `Warden.java:488-489` DIG_COOLDOWN
/// 1200 → no dig within the window.
/// PATH: warden A `{}` (8.5, 64.0, 0.5) + warden B (no NBT) (12.5, 64.0,
/// 0.5); player 6 blocks west of A. Await A's pose-14 row → /damage A
/// (invulnerable key) + /damage B (success key — the same-scenario positive
/// control that the command path works) → await A's removal.
/// EXPECT: A: index-6 row 14 within 30 ticks; WARDEN_DIG ×1 with pos[0] ≤ 9
/// (5.0/1.0 EXACT); `commands.damage.invulnerable` for A; A's RemoveEntities
/// within [pose_tick+95, pose_tick+105]. B: NO index-6 row 14, NO WARDEN_DIG
/// with pos[0] ≥ 11, NO removal within 150 ticks; `commands.damage.success`
/// for B (1 generic damage on a 500-health warden — attr_base CITED).
/// WHY: 100 = DIGGING_DURATION; the pose ordinal 14 is the Pose enum
/// position; the invulnerability gate is the literal isInvulnerableTo
/// override; the finalizeSpawn split is the SummonCommand NBT gate.
/// DETECTS: a missing dig animation/sound/removal, a wrong duration, an
/// invulnerability gate that never fires, a dig cooldown that fails to
/// protect the summoned warden.
/// LIMITS: warden B may SNIFF (TryToSniff — pose 12 ≠ 14, harmless; the
/// sniff-anger gate is 6 XZ — `Sniffing.java:17,42` — B is 10 blocks from
/// the player → no anger); B's stroll is irrelevant (no assertions on B's
/// position); A's dig start tick carries the first-brain-tick variance
/// (±2) — the removal window absorbs it.
async fn sc_warden_dig_lifecycle_and_invulnerability(b: &Backend) {
    let a = rig(b, OP_DIG, PLAYER_POS).await;
    let wa = summon(b, &a, "warden", WARDEN_POS, "{}").await;
    let wb = summon(b, &a, "warden", [12.5, 64.0, 0.5], "").await;
    // Await A's DIGGING pose.
    let ev = await_event(
        b,
        &a,
        0,
        30,
        "warden A's DIGGING pose (index 6 = 14)",
        |ev| {
            meta_rows(ev, wa.id, IDX_POSE)
                .iter()
                .any(|(_, v)| matches!(v, MetaValue::Pose(p) if *p == POSE_DIGGING))
        },
    )
    .await;
    let pose_tick = meta_rows(&ev, wa.id, IDX_POSE)
        .iter()
        .find(|(_, v)| matches!(v, MetaValue::Pose(p) if *p == POSE_DIGGING))
        .map(|(t, _)| *t)
        .expect("the await gate proves the pose row");
    let dig_sounds = sound_reports(&ev, "entity.warden.dig");
    assert_eq!(
        dig_sounds.len(),
        1,
        "vanilla: exactly one WARDEN_DIG at dig start (Digging.java:30):\n{}",
        fmt_events(&ev)
    );
    assert!(
        (dig_sounds[0].1 - 5.0).abs() < 1e-6 && (dig_sounds[0].2 - 1.0).abs() < 1e-6,
        "vanilla: WARDEN_DIG is playSound(5.0F, 1.0F) EXACT (Digging.java:30), got ({}, {})",
        dig_sounds[0].1,
        dig_sounds[0].2
    );
    // The invulnerability pair — A (digging) rejects, B (standing) accepts.
    exec_fail(
        b,
        &a,
        "damage @e[type=minecraft:warden,sort=nearest,limit=1] 1",
        "commands.damage.invulnerable",
    )
    .await;
    ok(
        b,
        &a,
        "damage @e[type=minecraft:warden,sort=furthest,limit=1] 1",
        "commands.damage.success",
    )
    .await;
    // A sinks away 100 ticks after the dig start.
    let gone = await_event(b, &a, 0, 130, "warden A's DISCARDED removal (DIGGING_DURATION 100 — WardenAi.java:49 + Digging.java:38-42)", |ev| {
        removed_ids(ev).contains(&wa.id)
    })
    .await;
    let rem_tick = gone
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } if ids.contains(&wa.id) => Some(e.tick),
            _ => None,
        })
        .expect("the await gate proves the removal");
    assert!(
        rem_tick >= pose_tick + 95 && rem_tick <= pose_tick + 105,
        "vanilla: the dig behavior runs DIGGING_DURATION = 100 ticks then removes (WardenAi.java:49 + Digging.java:38-42) — pose @{pose_tick}, removal @{rem_tick} must sit in [pose+95, pose+105]"
    );
    // B never digs and is never removed in the window.
    let all = a.events_since(0);
    let b_poses = meta_rows(&all, wb.id, IDX_POSE);
    assert!(
        !b_poses
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Pose(p) if *p == POSE_DIGGING)),
        "vanilla: warden B (finalizeSpawn → DIG_COOLDOWN 1200 — Warden.java:488-489) must NOT dig:\n{}",
        fmt_events(&all)
    );
    // A is the ONLY digger: exactly one WARDEN_DIG in the whole window
    // (Digging.java:30 fires once per dig; B never reaches the DIG
    // activity).
    let digs = sound_reports(&all, "entity.warden.dig");
    assert_eq!(
        digs.len(),
        1,
        "vanilla: exactly one WARDEN_DIG (A only — B's DIG_COOLDOWN blocks the DIG activity):\n{}",
        fmt_events(&all)
    );
    assert!(
        !removed_ids(&all).contains(&wb.id),
        "vanilla: warden B survives the window (no dig removal — Digging.java:38-42 never runs for B)"
    );
    a.assert_healthy();
}

/// VANILLA: the sculk-shrieker warning/summon chain — `SculkShriekerBlockEntity
/// .tryShriek` (`:125-136`): player + !SHRIEKING → `canRespond` (CAN_SUMMON
/// — set via the fixture — + difficulty != PEACEFUL + `spawn_wardens`
/// (`GameRules.java:77` default true)) → `tryToWarn` →
/// `WardenSpawnTracker.tryWarn` (`WardenSpawnTracker.java:71-96`): no warden
/// within 48³ (`:98-103`), nearby players (16) + trigger, any-on-cooldown →
/// empty; else the highest tracker +1 (clamp 0..4, cooldown 200 —
/// `:112-127`) → `shriek` (`:151-158`): SHRIEKING=true + scheduleTick(90) +
/// levelEvent **3007** + GameEvent.SHRIEK. Expiry (`SculkShriekerBlock.java:
/// 66-78` tick) → `tryRespond` (`:174-183`): level < 4 → summon fails
/// (`:200-202` — `warningLevel < 4 → false`) → the reply-sound ladder
/// WARDEN_NEARBY_CLOSE/CLOSER/CLOSEST (5.0/1.0 HOSTILE — `:52-55,185-198`);
/// level 4 → `trySummonWarden` → `SpawnUtil.trySpawnMob(WARDEN, TRIGGERED,
/// ..., 20, 5, 6, ON_TOP_OF_COLLIDER, false)` (`:200-202`; `SpawnUtil.java:
/// 23-52` — `Mob.checkSpawnRules` = true unconditionally (`Mob.java:889-891`)
/// and the warden's `checkSpawnObstruction` (`Warden.java:146-148`) passes on
/// open flat ground); EVERY response: `applyDarknessAround(center, null, 40)`
/// (radius **40** — `:48`). **r4 LADDER** (the stock round-2 refutation:
/// `/warden_spawn_tracker` is DEBUG_DEV_COMMANDS-only — `Commands.java:283-
/// 287` — the production dispatcher never registers it, stock replies
/// `command.unknown.command`): four step-ons ≥ 200 ticks apart walk the
/// tracker 0→1→2→3→4 NATURALLY (the per-player tracker ticks every server
/// tick — `ServerPlayer.java:668`); the reply sounds ARE the observable
/// ladder evidence. The TRIGGERED warden: `Warden.finalizeSpawn`
/// (`Warden.java:488-497`): Pose.EMERGING + IS_EMERGING 134 (`WardenAi.java:
/// 50` — ceil(133.59999)) + WARDEN_AGITATED (5.0/1.0 EXACT — `:493`);
/// `Emerging.start` plays WARDEN_EMERGE (5.0/1.0 — `Emerging.java:22-25`).
/// Emerging invulnerability: `isInvulnerableTo` (`Warden.java:156-158` —
/// digging/emerging + non-BYPASSES source) → /damage →
/// `commands.damage.invulnerable` (`DamageCommand.java:39-43`); after 134
/// ticks → STANDING (index-6 row 0 — `Emerging.stop` `:24-28`) → /damage →
/// success. Warden.java:132-133 → ServerEntity.java:337 →
/// ClientboundAddEntityPacket.java:36-37,74-85 carries EMERGING as data=1.
/// PATH: step onto the 0.5-tall shrieker (10,64,8) four times, stepping
/// off immediately after each activation. LivingEntity.java:3323 →
/// Entity.java:1032-1038 invokes stepOn while grounded, including while
/// players keep ticking in a frozen world (TickRateManager.java:72-73).
/// Remaining on the block until expiry may let the 200-player-tick cooldown
/// expire before 90 world ticks and immediately start an unintended shriek.
/// EXPECT: each rung has one true→false cycle, local level event 3007 at
/// the block, darkness 260/0/0x08 and exactly its own reply, with a single
/// emerging warden replacing the fourth reply. Check EMERGING → STANDING
/// and damage rejection → acceptance.
/// WHY: SculkShriekerBlockEntity.java:51-56 maps 4 to LISTENING_ANGRY
/// only when the spawn fails. ServerLevel.java:1173-1184 sends global=false.
/// A full 205 ticks between expiry and the next activation covers both the
/// 200-tick cooldown and (with the next 90) expiration of the prior effect.
/// DETECTS: a missing shriek state transition, a missing level event, a
/// wrong reply-sound ladder, a spawn that fires below level 4, a reply sound
/// at level 4, a missing emerging pose/invulnerability, a darkness radius
/// that misses the player.
/// LIMITS: the spawn POSITION is RNG within the XZ-5/Y-6 envelope
/// (`SpawnUtil.java:29-31`) — bounded, disclosed; the tracker cooldown is
/// per-player (one player in the fixture); the spawned warden's
/// post-emerging behavior (sniff/stroll/own aura) is irrelevant to the
/// assertions; a doPush touch-anger IF the spawn overlaps the player is
/// unasserted (the +35 stays CALM — no attack discriminator needed).
async fn sc_warden_shrieker_warning_and_triggered_spawn(b: &Backend) {
    let a = rig(b, OP_SHRIEK, [10.5, 64.0, 9.5]).await;
    let shrieker = [10, 64, 8];
    let state_quiet = vanilla::state(
        "sculk_shrieker",
        &[("shrieking", "false"), ("can_summon", "true")],
    );
    let state_shrieking = vanilla::state(
        "sculk_shrieker",
        &[("shrieking", "true"), ("can_summon", "true")],
    );
    cmd(
        b,
        &a,
        &format!(
            "setblock {} {} {} sculk_shrieker[can_summon=true]",
            shrieker[0], shrieker[1], shrieker[2]
        ),
        "commands.setblock.success",
    )
    .await;
    steps(b, 4).await;
    assert_eq!(
        block_at(&a, shrieker),
        state_quiet,
        "PRECONDITION: the shrieker is placed quiet with can_summon=true"
    );

    let darkness = vanilla::mob_effect("darkness");
    let player_id = a.st().entity;
    let warden = vanilla::entity_type("warden");
    let replies = [
        "entity.warden.nearby_close",
        "entity.warden.nearby_closer",
        "entity.warden.nearby_closest",
        "entity.warden.listening_angry",
    ];
    let mut last_mark = a.mark();
    for rung in 1..=4 {
        if rung > 1 {
            b.tick_bulk(205).await;
        }
        last_mark = a.mark();
        send_step(&a, [10.5, 64.5, 8.5], 0.0, 0.0, true);
        let activated = await_event(
            b,
            &a,
            last_mark,
            10,
            &format!("the SHRIEKING=true transition (activation {rung})"),
            |ev| {
                state_ticks(ev, shrieker)
                    .iter()
                    .any(|(_, s)| *s == state_shrieking)
            },
        )
        .await;
        send_step(&a, [10.5, 64.0, 9.5], 0.0, 0.0, true);
        b.quiet().await;
        let signals: Vec<_> = activated
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::LevelEvent {
                    kind: 3007,
                    pos,
                    data,
                    global,
                } => Some((*pos, *data, *global)),
                _ => None,
            })
            .collect();
        assert_eq!(
            signals,
            [(shrieker, 0, false)],
            "vanilla: rung {rung} sends one local shriek at the triggering block"
        );
        b.tick_bulk(85).await;
        let expired = await_event(
            b,
            &a,
            last_mark,
            25,
            &format!("the SHRIEKING=false expiry (activation {rung})"),
            |ev| {
                state_ticks(ev, shrieker)
                    .iter()
                    .any(|(_, s)| *s == state_quiet)
            },
        )
        .await;
        let states = state_ticks(&expired, shrieker);
        assert_eq!(
            states.iter().map(|(_, s)| *s).collect::<Vec<_>>(),
            [state_shrieking, state_quiet],
            "vanilla: one complete cycle at rung {rung}: {states:?}"
        );
        assert!(
            states[0].0 < states[1].0,
            "vanilla: expiry must follow activation {rung}: {states:?}"
        );
        for (index, name) in replies.iter().enumerate() {
            let sounds = sound_reports(&expired, name);
            let expected = usize::from(rung < 4 && rung == index + 1);
            assert_eq!(
                sounds.len(),
                expected,
                "vanilla: rung {rung}, expected {expected} {name}, got {sounds:?}"
            );
            for (_, volume, pitch) in sounds {
                assert_eq!(
                    (volume, pitch),
                    (5.0, 1.0),
                    "vanilla: rung {rung} reply {name}"
                );
            }
        }
        let dark = effect_rows(&expired, player_id, darkness);
        assert_eq!(
            dark.len(),
            1,
            "vanilla: rung {rung} applies darkness once, got {dark:?}"
        );
        assert_eq!(
            (dark[0].1, dark[0].2, dark[0].3),
            (0, DARKNESS_DURATION, 0x08),
            "vanilla: rung {rung} adds fresh darkness with blend"
        );
        if rung < 4 {
            assert!(
                !expired
                    .iter()
                    .any(|e| matches!(&e.pkt, Cb::AddEntity {kind, ..} if *kind == warden)),
                "vanilla: warning {rung} must not spawn a warden"
            );
        }
    }
    let ev_spawn = await_event(
        b,
        &a,
        last_mark,
        30,
        "the level-4 warden AddEntity (TRIGGERED spawn)",
        |ev| {
            ev.iter()
                .any(|e| matches!(&e.pkt, Cb::AddEntity {kind, ..} if *kind == warden))
        },
    )
    .await;
    let spawns: Vec<_> = ev_spawn
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::AddEntity {
                id,
                kind,
                pos,
                data,
                ..
            } if *kind == warden => Some((*id, *pos, *data)),
            _ => None,
        })
        .collect();
    assert_eq!(
        spawns.len(),
        1,
        "vanilla: one TRIGGERED warden, got {spawns:?}"
    );
    let (wid, pos, data) = spawns[0];
    assert_eq!(
        data, 1,
        "vanilla: the EMERGING warden pairs with data=1 (Warden.java:133)"
    );
    assert!(
        (pos[0] - 10.5).abs() <= 5.0
            && (pos[2] - 8.5).abs() <= 5.0
            && (58.0..=70.0).contains(&pos[1]),
        "vanilla: TRIGGERED spawn within XZ-5/Y-6 (SpawnUtil.java:29-31, EntityType.java:173), got {pos:?}"
    );
    // The finalizeSpawn + Emerging.start sounds (both 5.0/1.0 EXACT).
    let _ev_emerge = await_event(
        b,
        &a,
        0,
        20,
        "the WARDEN_EMERGE sound (Emerging.start — Emerging.java:22-25)",
        |ev| !sound_reports(ev, "entity.warden.emerge").is_empty(),
    )
    .await;
    let all = a.events_since(0);
    let agitated = sound_reports(&all, "entity.warden.agitated");
    assert_eq!(
        agitated.len(),
        1,
        "vanilla: the TRIGGERED finalizeSpawn sounds WARDEN_AGITATED 5.0/1.0 (Warden.java:490-493):\n{}",
        fmt_events(&all)
    );
    assert!(
        (agitated[0].1 - 5.0).abs() < 1e-6 && (agitated[0].2 - 1.0).abs() < 1e-6,
        "vanilla: WARDEN_AGITATED is playSound(5.0F, 1.0F) EXACT (Warden.java:493), got ({}, {})",
        agitated[0].1,
        agitated[0].2
    );
    let emerge = sound_reports(&all, "entity.warden.emerge");
    assert_eq!(
        emerge.len(),
        1,
        "vanilla: Emerging.start plays WARDEN_EMERGE 5.0/1.0 (Emerging.java:22-25):\n{}",
        fmt_events(&all)
    );
    assert!(
        (emerge[0].1 - 5.0).abs() < 1e-6 && (emerge[0].2 - 1.0).abs() < 1e-6,
        "vanilla: WARDEN_EMERGE is playSound(5.0F, 1.0F) EXACT (Emerging.java:24), got ({}, {})",
        emerge[0].1,
        emerge[0].2
    );
    // The full ladder matrix: four shrieks + the reply ladder 1/1/1/none.
    let level_events: Vec<u64> = all
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::LevelEvent { kind: 3007, .. }))
        .map(|e| e.tick)
        .collect();
    assert_eq!(
        level_events.len(),
        4,
        "vanilla: exactly four shrieks fired (one per ladder rung):\n{}",
        fmt_events(&all)
    );
    assert_eq!(
        sound_reports(&all, "entity.warden.nearby_close").len(),
        1,
        "vanilla: exactly one level-1 reply CLOSE across the whole ladder:\n{}",
        fmt_events(&all)
    );
    assert_eq!(
        sound_reports(&all, "entity.warden.nearby_closer").len(),
        1,
        "vanilla: exactly one level-2 reply CLOSER:\n{}",
        fmt_events(&all)
    );
    assert_eq!(
        sound_reports(&all, "entity.warden.nearby_closest").len(),
        1,
        "vanilla: exactly one level-3 reply CLOSEST:\n{}",
        fmt_events(&all)
    );
    // The emerging pose + invulnerability (isInvulnerableTo — Warden.java:
    // 156-158: digging/emerging + non-BYPASSES source → hurtServer false →
    // DamageCommand.java:39-43 throws commands.damage.invulnerable).
    let emerging = await_event(b, &a, 0, 30, "the EMERGING pose row (index 6 = 13)", |ev| {
        meta_rows(ev, wid, IDX_POSE)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Pose(p) if *p == POSE_EMERGING))
    })
    .await;
    let t_emerge = meta_rows(&emerging, wid, IDX_POSE)
        .iter()
        .find_map(|(t, v)| matches!(v, MetaValue::Pose(p) if *p == POSE_EMERGING).then_some(*t))
        .expect("EMERGING pose tick");
    exec_fail(
        b,
        &a,
        "damage @e[type=minecraft:warden,limit=1] 1",
        "commands.damage.invulnerable",
    )
    .await;
    // After EMERGE_DURATION 134 the warden exits EMERGING and becomes
    // targetable (WardenAi.java:50 + Emerging.java:27-31 + Warden.java:156-162).
    // In Brain.tick (Brain.java:458-459), startEachNonRunningBehavior runs
    // BEFORE tickEachRunningBehavior: once IS_EMERGING expires and
    // updateActivity switches EMERGE → IDLE, TryToSniff (TryToSniff.java:25,
    // POSE_SNIFFING=12) or Roar (Roar.java:36, POSE_ROARING=11) can overwrite
    // the pose on the exact tick Emerging.stop() runs, causing
    // `body.hasPose(Pose.EMERGING)` (:28) to evaluate false so POSE_STANDING is
    // skipped on the wire. Either transition leaves isDiggingOrEmerging() false
    // and unblocks /damage below.
    let emerged = await_event(
        b,
        &a,
        a.mark(),
        180,
        "pose exit from EMERGING after EMERGE_DURATION 134 (WardenAi.java:50 + Emerging.java:27-31 + TryToSniff.java:25)",
        |ev| {
            meta_rows(ev, wid, IDX_POSE).iter().any(|(_, v)| {
                matches!(
                    v,
                    MetaValue::Pose(p)
                        if *p == POSE_STANDING || *p == POSE_SNIFFING || *p == POSE_ROARING
                )
            })
        },
    )
    .await;
    let t_exit = meta_rows(&emerged, wid, IDX_POSE)
        .iter()
        .find_map(|(t, v)| {
            matches!(
                v,
                MetaValue::Pose(p)
                    if *p == POSE_STANDING || *p == POSE_SNIFFING || *p == POSE_ROARING
            )
            .then_some(*t)
        })
        .expect("post-EMERGING pose tick");
    assert!(
        t_exit >= t_emerge + 132,
        "vanilla: warden must remain EMERGING across EMERGE_DURATION=134 (WardenAi.java:50), emerged at {t_emerge}, exited at {t_exit}"
    );
    ok(
        b,
        &a,
        "damage @e[type=minecraft:warden,limit=1] 1",
        "commands.damage.success",
    )
    .await;
    a.assert_healthy();
}

dual! {
    warden_anger_ladder_calm_to_agitated / stock_warden_anger_ladder_calm_to_agitated => sc_warden_anger_ladder_calm_to_agitated();
    warden_projectile_vibration_anger_branches / stock_warden_projectile_vibration_anger_branches => sc_warden_projectile_vibration_anger_branches();
    warden_darkness_aura_radius_and_cadence / stock_warden_darkness_aura_radius_and_cadence => sc_warden_darkness_aura_radius_and_cadence();
    warden_melee_impact_zombie_kill / stock_warden_melee_impact_zombie_kill => sc_warden_melee_impact_zombie_kill();
    warden_dig_lifecycle_and_invulnerability / stock_warden_dig_lifecycle_and_invulnerability => sc_warden_dig_lifecycle_and_invulnerability();
    warden_shrieker_warning_and_triggered_spawn / stock_warden_shrieker_warning_and_triggered_spawn => sc_warden_shrieker_warning_and_triggered_spawn();
}
