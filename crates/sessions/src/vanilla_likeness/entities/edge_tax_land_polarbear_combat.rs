//! `edge_tax_land_polarbear` COMBAT rows — the POLAR BEAR slice of the trio
//! (uniform setup mask ENT-edge_polarbear_panda_parrot-01). Status: AWAITING
//! VALIDATION. PB1 attack cadence + standing telegraph + warning cooldown,
//! PB2 baby no-retaliation vs adult control, PB3 baby-gated player targeting,
//! PB5a/PB5b the persistent-anger band (disjunctive form per the coordinator
//! ruling — the anger end time is NOT synched, behavior-only).
//!
//! The full wire-index inventory (RE-DERIVED chain), the mask class and the
//! shared constants live in `edge_tax_land_polarbear_support`.
//!
//! Difficulty: every combat row sets the NORMAL difficulty precondition
//! FIRST (cubes-slice EASY trap — the reference defaults to EASY where
//! `Player.java:693-697` scales damage; NORMAL passes the bear's 6.0 through
//! and `ServerPlayer.tickRegeneration` (`ServerPlayer.java:844-863`) only
//! heals on PEACEFUL, so the health deltas are exact).

use super::edge_mobcombat_support::damage_type_id;
use super::edge_spawn_support::summon;
use super::edge_tax_land_polarbear_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};

const OP_PB: &str = "TaxLaPbOp";

/// DamageEvents on the player from bear `bid` (mob_attack source, attributed
/// by cause == direct == bid — `Mob.doHurtTarget` + the verified
/// `zombie_melee_hits` attribution pattern).
fn bear_hits(
    ev: &[crate::vanilla_likeness::harness::Event],
    player_id: i32,
    ty: i32,
    bid: i32,
) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                ..
            } if *id == player_id && *source_type == ty && *cause == bid && *direct == bid => {
                Some(e.tick)
            }
            _ => None,
        })
        .collect()
}

/// The observing player's own entity id (the DamageEvent victim for player
/// damage — the warden-suite pattern).
fn player_id(c: &crate::vanilla_likeness::harness::Client) -> i32 {
    { c.st().entity }
}

/// The player's health timeline (tick, health) + DamageEvent rows (tick,
/// id, source_type, cause, direct) — the debug dump for the PB1 damage
/// asserts (probe P-E red form: the second hit read 14 → 11.333332).
fn damage_timeline(ev: &[crate::vanilla_likeness::harness::Event], pid: i32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in ev {
        match &e.pkt {
            Cb::Health { health, food, .. } => {
                out.push(format!("t{} Health {health} food {food}", e.tick))
            }
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                ..
            } => out.push(format!(
                "t{} DamageEvent victim {id} ty {source_type} cause {cause} direct {direct}",
                e.tick
            )),
            _ => {}
        }
    }
    let _ = pid;
    out
}

// ---------------------------------------------------------------------------
// PB1 — cadence + telegraph
// ---------------------------------------------------------------------------

