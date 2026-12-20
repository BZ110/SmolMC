//! `edge_tax_phgh` PROBE — the probe-gating witnesses for the PHANTOM+GHAST
//! slice (binding ruling 2: STOCK-PROBE EVERY meta index before shipping any
//! row that asserts one; probe-red = re-derive + D-ledger, never ship the
//! unprobed number). These four witnesses are shipped as PROBE LINEAGE
//! (bat R1 precedent: strict subsets of the law rows, flagged in the area
//! doc) — they are the empirical gates for:
//!
//! - **P1** (Q1): `/summon phantom {size:10b}` — does the NBT size SURVIVE?
//!   SummonCommand's NBT overload passes `finalize = false`
//!   (`SummonCommand.java:44/:53` — `spawnEntity(..., false)`), so
//!   `finalizeSpawn` (`Phantom.java:150-154`, the size reset) is SKIPPED and
//!   the load-set size (`Phantom.java:160` via `getIntOr`, numeric coercion
//!   `TagValueInput.java:223-227`) reaches the wire. EXPECT idx-16 `Int(10)`
//!   rows (pairing + dirty resend, B-D2 shape). The clamped-to-zero twin
//!   `{size:-5b}` emits ZERO idx-16 rows (clamp 0 == default → no dirty).
//! - **P2+P4** (cadence): ghast charge 1015@T+9 / 1016@T+19 / Bool(true) at
//!   T+10 / Bool(false) at T+19 / re-fire +60 — the derived off-by-one risk
//!   (start tick T first-increments via `GoalSelector.tick`'s start +
//!   `tickRunningGoals(true)` same pass, `GoalSelector.java:124-130`).
//! - **P3** (MONSTERS_BURN feasibility): the flat reference world's
//!   `gameplay/monsters_burn` resolution (`EnvironmentAttributes.java:65`
//!   default FALSE; timeline `day.json:90` keyframes) decides whether the
//!   burn row is authorable at all. Probe-red here → the burn row becomes a
//!   masked exclusion with mechanism wording + a D-ledger entry.
//! - **P5** (Q2, reflected kill): the empirical deflection-timing gate —
//!   punch-the-fireball mid-flight, aim at the ghast, measure whether the
//!   ghast dies in one hit and drops `music_disc_tears` (the disc's
//!   condition chain — direct fireball + killed_by_player,
//!   `ghast.json` pool idx 2 — IS the mechanism proof that a player-owned
//!   fireball landed the kill).
//!
//! Status: AWAITING VALIDATION.

use super::edge_ai_goals2_support::level_events_full;
use super::edge_breed_support::damage_type_id;
use super::edge_drops_support::item_data;
use super::edge_tax_equine_support::*;
use super::edge_tax_phgh_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, fmt_events};
use crate::vanilla_likeness::vanilla;

/// The probe mask — delegates to the UNIFORM ENT-edge_phantom_ghast-01 mask
/// so every probe row carries the identical mask token.
fn probe_mask(b: &Backend, what: &str) {
    require_phgh_surface(b, what);
}

/// Keeps the ghast inside the target band (`Ghast.java:65-67` |dy| ≤ 4) by
/// console-tpping it home. The server's `@e[type=minecraft:ghast,limit=1]`
/// INTERMITTENTLY misses a LIVING ghast (`argument.entity.notfound.entity`) —
/// a stock/harness trap: the ghast random-walks ±0.15 blk/tick
/// (`RandomFloatAroundGoal` canContinue=false, `Ghast.java:398-404`) and the
/// selector drops it at random (~40% of asserting runs panic on it). On a miss
/// the tp is SKIPPED (the asserting `cmd` would panic and abort a healthy
/// scene); the ghast stays near GH_POS and the cadence laws (delta-based) are
/// unaffected. Fixture only.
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

/// The ghast target geometry shared by the ghast probes: player at the
/// origin, ghast 10 blocks north at |dy| = 1.5.
const GH_POS: [f64; 3] = [0.5, 65.5, 10.5];

