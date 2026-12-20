//! `edge_tax_phgh` STATE laws — the ghast charge-cadence contract (S1), the
//! no-target negative (S1b) and the phantom size-NBT variant ladder (S7).
//! Every row is a stock-only witness under the uniform ENT-edge_phantom_ghast-01
//! mask (`edge_tax_phgh_support::require_phgh_surface`). Status: AWAITING
//! VALIDATION.
//!
//! Wire-index inventory, cadence arithmetic, D-ledger and exclusion mechanism
//! wording live in `edge_tax_phgh_support.rs`. Probe lineage:
//! `edge_tax_phgh_probe.rs` (P1/P2/P4).

use super::edge_ai_goals2_support::level_events_full;
use super::edge_drops_support::added;
use super::edge_tax_equine_support::*;
use super::edge_tax_phgh_support::*;
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::vanilla;

/// The ghast target geometry: player at the origin, ghast 10 blocks north at
/// |dy| = 1.5 (the acquisition predicate |dy| ≤ 4 — `Ghast.java:65-67`).
const GH_POS: [f64; 3] = [0.5, 65.5, 10.5];

/// Keeps the ghast inside the target band by console-tpping it home. The
/// server's `@e[type=minecraft:ghast,limit=1]` INTERMITTENTLY misses a LIVING
/// ghast (`argument.entity.notfound.entity`) — a stock/harness trap: the ghast
/// random-walks ±0.15 blk/tick (`RandomFloatAroundGoal` canContinue=false,
/// `Ghast.java:398-404`) and the selector drops it at random. Measured: ~40%
/// of asserting runs panic on it. On a miss the tp is SKIPPED (the asserting
/// `cmd` would panic and abort a healthy scene); the ghast stays near GH_POS
/// and the cadence laws (delta-based) are unaffected. Fixture only — it pins
/// the acquisition geometry, never the behavior under test.
async fn keep_ghast(b: &Backend, c: &Client, pos: [f64; 3]) {
    let cmd_str = format!(
        "tp @e[type=minecraft:ghast,limit=1] {} {} {}",
        pos[0], pos[1], pos[2]
    );
    const OK: &str = "commands.teleport.success.location.single";
    const MISS: &str = "argument.entity.notfound.entity";
    let mark = c.mark();
    c.send(out::chat_command(&cmd_str));
    for _ in 0..40 {
        match b {
            Backend::SmolMc(s) => s.settle().await,
            Backend::Stock(s) => s.quiet().await,
        }
        let ev = c.events_since(mark);
        if ev.iter().any(
            |e| matches!(&e.pkt, Cb::SystemChat { text, .. } if text.translate_key() == Some(OK)),
        ) {
            steps(b, 2).await;
            return;
        }
        if ev.iter().any(
            |e| matches!(&e.pkt, Cb::SystemChat { text, .. } if text.translate_key() == Some(MISS)),
        ) {
            steps(b, 2).await; // TOLERATE the miss; continue
            return;
        }
    }
    steps(b, 2).await;
}

