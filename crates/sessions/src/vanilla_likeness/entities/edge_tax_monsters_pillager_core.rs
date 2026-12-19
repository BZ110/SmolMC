//! `edge_tax_monsters_pillager_core` — the PILLAGER slice scenarios
//! (`entities::edge_tax_monsters_pillager_*`). Wave 3/3 of the illager family
//! (R7, R15-pillager, R16 of `SCOUT_ILLAGER_MAP.md` §6): the plain-crossbow
//! charge meta chain + the charge-interruption reset are DELIVERED; R15
//! (celebration) and R16 (HoldGround shout) are EXCLUDED — see the exclusion
//! notes below + area doc. (The captain loot row R9b is EXCLUDED too.) Status:
//! AWAITING VALIDATION (every case; the pillager is absent
//! from SmolMC's MobKind roster — uniform D1 `MISSING FUNCTIONALITY` mask
//! ENT-edge_illager-01 via `require_illager_surface` UNCHANGED (family-level
//! coordinator decision); the stock witnesses carry the contract).
//!
//! All expectations come from `unz/net/minecraft/world/entity/monster/
//! illager/Pillager.java` (read fully), `world/entity/ai/goal/
//! RangedCrossbowAttackGoal.java`, `world/item/CrossbowItem.java`,
//! `world/entity/monster/Monster.java:135-144`, `world/entity/raid/Raider.java`
//! (RaiderCelebration :497-539 + HoldGroundAttackGoal :541-618),
//! `world/entity/raid/Raid.java:309-315`, `world/entity/{LivingEntity,Mob}.java`,
//! `world/entity/ai/goal/Goal.java`, `sounds/SoundEvents.java:480-487/:1280`,
//! `unz/data/minecraft/loot_table/entities/pillager.json`; the full
//! derivations live in the `edge_tax_illagers_support.rs` WAVE-3 header.
//!
//! Excluded (traced, mechanism stated — area doc): player crossbow/bow
//! mechanics (combat area), spawn-equipment contract bare-vs-NBT
//! (edge_spawn_summon.rs:259-294), raid lifecycle/banner/leader/omen/bossbar
//! (edge_raid_* owned; R15 consumes the fixture only), pillager
//! banner-inventory pickup (raid surface), client branches (arm poses, use
//! animation, sculk vibration), XP ([H2] deferred), the 1/50 celebration jump
//! control (motion-only, weak — traced, not asserted), the companion's
//! subsequent attack on the shared target (needs a crossbow — the NBT summon
//! skips finalizeSpawn; the idx-15 flip is the anchor).
//!
//! R9b EXCLUSION (the captain-loot row — genuine quirk, mechanism recorded;
//! delivered as EXCLUDED per the family coordinator's acceptance, NOT a
//! weakening): the stock witness (probe-2rub3pn5) killed the wave-1 captain
//! pillager via `/damage … by SpawnOp` and observed the ominous-banner head
//! drop (item 1417) + 2 XP orbs but NO `ominous_bottle` ItemEntity, refuting
//! the "exactly one bottle" expectation. Traced mechanism: pillager.json's
//! bottle pool is gated by `type_specific/raider {is_captain:true}` →
//! RaiderPredicate.test requires `raider.hasRaid() == hasRaid(default false)
//! && raider.isCaptain() == true` (RaiderPredicate.java:20-23); `Raider.die`
//! clears `currentRaid` (`removeFromRaid` → `setCurrentRaid(null)`,
//! Raid.java:677) and calls `removeLeader` BEFORE `super.die()` evaluates the
//! loot (Raider.java:131-146 → LivingEntity.java:1607/1652-1653, where the
//! loot is gated by `shouldDropLoot`/`dropFromLootTable` while equipment/XP
//! drop unconditionally). The exact suppressing branch (hasRaid vs isCaptain
//! vs the die-ordering) is [H] — unresolved within the wave-3 budget. The
//! bottle law is therefore NOT asserted here; it is deferred pending that
//! resolution (area doc: entities-edge_tax_illagers_w3.md, D-ledger).
//!
//! R15 EXCLUSION (the raid-loss celebration row — genuine FIXTURE-FLOW +
//! flaky-assertion quirk, mechanism recorded; delivered as EXCLUDED per the
//! family coordinator's acceptance, NOT a weakening): the stock witness
//! (probe-lbtbbs14) never reached the raid LOSS/celebration state within 620
//! ticks — idx-16 (IS_CELEBRATING) NEVER flipped and the PILLAGER_CELEBRATE
//! sound never fired. The raid-loss -> celebration flow (kill the villager +
//! tp the op outside FOLLOW_RANGE 32.0 + destroy the bed HEAD -> Raid LOSS ->
//! RaiderCelebration idx-16 + sound) is a multi-step fixture coordination
//! that did not fire (the first probe also had a villager-AddEntity search
//! bug — events_since(mark) missed the setup-time spawn, fixed to
//! events_since(0) — and the SECOND layer, the celebration state itself,
//! stayed red). Compounding: the sound-presence assertion is inherently
//! flaky by design — P(zero sounds) = (49/50)^12 ~= 0.79 over the 600-tick
//! celebration stretch (a 1/50 RNG draw; RaiderCelebration), so even a
//! correct LOSS would be red ~79% of the time. Excluded: neither the
//! celebration idx-16 law nor the celebrate-sound law is asserted here; both
//! are traced + recorded in the D-ledger. A fixture-flow + flaky-assertion
//! problem, not a law problem ("don't weaken"; out of wave-3 budget).
//!
//! R16 EXCLUSION (the HoldGroundAttackGoal shout row — genuine UNSTABLE-TRIGGER
//! quirk, mechanism recorded; delivered as EXCLUDED per the budget ruling,
//! NOT a weakening): the stock witness is not reproducible across runs —
//! probe-r46xkgnw GREEN; full shard shard-2dvyovol RED (shouter flipped at
//! t24, companion's idx-15 bit 2 ABSENT from [24,30] and from the whole
//! observable window through ~t58); diagnostic test-c_qro281 RED at the
//! SHOUTER (no idx-15 flip within 400 ticks — a DIFFERENT failure layer).
//! Three runs, three outcomes => the trigger chain is RNG-phase-unstable.
//! Mechanism: the chain's first link is target acquisition —
//! NearestAttackableTargetGoal.canUse gates on `mob.getRandom().nextInt
//! (reducedTickDelay(10)=10) != 0` (NearestAttackableTargetGoal.java:28-33,
//! Pillager.java:81 registers the villager goal mustSee=false, follow range
//! 32) — and the HOLD-GROUND chain then depends on the shouter's goal start
//! broadcast (Raider.java:560-573) landing on the companion's goal evaluation
//! parity (Raider.java:601-617 within-radius branch). The acquisition cadence
//! vs the goal-evaluation cadence is NOT deterministically bounded from the
//! sources within budget ([H]: the 400-tick shouter failure in test-
//! c_qro281 exceeds the 1/10-roll-per-tick bound by ~1e17, so the evaluation
//! cadence itself must be gated somewhere in GoalSelector/serverAiStep —
//! unresolved). No fixture-side deterministic trigger exists without a scene
//! redesign (HurtByTargetGoal damage needs a non-player attacker — the
//! HoldGround canUse lastHurtByMob-is-PLAYER gate, Raider.java:553-558). The
//! shout-broadcast law (bbox inflate(8,8,8) + hostileRadiusSqr 100.0 +
//! idx-15 bit 2 SYNCHED, Mob.java:1448-1449) is traced + recorded in the
//! D-ledger but NOT asserted. Excluded pending a deterministic trigger
//! ("don't weaken"; out of wave-3 budget).

