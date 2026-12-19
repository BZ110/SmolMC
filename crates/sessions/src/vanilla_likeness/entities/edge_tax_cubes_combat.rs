//! `edge_tax_cubes` COMBAT — touch damage with the species contrast (C4),
//! the fall / fire-immunity contrast (C7) and the landing-squish sound
//! pair (C6). Status: AWAITING VALIDATION.
//!
//! Derivations, index inventory, dedup ledger and exclusions: the support
//! module doc (`edge_tax_cubes_support.rs`). All rows are stock-only
//! witnesses behind the uniform mask ENT-edge_cubes-01
//! ([`require_cubes_surface`]).

use super::edge_tax_cubes_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};

// ---------------------------------------------------------------------------
// C4 — touch damage: the size/AI gates and the species contrast
// ---------------------------------------------------------------------------

/// VANILLA: `playerTouch` -> `dealDamage` (`AbstractCubeMob.java:232-238`)
/// gated `isAlive ∧ doTeamsAllowDamage ∧ isWithinMeleeAttackRange ∧
/// hasLineOfSight` (:244); damage = `getAttackDamage()` via the `mobAttack`
/// source (:245-247); success -> `entity.slime.attack` sound (BOTH
/// species — :248, `SoundEvents.java:1476`) pitch `(r−r)·0.2+1` ∈ (0.8,1.2)
/// + post-attack effects (:249). `canDealDamage`: slime `!isTiny ∧
/// isEffectiveAi` (:261-263) vs magma `isEffectiveAi` only
/// (`MagmaCube.java:116-119`) → a size-1 slime deals ZERO (isTiny), a
/// size-1 magma deals 3 (ATTACK_DAMAGE 1 + 2 — `MagmaCube.java:64/:121-124`).
/// A landed hit sets `damageCooldownTime = 20` (`LivingEntity.java:1301-1307`)
/// → the invulnerable window between touches. Touch damage = the attribute
/// value: slime size-2 = 2 (`Slime.java:124`), magma size-1 = 3.
/// PATH: op player as BOTH the victim and the observer; AI-on cubes
/// (no NoAI — `isEffectiveAi` must hold) summoned ON the player's own
/// position (collision push keeps them in melee range — contact is
/// GUARANTEED: probe-tb1vl3r3 showed a 1.5-blocks-away slime never
/// touched within 60 ticks) with `PersistenceRequired` + CustomName on a
/// difficulty-normal server (the reference runs EASY — probe-9v1x4fu2:
/// the magma hit synced 17.5 = 20 − min(3/2+1, 3), the EASY scaling
/// Player.java:694-696; slime 2.0 → min(2,2) = 2.0 is identical on
/// EASY/normal, so only the magma row needed the precondition); phase A: size-1 slime (zero-damage
/// negative); phase C: size-2 slime (2.0 hit + persistence); phase D:
/// size-1 magma (3.0 hit — the species contrast; the player is reset to
/// full with `instant_health` first). Each phase's cube console-killed
/// before the next (phase-C kill splits into harmless size-1 children —
/// C2 CITED).
/// EXPECT: phase A: ZERO DamageEvents on the player + ZERO
/// `entity.slime.attack` sounds in 40 ticks (contact GUARANTEED by the
/// on-player summon — the zero is the isTiny gate, not a failed approach).
/// Phase C: the first hit = one `mob_attack` DamageEvent, cause == direct
/// == the slime; NO health sync before the first hit (baseline = the
/// untouched 20.0 default); the FIRST post-hit sync == 18.0 (delta EXACTLY
/// 2.0); one `entity.slime.attack` per hit, the first with volume 1.0,
/// pitch open (0.8,1.2), source HOSTILE 5; a SECOND hit within 4 ticks
/// (the chase persists — bounded by LETHALITY: the touch rate kills a
/// full-health player in ~10 ticks, LIMITS). Phase D: the first post-hit
/// sync == 17.0 (reset 20.0 − 3.0), one `entity.slime.attack` (magma uses
/// the SAME sound — :248).
/// WHY: the damages are the exact attribute literals (size² health C2
/// CITED; attack = actual + magma's +2); the first-sync extraction dodges
/// the stamp-granularity interference (probe-ewuiwgwj: a +0.8333
/// regen-adjacent bump and a second full hit shared one stamp batch).
/// DETECTS: a size-1 slime that deals damage (the isTiny gate dropped),
/// a magma that deals 1 instead of 3 (the +2 dropped), a wrong first-hit
/// delta (17.0/18.0 are exact), a missing attack sound, the wrong damage
/// source attribution, knockback-free geometry broken (a hit that moves
/// the victim out of the chase would still satisfy the first-hit row —
/// the persistence row catches it).
/// LIMITS: the goal-driven MELEE path (`doHurtTarget` application) is
/// UNTRACED [H] — not asserted (support doc V11); the pitch band is open
/// (the jitter endpoints are unreachable); the hurt-COOLDOWN window
/// (LivingEntity.java:1293-1307) is NOT asserted — probe-pi71rr4j showed
/// ~1 full 2.0 hit PER TICK (the cited cooldown did not visibly throttle
/// equal-damage touch hits — UNEXPLAINED, flagged for parent review);
/// intermediate health samples are not asserted — only the first post-hit
/// sync (the +0.8333 bump of probe-ewuiwgwj is RESOLVED: saturation regen
/// ~0.1667 HP/tick, food 20 / saturation 3→0 observed); the touch rate is
/// LETHAL — a full-health player dies in ~10 ticks (probe-pi71rr4j
/// PlayerCombatKill death.attack.mob naming CubB; the death → respawn
/// chunk-unload removed CubB and broke the cleanup selector), hence the
/// 4-tick persistence bound + the instant_health reset before phase D;
/// cube jump SOUNDS are not asserted absent in phase A (they are the C5
/// contract).
async fn sc_cubes_touch_damage_species_contrast(b: &Backend) {
    require_cubes_surface(b, "touch damage");
    let Backend::Stock(s) = b else {
        unreachable!("the mask panics on SmolMC")
    };
    let c = rig(b, "CubTouchOp", [8.5, 64.0, 8.5]).await;
    // PRECONDITION — difficulty normal: the reference server runs EASY
    // (probe-9v1x4fu2: the magma hit synced 17.5 = 20 − min(3/2+1, 3) —
    // the EASY scaling Player.java:694-696; slime 2.0 -> min(2,2) = 2.0
    // is EASY/normal-identical, which is why phase C matched anyway).
    // Normal makes BOTH attribute laws exact (2.0 / 3.0).
    s.difficulty("normal").await;
    let me = c.entity();
    let mob_attack = damage_type_id(&c, "minecraft:mob_attack");

    // Phase A — the negative: a size-1 slime (isTiny) deals ZERO. The
    // cube spawns ON the player (collision push keeps it in melee range)
    // so contact is GUARANTEED — the zero is then the isTiny gate, not a
    // failed approach (probe-tb1vl3r3: a 1.5-blocks-away slime hopped
    // slowly and never touched within 60 ticks).
    let ma = c.mark();
    let _a = summon_cube(b, &c, "slime", [8.5, 64.0, 8.5], 1, "CustomName:\"CubA\"").await;
    steps(b, 40).await;
    b.quiet().await;
    let ev = c.events_since(ma);
    let hits_a = damage_events_of(&ev, me);
    assert!(
        hits_a.is_empty(),
        "vanilla: a size-1 slime must deal ZERO touch damage (canDealDamage \
         = !isTiny ∧ isEffectiveAi — AbstractCubeMob.java:261-263), got \
         {hits_a:?}:\n{}",
        fmt_events(&ev)
    );
    let atk_a = sound_full(&ev, SN_SLIME_ATTACK);
    assert!(
        atk_a.is_empty(),
        "vanilla: the SLIME_ATTACK sound plays ONLY on a successful hit \
         (:247-250) — a size-1 slime never hits: {atk_a:?}"
    );
    console_kill(b, &c, "CubA").await;
    await_event(b, &c, ma, 30, "the phase-A cleanup removal", |ev| {
        removed_at(ev, _a).is_some()
    })
    .await;
    steps(b, 5).await;

    // Phase C — the positive: a size-2 slime deals exactly 2.0 (spawned
    // ON the player — contact guaranteed).
    let mc = c.mark();
    let b_cube = summon_cube(b, &c, "slime", [8.5, 64.0, 8.5], 2, "CustomName:\"CubB\"").await;
    let first = await_event(b, &c, mc, 90, "the first size-2 touch hit", |ev| {
        damage_events_of(ev, me)
            .iter()
            .any(|(_, ty, _, _)| *ty == mob_attack)
    })
    .await;
    let ev = first;
    let hits = damage_events_of(&ev, me);
    let (t_hit, _ty, cause, direct) = *hits
        .iter()
        .find(|(_, ty, _, _)| *ty == mob_attack)
        .expect("the await predicate just saw it");
    assert_eq!(
        (cause, direct),
        (b_cube, b_cube),
        "vanilla: the touch hit is attributed to the slime (mobAttack \
         source — :245): cause {cause}, direct {direct}, cube #{b_cube}"
    );
    // Health law: the baseline is the untouched 20.0 default (phase A
    // dealt zero — NO health sync before the first hit) and the FIRST
    // post-hit sync == 18.0 (20.0 − 2.0 — ATTACK_DAMAGE = actual size,
    // Slime.java:124). Later samples ride regen/extra hits (probe-
    // ewuiwgwj: a +0.8333 regen-adjacent bump and a second full 2.0 hit
    // shared the stamp batch) — only the FIRST post-hit sync is asserted.
    let first_idx = ev
        .iter()
        .position(|e| {
            matches!(&e.pkt, Cb::DamageEvent { id, source_type, .. }
                if *id == me && *source_type == mob_attack)
        })
        .expect("the await predicate just saw it");
    let health_syncs: Vec<(usize, f32)> = ev
        .iter()
        .enumerate()
        .filter_map(|(i, e)| match &e.pkt {
            Cb::EntityData { id, values } if *id == me => values
                .iter()
                .find(|(k, _)| *k == CUBE_IDX_HEALTH)
                .and_then(|(_, v)| match v {
                    MetaValue::Float(f) => Some((i, *f)),
                    _ => None,
                }),
            _ => None,
        })
        .collect();
    assert!(
        health_syncs.iter().all(|(i, _)| *i > first_idx),
        "vanilla: no health change before the first hit — the baseline is \
         the untouched 20.0 default:\n{}",
        fmt_events(&ev)
    );
    let post = health_syncs
        .iter()
        .find(|(i, _)| *i > first_idx)
        .map(|(_, f)| *f)
        .expect("the hit sync follows the DamageEvent");
    assert!(
        (post - 18.0).abs() < 1e-4,
        "vanilla: the size-2 touch deals EXACTLY 2.0 — first post-hit sync \
         18.0 = 20.0 baseline − 2.0 (ATTACK_DAMAGE = actual size, \
         Slime.java:124), got {post}:\n{}",
        fmt_events(&ev)
    );
    // Sound law: one SLIME_ATTACK per successful hit (:247-250); the
    // first carries volume 1.0, pitch open (0.8,1.2), source HOSTILE 5
    // (:248 + :282-285).
    let atk = sound_full(&ev, SN_SLIME_ATTACK);
    let n_hits = hits
        .iter()
        .filter(|(_, ty, _, _)| *ty == mob_attack)
        .count();
    assert!(
        !atk.is_empty() && atk.len() == n_hits,
        "vanilla: one SLIME_ATTACK per successful hit (:248): {} attacks \
         vs {n_hits} hits:\n{}",
        atk.len(),
        fmt_events(&ev)
    );
    let (t_atk, vol, pitch, src) = atk[0];
    assert!(
        t_atk >= t_hit && t_atk <= t_hit + 1,
        "vanilla: the attack sound lands with the hit ({t_atk} vs {t_hit})"
    );
    assert!(
        (vol - 1.0).abs() < 1e-6 && pitch > 0.8 && pitch < 1.2 && src == SRC_HOSTILE,
        "vanilla: SLIME_ATTACK is volume 1.0, pitch open (0.8,1.2) \
         (:248), source HOSTILE 5 (:282-285): v{vol} p{pitch} s{src}"
    );
    // The hurt-cooldown window (LivingEntity.java:1293-1307: equal-or-lower
    // damage rejected while damageCooldownTime > 10) is NOT asserted here:
    // probe-pi71rr4j showed ~1 full 2.0 hit PER TICK — the cited cooldown
    // did not visibly throttle equal-damage touch hits (UNEXPLAINED,
    // flagged for parent review). The law stays the cited hurtServer
    // contract (edge_phys family).
    // Persistence (BOUNDED to 4 ticks): the chase lands a second hit.
    // The bound is LETHALITY, not slack: probe-pi71rr4j showed ~1 full
    // 2.0 hit per tick (the player died at t151 — PlayerCombatKill
    // `death.attack.mob` naming CubB — inside the old +25 window; the
    // respawn chunk-unload then removed CubB (RemoveEntities [3],[4] +
    // player EntityEvent 60 POOF at t153) and the cleanup /damage
    // answered `argument.entity.notfound`). Observed ~1 hit/tick vs the
    // cited hurtServer cooldown (LivingEntity.java:1293-1307) is
    // UNEXPLAINED (flagged). The second hit lands 1-2 ticks after the
    // first (contact persists through knockback — the 10-hit death run);
    // cap 4 keeps the worst case <= ~5 hits (~10-12 HP left; saturation
    // regen observed ~0.1667 HP/tick).
    let ev2 = await_event(b, &c, mc, 4, "the second size-2 touch hit", |ev| {
        damage_events_of(ev, me)
            .iter()
            .filter(|(_, ty, ..)| *ty == mob_attack)
            .count()
            >= 2
    })
    .await;
    let total = damage_events_of(&ev2, me)
        .into_iter()
        .filter(|(_, ty, ..)| *ty == mob_attack)
        .count();
    assert!(
        total >= 2,
        "vanilla: the targeting slime keeps touching the stationary \
         player — >= 2 mob_attack hits within 4 ticks, got {total}:\n{}",
        fmt_events(&ev2)
    );
    // probe-eitgw7jf: `/damage @e[name=CubB,limit=1]` answered
    // `argument.entity.notfound` — CubB was GONE before the cleanup.
    // Liveness + event tail pin the removal (tick + packet list).
    {
        let st = c.st();
        let alive = st.entities.contains_key(&b_cube);
        let tail: Vec<String> = st.events[ma..]
            .iter()
            .rev()
            .filter(|e| {
                !matches!(
                    e.pkt,
                    Cb::SystemChat { .. }
                        | Cb::Other { .. }
                        | Cb::MoveEntity { .. }
                        | Cb::EntityMotion { .. }
                        | Cb::EntityPositionSync { .. }
                )
            })
            .take(120)
            .map(|e| format!("t{} {:?}", e.tick, e.pkt))
            .collect();
        assert!(
            alive,
            "SETUP: CubB #{b_cube} vanished before the cleanup kill — \
             newest events first:\n{}",
            tail.join("\n")
        );
    }
    console_kill(b, &c, "CubB").await;
    await_event(b, &c, mc, 30, "the phase-C cleanup removal", |ev| {
        removed_at(ev, b_cube).is_some()
    })
    .await;
    steps(b, 25).await; // the split children (size 1) are harmless (C2 CITED).

    // Phase D — the species contrast: a size-1 MAGMA deals 3.0 (1 + 2),
    // spawned ON the player (contact guaranteed). The phase-C hits + regen
    // drift made the baseline unknown — reset to full first (instant_health
    // amplifier 10 clamps to the 20.0 max).
    s.run(
        "effect give CubTouchOp minecraft:instant_health 1 10",
        "Applied effect Instant Health",
    )
    .await;
    let md = c.mark();
    let d = summon_cube(
        b,
        &c,
        "magma_cube",
        [8.5, 64.0, 8.5],
        1,
        "CustomName:\"CubD\"",
    )
    .await;
    let ev = await_event(b, &c, md, 60, "the magma touch hit", |ev| {
        damage_events_of(ev, me)
            .iter()
            .any(|(_, ty, _, _)| *ty == mob_attack)
    })
    .await;
    let hits = damage_events_of(&ev, me);
    let (_t_hit, _ty, cause, direct) = *hits
        .iter()
        .find(|(_, ty, _, _)| *ty == mob_attack)
        .expect("the await predicate just saw it");
    assert_eq!(
        (cause, direct),
        (d, d),
        "vanilla: the magma hit is attributed to the cube"
    );
    // Same extraction law as phase C: the FIRST post-hit sync == 17.0
    // (20.0 reset baseline − 3.0 — ATTACK_DAMAGE 1 + 2, MagmaCube.java:64/
    // :121-124).
    let first_idx = ev
        .iter()
        .position(|e| {
            matches!(&e.pkt, Cb::DamageEvent { id, source_type, .. }
                if *id == me && *source_type == mob_attack)
        })
        .expect("the await predicate just saw it");
    let health_syncs: Vec<(usize, f32)> = ev
        .iter()
        .enumerate()
        .filter_map(|(i, e)| match &e.pkt {
            Cb::EntityData { id, values } if *id == me => values
                .iter()
                .find(|(k, _)| *k == CUBE_IDX_HEALTH)
                .and_then(|(_, v)| match v {
                    MetaValue::Float(f) => Some((i, *f)),
                    _ => None,
                }),
            _ => None,
        })
        .collect();
    let post = health_syncs
        .iter()
        .find(|(i, _)| *i > first_idx)
        .map(|(_, f)| *f)
        .expect("the hit sync follows the DamageEvent");
    assert!(
        (post - 17.0).abs() < 1e-4,
        "vanilla: the size-1 magma touch deals EXACTLY 3.0 — first \
         post-hit sync 17.0 = 20.0 reset baseline − 3.0 (ATTACK_DAMAGE \
         1 + 2 — MagmaCube.java:64/:121-124), got {post}:\n{}",
        fmt_events(&ev)
    );
    let atk = sound_full(&ev, SN_SLIME_ATTACK);
    assert!(
        !atk.is_empty(),
        "vanilla: the magma touch ALSO plays entity.slime.attack (:248 — \
         the shared AbstractCubeMob sound):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// C7 — fall contrast + the magma fire/lava immunity pair
// ---------------------------------------------------------------------------

/// VANILLA: magma_cube IS in `data/minecraft/tags/entity_type/
/// fall_damage_immune.json` (18-entry tag; slime ABSENT) →
/// `calculateFallDamage` returns 0 (`LivingEntity.java:1962-1964`) → no
/// `causeFallDamage` hurt (:1914-1922). Slime: the normal
/// `floor((fd + 1e-6 − 3)·1·1)` (:1966-1973) — the BASE formula + the
/// bit-faithful port are the `edge_phys` contracts (CITED; C7 asserts the
/// membership delta only). Fire: magma `.fireImmune()`
/// (`EntityTypes.java:256` → `Entity.fireImmune():1691-1692`) +
/// `isInvulnerableToBase` IS_FIRE (:3292) + `isOnFire() = false`
/// (`MagmaCube.java:79-82`); the slime has NO fire flag
/// (`EntityTypes.java:311`) → lava burns it (band form — the burn rate is
/// the fire-damage contract, CITED not re-derived).
/// PATH: op observer; phase A: a size-2 slime + a size-2 magma summoned
/// at y = 69 (5 blocks over the grass y 64) with AI ON +
/// PersistenceRequired — gravity rides `travel()`, gated `isEffectiveAi`
/// (`LivingEntity.java:3317-3318` → :2619), so a NoAI cube HOVERS
/// (stock-observed probe-ju9qfw98: MoveEntity delta [0,0,0] at y 69) and
/// can never land; 60 bounded ticks (landing ~13 — the edge_phys window
/// CITED). Phase B: a 1×2 lava column capped with glass at x/z 11.5/3.5
/// (slime) and 13.5/3.5 (magma), AI-on cubes summoned into it, 30-tick
/// window.
/// EXPECT: phase A: the slime takes EXACTLY ONE `fall` DamageEvent and
/// ends at 4.0 − dmg (the ported fd); the magma takes ZERO `fall` events
/// and its health stays 4.0. Phase B: the magma shows ZERO DamageEvents
/// and health 4.0 flat; the slime control shows >= 1 DamageEvent (the
/// in-scenario proof the lava channel is live).
/// WHY: the fall damage is the `edge_phys` port of the cited formula (the
/// lava row is a guaranteed zero for the immune species — the tag is
/// exact; the slime row is a band because the burn rate belongs to the
/// fire contract).
/// DETECTS: the immune tag applied to the slime (no fall events), the
/// tag missing for magma (fall events on the magma), fire immunity
/// dropped (lava damage on the magma), a lava setup that never touches
/// the slime (the control row would show zero too — masked).
/// LIMITS: the fall-distance float sums ride the `edge_phys` port (the
/// 3.9/4/12 rows prove its exactness — CITED); the slime's exact burn
/// count is NOT asserted (fire-damage contract); the magma jump-out
/// (`MagmaCube.java:103-114` + the float goal) cannot escape the capped
/// column (the glass cap at y 66).
async fn sc_cubes_fall_and_lava_immunity_contrast(b: &Backend) {
    require_cubes_surface(b, "fall/lava contrast");
    let c = rig(b, "CubFallOp", [0.5, 64.0, 0.5]).await;

    // Phase A — the 5-block fall contrast (both size 2 → equal health 4.0).
    // AI ON: gravity is gated `isEffectiveAi` (LivingEntity.java:3317-3318
    // → :2619) — a NoAI cube hovers (probe-ju9qfw98) and never lands.
    let ma = c.mark();
    let s_fall = summon_cube(
        b,
        &c,
        "slime",
        [5.5, GROUND + 5.0, 3.5],
        2,
        "CustomName:\"CubFallS\"",
    )
    .await;
    let m_fall = summon_cube(
        b,
        &c,
        "magma_cube",
        [7.5, GROUND + 5.0, 3.5],
        2,
        "CustomName:\"CubFallM\"",
    )
    .await;
    steps(b, 60).await;
    b.quiet().await;
    let ev = c.events_since(ma);
    let (_, _, fd) = living_fall(GROUND + 5.0, GROUND, false);
    let dmg = living_fall_damage(fd);
    let s_falls = hit_ticks(&c, &ev, s_fall, "fall");
    assert_eq!(
        s_falls.len(),
        if dmg > 0 { 1 } else { 0 },
        "vanilla: the slime (NOT in fall_damage_immune) takes the ported \
         fall damage {dmg} (fd {fd}) — fall events {s_falls:?}:\n{}",
        fmt_events(&ev)
    );
    if dmg > 0 {
        let hp = healths(&ev, s_fall);
        assert_eq!(
            hp.last().map(|(_, h)| *h),
            Some(4.0 - dmg as f32),
            "vanilla: the size-2 slime ends the fall at 4.0 − {dmg} = {}:\n{}",
            4.0 - dmg as f32,
            fmt_events(&ev)
        );
    }
    let m_falls = hit_ticks(&c, &ev, m_fall, "fall");
    assert!(
        m_falls.is_empty(),
        "vanilla: magma_cube IS in fall_damage_immune.json -> \
         calculateFallDamage 0 (LivingEntity.java:1962-1964) — zero fall \
         events, got {m_falls:?}:\n{}",
        fmt_events(&ev)
    );
    let m_hp = healths(&ev, m_fall);
    assert!(
        m_hp.iter().all(|(_, h)| *h == 4.0),
        "vanilla: the magma's health stays 4.0 through the fall: {m_hp:?}"
    );

    // Phase B — the lava pair: the immune magma flat, the burning slime.
    // A 1×2 lava column capped with glass (the magma jump-out cannot escape).
    fill(b, &c, [11, 64, 3], [11, 65, 3], "lava").await;
    setblock(b, &c, [11, 66, 3], "glass").await;
    fill(b, &c, [13, 64, 3], [13, 65, 3], "lava").await;
    setblock(b, &c, [13, 66, 3], "glass").await;
    let mb = c.mark();
    let s_lava = summon_cube(
        b,
        &c,
        "slime",
        [11.5, 65.0, 3.5],
        2,
        "CustomName:\"CubLavaS\"",
    )
    .await;
    let m_lava = summon_cube(
        b,
        &c,
        "magma_cube",
        [13.5, 65.0, 3.5],
        2,
        "CustomName:\"CubLavaM\"",
    )
    .await;
    steps(b, 30).await;
    b.quiet().await;
    let ev = c.events_since(mb);
    let m_hits = damage_events_of(&ev, m_lava);
    assert!(
        m_hits.is_empty(),
        "vanilla: magma_cube is fireImmune (EntityTypes.java:256 -> \
         Entity.java:1691-1692; isInvulnerableToBase IS_FIRE :3292; \
         isOnFire() = false — MagmaCube.java:79-82) — zero DamageEvents \
         in lava, got {m_hits:?}:\n{}",
        fmt_events(&ev)
    );
    let m_hp = healths(&ev, m_lava);
    assert!(
        m_hp.iter().all(|(_, h)| *h == 4.0),
        "vanilla: the magma's health stays 4.0 in lava: {m_hp:?}"
    );
    let s_hits = damage_events_of(&ev, s_lava);
    assert!(
        !s_hits.is_empty(),
        "vanilla: the slime is NOT fire-immune (EntityTypes.java:311 — no \
         flag) — lava must burn it (the in-scenario positive proof the \
         lava channel is live):\n{}",
        fmt_events(&ev)
    );
    let _ = s_lava;
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// C6 — the landing-squish sound pair
// ---------------------------------------------------------------------------

/// VANILLA: the landing tick (`onGround ∧ ¬wasOnGround`,
/// `AbstractCubeMob.java:127-144`) is the squish-sound trigger. The SOUND
/// laws are EXCLUDED (v2 — divergence A): summoned cubes emit ZERO
/// squish packets (test-ni3y33sn: idle summons landed repeatedly under
/// GLOBAL capture with zero sound packets of any kind; the natural layer
/// nonetheless CORROBORATES the laws — test-5rael48m natural squish
/// volume 0.8 = 0.4·2, pitch (1.07,1.38) inside the ((r−r)·0.2+1)/0.8
/// open band (1.0,1.5), :143). C6 v2 therefore asserts the LANDING EDGE
/// itself — the on-ground transition (false→true) at the cube's own
/// packet-embedded id (Event.id is the PROTOCOL packet id — harness
/// trap) — which is the exact trigger condition of the excluded sound
/// law and attribution-proof (no natural contamination: the natural cube
/// layer sits at y~512, ~448 blocks up, and the ids are ours).
/// PATH: op observer; four AI-ON cubes summoned 5 blocks over the grass
/// (y 69 → y 64): slime size 1/2 + magma size 1/2, spaced 4 blocks;
/// 40-tick window (landing ~13 — the edge_phys window CITED). AI ON is
/// FORCED: gravity rides `travel()`, gated `isEffectiveAi`
/// (`LivingEntity.java:3317-3318` → :2619) — a NoAI cube hovers
/// (stock-observed probe-ju9qfw98) and never lands.
/// EXPECT: per row: >= 1 on-ground transition edge in the window.
/// WHY: the fall from GROUND+5 with AI-on gravity guarantees a landing
/// within the cited ~13-tick window; divergence B (targeted cubes never
/// re-JUMP) does not affect the initial fall-landing; re-landings after
/// re-jumps are legitimate extras (no per-edge count bound).
/// DETECTS: a cube that never lands (hovering — the NoAI regression), a
/// failed summon, a fall that stops short (dimension/physics regression).
/// LIMITS: the squish SOUND variant law (tiny vs big, volume 0.4·size,
/// pitch (1.0,1.5), source 5) is EXCLUDED — divergence A (summoned
/// cubes emit zero jump/squish packets under global capture; natural
/// corroboration cited above); per-landing uniqueness untestable (the
/// AI-on cube re-jumps and re-lands); absolute-tick bound dropped
/// (event ticks are ABSOLUTE game time — probe-tx157leq); the
/// fall-TIME law rides C7 (same mechanism, stock-passed); landing
/// particles (:131-141) presentation-level (excluded); the slime rows'
/// fall damage is the C7 contract (not re-asserted).
fn landing_ticks(ev: &[Event], entity: i32) -> Vec<u64> {
    let mut out = Vec::new();
    let mut prev: Option<bool> = None;
    for e in ev.iter() {
        if let Cb::MoveEntity {
            id: eid, on_ground, ..
        } = &e.pkt
        {
            if *eid == entity {
                if prev == Some(false) && *on_ground {
                    out.push(e.tick);
                }
                prev = Some(*on_ground);
            }
        }
    }
    out
}

async fn sc_cubes_landing_squish_sound_variants(b: &Backend) {
    require_cubes_surface(b, "squish sounds");
    let c = rig(b, "CubSquishOp", [0.5, 64.0, 0.5]).await;
    let rows: &[(&str, i32)] = &[
        ("slime", 1),
        ("slime", 2),
        ("magma_cube", 1),
        ("magma_cube", 2),
    ];
    let m = c.mark();
    let mut ids = Vec::new();
    for (i, &(kind, size)) in rows.iter().enumerate() {
        // AI ON: gravity is gated `isEffectiveAi` (LivingEntity.java:3317-
        // 3318 → :2619) — a NoAI cube hovers (probe-ju9qfw98) and never
        // lands, so the landing edge never fires.
        let id = summon_cube(
            b,
            &c,
            kind,
            [3.5 + 4.0 * i as f64, GROUND + 5.0, 3.5],
            size,
            &format!("CustomName:\"CubSq{i}\""),
        )
        .await;
        ids.push(id);
    }
    steps(b, 40).await;
    b.quiet().await;
    let ev = c.events_since(m);
    for (&(kind, size), &id) in rows.iter().zip(ids.iter()) {
        let landings = landing_ticks(&ev, id);
        assert!(
            !landings.is_empty(),
            "vanilla: {kind} size {size} must LAND within the 40-tick window \
              (fall from GROUND+5; the squish trigger condition \
              :127-144) — landings {landings:?}:\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

dual! {
    cubes_touch_damage_species_contrast / stock_cubes_touch_damage_species_contrast => sc_cubes_touch_damage_species_contrast();
    cubes_fall_and_lava_immunity_contrast / stock_cubes_fall_and_lava_immunity_contrast => sc_cubes_fall_and_lava_immunity_contrast();
    cubes_landing_squish_sound_variants / stock_cubes_landing_squish_sound_variants => sc_cubes_landing_squish_sound_variants();
}