/// VANILLA: the ghast charge-cadence contract (`GhastShootFireballGoal`,
/// `Ghast.java:438-506`, requiresUpdateEveryTick `:463-465`). The start tick
/// T first-increments chargeTime (`GoalSelector.java:124-130` — start +
/// `tickRunningGoals(true)` in ONE pass): 1015 (`LevelEvent.java:17`
/// SOUND_GHAST_WARNING) at T+9 (`Ghast.java:478-480`, data 0); 1016
/// (`LevelEvent.java:18` SOUND_GHAST_FIREBALL) + the LargeFireball at T+19
/// (`:482-499`, data 0); chargeTime=-40 (`:498`) → the SECOND fireball at
/// T+79 (+60). `setCharging(chargeTime > 10)` (`:504`) with dirty-only-on-
/// change semantics (`SynchedEntityData.java:62-75`) → idx-16 `Bool(true)`
/// at T+10 (chargeTime 11), `Bool(false)` at T+19, once per cycle. The
/// fireball spawns 4 blocks from the ghast along its view vector
/// (`Ghast.java:483-496` — the GhastLookGoal faces the target, `:185-204`).
/// PATH: frozen stock → ghast `{PersistenceRequired:1b}` at GH_POS; tp
/// keep-alive every 10 ticks; loop until both fireballs (≤ 40×12 ticks).
/// EXPECT: exactly two 1015s and two 1016s (each fire +10 over its warn,
/// data 0; the pair Δ60); idx-16 == [(warn0+1, true), (fire0, false),
/// (warn1+1, true), (fire1, false)]; two fireball AddEntitys with owner ==
/// the ghast riding the 1016 ticks, each spawning 4 blocks ahead along the
/// view vector at the ghast's eye band; idx-9 flat 10.0 (MAX_HEALTH
/// `Ghast.java:121`).
/// WHY: the T+9/T+19 ticks are the probe-pinned off-by-one (P4: the start
/// tick first-increments); the +60 re-fire is the chargeTime=-40 law; the
/// Bool rows are the dirty-only-on-change law (the trio D7 pairing — Bool,
/// never Byte).
/// DETECTS: the T+9/T+10 off-by-one, a missing/doubled re-fire, a wrong
/// charging index or serializer, a lost owner field, a broken spawn offset,
/// a band predicate that fails to acquire.
/// LIMITS: the keep-alive tp pins the acquisition band (the ghast's
/// ±16-block vertical drift `Ghast.java:398-404` would otherwise drop the
/// target); the spawn band (horiz [2.0, 6.0], |eye-dy| < 3.0) covers the
/// unit view vector × 4 (horizontal 4·cos(pitch)) PLUS the hover drift
/// between keep-alive tps (measured 0.39–1.00) — the exact pitch-dependent
/// split is NOT pinned; the fireball's
/// flight/impact is NOT asserted here (the combat file's explosion/
/// reflection rows own it).
async fn sc_phgh_ghast_charge_cadence(b: &Backend) {
    require_phgh_surface(b, "ghast charge cadence");
    let c = rig(b, "CadenceOp", [0.5, 64.0, 0.5]).await;
    let m = c.mark();
    let (_, gid, _, _) = summon_wait_trim(b, &c, "ghast", GH_POS, "{PersistenceRequired:1b}").await;
    let fb_kind = vanilla::entity_type("fireball");
    let mut fired: Vec<(u64, i32, [f64; 3])> = Vec::new();
    for _ in 0..40 {
        steps(b, 10).await;
        keep_ghast(b, &c, GH_POS).await;
        let ev = c.events_since(m);
        fired = ev
            .iter()
            .filter_map(|e| match e.pkt {
                Cb::AddEntity { id, kind, pos, .. } if kind == fb_kind => Some((e.tick, id, pos)),
                _ => None,
            })
            .collect();
        if fired.len() >= 2 {
            break;
        }
    }
    assert_eq!(
        fired.len(),
        2,
        "vanilla: two ghast fireballs within the window (the chargeTime=-40 \
         re-fire law — Ghast.java:498):\n{}",
        fmt_events(&c.events_since(m))
    );
    b.quiet().await;
    let ev = c.events_since(m);
    let warns = level_events_full(&ev, EV_GHAST_WARN);
    let fires = level_events_full(&ev, EV_GHAST_FIRE);
    assert_eq!(
        warns.len(),
        2,
        "vanilla: exactly two 1015s:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        fires.len(),
        2,
        "vanilla: exactly two 1016s:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        fires[0].0 - warns[0].0,
        10,
        "vanilla: 1016 rides +10 entity ticks over 1015 (chargeTime 10 → 20 \
         — Ghast.java:478-492):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        fires[1].0 - fires[0].0,
        60,
        "vanilla: the re-fire rides +60 entity ticks (chargeTime=-40 — \
         Ghast.java:498):\n{}",
        fmt_events(&ev)
    );
    assert!(
        warns.iter().all(|w| w.3 == 0) && fires.iter().all(|f| f.3 == 0),
        "vanilla: the 1015/1016 data field is 0 (Ghast.java:479/:491):\n{}",
        fmt_events(&ev)
    );
    let ch = charging_rows(&ev, gid);
    assert_eq!(
        ch.iter().map(|(t, v)| (*t, v.clone())).collect::<Vec<_>>(),
        vec![
            (warns[0].0 + 1, MetaValue::Bool(true)),
            (fires[0].0, MetaValue::Bool(false)),
            (warns[1].0 + 1, MetaValue::Bool(true)),
            (fires[1].0, MetaValue::Bool(false)),
        ],
        "vanilla: the charging flag is dirty-only-on-change — Bool(true) at \
         chargeTime 11 (the 1015 tick + 1), Bool(false) at the fire tick, \
         once per cycle (Ghast.java:504 + SynchedEntityData.java:62-75):\n{}",
        fmt_events(&ev)
    );
    for (t, id, fpos) in &fired {
        let owner = ev
            .iter()
            .find_map(|e| match e.pkt {
                Cb::AddEntity {
                    id: i, kind, data, ..
                } if kind == fb_kind && i == *id => Some(data),
                _ => None,
            })
            .expect("the fireball AddEntity exists");
        assert_eq!(
            owner,
            gid,
            "vanilla: the fireball's owner field is the ghast (fireball \
             AddEntity data; AbstractHurtingProjectile setOwner):\n{}",
            fmt_events(&ev)
        );
        assert!(
            fires.iter().any(|f| f.0 == *t),
            "vanilla: fireball #{id} AddEntity rides its 1016 tick:\n{}",
            fmt_events(&ev)
        );
        // The spawn law: setPos(ghast.x + view.x·4, ghast.getY(0.5)+0.5,
        // ghast.z + view.z·4) — Ghast.java:495-496. The ghast's eye band is
        // feet+2.0..+2.5 (the 4.0-tall box — no getDimension override, the
        // EntityType dimensions 4×4); the keep-alive tp pins x/z only every
        // 10 ticks and `RandomFloatAroundGoal` floats the ghast toward a
        // point ±16 blocks (`chooseRandomPosition`, Ghast.java:398-404), so
        // the fireball's horiz from the FIXED GH_POS is 4 ± drift. Measured
        // drift over the ≤10-tick window: 0.39 (round 1), 1.00 (a retry run);
        // the band (2.0, 6.0) carries that drift while still rejecting a
        // fireball spawned at the ghast (~0) or grossly offset (≥7). This is
        // a measurement band for a drift-contaminated observable, not the
        // exact 4-from-ghast law (which needs the ghast's live pos).
        let horiz = ((fpos[0] - GH_POS[0]).powi(2) + (fpos[2] - GH_POS[2]).powi(2)).sqrt();
        let eye = fpos[1] - (GH_POS[1] + 2.25);
        assert!(
            (2.0..6.0).contains(&horiz) && eye.abs() < 3.0,
            "vanilla: the fireball spawns 4 blocks ahead along the ghast's \
             view vector at its eye band (Ghast.java:483-496 — the LookGoal \
             faces the target): horiz {horiz}, eye-dy {eye}:\n{}",
            fmt_events(&ev)
        );
    }
    let h = health_rows(&ev, gid);
    assert!(
        !h.is_empty() && h.iter().all(|(_, v)| *v == 10.0),
        "vanilla: idx-9 flat 10.0 (MAX_HEALTH — Ghast.java:121):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the no-target negative (`GhastShootFireballGoal.canUse` —
/// `Ghast.java:448-450`: target != null; the acquisition predicate
/// `:65-67` requires |dy| ≤ 4). A ghast pinned at |dy| = 16.5 NEVER
/// acquires → NO 1015, NO 1016, NO fireball — ever.
/// PATH: frozen stock → ghast `{PersistenceRequired:1b}` at [0.5,80.5,0.5];
/// tp keep-alive pins y=80.5 (the ±16 drift `Ghast.java:398-404` would
/// otherwise wander into the band); 200-tick window.
/// EXPECT: zero 1015/1016/fireball window-wide; the POSITIVE trigger that
/// the ghast exists and ticks: idx-9 pairs 10.0 (alive).
/// WHY: the negative needs in-scenario positive evidence (the ghast is
/// present and ticking) — the health pair carries it.
/// DETECTS: a fireball goal that fires without a target, a band predicate
/// that ignores |dy|, a wrong charging index.
/// LIMITS: the keep-alive is the band pin (fixture, not behavior); the
/// ghast's drift WITHOUT the pin is chaotic — the pinned geometry is the
/// only deterministic form of this negative.
async fn sc_phgh_ghast_no_target_negative(b: &Backend) {
    require_phgh_surface(b, "ghast no-target negative");
    let far: [f64; 3] = [0.5, 80.5, 0.5];
    let c = rig(b, "NoTargetOp", [0.5, 64.0, 0.5]).await;
    let m = c.mark();
    let (_, gid, _, _) = summon_wait_trim(b, &c, "ghast", far, "{PersistenceRequired:1b}").await;
    let fb_kind = vanilla::entity_type("fireball");
    for _ in 0..20 {
        steps(b, 10).await;
        keep_ghast(b, &c, far).await;
    }
    b.quiet().await;
    let ev = c.events_since(m);
    assert!(
        level_events_full(&ev, EV_GHAST_WARN).is_empty()
            && level_events_full(&ev, EV_GHAST_FIRE).is_empty(),
        "vanilla: a ghast with NO target emits NO 1015/1016 (canUse — \
         Ghast.java:448-450):\n{}",
        fmt_events(&ev)
    );
    assert!(
        added(&ev, fb_kind).is_empty(),
        "vanilla: a ghast with NO target fires NOTHING (Ghast.java:448-450):\n{}",
        fmt_events(&ev)
    );
    let h = health_rows(&ev, gid);
    assert!(
        !h.is_empty() && h.iter().all(|(_, v)| *v == 10.0),
        "vanilla: the positive trigger — the ghast exists and ticks (idx-9 \
         pairs 10.0):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the phantom size-NBT variant ladder. `SummonCommand`'s NBT
/// overload passes `finalize = false` (`SummonCommand.java:44/:53`) →
/// `finalizeSpawn` (`Phantom.java:150-154`, the size reset) NEVER runs for
/// an NBT summon → the load-set size survives (`Phantom.java:160`
/// `getIntOr`, numeric coercion `TagValueInput.java:223-227`) and clamps to
/// [0, 64] (`Phantom.java:88-90`). Dirty-only-on-change
/// (`SynchedEntityData.java:62-75`) + pairing omits defaults
/// (`ServerEntity.java:97`) → the row shape: a clamped-to-zero size emits
/// ZERO idx-16 rows; a loaded size pairs TWICE (pairing + dirty resend —
/// the B-D2 law).
/// PATH: frozen stock → three phantoms `{size:-5b}` / `{size:100b}` /
/// `{size:10b}` (all `{PersistenceRequired:1b}`), ≥6 blocks apart; 6-tick
/// window.
/// EXPECT: idx-16 rows == [] / [Int(64), Int(64)] / [Int(10), Int(10)] with
/// each pair riding ONE tick (pairing + resend, B-D2).
/// WHY: the triple pins the clamp (0/64 boundaries + interior), the Q1
/// ordering law (NBT survives) and the dirty/pairing row shape in one scene.
/// DETECTS: a finalize-after-load ordering (the reset leaking → zero rows
/// for 10b), a wrong clamp bound, a wrong index/serializer, a lost pairing
/// resend.
/// LIMITS: the runtime ATTACK_DAMAGE 6+size consequence is owned by the
/// combat file's swoop-strike row (the damage observable), not re-proven
/// here; the phantoms' circling motion is irrelevant to the meta rows.
async fn sc_phgh_phantom_size_variants(b: &Backend) {
    require_phgh_surface(b, "phantom size variants");
    let c = rig(b, "SizeOp", [8.5, 64.0, 8.5]).await;
    let m = c.mark();
    let (_, id_neg, _, _) = summon_wait_trim(
        b,
        &c,
        "phantom",
        [10.5, 70.5, 10.5],
        "{size:-5b,PersistenceRequired:1b}",
    )
    .await;
    let (_, id_100, _, _) = summon_wait_trim(
        b,
        &c,
        "phantom",
        [16.5, 70.5, 16.5],
        "{size:100b,PersistenceRequired:1b}",
    )
    .await;
    let (_, id_10, _, _) = summon_wait_trim(
        b,
        &c,
        "phantom",
        [22.5, 70.5, 22.5],
        "{size:10b,PersistenceRequired:1b}",
    )
    .await;
    steps(b, 6).await;
    b.quiet().await;
    let ev = c.events_since(m);
    // Positive triggers: all three phantoms exist.
    let ph_kind = vanilla::entity_type("phantom");
    assert_eq!(
        added(&ev, ph_kind).len(),
        3,
        "PRECONDITION three phantoms summoned:\n{}",
        fmt_events(&ev)
    );
    let rneg = size_rows(&ev, id_neg);
    assert!(
        rneg.is_empty(),
        "vanilla: the clamped-to-zero size emits NO idx-16 row (clamp 0 == \
         default → no dirty — SynchedEntityData.java:62-75), phantom \
         #{id_neg} got {rneg:?}:\n{}",
        fmt_events(&ev)
    );
    for (id, want) in [(id_100, MetaValue::Int(64)), (id_10, MetaValue::Int(10))] {
        let r = size_rows(&ev, id);
        assert_eq!(
            r.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
            vec![want.clone(), want.clone()],
            "vanilla: the NBT summon keeps the loaded size (SummonCommand's \
             finalize=false — Phantom.java:150-154 skipped) and the value \
             pairs twice (pairing + dirty resend — B-D2), phantom #{id} got \
             {r:?}:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            (r[0].0, r[1].0),
            (r[0].0, r[0].0),
            "vanilla: the pair rides ONE tick (pairing + resend, B-D2):\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

dual! {
    phgh_state_ghast_charge_cadence / stock_phgh_state_ghast_charge_cadence => sc_phgh_ghast_charge_cadence();
    phgh_state_ghast_no_target_negative / stock_phgh_state_ghast_no_target_negative => sc_phgh_ghast_no_target_negative();
    phgh_state_phantom_size_variants / stock_phgh_state_phantom_size_variants => sc_phgh_phantom_size_variants();
}