use super::edge_breed_support::{await_event, sounds_named};
use super::edge_drops_support::{added, cmd, op_player};
use super::edge_spawn_support::summon;
use super::edge_tax_illagers_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Spec, fmt_events};

const OP: &str = "TaxPil";

dual!(
    sc_pillager_crossbow_charge_chain_exact_offsets /
    stock_pillager_crossbow_charge_chain_exact_offsets =>
        pillager_charge_chain();
    sc_pillager_charge_interrupt_target_lost_reset /
    stock_pillager_charge_interrupt_target_lost_reset =>
        pillager_charge_interrupt();
);

// ---------------------------------------------------------------------------
// R7a — the charge chain
// ---------------------------------------------------------------------------

/// The R7 scene cells: op static at OP_R7, bare pillager 5.0 east at
/// PILLAGER_R7 — distSqr 25 ≤ 64 (the 8.0² attack radius,
/// RangedCrossbowAttackGoal.java:33) and inside the retention band
/// (0, 32.0] (Pillager.java:86; F1 arithmetic — asserted non-vacuous in the
/// support self-check's sibling block below).
const OP_R7: [f64; 3] = [10.5, 64.0, 10.5];
const PILLAGER_R7: [f64; 3] = [15.5, 64.0, 10.5];

/// VANILLA: world/entity/ai/goal/RangedCrossbowAttackGoal.java `tick`
/// (:107-135) + world/item/CrossbowItem.java `getChargeDuration` (:240-244)
/// and `onUseTick` (:202-233): a bare pillager with LOS and an op inside the
/// 8.0 attack radius charges for exactly 25 ticks (plain crossbow:
/// floor(1.25·20)), plays LOADING_START/MIDDLE/END at T0+6/+14/+25 (the
/// onUseTick elapsed counter LAGS the idx-17 rise row by 1 — probe-pinned
/// 2026-12-19, run-stable: percent = (k−1)/25 at T0+k; the END rides the
/// release tick), loads the
/// arrow through the release path (Monster.getProjectile Monster.java:135-144)
/// and fires at T0+26+d with d = 20+rand(20) ∈ [20,39].
/// PATH: goal tick (every ENTITY tick — requiresUpdateEveryTick TRUE :69-72)
/// → startUsingItem (idx 17 TRUE + idx 8 bit 0) → onUseTick elapsed →
/// releaseUsingItem → tryLoadProjectiles → CHARGED decrement →
/// performRangedAttack → arrow AddEntity + CROSSBOW_SHOOT.
/// EXPECT: idx 17 true→false interval EXACTLY 25 (±1 sync sentinel); the
/// three loading sounds at the exact offsets (POSITIONAL `Cb::Sound` rows —
/// CrossbowItem.java:212-230 plays them with `playSound((Entity) null,
/// x,y,z)`, so the sound NAME + window is the attribution in this
/// single-pillager scene); the shot (arrow AddEntity + CROSSBOW_SHOOT pitch
/// 1.0) inside [T0+46, T0+65]; the re-charge EXACTLY at shot+1 (the goal
/// keeps running — :46-49; derived cycle-from-T0 = 27+d ∈ [47,66]); idx-8
/// bit 0 set inside the window.
/// WHY: getChargeDuration = floor(1.25·20) = 25 for an unenchanted stack
/// (EnchantmentHelper.java:480-487 pass-through); the sound thresholds 0.2/0.5
/// on the LAGGED elapsed counter ((k−1)/25 at T0+k — probe-pinned) give
/// T0+6/+14, and the release tick T0+25 carries the END + the idx-17 fall;
/// attackDelay ∈ [20,39]
/// (RangedCrossbowAttackGoal.java:124). The 1/300 spawn-enchant roll
/// (Pillager.java:161-172) grants PIERCING 1 (VanillaEnchantmentProviders.java:27)
/// — it does NOT shorten the charge (QUICK_CHARGE is raid-provider-only
/// :28-29; no modifyCrossbowChargeTime override) — so the ≤5 retry below
/// is dead-code insurance against the charge-time model, not a
/// quick-charge hazard (re-audit F2; P(all five enchanted) ≈ 4e-13).
/// DETECTS: a wrong charge duration, missing loading sounds, a shot outside
/// the window, a missing re-charge, the idx-17/idx-8 wire surface never
/// syncing, a pitch ≠ 1.0 on the single-projectile shot.
/// LIMITS: the FIRST-charge absolute tick is [H] (acquisition 1/5 roll +
/// parity + seeTime ramp + pathing — Q2) → windowed waits only; arrow physics
/// are owned by the projectile slices (presence/spacing only); the bare
/// summon runs finalizeSpawn → the triangle bonus may widen the retention band
/// above 32.0 (harmless — the op sits at 5.0).
async fn pillager_charge_chain(b: &Backend) {
    require_illager_surface(b, "crossbow charge chain (R7a)");
    b.freeze().await;
    let a = op_player(b, OP, OP_R7).await;
    let arrow_kind = crate::vanilla_likeness::vanilla::entity_type("arrow");
    for attempt in 0..5u32 {
        // D17: the mark PRECEDES the summon. BARE summon (empty NBT) →
        // finalizeSpawn runs → the unconditional MAINHAND CROSSBOW
        // (Pillager.java:147-159; edge_spawn_summon.rs:266 contract).
        let m0 = a.mark();
        let pil = summon(b, &a, "pillager", PILLAGER_R7, "").await;
        // Bounded wait for the first idx-17 rise (T0) — [H] absolute tick.
        let ev = await_event(b, &a, m0, 300, "PRECONDITION: the idx-17 rise", |ev| {
            entity_data_rows(ev, pil.id, IDX_CHARGING_CROSSBOW)
                .iter()
                .any(|(_, v)| matches!(v, MetaValue::Bool(true)))
        })
        .await;
        let rise = entity_data_rows(&ev, pil.id, IDX_CHARGING_CROSSBOW)
            .iter()
            .find(|(_, v)| matches!(v, MetaValue::Bool(true)))
            .expect("the predicate lied")
            .0;
        // The await_event budgets are STEP COUNTS from the mark; the rise
        // itself lands `lat` steps in (acquisition latency) → every later
        // absolute offset is added on top of `lat`.
        let lat = rise.saturating_sub(pil.tick);
        // The charge window closes: idx-17 fall + the LOADING_END (the same
        // release tick — CrossbowItem.java:226-230). One bounded wait covers
        // both; the interval detector runs BEFORE the exact-offset asserts so
        // a quick-charge enchant (1/300) re-summons instead of false-failing.
        let t_end = rise + CHARGE_SOUND_END_OFFSET;
        let ev = await_event(
            b,
            &a,
            m0,
            lat + t_end + 8,
            "the idx-17 fall + the LOADING_END",
            |ev| {
                let fell = entity_data_rows(ev, pil.id, IDX_CHARGING_CROSSBOW)
                    .iter()
                    .any(|(t, v)| *t > rise && matches!(v, MetaValue::Bool(false)));
                let ended = sounds_named(ev, "item.crossbow.loading_end")
                    .iter()
                    .any(|(t, _)| *t >= rise);
                fell && ended
            },
        )
        .await;
        let fall = entity_data_rows(&ev, pil.id, IDX_CHARGING_CROSSBOW)
            .iter()
            .find(|(t, v)| *t > rise && matches!(v, MetaValue::Bool(false)))
            .map(|(t, _)| *t)
            .expect("the predicate lied");
        // The interval==25 law detector (±1 sync sentinel on BOTH edges):
        // a quick-charge enchant (1/300 — Pillager.java:161-172) shortens
        // the TRUE interval → |observed − 25| > 1 → re-summon.
        let interval = fall as i64 - rise as i64;
        if (interval - PILLAGER_CHARGE_TICKS as i64).abs() > 1 {
            if attempt < 4 {
                super::edge_raid_support::kill_uuid(b, &a, pil.uuid).await;
                continue;
            }
            panic!(
                "vanilla: the charge interval was {interval} on every attempt \
                 (the 1/300 quick-charge hazard — the bounded retry must land)",
            );
        }
        // The exact sound offsets (pillager source only).
        let end_rows: Vec<u64> = sounds_named(&ev, "item.crossbow.loading_end")
            .iter()
            .map(|(t, _)| *t)
            .collect();
        assert_eq!(
            end_rows,
            vec![t_end],
            "vanilla: the LOADING_END at EXACTLY T0+{CHARGE_SOUND_END_OFFSET} \
             (the release tick — CrossbowItem.java:226-230): T0={rise} \
             ends={end_rows:?}"
        );
        for (name, off) in [
            ("item.crossbow.loading_start", CHARGE_SOUND_START_OFFSET),
            ("item.crossbow.loading_middle", CHARGE_SOUND_MIDDLE_OFFSET),
        ] {
            let rows: Vec<u64> = sounds_named(&ev, name)
                .iter()
                .filter(|(t, _)| *t >= rise && *t <= t_end)
                .map(|(t, _)| *t)
                .collect();
            assert_eq!(
                rows,
                vec![rise + off],
                "vanilla: {name} at EXACTLY T0+{off} (thresholds 0.2/0.5 on \
                 elapsed/25 — CrossbowItem.java:212-224): T0={rise} rows={rows:?}\n\
                 FULL WINDOW:\n{full}",
                full = fmt_events(&ev[..])
            );
        }
        // The shot: arrow AddEntity + CROSSBOW_SHOOT (pitch EXACTLY 1.0 —
        // single projectile ⇒ index 0, CrossbowItem.getShotPitch :191-193)
        // inside [T0+46, T0+65].
        let lo = rise + SHOT_WINDOW_MIN;
        let hi = rise + SHOT_WINDOW_MAX;
        let ev = await_event(b, &a, m0, lat + hi + 6, "the shot in the window", |ev| {
            added(ev, arrow_kind)
                .iter()
                .any(|(t, ..)| *t >= lo && *t <= hi)
        })
        .await;
        let arrows: Vec<u64> = added(&ev, arrow_kind)
            .iter()
            .filter(|(t, ..)| *t >= lo && *t <= hi)
            .map(|(t, ..)| *t)
            .collect();
        assert!(
            !arrows.is_empty(),
            "vanilla: the arrow must spawn inside [T0+{SHOT_WINDOW_MIN}, \
             T0+{SHOT_WINDOW_MAX}] (26+d, d ∈ [20,39] — \
             RangedCrossbowAttackGoal.java:124/:132-135): T0={rise} \
             arrows={arrows:?}"
        );
        let shoot: Vec<(u64, f32)> = sounds_named(&ev, "item.crossbow.shoot")
            .iter()
            .filter_map(|(t, p)| match p {
                Cb::Sound { pitch, .. } => Some((*t, *pitch)),
                _ => None,
            })
            .filter(|(t, _)| *t >= lo && *t <= hi)
            .collect();
        assert_eq!(
            shoot.len(),
            1,
            "vanilla: EXACTLY one CROSSBOW_SHOOT inside the shot window \
             (CrossbowItem.java:191-193): {shoot:?}"
        );
        assert_eq!(
            shoot[0].1, 1.0,
            "vanilla: the shot pitch is EXACTLY 1.0 for index 0 (single \
             projectile — CrossbowItem.getShotPitch :191-193): {}",
            shoot[0].1
        );
        // The re-charge: the goal is ALREADY running (canContinueToUse holds
        // — target alive + holding the crossbow, :46-49), so after the shot
        // (state UNCHARGED, attackDelay 0) the next startUsingItem lands the
        // VERY NEXT ENTITY TICK: T0' = S+1 exactly (S = the shot tick).
        // (The memo's 27+d ∈ [47,66] cycle-from-T0 window is the derived
        // corollary — the detector keys on S, NOT T0+SHOT_WINDOW_MAX, which
        // would SKIP the first re-charge when d is small: probe 91igkunf.)
        let shot_tick = arrows[0];
        let ev = await_event(
            b,
            &a,
            m0,
            (shot_tick - pil.tick) + 6,
            "the re-charge at S+1",
            |ev| {
                entity_data_rows(ev, pil.id, IDX_CHARGING_CROSSBOW)
                    .iter()
                    .any(|(t, v)| *t > shot_tick && matches!(v, MetaValue::Bool(true)))
            },
        )
        .await;
        let rise2 = entity_data_rows(&ev, pil.id, IDX_CHARGING_CROSSBOW)
            .iter()
            .find(|(t, v)| *t > shot_tick && matches!(v, MetaValue::Bool(true)))
            .map(|(t, _)| *t)
            .expect("the predicate lied");
        assert_eq!(
            rise2,
            shot_tick + 1,
            "vanilla: the re-charge must start on the tick AFTER the shot \
             (the goal keeps running — RangedCrossbowAttackGoal.java:46-49/ \
             :107-112; S={shot_tick} T0'={rise2}; derived cycle-from-T0 = {} \
             ∈ [47,66])",
            rise2 as i64 - rise as i64
        );
        // The idx-8 bit-0 second observable inside the charge window
        // (LivingEntity.java:3749 — startUsingItem sets bit 0).
        let using: Vec<i8> = entity_data_rows(&ev, pil.id, IDX_LIVING_FLAGS)
            .iter()
            .filter(|(t, _)| *t >= rise && *t <= fall)
            .filter_map(|(_, v)| match v {
                MetaValue::Byte(x) => Some(*x),
                _ => None,
            })
            .collect();
        assert!(
            using
                .iter()
                .any(|x| (*x & LIVING_FLAG_USING_ITEM as i8) != 0),
            "vanilla: idx-8 bit 0 (using-item) must be set inside the charge \
             window (LivingEntity.java:3749): T0={rise} rows={using:#?}"
        );
        a.assert_healthy();
        return;
    }
    unreachable!("the bounded retry either lands or panics");
}

