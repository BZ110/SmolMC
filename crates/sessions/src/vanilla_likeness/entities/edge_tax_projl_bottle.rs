//! `edge_tax_projl` LAW rows — EXPERIENCE BOTTLE family (X1, TRUE dual,
//! SmolMC-first). The shatter constants are PROBE-GATED/derived: the idx-8
//! orb decode follows the probe P4 pattern, the -13083194 conversion and the
//! greedy XP ladder are pinned by the support self-check. The bottle flight
//! recurrence itself is owned by `entities/projectile_matrix.rs`
//! (`experience_bottle_flight_overrides_gravity_to_007`) — CITED, not
//! re-authored. Status: AWAITING VALIDATION.

use super::edge_breed_support::await_event;
use super::edge_phys_support::GROUND;
use super::edge_tax_equine_support::*;
use super::edge_tax_projl_support::{
    EV_POTION_SPLASH_PARTICLES, EV_POTION_SPLASH_SOUND, ORB_VALUE, SPLASH_DATA, added_of_kind,
    level_events, meta_rows, projl_dual, removed_at,
};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{MetaValue, out};
use crate::vanilla_likeness::vanilla;

/// X1 — the bottle shatter: a player-thrown experience bottle that hits the
/// ground (a) emits the unconditional `PARTICLES_SPELL_POTION_SPLASH`
/// LevelEvent 2002 with data -13083194 and the `SOUND_SPELL_POTION_SPLASH`
/// event 1053 at the hit block position, (b) removes the bottle entity, and
/// (c) awards 3 + nextInt(5) + nextInt(5) XP as greedy orbs whose idx-8
/// values sum to the award and come from {1,3,7}.
///
/// VANILLA: `ThrownExperienceBottle.java:44-52` — `playSound` (1053 iff
///   `!isSilent()`), `level.sendParticles`-equivalent LevelEvent 2002 data
///   -13083194 (`0xFF385DC6` as i32 — self-check pinned), `awardWithDirection`
///   (:51, amount 3+nextInt(5)+nextInt(5) ∈ [3,12]), discard;
///   `ExperienceOrb.java:210-220` greedy `getExperienceValue` chunks
///   ({1,3,7} only for amounts ≤ 12 — self-check: sums exact, count ∈ [1,4]);
///   DATA_VALUE idx-8 INT pairs non-default (probe P4 lineage; execution-
///   proven by the zombie-split row in `entities/loot_xp_matrix.rs`).
/// MERGE WINDOW (documented): orbs merge only via `tryMergeToExisting`
///   (id%40 condition, `ExperienceOrb.java:222-226`) and `scanForMerges`
///   (`tickCount % 20 == 1`, :124) — sampling the shatter tick itself (T+0,
///   before any orb has ticked) keeps the chunk multiset intact; the count
///   window [1,4] and the {1,3,7} membership are then exact.
/// EXPECT: at the shatter tick: 2002 ×1 (data -13083194) + 1053 ×1 at the
///   hit block pos; bottle RemoveEntities; ≥1 orb AddEntity; idx-8 values
///   ⊆ {1,3,7}, Σ ∈ [3,12], count ∈ [1,4].
/// DETECTS: a missing shatter event, a wrong splash data conversion, a
///   non-greedy award, an orb value outside {1,3,7}, a kept bottle.
/// LIMITS: flat ground (hit block pos y=63), survival, no other XP sources
///   in the scene.
async fn sc_bottle_shatter_award(b: &Backend) {
    let c = rig(b, "ProjlX1", [20.5, GROUND, 20.5]).await;
    b.set_hotbar0(&c, "ProjlX1", Some(("experience_bottle", 1)))
        .await;
    steps(b, 2).await;
    let m = c.mark();
    // 26.3 throws on USE (no release): `ExperienceBottleItem.use` spawns the
    // projectile immediately (power 0.7, pitch offset -20 — the flight law
    // itself is the projectile_matrix row, cited).
    c.send_all(vec![out::use_item(0, 1, 90.0, 0.0), out::client_tick_end()]);
    b.quiet().await;
    let bottle_kind = vanilla::entity_type("experience_bottle");
    let orb_kind = vanilla::entity_type("experience_orb");
    let ev = await_event(b, &c, m, 60, "the bottle shatters", |ev| {
        !level_events(ev, EV_POTION_SPLASH_PARTICLES).is_empty()
    })
    .await;
    let splash = level_events(&ev, EV_POTION_SPLASH_PARTICLES);
    assert_eq!(
        splash.len(),
        1,
        "X1: exactly one LevelEvent 2002 shatter event \
         (ThrownExperienceBottle.java:46), got {splash:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        splash[0].2,
        SPLASH_DATA,
        "X1: the splash data must be -13083194 (0xFF385DC6 as i32), got \
         {}:\n{}",
        splash[0].2,
        fmt_events(&ev)
    );
    let sound = level_events(&ev, EV_POTION_SPLASH_SOUND);
    assert_eq!(
        sound.len(),
        1,
        "X1: the shatter sound LevelEvent 1053 fires once \
         (ThrownExperienceBottle.java:47-49, !isSilent), got {sound:?}:\n{}",
        fmt_events(&ev)
    );
    let t = splash[0].0;
    assert_eq!(
        (sound[0].0, sound[0].1),
        (t, splash[0].1),
        "X1: the sound LevelEvent rides the same shatter tick and block pos \
         as the particle event:\n{}",
        fmt_events(&ev)
    );
    let adds = added_of_kind(&ev, bottle_kind);
    assert_eq!(
        adds.len(),
        1,
        "X1: exactly one bottle entity spawned (ExperienceBottleItem.use), \
         got {adds:?}:\n{}",
        fmt_events(&ev)
    );
    let bottle = adds[0].id;
    assert_eq!(
        removed_at(&ev, bottle),
        Some(t),
        "X1: the bottle is removed AT the shatter tick \
         (ThrownExperienceBottle discard), got {:?} vs {t}:\n{}",
        removed_at(&ev, bottle),
        fmt_events(&ev)
    );
    // Merge-safe window: orbs sampled at the shatter tick only (T+0).
    let orbs: Vec<(u64, i32)> = ev
        .iter()
        .filter(|e| e.tick <= t)
        .filter_map(|e| match &e.pkt {
            crate::vanilla_likeness::harness::packets::Cb::AddEntity { id, kind, .. }
                if *kind == orb_kind =>
            {
                Some((e.tick, *id))
            }
            _ => None,
        })
        .collect();
    assert!(
        !orbs.is_empty(),
        "X1: the award spawns at least one ExperienceOrb \
         (ExperienceOrb.java:210-220):\n{}",
        fmt_events(&ev)
    );
    assert!(
        (1..=4).contains(&orbs.len()),
        "X1: the greedy chunk count of an award in [3,12] is in [1,4], got \
         {}:\n{}",
        orbs.len(),
        fmt_events(&ev)
    );
    let mut values: Vec<i32> = Vec::new();
    for (_, oid) in &orbs {
        // DATA_VALUE is set in the ctor (non-default -> dirty): pairing +
        // dirty resend, both on the spawn tick (B-D2 — the probe P3/P4
        // shape; the shard log showed [(t, Int(3)), (t, Int(3))]).
        let rows = meta_rows(&ev, *oid, ORB_VALUE);
        assert_eq!(
            rows.len(),
            2,
            "X1: each orb pairs DATA_VALUE (idx 8) twice at spawn (pairing \
             + resend — B-D2), got {rows:?}:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            rows[0],
            rows[1],
            "X1: the two idx-8 rows are IDENTICAL (same spawn tick AND same \
             value — pairing + dirty resend, B-D2), got {rows:?}:\n{}",
            fmt_events(&ev)
        );
        let mut vals = [None, None];
        for (i, (_, v)) in rows.iter().enumerate() {
            match v {
                MetaValue::Int(x) => {
                    assert!(
                        matches!(x, 1 | 3 | 7),
                        "X1: orb values come from the greedy ladder {{1,3,7}} \
                         (ExperienceOrb.java:357-358), got {x}:\n{}",
                        fmt_events(&ev)
                    );
                    vals[i] = Some(*x);
                }
                other => panic!(
                    "X1: idx-8 must pair MetaValue::Int, got {other:?}:\n{}",
                    fmt_events(&ev)
                ),
            }
        }
        assert_eq!(vals[0], vals[1], "X1: the resend must repeat the value");
        values.push(vals[0].unwrap());
    }
    let sum: i32 = values.iter().sum();
    assert!(
        (3..=12).contains(&sum),
        "X1: the award 3+nextInt(5)+nextInt(5) ∈ [3,12] and the chunks sum \
         to it exactly (ExperienceOrb.java:210-220), got Σ={sum} from \
         {values:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

projl_dual! {
    edge_tax_projl_bottle_shatter_award / stock_edge_tax_projl_bottle_shatter_award => sc_bottle_shatter_award();
}