/// VANILLA: the polar bear's melee law and its standing telegraph.
///   `PolarBearMeleeAttackGoal(mob, 1.25, true)` (`PolarBear.java:259-262`);
///   `MeleeAttackGoal.requiresUpdateEveryTick() = true`
///   (`MeleeAttackGoal.java:100-103`) → `resetAttackCooldown =
///   adjustedTickDelay(20)` returns ticks UNSCALED (`Goal.java:48-54`) →
///   EXACTLY 20 ticks between attacks while in range. Full hit every time:
///   `damageCooldownTime = 20` on the full hit (`LivingEntity.java:1301-1307`)
///   decrements per tick (`:472-473`, mobs only) → 0 ≤ 10 at the next
///   20-tick attack → the `> 10` gate (`:1293-1300`) never engages.
///   Damage 6.0 (ATTACK_DAMAGE — `PolarBear.java:111`); NORMAL difficulty
///   passes it through (`Player.java:689-697` scales only PEACEFUL/EASY/HARD)
///   and no natural regen runs on NORMAL (`ServerPlayer.java:845-846`).
///   The TELEGRAPH (`PolarBear.java:264-285`): when `canPerformAttack`
///   (ready ∧ melee range ∧ LOS — `MeleeAttackGoal.java:154-156`; reach
///   sqrt(2.04)−0.6 ≈ 0.828 AABB expansion — `Mob.java:117,1459-1475`) is
///   FALSE but `distSqr < (targetWidth+3)² = 3.6² = 12.96` → if
///   `getTicksUntilNextAttack() <= 10` → `setStanding(true)` +
///   `playWarningSound` (`:276-279`); the warning cooldown is EXACTLY 40
///   ticks (`warningSoundTicks = 40` `:177-183`, per-tick decrement
///   `:207-209`); `setStanding(false)` on attack (`:269`) and on the
///   ready-reset (`:271-274`). STANDING = index **18** BOOLEAN
///   (`PolarBear.java:65` — RE-DERIVED chain: Entity 0-7 + LivingEntity
///   8-14 + Mob 15 + AgeableMob 16-17 + the one PolarBear define;
///   `Animal`/`PathfinderMob` define none). The sound is `makeSound` →
///   volume 1.0 (`LivingEntity.java:2453-2455`) + voice pitch
///   (rand−rand)·0.2+1.0 ∈ (0.8, 1.2) OPEN (`:2457-2459`); stock sounds
///   arrive as POSITION-BASED `Cb::Sound` with no entity id
///   (`ServerLevel.java:1117-1128` — probe P-E D10), so attribution is the
///   SCENE-ISOLATED window match (one bear in the scene).
/// PATH: op player, difficulty normal, natural_health_regeneration gamerule
/// OFF (the FoodData.java:50 saturation regen is the damage-law confounder);
/// settle 2 ticks after each command; provoke via one ATTACK packet
///   (HurtByTarget path — `PolarBearHurtByTargetGoal` adult:
///   `PolarBear.java:294-318`); 2 adjacent hits (cadence band); teleport the
///   player to 2.5 blocks (out of the ~1.83 melee intersection, inside
///   3.6²) → telegraph leg; teleport back adjacent → the 3rd hit releases
///   standing. Health deltas are the 6.0 law (Cb::Health).
/// EXPECT: hits ≥ 2 with gaps ∈ [16, 24] (20t law + jitter band), each
///   health delta EXACTLY 6.0 (20 → 14 → 8); in the telegraph window ≥ 1
///   idx-18 true row + ≥ 1 warning (1.0, pitch (0.8, 1.2)) with ≥ 40 ticks
///   between consecutive warnings and ZERO player DamageEvents (out of
///   melee range); after returning: the 3rd hit (health 2.0) and an idx-18
///   false row.
/// WHY: every quantity is deterministic except the chase latency (banded)
///   and the pitch RNG (ranged); the warning cooldown and cadence are exact
///   constants.
/// DETECTS: wrong STANDING index (the memo's chain error forms), the cadence
///   doubled/halved, the telegraph gate off (≤ 10 vs < 10), the warning
///   cooldown missing (stacked warnings), damage scaling on NORMAL, standing
///   never released on attack.
/// LIMITS: the client-side stand animation/dimension scaling
///   (`PolarBear.java:194-229` — no server packet) is excluded; the
///   0.828 reach boundary itself is edge_phys/melee-suite territory (the
///   2.5-block placement sits well inside the telegraph band on both sides).
async fn sc_polarbear_attack_cadence_and_standing_telegraph(b: &Backend) {
    require_pbp_surface(b, "polar bear attack cadence");
    b.freeze().await;
    let a = op_player(b, OP_PB, [8.5, 64.0, 8.5]).await;
    // The stock difficulty reply (chat.type.admin) arrives ASYNC — settle so
    // it cannot race into the next command's reply window (probe P-E red
    // form: summon saw the difficulty reply as its first text).
    set_difficulty(b, &a, "normal", 2).await;
    steps(b, 2).await;
    // Player regen is the damage-law confounder: FoodData.java:50 heals
    // saturation/6 per 10 ticks once hurt at food ≥ 20 (probe P-E red form:
    // 20 → 14.833333 = the 6.0 hit PLUS a 5/6 saturation heal). The gamerule
    // off isolates the bear's 6.0 law — regen itself is the food-slice's
    // contract, not this slice's.
    gamerule(b, &a, "natural_health_regeneration", "false").await;
    steps(b, 2).await;
    let pid = player_id(&a);
    let ty = damage_type_id(&a, "minecraft:mob_attack");
    let m0 = a.mark();
    let s = summon(b, &a, "polar_bear", [10.0, 64.0, 8.5], "{}").await;
    // Provoke: one player attack → HurtByTargetGoal targets the player.
    // The settle tick matches the passing punch pattern (edge_ai_animals.rs:58-61:
    // summon → b.tick(2) → out::attack) — probe P-E red form: a same-tick
    // punch left the bear with NO target (it never moved in 80 ticks).
    b.tick(2).await;
    a.send(out::attack(s.id));
    b.quiet().await;
    let h0 = last_player_health(&a);
    assert!(
        (h0 - 20.0).abs() < 1e-6,
        "vanilla: the player starts at 20.0 health, got {h0}"
    );
    // Hit 1 (bounded chase window).
    let m1 = a.mark();
    let ev1 = await_event(
        b,
        &a,
        m1,
        80,
        "the bear's first mob_attack DamageEvent on the player",
        |ev| !bear_hits(ev, pid, ty, s.id).is_empty(),
    )
    .await;
    let hits1 = bear_hits(&ev1, pid, ty, s.id);
    assert!(
        !hits1.is_empty(),
        "vanilla: the provoked adult bear must attack:\n{}",
        fmt_events(&ev1)
    );
    let h1 = last_player_health(&a);
    assert!(
        (h0 - h1 - 6.0).abs() < 1e-6,
        "vanilla: NORMAL difficulty + ATTACK_DAMAGE 6.0 (PolarBear.java:111) — \
         the first hit must take health 20.0 → 14.0 EXACTLY (no scaling, no \
         armor; player regen OFF via the natural_health_regeneration gamerule \
         — FoodData.java:50), got {h0} → {h1}. Timeline: {:?}",
        damage_timeline(&a.events_since(m1), pid)
    );
    // Hit 2: the 20t cadence band.
    let m2 = a.mark();
    let ev2 = await_event(
        b,
        &a,
        m2,
        60,
        "the bear's second attack (20t cadence)",
        |ev| !bear_hits(ev, pid, ty, s.id).is_empty(),
    )
    .await;
    let hits2 = bear_hits(&ev2, pid, ty, s.id);
    assert!(
        !hits2.is_empty(),
        "vanilla: the cadence law (20t — MeleeAttackGoal.java:146-148 \
        via Goal.java:48-54) must produce a second attack:\n{}",
        fmt_events(&ev2)
    );
    let gap = hits2[0] - hits1[0];
    assert!(
        (16..=24).contains(&gap),
        "vanilla: the attack gap must sit in the 20t cadence band [16, 24] \
         (exact 20 — resetAttackCooldown = adjustedTickDelay(20) unscaled; \
         the band covers chase/LOS jitter + packet ordering), got {gap} \
         ({} → {}):\n{}",
        hits1[0],
        hits2[0],
        fmt_events(&ev2)
    );
    let h2 = last_player_health(&a);
    assert!(
        (h1 - h2 - 6.0).abs() < 1e-6,
        "vanilla: the second hit is a FULL 6.0 \
        (damageCooldownTime 20 → 0 ≤ 10 at the next attack — LivingEntity.java:1293-1307,472-473), \
        got {h1} → {h2}. Timeline: {:?}",
        damage_timeline(&a.events_since(m1), pid)
    );
    // Telegraph leg: teleport to 2.5 blocks (out of melee, inside 3.6²).
    teleport_player(b, OP_PB, [10.0, 64.0, 11.0]).await;
    let m3 = a.mark();
    let ev3 = await_event(
        b,
        &a,
        m3,
        60,
        "the standing telegraph (idx 18 true)",
        |ev| bool_rows(ev, s.id, PB_STANDING).iter().any(|(_, v)| *v),
    )
    .await;
    assert!(
        bool_rows(&ev3, s.id, PB_STANDING).iter().any(|(_, v)| *v),
        "vanilla: at 2.5 blocks (distSqr 6.25 < 12.96, canPerformAttack false) the \
         bear must raise STANDING(18) while ticksUntilNextAttack ≤ 10 \
         (PolarBear.java:270-279):\n{}",
        fmt_events(&ev3)
    );
    assert!(
        bear_hits(&ev3, pid, ty, s.id).is_empty(),
        "vanilla: out of melee range the bear must NOT attack (canPerformAttack \
         false — MeleeAttackGoal.java:154-156):\n{}",
        fmt_events(&ev3)
    );
    let warns = scene_sounds(&ev3, "entity.polar_bear.warning");
    assert!(
        !warns.is_empty(),
        "vanilla: the telegraph plays POLAR_BEAR_WARNING (PolarBear.java:278,177-183):\n{}",
        fmt_events(&ev3)
    );
    for (i, w) in warns.iter().enumerate() {
        assert!(
            (w.1 - 1.0).abs() < 1e-6 && w.2 > 0.8 && w.2 < 1.2,
            "vanilla: warning = makeSound → 1.0 volume + voice pitch (0.8, 1.2) OPEN \
             (LivingEntity.java:2453-2459), got {}/{}",
            w.1,
            w.2
        );
        if i > 0 {
            assert!(
                w.0 - warns[i - 1].0 >= PB_WARNING_COOLDOWN,
                "vanilla: warnings are ≥ 40 ticks apart (warningSoundTicks = 40 — \
                 PolarBear.java:177-183,207-209), got {} then {}",
                warns[i - 1].0,
                w.0
            );
        }
    }
    // Return adjacent: the 3rd hit releases standing.
    teleport_player(b, OP_PB, [9.25, 64.0, 8.5]).await;
    let m4 = a.mark();
    let ev4 = await_event(
        b,
        &a,
        m4,
        60,
        "the third attack back in melee range",
        |ev| !bear_hits(ev, pid, ty, s.id).is_empty(),
    )
    .await;
    let hits4 = bear_hits(&ev4, pid, ty, s.id);
    assert!(
        !hits4.is_empty(),
        "vanilla: back in melee range the bear attacks again:\n{}",
        fmt_events(&ev4)
    );
    let h4 = last_player_health(&a);
    assert!(
        (h2 - h4 - 6.0).abs() < 1e-6,
        "vanilla: the third hit is a FULL 6.0 (8.0 → 2.0), got {h2} → {h4}"
    );
    let rel = bool_rows(&ev4, s.id, PB_STANDING).iter().any(|(_, v)| !*v);
    assert!(
        rel,
        "vanilla: the attack path calls setStanding(false) (PolarBear.java:269) — \
         an idx-18 false row must pair with the hit:\n{}",
        fmt_events(&ev4)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// PB2 — baby no-retaliation + adult control
// ---------------------------------------------------------------------------

/// VANILLA: a BABY polar bear never retaliates; an adult does.
///   `PolarBearHurtByTargetGoal.start` (`PolarBear.java:301-309`):
///   `super.start()` sets the target, then — baby → `alertOthers()` +
///   `stop()`; `TargetGoal.stop` CLEARS the target (`TargetGoal.java:90-93`
///   → `setTarget(null)`) → the baby's melee goal can never fire (its
///   `canUse` needs a target — `MeleeAttackGoal.java:44-55`). `alertOther`
///   filters to ADULTS only (`:311-317`) — the alert does not reach babies.
///   The adult path: `HurtByTargetGoal.start` (`HurtByTargetGoal.java:68-79`)
///   keeps the target → melee → `doHurtTarget` → mob_attack DamageEvent.
///   Probe legs on the same summon: `NoAI:1b` pairs MOB_FLAGS(15) byte 1
///   (`Mob.java:103,1423-1425`); `Age:-24000` pairs BABY(16) true
///   (`AgeableMob.java:30,104`).
/// PATH: op player, difficulty normal; probe pair `{Age:-24000,NoAI:1b}`
///   away from the player; live baby `{Age:-24000}` adjacent; live adult
///   `{}` at 3.0 blocks; ATTACK the baby → 25-tick window → baby-attributed
///   negatives; then ATTACK the adult → bounded control wait.
/// EXPECT: the probe pair bundles idx 15 = Byte(1) AND idx 16 = true; ZERO
///   DamageEvents on the player attributed to the baby, ZERO warning sounds
///   from the baby, ZERO idx-18 rows for the baby in the window; the adult
///   control lands ≥ 1 player DamageEvent (cause == adult) within 60 ticks.
/// WHY: the baby's target-clear is structural (stop() after alertOthers);
///   the adult's retaliation is the HurtByTarget path.
/// DETECTS: a baby that retaliates (the stop()-clear missing), the alert
///   reaching babies, the wrong NoAI/baby indices, a passive adult control.
/// LIMITS: the adult control may ALSO be alert-driven (baby → adult alert —
///   the same retaliation law either way); the knockback repositioning is
///   not asserted; the alert-others search radius law is HurtByTarget
///   suite-adjacent (not re-derived here).
async fn sc_polarbear_baby_no_retaliation_adult_control(b: &Backend) {
    require_pbp_surface(b, "polar bear baby no-retaliation");
    b.freeze().await;
    let a = op_player(b, OP_PB, [8.5, 64.0, 8.5]).await;
    // The stock difficulty reply (chat.type.admin) arrives ASYNC — settle so
    // it cannot race into the next command's reply window (probe P-E red
    // form: summon saw the difficulty reply as its first text).
    set_difficulty(b, &a, "normal", 2).await;
    steps(b, 2).await;
    // Player regen is the damage-law confounder: FoodData.java:50 heals
    // saturation/6 per 10 ticks once hurt at food ≥ 20 (probe P-E red form:
    // 20 → 14.833333 = the 6.0 hit PLUS a 5/6 saturation heal). The gamerule
    // off isolates the bear's 6.0 law — regen itself is the food-slice's
    // contract, not this slice's.
    gamerule(b, &a, "natural_health_regeneration", "false").await;
    steps(b, 2).await;
    let pid = player_id(&a);
    let ty = damage_type_id(&a, "minecraft:mob_attack");
    // Probe pair: NoAI + baby indices (far corner, never provoked).
    let mp = a.mark();
    let probe = summon(
        b,
        &a,
        "polar_bear",
        [13.5, 64.0, 11.5],
        "{Age:-24000,NoAI:1b}",
    )
    .await;
    let evp = await_event(b, &a, mp, 5, "the probe pair's NoAI + baby rows", |ev| {
        byte_rows(ev, probe.id, MOB_FLAGS).len() > 0 && bool_rows(ev, probe.id, AGE_BABY).len() > 0
    })
    .await;
    assert_eq!(
        last_byte(&evp, probe.id, MOB_FLAGS),
        Some(1),
        "vanilla: NoAI:1b pairs MOB_FLAGS(15) = Byte(1) (Mob.java:103,1423-1425 — \
         the trio chain carries the Mob leg: PolarBear → Animal → AgeableMob → \
         PathfinderMob → Mob), got {:?}:\n{}",
        last_byte(&evp, probe.id, MOB_FLAGS),
        fmt_events(&evp)
    );
    assert_eq!(
        last_bool(&evp, probe.id, AGE_BABY),
        Some(true),
        "vanilla: Age:-24000 pairs BABY(16) = BOOL true (AgeableMob.java:30,104 — \
         probe P-A: boolean accessors pair MetaValue::Bool), got {:?}:\n{}",
        last_bool(&evp, probe.id, AGE_BABY),
        fmt_events(&evp)
    );
    // Live baby adjacent + adult control at 3.0.
    let mb = a.mark();
    let baby = summon(b, &a, "polar_bear", [9.5, 64.0, 8.5], "{Age:-24000}").await;
    let adult = summon(b, &a, "polar_bear", [9.5, 64.0, 11.5], "{}").await;
    b.tick(2).await;
    a.send(out::attack(baby.id));
    b.quiet().await;
    steps(b, 25).await;
    let babywin = a.events_since(mb);
    assert!(
        bear_hits(&babywin, pid, ty, baby.id).is_empty(),
        "vanilla: a BABY polar bear never retaliates — its HurtByTarget goal \
         clears the target after alertOthers (PolarBear.java:301-309 + \
         TargetGoal.java:90-93), so NO DamageEvent may be attributed to it:\n{}",
        fmt_events(&babywin)
    );
    assert!(
        scene_sounds(&babywin, "entity.polar_bear.warning").is_empty(),
        "vanilla: the baby never targets → the melee telegraph (PolarBear.java:276-279) \
         cannot fire:\n{}",
        fmt_events(&babywin)
    );
    assert!(
        bool_rows(&babywin, baby.id, PB_STANDING).is_empty(),
        "vanilla: no standing rows for the baby (the telegraph needs a target):\n{}",
        fmt_events(&babywin)
    );
    // Adult control: retaliate within the bounded window.
    a.send(out::attack(adult.id));
    b.quiet().await;
    let mc = a.mark();
    let evc = await_event(b, &a, mc, 60, "the adult's retaliation DamageEvent", |ev| {
        !bear_hits(ev, pid, ty, adult.id).is_empty()
    })
    .await;
    assert!(
        !bear_hits(&evc, pid, ty, adult.id).is_empty(),
        "vanilla: the ADULT control must retaliate (HurtByTargetGoal.start keeps \
         the target — HurtByTargetGoal.java:68-79):\n{}",
        fmt_events(&evc)
    );
    let h = last_player_health(&a);
    assert!(
        h >= 2.0,
        "vanilla: the player survives the bounded window at {h}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// PB3 — baby-gated player targeting
// ---------------------------------------------------------------------------

/// VANILLA: an adult polar bear does NOT target a player on its own — only
///   when a BABY is nearby. `PolarBearAttackPlayersGoal` (targetSelector
///   goal 2 — `PolarBear.java:102,320-353`): `canUse` FALSE for babies
///   (`:328-331`) and for adults UNLESS `super.canUse()` (a player within
///   the goal's 20-block range — `:324`) AND some PolarBear in
///   `bbox.inflate(8, 4, 8)` is a baby (`:332-342`). Without it: the
///   nearest-player goal (`:103`, range 10, `isAngryAt` selector) needs
///   persistent anger (absent — never provoked) and the hurt-by goal needs
///   a hit (absent). With a baby in range: target set → melee chase →
///   mob_attack DamageEvent (6.0, NORMAL).
/// PATH: op player, difficulty normal; adult adjacent, NO baby → 60-tick
///   negative window (positive evidence: AddEntity + position rows + health
///   unchanged); then summon a NoAI baby `{Age:-24000,NoAI:1b}` 2.0 blocks
///   from the adult (inside inflate(8,4,8); NoAI so the baby itself never
///   acts) → bounded wait for the first attack.
/// EXPECT: zero player DamageEvents in the alone window; ≥ 1 attributed
///   DamageEvent + health 20.0 → 14.0 after the baby arrives.
/// WHY: the gating is structural; the chase latency is the only RNG
///   (banded).
/// DETECTS: the bear targeting a player with no baby (the gate inverted or
///   missing), the baby-not-counting leg, the wrong damage surface.
/// LIMITS: the follow-distance ×0.5 override (`PolarBear.java:349-352`) is
///   not re-asserted; the NoAI baby stands in for the gate trigger only.
async fn sc_polarbear_baby_gated_player_targeting(b: &Backend) {
    require_pbp_surface(b, "polar bear baby-gated targeting");
    b.freeze().await;
    let a = op_player(b, OP_PB, [8.5, 64.0, 8.5]).await;
    // The stock difficulty reply (chat.type.admin) arrives ASYNC — settle so
    // it cannot race into the next command's reply window (probe P-E red
    // form: summon saw the difficulty reply as its first text).
    set_difficulty(b, &a, "normal", 2).await;
    steps(b, 2).await;
    // Player regen is the damage-law confounder: FoodData.java:50 heals
    // saturation/6 per 10 ticks once hurt at food ≥ 20 (probe P-E red form:
    // 20 → 14.833333 = the 6.0 hit PLUS a 5/6 saturation heal). The gamerule
    // off isolates the bear's 6.0 law — regen itself is the food-slice's
    // contract, not this slice's.
    gamerule(b, &a, "natural_health_regeneration", "false").await;
    steps(b, 2).await;
    let pid = player_id(&a);
    let ty = damage_type_id(&a, "minecraft:mob_attack");
    let m = a.mark();
    let bear = summon(b, &a, "polar_bear", [10.0, 64.0, 8.5], "{}").await;
    steps(b, 60).await;
    let alone = a.events_since(m);
    assert!(
        bear_hits(&alone, pid, ty, bear.id).is_empty(),
        "vanilla: an unprovoked adult bear with NO baby nearby must not target \
         the player (PolarBearAttackPlayersGoal needs a baby in inflate(8,4,8) \
         — PolarBear.java:328-347; the anger goal needs isAngryAt — :103):\n{}",
        fmt_events(&alone)
    );
    assert!(
        (last_player_health(&a) - 20.0).abs() < 1e-6,
        "vanilla: the player's health must be untouched in the alone window"
    );
    // The baby trigger.
    let mb = a.mark();
    let _baby = summon(
        b,
        &a,
        "polar_bear",
        [10.0, 64.0, 10.5],
        "{Age:-24000,NoAI:1b}",
    )
    .await;
    let ev = await_event(
        b,
        &a,
        mb,
        100,
        "the first attack after the baby arrives",
        |ev| !bear_hits(ev, pid, ty, bear.id).is_empty(),
    )
    .await;
    assert!(
        !bear_hits(&ev, pid, ty, bear.id).is_empty(),
        "vanilla: with a baby within inflate(8,4,8) the adult MUST target and \
         attack the player (PolarBear.java:332-347):\n{}",
        fmt_events(&ev)
    );
    let h = last_player_health(&a);
    assert!(
        (20.0 - h - 6.0).abs() < 1e-6,
        "vanilla: the first gated attack is a full 6.0 (20.0 → 14.0), got {h}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// PB5a — persistent anger: re-aggro INSIDE the band
// ---------------------------------------------------------------------------

/// VANILLA: the persistent-anger band, POSITIVE leg (disjunctive form per
///   the coordinator ruling — the anger end time is NOT synched; behavior
///   only). `PolarBear.startPersistentAngerTimer` (`PolarBear.java:132-135`)
///   sets the end to `gameTime + PERSISTENT_ANGER_TIME.sample()` where
///   `PERSISTENT_ANGER_TIME = TimeUtil.rangeOfSeconds(20, 39)`
///   (`PolarBear.java:70`) = `UniformInt.of(400, 780)` INCLUSIVE
///   (`TimeUtil.java:16-18`). `updatePersistentAnger` (`PolarBear.java:211-213`
///   → `NeutralMob.java:63-104`) re-samples EVERY tick while a target is
///   present (stayAngryIfTargetPresent = true). The player leaving the
///   FOLLOW_RANGE (20 — `Mob.java` FOLLOW_RANGE 20, `PolarBear.java:111`)
///   stops+clears the hurt-by target (`TargetGoal.java:58-60,90-93`) → the
///   LAST sample freezes the end ∈ [T_clear+400, T_clear+780]. Returning
///   inside the 10-block `isAngryAt` goal range (`PolarBear.java:103`)
///   re-targets while the anger is live.
/// PATH: op player, difficulty normal; provoke (ATTACK) → 3 ticks (target
///   set + first sample) → teleport 40 blocks → 297 ticks (total +300 <
///   +400 — INSIDE the band for ANY sample) → teleport back adjacent →
///   bounded wait for the re-aggro attack.
/// EXPECT: ≥ 1 player DamageEvent attributed to the bear after the return
///   (re-aggro), health delta 6.0.
/// WHY: +300 < +400 ≤ end for every possible sample — the re-aggro is
///   guaranteed while the chase latency stays bounded.
/// DETECTS: anger expiring immediately (no persistent anger), the re-target
///   goal missing the isAngryAt leg, the band's lower bound violated by the
///   implementation (anger shorter than 400).
/// LIMITS: the band's EXACT sample is RNG (disjunctive form only — no exact
///   law asserted, per the ruling); the wander between leave and return is
///   absorbed by the 10-block goal range around the summon area.
async fn sc_polarbear_anger_reaggro_within_band(b: &Backend) {
    require_pbp_surface(b, "polar bear anger re-aggro (band positive leg)");
    b.freeze().await;
    let a = op_player(b, OP_PB, [8.5, 64.0, 8.5]).await;
    // The stock difficulty reply (chat.type.admin) arrives ASYNC — settle so
    // it cannot race into the next command's reply window (probe P-E red
    // form: summon saw the difficulty reply as its first text).
    set_difficulty(b, &a, "normal", 2).await;
    steps(b, 2).await;
    // Player regen is the damage-law confounder: FoodData.java:50 heals
    // saturation/6 per 10 ticks once hurt at food ≥ 20 (probe P-E red form:
    // 20 → 14.833333 = the 6.0 hit PLUS a 5/6 saturation heal). The gamerule
    // off isolates the bear's 6.0 law — regen itself is the food-slice's
    // contract, not this slice's.
    gamerule(b, &a, "natural_health_regeneration", "false").await;
    steps(b, 2).await;
    let pid = player_id(&a);
    let ty = damage_type_id(&a, "minecraft:mob_attack");
    let m = a.mark();
    let bear = summon(b, &a, "polar_bear", [10.0, 64.0, 8.5], "{}").await;
    b.tick(2).await;
    a.send(out::attack(bear.id));
    b.quiet().await;
    steps(b, 3).await; // the hurt-by goal sets the target; the first anger samples.
    // Leave beyond the follow range (20) → the hurt-by goal stops + clears.
    teleport_player(b, OP_PB, [48.5, 64.0, 8.5]).await;
    steps(b, 297).await; // total +300 — inside the band for ANY sample.
    // Return adjacent → the isAngryAt goal re-targets.
    teleport_player(b, OP_PB, [10.5, 64.0, 9.0]).await;
    let mr = a.mark();
    let ev = await_event(
        b,
        &a,
        mr,
        120,
        "the re-aggro attack inside the anger band",
        |ev| !bear_hits(ev, pid, ty, bear.id).is_empty(),
    )
    .await;
    assert!(
        !bear_hits(&ev, pid, ty, bear.id).is_empty(),
        "vanilla: at +300 the anger (sampled ∈ [400, 780] — PolarBear.java:70,133-135 \
         + TimeUtil.java:16-18) is GUARANTEED live → the isAngryAt goal (PolarBear.java:103) \
         must re-target and attack:\n{}",
        fmt_events(&ev)
    );
    let h = last_player_health(&a);
    assert!(
        (20.0 - h - 6.0).abs() < 1e-6,
        "vanilla: the re-aggro hit is a full 6.0, got {h}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// PB5b — persistent anger: EXPIRED after the band (negative leg)
// ---------------------------------------------------------------------------

/// VANILLA: the persistent-anger band, NEGATIVE leg (the disjunctive pair
///   with PB5a). After the last anger sample the end ≤ T_sample+780
///   (`TimeUtil.rangeOfSeconds(20,39)` = `UniformInt.of(400,780)` —
///   `PolarBear.java:70`; `TimeUtil.java:16-18`); returning at +900 (>
///   +785 for any clear by +5) finds `isAngryAt` FALSE
///   (`NeutralMob.java:115-132` — endTime passed) and `universal_anger`
///   FALSE (`GameRules.java:82`) → NO re-target: the hurt-by timestamp is
///   consumed (`HurtByTargetGoal.java:38-44`), the baby gate has no baby
///   (`PolarBear.java:328-347`), and the anger goal's selector fails.
/// PATH: op player, difficulty normal; provoke (the player's ATTACK lands a
///   DamageEvent on the bear — the trigger PROOF); 3 ticks; teleport 40
///   blocks; 897 ticks; teleport back adjacent; 100-tick window.
/// EXPECT: ZERO player DamageEvents attributed to the bear in the return
///   window (while the scene is provably live — the bear was provoked and
///   is tracked, and PB5a's positive leg proves the capture works).
/// WHY: +900 exceeds the 780 upper bound + the ≤ 5-tick clear margin; the
///   negative is structural once expired.
/// DETECTS: anger living past the band (the sample not applied / the end
///   time ignored), the expired-anger goal still re-targeting, universal
///   anger leaking on.
/// LIMITS: medium confidence recorded per the ruling (the exact law is not
///   asserted — only the disjunctive bracket with PB5a); the bear's wander
///   is absorbed by the adjacent return placement.
async fn sc_polarbear_anger_expires_after_band(b: &Backend) {
    require_pbp_surface(b, "polar bear anger expiry (band negative leg)");
    b.freeze().await;
    let a = op_player(b, OP_PB, [8.5, 64.0, 8.5]).await;
    // The stock difficulty reply (chat.type.admin) arrives ASYNC — settle so
    // it cannot race into the next command's reply window (probe P-E red
    // form: summon saw the difficulty reply as its first text).
    set_difficulty(b, &a, "normal", 2).await;
    steps(b, 2).await;
    // Player regen is the damage-law confounder: FoodData.java:50 heals
    // saturation/6 per 10 ticks once hurt at food ≥ 20 (probe P-E red form:
    // 20 → 14.833333 = the 6.0 hit PLUS a 5/6 saturation heal). The gamerule
    // off isolates the bear's 6.0 law — regen itself is the food-slice's
    // contract, not this slice's.
    gamerule(b, &a, "natural_health_regeneration", "false").await;
    steps(b, 2).await;
    let pid = player_id(&a);
    let ty = damage_type_id(&a, "minecraft:mob_attack");
    let m = a.mark();
    let bear = summon(b, &a, "polar_bear", [10.0, 64.0, 8.5], "{}").await;
    b.tick(2).await;
    // Trigger PROOF: the provoke hit lands on the bear (player_attack source).
    // ORDER MATTERS: mark BEFORE the send — the punch's DamageEvent arrives
    // within a few ticks and a `quiet()` before the mark would DRAIN it
    // (probe shard sj9g_0hl/os43tb_y red form).
    let mp = a.mark();
    a.send(out::attack(bear.id));
    let prove = await_event(b, &a, mp, 80, "the provoke DamageEvent on the bear", |ev| {
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == bear.id))
    })
    .await;
    assert!(
        prove
            .iter()
            .any(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == bear.id)),
        "vanilla: the provoke must register (lastHurtByMob set — the anger source):\n{}",
        fmt_events(&prove)
    );
    steps(b, 3).await;
    teleport_player(b, OP_PB, [48.5, 64.0, 8.5]).await;
    steps(b, 897).await; // +900 total — past the 780 upper bound + margin.
    teleport_player(b, OP_PB, [10.5, 64.0, 9.0]).await;
    let mr = a.mark();
    steps(b, 100).await;
    let win = a.events_since(mr);
    assert!(
        bear_hits(&win, pid, ty, bear.id).is_empty(),
        "vanilla: at +900 the anger (≤ sample+780 — PolarBear.java:70 + \
         TimeUtil.java:16-18) has EXPIRED → isAngryAt false (NeutralMob.java:115-132) \
         → no re-target, no attack:\n{}",
        fmt_events(&win)
    );
    let h = last_player_health(&a);
    assert!(
        (h - 20.0).abs() < 1e-6,
        "vanilla: the player takes no damage in the expired window, got {h}"
    );
    a.assert_healthy();
}

dual! {
    polarbear_attack_cadence_and_standing_telegraph / stock_polarbear_attack_cadence_and_standing_telegraph => sc_polarbear_attack_cadence_and_standing_telegraph();
    polarbear_baby_no_retaliation_adult_control / stock_polarbear_baby_no_retaliation_adult_control => sc_polarbear_baby_no_retaliation_adult_control();
    polarbear_baby_gated_player_targeting / stock_polarbear_baby_gated_player_targeting => sc_polarbear_baby_gated_player_targeting();
    polarbear_anger_reaggro_within_band / stock_polarbear_anger_reaggro_within_band => sc_polarbear_anger_reaggro_within_band();
    polarbear_anger_expires_after_band / stock_polarbear_anger_expires_after_band => sc_polarbear_anger_expires_after_band();
}