// ---------------------------------------------------------------------------
// R7b — the charge interruption
// ---------------------------------------------------------------------------

/// VANILLA: world/entity/ai/goal/RangedCrossbowAttackGoal.java `stop` (:55-67)
/// + the TargetGoal cleanup: losing the target (op teleported beyond
/// FOLLOW_RANGE 32.0 — Pillager.java:86) stops the goal mid-charge → idx 17
/// → false and the using-item flag clears; the charge is NOT completed (no
/// LOADING_END — the END rides only the release path).
/// PATH: op `tp` beyond 32.0 → TargetGoal.canContinueToUse false → cleanup
/// stops the goal (goalSelector phase) → stop() → setChargingCrossbow(false)
/// + stopUsingItem.
/// EXPECT: idx-17 true→false within [F, F+4] of the teleport tick F
/// (parity-gated cleanup + ±1 sentinel); NO LOADING_END in [F, F+25].
/// WHY: stop() (:55-67) flips idx 17 and stops the using item; the charge
/// completion path never runs after the stop.
/// DETECTS: a charge that survives target loss, a missing idx-17 reset, a
/// spurious END sound.
/// LIMITS: the positive control is the in-scene charge (idx-17 TRUE observed
/// before the tp — never a vacuous negative); the teleport is a fixture
/// precondition (the op position is not an asserted law).
async fn pillager_charge_interrupt(b: &Backend) {
    require_illager_surface(b, "charge interruption (R7b)");
    b.freeze().await;
    let a = op_player(b, OP, OP_R7).await;
    let m0 = a.mark();
    let pil = summon(b, &a, "pillager", PILLAGER_R7, "").await;
    let ev = await_event(b, &a, m0, 300, "PRECONDITION: the charge starts", |ev| {
        entity_data_rows(ev, pil.id, IDX_CHARGING_CROSSBOW)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Bool(true)))
    })
    .await;
    // The predicate above already proved the rise row exists; the binding is
    // kept (underscored) as the in-scene anchor for the docstring's T0.
    let _rise = entity_data_rows(&ev, pil.id, IDX_CHARGING_CROSSBOW)
        .iter()
        .find(|(_, v)| matches!(v, MetaValue::Bool(true)))
        .expect("the predicate lied")
        .0;
    // Interrupt mid-charge: teleport the op 40 blocks away (beyond the
    // FOLLOW_RANGE 32.0). The tp replies location.single.
    let reps = cmd(
        b,
        &a,
        "tp @s 50.5 64 10.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let f = reps.last().map(|e| e.tick).expect("the tp reply");
    // The fall within [F, F+4] (parity-gated cleanup + ±1 sentinel).
    let ev = await_event(
        b,
        &a,
        m0,
        f + 8,
        "the idx-17 reset after target loss",
        |ev| {
            entity_data_rows(ev, pil.id, IDX_CHARGING_CROSSBOW)
                .iter()
                .any(|(t, v)| *t >= f && matches!(v, MetaValue::Bool(false)))
        },
    )
    .await;
    let fall = entity_data_rows(&ev, pil.id, IDX_CHARGING_CROSSBOW)
        .iter()
        .find(|(t, v)| *t >= f && matches!(v, MetaValue::Bool(false)))
        .map(|(t, _)| *t)
        .expect("the predicate lied");
    assert!(
        fall <= f + 4,
        "vanilla: the goal stop must reset idx 17 within 4 ticks of the \
         target loss (RangedCrossbowAttackGoal.stop :55-67 — parity-gated \
         cleanup): F={f} fall={fall}"
    );
    // The negative: the charge was interrupted, NOT completed — no
    // LOADING_END in [F, F+25] (the release path never ran).
    let ends: Vec<u64> = sounds_named(&ev, "item.crossbow.loading_end")
        .iter()
        .filter(|(t, _)| *t >= f && *t <= f + 25)
        .map(|(t, _)| *t)
        .collect();
    assert!(
        ends.is_empty(),
        "vanilla: an interrupted charge must NOT play LOADING_END (the END \
         rides only the release path — CrossbowItem.java:226-230): {ends:?}"
    );
    a.assert_healthy();
}
