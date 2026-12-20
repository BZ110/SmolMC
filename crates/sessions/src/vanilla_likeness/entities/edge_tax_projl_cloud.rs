//! `edge_tax_projl` LAW rows — AREA EFFECT CLOUD family (C1/C2, masked
//! duals — ENT-edge_projl-01: the SmolMC side of every row panics in
//! [`require_cloud_surface`] because SmolMC has no AreaEffectCloud surface;
//! the contract is stock-witnessed). Indices are PROBE-GATED (Q1): probe P3
//! confirmed 8/9/10 + the T+1/T+20 waiting transitions; the C1 f32 ladder is
//! pinned by the support self-check (direct f32 computation). Exact-tick
//! windows are measured PER TICK: `tick step N` smears every packet stamp
//! with the bulk-END fixed_tick (harness pump reads `fixed_tick` at receive;
//! `step_bulk` stores the target before the command runs). Status: AWAITING
//! VALIDATION.

use super::edge_phys_support::GROUND;
use super::edge_tax_equine_support::*;
use super::edge_tax_projl_support::{
    AEC_PARTICLE, AEC_RADIUS, AEC_WAITING, meta_rows, projl_dual, removed_at, require_cloud_surface,
};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::MetaValue;
use crate::vanilla_likeness::vanilla;