/// P1 — the Q1 size-NBT ordering probe.
///
/// VANILLA: `SummonCommand.java:44` (the NBT overload) calls
/// `spawnEntity(..., finalize = false)` → `finalizeSpawn` (`Phantom.java:150-
/// 154`) NEVER runs for an NBT summon → the load-set size survives;
/// `setPhantomSize` (`Phantom.java:88-90`) clamps to [0, 64] and the synced
/// set marks dirty only on change (`SynchedEntityData.java:62-75`).
/// PATH: frozen stock → `/summon phantom {size:10b}` → idx-16 rows; twin
/// `{size:-5b}` (clamp → 0) → zero rows.
/// EXPECT: the 10b phantom pairs `Int(10)` (pairing + dirty resend, B-D2);
/// the -5b phantom emits NO idx-16 row.
/// DETECTS: a finalize-after-load ordering (the size reset leaking → zero
/// rows for 10b), a wrong clamp bound, a wrong index.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn phgh_probe_size_nbt_q1() {
    let b = Backend::stock("smolmc-flat").await;
    probe_mask(&b, "probe P1 size-NBT");
    let c = rig(&b, "SizeProbe", [8.5, 64.0, 8.5]).await;
    let m = c.mark();
    let (_, id_10, _, _) = summon_wait_trim(
        &b,
        &c,
        "phantom",
        [10.5, 70.5, 10.5],
        "{size:10b,PersistenceRequired:1b}",
    )
    .await;
    let (_, id_neg, _, _) = summon_wait_trim(
        &b,
        &c,
        "phantom",
        [16.5, 70.5, 16.5],
        "{size:-5b,PersistenceRequired:1b}",
    )
    .await;
    steps(&b, 6).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let r10 = size_rows(&ev, id_10);
    assert!(
        !r10.is_empty() && r10.iter().all(|(_, v)| *v == MetaValue::Int(10)),
        "vanilla: the NBT summon keeps the loaded size (SummonCommand's \
         finalize=false — Phantom.java:150-154 skipped): idx-16 must pair \
         Int(10), phantom #{id_10} got {r10:?}:\n{}",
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
    c.assert_healthy();
}

/// P2+P4 — the ghast charge-cadence probe (index + off-by-one gate).
///
/// VANILLA: `GhastShootFireballGoal` (`Ghast.java:438-506`,
/// requiresUpdateEveryTick `:463-465`): start tick T first-increments
/// chargeTime (GoalSelector.java:124-130 — start + tickRunningGoals(true)
/// in ONE pass); 1015 at chargeTime==10 = T+9 (`:478-480`); 1016 +
/// LargeFireball at chargeTime==20 = T+19 (`:482-499`); chargeTime=-40
/// (`:498`) → the SECOND fireball at T+79; `setCharging(chargeTime > 10)`
/// (`:504`) → Bool(true) at T+10, Bool(false) at T+19 (dirty-only-on-change,
/// `SynchedEntityData.java:62-75`).
/// PATH: frozen stock → ghast {PersistenceRequired:1b} at [0.5,65.5,10.5]
/// (|dy| 1.5 ≤ 4 — the acquisition predicate `Ghast.java:65-67`); tp
/// keep-alive every 10 ticks pins the band; window 12×(10+2) = 144... the
/// loop runs until BOTH fireballs are seen (≤ 40 iterations).
/// EXPECT: exactly two 1015s (Δ60), two 1016s (Δ60, each +10 over its 1015,
/// data 0); idx-16 == [(warn0+1, true), (fire0, false), (warn1+1, true),
/// (fire1, false)]; two fireball AddEntitys owned by the ghast riding the
/// 1016 ticks; idx-9 flat 10.0.
/// DETECTS: the T+9/T+10 off-by-one, a missing re-fire, a wrong charging
/// index/type, a lost owner field, a broken band predicate.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn phgh_probe_ghast_cadence() {
    let b = Backend::stock("smolmc-flat").await;
    probe_mask(&b, "probe P2+P4 cadence");
    let c = rig(&b, "CadenceProbe", [0.5, 64.0, 0.5]).await;
    let m = c.mark();
    let (_, gid, _, _) =
        summon_wait_trim(&b, &c, "ghast", GH_POS, "{PersistenceRequired:1b}").await;
    let fb_kind = vanilla::entity_type("fireball");
    let mut fired: Vec<(u64, i32, i32)> = Vec::new();
    for _ in 0..40 {
        steps(&b, 10).await;
        keep_ghast(&b, &c, GH_POS).await;
        let ev = c.events_since(m);
        fired = ev
            .iter()
            .filter_map(|e| match e.pkt {
                Cb::AddEntity { id, kind, data, .. } if kind == fb_kind => Some((e.tick, id, data)),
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
        "PRECONDITION two ghast fireballs within the window (the -40 \
         chargeTime law — Ghast.java:498):\n{}",
        fmt_events(&c.events_since(m))
    );
    b.quiet().await;
    let ev = c.events_since(m);
    let warns = level_events_full(&ev, EV_GHAST_WARN);
    let fires = level_events_full(&ev, EV_GHAST_FIRE);
    assert_eq!(warns.len(), 2, "exactly two 1015s:\n{}", fmt_events(&ev));
    assert_eq!(fires.len(), 2, "exactly two 1016s:\n{}", fmt_events(&ev));
    assert_eq!(
        fires[0].0 - warns[0].0,
        10,
        "vanilla: 1016 rides exactly +10 entity ticks over 1015 (chargeTime \
         10 → 20 — Ghast.java:478-492):\n{}",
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
    for (t, id, owner) in &fired {
        assert_eq!(
            *owner,
            gid,
            "the fireball's owner field is the ghast:\n{}",
            fmt_events(&ev)
        );
        assert!(
            fires.iter().any(|f| f.0 == *t),
            "fireball #{id} AddEntity rides its 1016 tick:\n{}",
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

/// P3 — the flat-world MONSTERS_BURN feasibility probe (the burn row's
/// authoring gate).
///
/// VANILLA: `Mob.aiStep` (`Mob.java:508-510`) → `burnUndead` (`:540-554`) →
/// `isSunBurnTick` (`:556-568`): `MONSTERS_BURN` env attr (`Environment
/// Attributes.java:65` default FALSE; timeline `day.json:90` keyframes) ∧
/// br>0.5 ∧ `rand·30 < (br-0.4)·2` ∧ !water/powder ∧ canSeeSky →
/// `igniteForSeconds(8.0F)`. At noon (br≈1) the per-tick probability is
/// 1.2/30 = 4% → P(no burn in 200 ticks) ≈ 0.96^200 ≈ 3e-4.
/// PATH: frozen stock → `time set 6000` → phantom {PersistenceRequired:1b}
/// at [2.5,70.5,0.5] (open sky) → 200-tick window.
/// EXPECT: ≥1 idx-0 row with bit 0x01 set + ≥1 DamageEvent on the phantom
/// with the `minecraft:on_fire` type.
/// DETECTS: the probe is FEASIBILITY — a red result here retires the burn
/// row (masked exclusion + D-ledger timeline finding), it is not a defect.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn phgh_probe_phantom_burn_feasibility() {
    let b = Backend::stock("smolmc-flat").await;
    probe_mask(&b, "probe P3 burn feasibility");
    let c = rig(&b, "BurnProbe", [0.5, 64.0, 0.5]).await;
    b.time_set(6000).await;
    steps(&b, 2).await;
    let m = c.mark();
    let (_, pid, _, _) = summon_wait_trim(
        &b,
        &c,
        "phantom",
        [2.5, 70.5, 0.5],
        "{PersistenceRequired:1b}",
    )
    .await;
    steps(&b, 200).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let onfire = damage_type_id(&c, "minecraft:on_fire");
    let dmg: Vec<_> = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::DamageEvent { id, source_type, .. } if *id == pid && *source_type == onfire))
        .collect();
    assert!(
        !dmg.is_empty(),
        "FEASIBILITY: a noon phantom under open sky must take on_fire damage \
         (the MONSTERS_BURN resolution on the flat world — if this is red, \
         the burn row retires with mechanism wording):\n{}",
        fmt_events(&ev)
    );
    let flags = flag_rows(&ev, pid);
    assert!(
        flags
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Byte(x) if x & 0x01 != 0)),
        "the FLAG_ONFIRE bit must ride idx-0 (Entity.java:258):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// Aim the player's look angle from `from` (eye) at `to` (target center).
/// MC forward vector: (−sin yaw·cos pitch, −sin pitch, cos yaw·cos pitch) →
/// yaw = atan2(−dx, dz), pitch = −asin(dy/|v|).
fn aim_at(c: &Client, from: [f64; 3], to: [f64; 3]) {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let dz = to[2] - from[2];
    let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-9);
    let yaw = (-dx).atan2(dz).to_degrees() as f32;
    let pitch = -(dy / len).asin().to_degrees() as f32;
    c.send(out::move_rot(yaw, pitch, true));
}

/// P5 — the Q2 reflected-kill timing probe (highest-value row's gate).
///
/// VANILLA: the player's attack on a `#redirectable_projectile` entity runs
/// `deflectProjectile` (`Player.java:994-1003`) → AIM_DEFLECT
/// (`ProjectileDeflection.java:24-31`: velocity = lookAngle × 1.0) + owner
/// flip to the player (`Projectile.java:312-319`) + the NODAMAGE sound; the
/// interact gate is `isWithinEntityInteractionRange(bounds, 3.0)`
/// (`ServerGamePacketListenerImpl.java:2091` attack gate; :2138 is the interact gate). The deflected fireball hits
/// the ghast: `LargeFireball.onHitEntity` 6.0 `fireball(fb, player)` →
/// `Ghast.hurtServer` isReflectedFireball → `super.hurtServer(1000.0F)`
/// (`Ghast.java:105-112`) → death (10 max health) → the disc pool (ghast.json
/// pool idx 2: direct fireball + #is_projectile + killed_by_player) drops
/// `music_disc_tears` ×1 — the disc IS the mechanism proof.
/// PATH: frozen stock → ghast at GH_POS (keep-alive) → first fireball →
/// punch the fireball EVERY tick while aiming at the ghast's live synced
/// position (the 3.0-range gate makes out-of-range attacks no-ops) → the
/// ghast must die within 200 punch ticks (≤ ~3 fire cycles).
/// EXPECT: the ghast RemoveEntity + one `music_disc_tears` ItemEntity.
/// DETECTS: the empirical flake rate of the deflect window (Q2); a red here
/// retires the reflected-kill row to bounded/excluded treatment.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn phgh_probe_reflected_kill_timing() {
    let b = Backend::stock("smolmc-flat").await;
    probe_mask(&b, "probe P5 reflected kill");
    let c = rig(&b, "DeflectProbe", [0.5, 64.0, 0.5]).await;
    let m = c.mark();
    let (_, gid, _, _) =
        summon_wait_trim(&b, &c, "ghast", GH_POS, "{PersistenceRequired:1b}").await;
    let fb_kind = vanilla::entity_type("fireball");
    let mut fb: Option<(u64, i32)> = None;
    for _ in 0..40 {
        steps(&b, 10).await;
        keep_ghast(&b, &c, GH_POS).await;
        let ev = c.events_since(m);
        if let Some((t, id)) = ev.iter().find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == fb_kind => Some((e.tick, id)),
            _ => None,
        }) {
            fb = Some((t, id));
            break;
        }
    }
    let (_, fb_id) = fb.expect("PRECONDITION the ghast fires within the window");
    // Punch loop: aim at the ghast's live position, attack every tick.
    let mut gone = false;
    for _ in 0..200 {
        let (alive, gpos) = {
            let st = c.st();
            (
                st.entities.contains_key(&gid),
                st.entities.get(&gid).map(|e| e.pos),
            )
        };
        if !alive {
            gone = true;
            break;
        }
        if let Some(p) = gpos {
            aim_at(&c, [0.5, 65.32, 0.5], [p[0], p[1] + 2.0, p[2]]);
        }
        c.send(out::attack(fb_id));
        b.tick(1).await;
    }
    assert!(
        gone,
        "vanilla: the deflected fireball must kill the ghast in one hit \
         (1000.0F — Ghast.java:105-112) within 200 punch ticks; the ghast \
         survived (Q2 flake gate):\n{}",
        fmt_events(&c.events_since(m))
    );
    b.quiet().await;
    b.tick(6).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let item_kind = vanilla::entity_type("item");
    let disc = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == item_kind => Some((e.tick, id)),
            _ => None,
        })
        .find(|(_, id)| {
            item_data(&ev, *id)
                .map(|(n, c)| n.ends_with("music_disc_tears") && c == 1)
                .unwrap_or(false)
        });
    assert!(
        disc.is_some(),
        "vanilla: the ghast death drops music_disc_tears ×1 (ghast.json pool \
         3 — direct fireball + #is_projectile + killed_by_player):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}