/// C2 — the default cloud waiting law (the cheapest AEC row): a default
/// `/summon area_effect_cloud` pairs NO radius rows (radius at its defined
/// default 3.0 — value-equality omission), pairs the DERIVED default
/// particle twice (idx-10), flips DATA_WAITING `Bool(true)` at the first
/// server tick and `Bool(false)` at tickCount == waitTime (20), and
/// persists past 200 ticks (default Duration -1 never discards).
///
/// VANILLA: `AreaEffectCloud.java:87-89` defaults Radius 3.0 / waiting false
///   / DEFAULT_PARTICLE (ENTITY_EFFECT, color -1); `readAdditionalSaveData`
///   (:353-366) `setRadius(3.0)` — equal, not dirty — but
///   `setCustomParticle(null)` -> `updateParticle` (:127-136) overwrites the
///   default with `ColorParticleOption(ENTITY_EFFECT,
///   ARGB.opaque(EMPTY.getColor()))` and EMPTY contents color is
///   `BASE_POTION_COLOR = -13083194` (`PotionContents.java:47/:112`) —
///   different from the defined default -> dirty -> pairing + resend (B-D2,
///   probe P4 lineage); `serverTick` (:215-224) `shouldWait = tickCount <
///   waitTime` — first tick flips false->true, tickCount 20 flips
///   true->false (an entity added between ticks first ticks on the NEXT
///   tick — B-D3); duration gate (:216) `duration != -1 && ...` — default
///   -1 never discards.
/// EXPECT: idx-8 ZERO rows; idx-10 == two rows (ENTITY_EFFECT, data
///   [255,56,93,198] = 0xFF385DC6 big-endian); idx-9 == [(T+1, true),
///   (T+20, false)]; no RemoveEntities through T+200.
/// DETECTS: a spurious default radius pairing, a missing derived-particle
///   pairing, a wrong wait-window boundary, a default-duration cloud that
///   discards early.
/// LIMITS: flat ground, no effects near the cloud (no victim rows).
async fn sc_cloud_default_waiting_persist(b: &Backend) {
    require_cloud_surface(b, "C2 default waiting/persist");
    let c = rig(b, "ProjlC2", [30.5, GROUND, 30.5]).await;
    let m = c.mark();
    let (t, id, _, _) =
        summon_wait_trim(b, &c, "area_effect_cloud", [10.5, GROUND, 10.5], "{}").await;
    // Per-tick through the waiting window (exact stamps — see module doc).
    steps(b, 22).await;
    let ev = c.events_since(m);
    let r8 = meta_rows(&ev, id, AEC_RADIUS);
    assert!(
        r8.is_empty(),
        "C2: the default radius 3.0 is default-equal (value equality) — \
         pairing omits it (AreaEffectCloud.java:87/:361), got {r8:?}:\n{}",
        fmt_events(&ev)
    );
    let r10 = meta_rows(&ev, id, AEC_PARTICLE);
    assert_eq!(
        r10.len(),
        2,
        "C2: the derived default particle pairs twice (pairing + resend — \
         updateParticle overwrites the -1 default with \
         ARGB.opaque(BASE_POTION_COLOR); AreaEffectCloud.java:127-136, \
         PotionContents.java:47/:112), got {r10:?}:\n{}",
        fmt_events(&ev)
    );
    let want_kind = vanilla::particle("entity_effect");
    for (_, v) in &r10 {
        match v {
            MetaValue::Particle(p) => {
                assert_eq!(
                    p.kind,
                    want_kind,
                    "C2: the derived particle kind is ENTITY_EFFECT, got {} \
                     (want {want_kind}):\n{}",
                    p.kind,
                    fmt_events(&ev)
                );
                assert_eq!(
                    p.data,
                    vec![255u8, 56, 93, 198],
                    "C2: the derived particle color is \
                     ARGB.opaque(BASE_POTION_COLOR) = 0xFF385DC6 \
                     big-endian, got {:?}:\n{}",
                    p.data,
                    fmt_events(&ev)
                );
            }
            other => panic!(
                "C2: idx-10 must pair MetaValue::Particle, got {other:?}:\n{}",
                fmt_events(&ev)
            ),
        }
    }
    let r9 = meta_rows(&ev, id, AEC_WAITING);
    assert_eq!(
        r9.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Bool(true), MetaValue::Bool(false)],
        "C2: DATA_WAITING flips Bool(true) at the first server tick and \
         Bool(false) at tickCount == waitTime 20 (index 9; \
         AreaEffectCloud.java:37/:219-224), got {r9:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (r9[0].0, r9[1].0),
        (t + 1, t + 20),
        "C2: the wait window is exactly [T+1, T+20] (B-D3 first-tick), got \
         {r9:?} vs T={t}:\n{}",
        fmt_events(&ev)
    );
    // Persistence past 200 ticks: bulk the remainder (stamp smear is fine
    // for a None-removal check).
    b.tick_bulk(180).await;
    let ev = c.events_since(m);
    assert_eq!(
        removed_at(&ev, id),
        None,
        "C2: the default Duration -1 never discards — the cloud persists \
         past 200 ticks (AreaEffectCloud.java:216), yet it was removed:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// C1 — the radiusPerTick discard threshold (f32-exact): a cloud with
/// `Radius:1.0f` + `RadiusPerTick:-0.1f` + `Duration:-1` applies the
/// per-tick decrement on every non-waiting server tick and DISCARDS at the
/// first application that drops below the strict 0.5 gate — the FIFTH one
/// (0.4999999 < 0.5) — while the first four (0.9, 0.79999995, 0.6999999,
/// 0.5999999) all survive.
///
/// VANILLA: `AreaEffectCloud.serverTick` (:227-237): when !shouldWait,
///   `radius += radiusPerTick; if (radius < 0.5F) { discard; return; }
///   setRadius(radius)` — the gate is STRICT `<` and the discard preempts
///   the pairing row for that tick; the f32 ladder 1.0 + (-0.1)×k is
///   IEEE-exact (verified by direct f32 computation — the support self-check
///   pins the ladder bits AND the boundary); waiting transitions per C2;
///   the derived default particle pairs per C2.
/// EXPECT: idx-9 == [(T+1, true), (T+20, false)]; idx-8 == four rows
///   [(T+20, 0.9), (T+21, 0.79999995), (T+22, 0.6999999), (T+23,
///   0.5999999)] with the exact f32 values (the summon pairing rows at T
///   carry 1.0 and are excluded by the tick filter); RemoveEntities at T+24
///   (the fifth application, 0.4999999 < 0.5 — no idx-8 row at T+24).
/// DETECTS: an off-by-one in the threshold (4 vs 5 applications), a `<=`
///   gate, a f64-vs-f32 ladder drift, a post-discard pairing row.
/// LIMITS: flat ground, no victims (no effect rows).
async fn sc_cloud_radius_per_tick_discard(b: &Backend) {
    require_cloud_surface(b, "C1 radiusPerTick discard");
    let c = rig(b, "ProjlC1", [30.5, GROUND, 30.5]).await;
    let m = c.mark();
    let (t, id, _, _) = summon_wait_trim(
        b,
        &c,
        "area_effect_cloud",
        [10.5, GROUND, 10.5],
        "{Radius:1.0f,RadiusPerTick:-0.1f,Duration:-1}",
    )
    .await;
    // Per-tick to T+26 (one past the discard at T+24) — exact stamps.
    steps(b, 26).await;
    let ev = c.events_since(m);
    let r9 = meta_rows(&ev, id, AEC_WAITING);
    assert_eq!(
        r9.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
        vec![MetaValue::Bool(true), MetaValue::Bool(false)],
        "C1: the waiting window is unchanged by the NBT (index 9; \
         AreaEffectCloud.java:37/:219-224), got {r9:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (r9[0].0, r9[1].0),
        (t + 1, t + 20),
        "C1: true rides T+1, false rides T+20 (B-D3), got {r9:?} vs T={t}:\n{}",
        fmt_events(&ev)
    );
    let t0 = t + 20; // the first non-waiting tick — first application
    let r8 = meta_rows(&ev, id, AEC_RADIUS);
    // Exact f32 ladder — same iteration as the server applies (verified by
    // direct f32 computation; see the support self-check for the bits).
    let mut r = 1.0f32;
    let mut want = Vec::new();
    for _ in 0..4 {
        r += -0.1f32;
        want.push(r);
    }
    let got: Vec<(u64, f32)> = r8
        .iter()
        .filter(|(tick, _)| *tick >= t0)
        .map(|(tick, v)| match v {
            MetaValue::Float(f) => (*tick, *f),
            other => panic!("C1: idx-8 must pair Float, got {other:?}"),
        })
        .collect();
    assert_eq!(
        got.len(),
        4,
        "C1: exactly four radius applications survive the strict < 0.5 gate \
         (AreaEffectCloud.java:231 — the fifth is 0.4999999), got {got:?}:\n{}",
        fmt_events(&ev)
    );
    for ((_, gv), wv) in got.iter().zip(want.iter()) {
        assert_eq!(
            gv.to_bits(),
            wv.to_bits(),
            "C1: the ladder is IEEE f32-exact (1.0 + (-0.1)×k), got {gv} \
             want {wv}:\n{}",
            fmt_events(&ev)
        );
    }
    assert_eq!(
        got.iter().map(|(tick, _)| *tick).collect::<Vec<_>>(),
        (t0..t0 + 4).collect::<Vec<_>>(),
        "C1: one application per server tick from T+20 (:227-237), got \
         {got:?}:\n{}",
        fmt_events(&ev)
    );
    let rr = removed_at(&ev, id);
    assert_eq!(
        rr,
        Some(t0 + 4),
        "C1: the fifth application (0.4999999 < 0.5) discards at T+24 \
         BEFORE any pairing row (:231-234), got {rr:?} vs T+{}:\n{}",
        t0 + 4,
        fmt_events(&ev)
    );
    let r10 = meta_rows(&ev, id, AEC_PARTICLE);
    assert_eq!(
        r10.len(),
        2,
        "C1: the derived default particle pairs twice per C2 \
         (AreaEffectCloud.java:127-136), got {r10:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

projl_dual! {
    edge_tax_projl_cloud_default_waiting_persist / stock_edge_tax_projl_cloud_default_waiting_persist => sc_cloud_default_waiting_persist();
    edge_tax_projl_cloud_radius_per_tick_discard / stock_edge_tax_projl_cloud_radius_per_tick_discard => sc_cloud_radius_per_tick_discard();
}
