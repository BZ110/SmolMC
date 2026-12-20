//! `edge_tax_equine` LLAMA rows — the eating-flag negative (L1, the
//! canEatGrass counterpart of the horse H5 row), the caravan chain
//! (L2), the single-spit retaliation unwind (L3) and the owner-gated
//! spit-hit damage contract (L4/L5). Status: AWAITING VALIDATION.
//!
//! The full wire-shape inventory lives in `edge_tax_equine_support`.
//! Dedup citations: the llama FEED/tame/strength contract is `edge_tame2`
//! (tame + wheat/hay feeding + the strength clamp matrix + breeding
//! offspring) — CITED; the llama-spit FLIGHT LAW (drag 0.99 / gravity
//! 0.06) and the provocation→first-spit cadence are `edge_proj3` J25 —
//! CITED (that witness explicitly left the entity-hit branch unasserted
//! as RNG — L4/L5 pin it deterministically via direct NBT summons); the
//! trader-llama despawn/leash facts are `edge_tame2` — CITED; the
//! WanderingTrader-leash fixture deferral stays with the leash/Wandering-
//! Trader family (tame2 "Not yet covered") — L2 uses a PLAIN llama head,
//! which needs no WanderingTrader at all.

use super::edge_tax_equine_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::vanilla;

const OP_EATL: &str = "TaxEqEatL";
const OP_CARAVAN: &str = "TaxEqCarav";
const OP_SPIT: &str = "TaxEqSpit";
const OP_SPO: &str = "TaxEqSpitO";
const OP_SPX: &str = "TaxEqSpitX";

/// Wild-tick settle after a summon (the `edge_tame2` pattern).
const SETTLE: u64 = 2;

/// The stock-only `data get entity` position reader triple.
async fn pos3(s: &crate::vanilla_likeness::harness::stock::Stock, sel: &str) -> [f64; 3] {
    [
        data_pos3(s, sel, 0).await,
        data_pos3(s, sel, 1).await,
        data_pos3(s, sel, 2).await,
    ]
}

fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// VANILLA: the llama leg of the eating-flag contract — the flag NEVER
/// clears. `AbstractHorse.aiStep` (560-590) wraps the whole grass-eating
/// block in `if (this.canEatGrass())` (574): the SET path (575-577) AND
/// the deterministic CLEAR path (`isEating() && ++eatingCounter > 50` →
/// reset + setEating(false), 579-582) are both INSIDE that gate.
/// `Llama.canEatGrass()` returns **FALSE** (Llama.java:433-435 — the only
/// override in the family; the AbstractHorse base is true, 603-605), so
/// an `{EatingHaystack:true}` llama keeps FLAG_EATING 0x10 of index 18
/// forever: the NBT load (AbstractHorse.java:843 → setEating 712-714)
/// syncs 0x10 at tracking start and NO code path in this fixture ever
/// clears it (NoAI freezes the goals; `doPlayerRide` 520 needs a mount
/// that never happens; the eatingCounter simply never runs).
/// PATH: op player; summon `{EatingHaystack:true,NoAI:1b}` llama; watch
/// index 18 over a 120-tick window (chunk 10).
/// EXPECT: the first index-18 report is exactly Byte(0x10) (the NBT
/// preload — the within-scenario positive evidence); NO later report
/// clears bit 0x10; the fresh flags read after the window still shows
/// 0x10 set.
/// WHY: the clear path is gated by `canEatGrass()` — the absence of any
/// cleared report over the window is the gate's observable consequence;
/// the window is the tame2 B1 discipline (AWAITED bulk steps, zero
/// un-awaited futures).
/// DETECTS: a canEatGrass gate that forgets the CLEAR leg (the llama
/// would clear at aiStep 51 exactly like the horse — the H5/L1 pair is
/// the discriminator), a phantom eating-flag change, or an unsynced flag.
/// LIMITS: the horse counterpart (H5) pins the 51-aiStep clear; this row
/// pins the gate's other side; NoAI fixture; one llama; the window is
/// bounded (120 ticks) — "forever" beyond the window is a source fact
/// (no other clear path exists for a stationary unmounted NoAI llama).
async fn sc_llama_eating_haystack_flag_never_clears(b: &Backend) {
    require_eating_flags_surface(b, "llama eating-flag never-clears");
    let a = rig(b, OP_EATL, [1.5, 64.0, 0.5]).await;
    let (_, llama, _, _) = summon_wait_frac(
        b,
        &a,
        "llama",
        [3.0, 64.0, 0.5],
        "{EatingHaystack:true,NoAI:1b}",
    )
    .await;
    steps(b, SETTLE).await;

    let reports = meta_reports(&a.events_since(0), llama, IDX_FLAGS);
    let first = reports.first().unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the eating llama must report index 18 at least \
             once:\n{}",
            fmt_events(&a.events_since(0))
        )
    });
    assert_eq!(
        first.1,
        MetaValue::Byte(FLAG_EATING),
        "vanilla: `{{EatingHaystack:true}}` loads FLAG_EATING 0x10 of index \
         18 (AbstractHorse.java:843, 125, 712-714); first report = {first:?}"
    );

    // AWAITED 120-tick window (chunk 10) — the clear path must never run.
    bulk_steps(b, 120, 10).await;
    let later = meta_reports(&a.events_since(0), llama, IDX_FLAGS);
    assert!(
        later
            .iter()
            .skip(1)
            .all(|(_, v)| !matches!(v, MetaValue::Byte(f) if *f & FLAG_EATING == 0)),
        "vanilla: `Llama.canEatGrass()` FALSE (Llama.java:433-435) gates \
         the WHOLE eating block — the 51-aiStep clear (AbstractHorse.java \
         579-582) must NEVER run for a llama; a cleared report appeared:\n{}",
        fmt_events(&a.events_since(0))
    );
    let fresh = horse_flags(&a, llama).unwrap_or(0);
    assert!(
        fresh & FLAG_EATING != 0,
        "vanilla: the fresh flags read after the window still shows 0x10 \
         set; flags = {fresh:#010b}"
    );
    a.assert_healthy();
}

/// VANILLA: the caravan chain — `LlamaFollowCaravanGoal` (registered
/// Llama.java:122, speed 2.0999999046325684) + the leash-attach path.
/// (1) LEASH: `Entity.interact` (2537-2552): held item is LEAD + the mob's
/// current leash holder is NOT a Player + `canHaveALeashAttachedTo`
/// (Leashable.java:57-59 — centre distance ≤ `leashSnapDistance()` 12.0,
/// Leashable.java:197-199, AND `canBeLeashed` — Mob.java:1402-1404
/// `!(instanceof Enemy)`, true for llamas) + `isAlive` →
/// `setLeashedTo(player, true)` + **LEAD_TIED sound `item.lead.tied`**
/// (SoundEvents.java:927 — volume 1.0 / pitch 1.0 defaults) +
/// `itemStack.shrink(1)` + SUCCESS_SERVER. The sound + the consumed lead
/// are the within-scenario proof the leash happened (the leash state
/// itself has NO wire surface).
/// (2) JOIN: a follower's `canUse` (26-80): `!isLeashed && !inCaravan` →
/// gather LLAMA/TRADER_LLAMA within the self bbox inflated (9, 4, 9)
/// (28-30); pass 1 prefers candidates `inCaravan() && !hasCaravanTail()`
/// (42-49); pass 2 (only if pass 1 found none) `isLeashed() &&
/// !hasCaravanTail()` (54-65); no candidate → false; `closestDistSquare
/// < 4.0` → false (69-71 — followers must start ≥ 2 blocks out); the
/// chain must bottom out at a LEASHED llama within depth 8
/// (`firstIsLeashed` 129-144); else `joinCaravan(closest)` (74-75).
/// (3) FOLLOW: `tick` (116-127): while in a caravan and the leash holder
/// is NOT a `LeashFenceKnotEntity`, `moveTo(head + normalize(head−me)·
/// max(dist−2, 0), speed)` — the follower converges to ~2 blocks of its
/// head. `canContinueToUse` (83-107) holds while the chain is valid and
/// the head is alive (the 676/`distCheckCounter` speed-up branch never
/// triggers at these distances).
/// (4) The head here is a NoAI llama (stationary anchor — NoAI freezes
/// its goals; the LEASH attach is interaction-driven, not goal-driven,
/// and `canBeLeashed` has no AI clause). Caravan state is PLAIN fields
/// (Llama.java:389-412 — no wire surface): the ONLY observable is the
/// followers' POSITION convergence, read stock-side via console
/// `data get entity` (the `edge_proj3_support::data_pos3` pattern) with
/// `CustomName` + the `name=` selector option
/// (EntitySelectorOptions.java:94-110 — `getPlainTextName().equals`).
/// PATH: op player with 2 leads; head llama `{NoAI,CustomName}` at 4
/// blocks → leash (LEAD_TIED + consumed) → follower f1 (AI, named) at 5
/// blocks from the head → bounded convergence wait → follower f2 (AI,
/// named) at ~3.3 blocks from the CONVERGED f1 — the SHORT approach
/// (revision 5: the source canUse gate is ≥ 2.0, LlamaFollowCaravanGoal.
/// java:69-70; the LONG approach ≈ 5.4 stalls deterministically at
/// ≈ 3.27 — area-doc OQ-3) → bounded convergence wait → join-target
/// discriminator + anchor-stability read.
/// EXPECT: the leash emits exactly one `item.lead.tied` (1.0/1.0) and
/// consumes one lead; f1's distance to the head drops from ≈5 to ≤ 2.75
/// within 300 ticks (movement ≥ 2.0 — the convergence is f1's own
/// navigation, not noise); f2 then joins BEHIND f1 (pass 1 finds f1:
/// inCaravan && !hasCaravanTail — the head now HAS a tail, so pass 2
/// would reject it) and converges to ≤ 2.75 of f1 (closure ≥ 0.5 — the
/// scaled self-navigation bound for the short approach); the join
/// TARGET is f1, not the head: f2→head ≥ 3.5 (f2 was summoned on the
/// FAR side of f1 from the head, so the far-side convergence puts f2
/// ≈ 4.8 out — a head-joiner would sit ~2.0-2.4 from it); the head
/// itself stays within 1.0 of its summon spot (the anchor never moves —
/// the convergence is provably the followers').
/// WHY: the join gates are exact (≥ 2 blocks out — `closestDistSquare
/// < 4.0 → false` (69-70), chain-to-leash, depth 8); the 2-block follow
/// target is the `max(dist−2, 0)` delta; the convergence bound carries
/// pathfinding slack (the observed arrival lands ~0.4 short of the 2.0
/// target — 2.75 is generous); the closure floor (0.5) scales with the
/// approach the source gate allows.
/// DETECTS: a caravan join that ignores the leash chain (an unleashed
/// head would never form one — f1 would never move), a join that ignores
/// the ≥ 2-block start gate, a follower that overshoots into the head
/// (no such gate in the source — but the 2-block delta target forbids
/// closing), a head that moves on its own, or a second joiner that
/// attaches to the head instead of the tail (the pass-1 preference).
/// LIMITS: the convergence read is STOCK-only console data-get (U7 RE-MASK:
/// the SmolMC leg is masked at the explicit stock-console guard below — the
/// old first-summon `commands.summon.failed` mask self-dissolved since llama
/// now summons); navigation pathfinding carries per-seed variance (the bounds
/// above are the invariant, not the exact path); the `LeashFenceKnotEntity`
/// exemption (118 — a knot-headed caravan does NOT follow) needs a fence
/// knot fixture this slice does not build; the CARAVAN_LIMIT constant
/// (16) is declared but the recursion hardcodes 8 (130) — both recorded.
async fn sc_llama_caravan_chain_follows_leashed_head(b: &Backend) {
    let a = rig(b, OP_CARAVAN, [2.0, 64.0, 2.0]).await;
    inventory(b, &a, OP_CARAVAN, &[(0, "lead", 2)]).await;

    // ---- The head: a NoAI llama, leashed to the player. ----
    // (U7 RE-MASK: the SmolMC leg masks HERE — the caravan observables are
    // stock-console data-get; the old first-summon `commands.summon.failed`
    // mask self-dissolved since llama now summons.)
    let head_nbt = "{NoAI:1b,CustomName:\"taxeq_head\"}";
    let (_, head, head_pos, _) = summon_wait_frac(b, &a, "llama", [6.0, 64.0, 2.0], head_nbt).await;
    steps(b, SETTLE).await;
    let head_sel = "@e[type=minecraft:llama,name=taxeq_head,limit=1]";
    let Backend::Stock(s) = &b else {
        panic!(
            "SETUP MASK (ENT-edge_tax_equine-01, caravan-console-dependent): edge_tax \
             llama caravan chain — the caravan observables (positions / leash state) \
             are STOCK-CONSOLE data-get only; SmolMC has no equivalent wire surface, \
             the leash attach needs serverbound INTERACT (0x1a, accepted-and-ignored, \
             lib.rs:3481) which is absent, and no caravan-follow AI is simulated. The \
             vanilla contract asserted below is stock-witnessed only."
        );
    };

    let ml = a.mark();
    poke(b, &a, head).await;
    steps(b, 4).await;
    let ev_leash = a.events_since(ml);
    assert_one_sound_exact(
        &ev_leash,
        "item.lead.tied",
        1.0,
        1.0,
        "the head leash attach",
    );
    b.refresh_inventory(&a).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: the leash attach consumes one lead (Entity.java:2549 \
         `itemStack.shrink(1)`)"
    );

    // ---- Follower 1: joins the head and converges. ----
    let f1_nbt = "{CustomName:\"taxeq_f1\"}";
    let (_, _, _, _) = summon_wait_frac(b, &a, "llama", [11.0, 64.0, 2.0], f1_nbt).await;
    steps(b, SETTLE).await;
    let f1_sel = "@e[type=minecraft:llama,name=taxeq_f1,limit=1]";
    let head0 = pos3(s, head_sel).await;
    let d0 = dist3(pos3(s, f1_sel).await, head0);
    assert!(
        d0 >= 4.5,
        "PRECONDITION: f1 must start ≥ 2 blocks out (the canUse gate \
         `closestDistSquare < 4.0`, LlamaFollowCaravanGoal.java:69-71); \
         d0 = {d0}"
    );

    let mut d1 = d0;
    let mut ticks1 = 0u64;
    for _ in 0..30 {
        bulk_steps(b, 10, 10).await;
        ticks1 += 10;
        let headp = pos3(s, head_sel).await;
        d1 = dist3(pos3(s, f1_sel).await, headp);
        if d1 <= 2.75 {
            break;
        }
    }
    assert!(
        d1 <= 2.75,
        "vanilla: the caravan follower converges to the head's 2-block \
         follow target (LlamaFollowCaravanGoal.tick 116-127: delta \
         max(dist−2, 0)) within 300 ticks; d = {d1} after {ticks1}"
    );
    assert!(
        d0 - d1 >= 2.0,
        "vanilla: the convergence is f1's OWN navigation — it moved ≥ 2.0 \
         blocks toward the head (d0 = {d0} → d1 = {d1})"
    );

    // ---- Follower 2: joins BEHIND f1 (pass 1: f1 is inCaravan &&
    // !hasCaravanTail; the head now has a tail and fails pass 2). ----
    let f2_nbt = "{CustomName:\"taxeq_f2\"}";
    let (_, _, _, _) = summon_wait_frac(b, &a, "llama", [11.0, 64.0, 4.5], f2_nbt).await;
    steps(b, SETTLE).await;
    let f2_sel = "@e[type=minecraft:llama,name=taxeq_f2,limit=1]";
    let f1_pos = pos3(s, f1_sel).await;
    let e0 = dist3(pos3(s, f2_sel).await, f1_pos);
    // Honesty note (gate-1 C-7): the closure floor below (e0 − e1 ≥ 0.5)
    // is jointly satisfiable with the e1 ≤ 2.75 convergence bound only
    // for e0 ≥ 3.25; the precondition asserted here (e0 ≥ 2.25) is the
    // source canUse gate's margin (closestDistSquare < 4.0 → false,
    // LlamaFollowCaravanGoal.java:69-70), NOT a closure-satisfiability
    // guarantee. The deterministic fixture supplies e0 ≈ 3.31 (byte-
    // identical across rounds 2-5), so there is no live risk — but a
    // future randomised geometry starting inside [2.25, 3.25) could fail
    // the closure floor with CORRECT vanilla behaviour; re-check the
    // floor if the fixture geometry ever changes.
    assert!(
        e0 >= 2.25,
        "PRECONDITION: f2 must start ≥ 2 blocks from f1 — the canUse gate \
         `closestDistSquare < 4.0 → return false` (LlamaFollowCaravanGoal.\
         java:69-70); the 0.25 margin keeps the start outside the gate; \
         e0 = {e0}"
    );

    let mut e1 = e0;
    let mut ticks2 = 0u64;
    // Trajectory probe (round-4 lesson: the stall is DETERMINISTIC —
    // e = 3.2702033715613172 byte-identical across rounds 2-4): sample
    // the e1 series so the failure discriminates stalled-constant vs
    // slow-convergence vs late-join.
    let mut traj: Vec<(u64, f64, f64, f64, f64)> = Vec::new();
    for _ in 0..30 {
        bulk_steps(b, 10, 10).await;
        ticks2 += 10;
        let f1 = pos3(s, f1_sel).await;
        let f2 = pos3(s, f2_sel).await;
        e1 = dist3(f2, f1);
        traj.push((ticks2, e1, f2[0], f2[2], f1[0]));
        if e1 <= 2.75 {
            break;
        }
    }
    if e1 > 2.75 {
        // Failure-path diagnostics (three console reads): f2→head ≈ 2.0
        // ⇒ f2 followed the HEAD, not f1 (a join-target inversion);
        // large f2→f1 AND large f2→head ⇒ f2 stalled or never joined.
        let head_p = pos3(s, head_sel).await;
        let f1_p = pos3(s, f1_sel).await;
        let f2_p = pos3(s, f2_sel).await;
        panic!(
            "vanilla: f2 joins the chain behind f1 (pass 1 prefers the \
             inCaravan && !hasCaravanTail candidate — LlamaFollowCaravanGoal. \
             java:42-49) and converges to f1's 2-block target within 300 \
             ticks; e = {e1} after {ticks2}; trajectory (tick:e): {} \
             diagnostics: f2→head = \
             {:.3}, f1→head = {:.3}, f2→f1 = {:.3}; absolute head = \
             ({:.2}, {:.2}, {:.2}), f1 = ({:.2}, {:.2}, {:.2}), f2 = \
             ({:.2}, {:.2}, {:.2})",
            traj.iter()
                .map(|(t, e, fx, fz, a1)| format!("{t}:e{e:.2}/f2({fx:.2},{fz:.2})/f1x{a1:.2}"))
                .collect::<Vec<_>>()
                .join(" "),
            dist3(f2_p, head_p),
            dist3(f1_p, head_p),
            dist3(f2_p, f1_p),
            head_p[0],
            head_p[1],
            head_p[2],
            f1_p[0],
            f1_p[1],
            f1_p[2],
            f2_p[0],
            f2_p[1],
            f2_p[2]
        );
    }
    assert!(
        e0 - e1 >= 0.5,
        "vanilla: f2's convergence is its OWN navigation — the gap to f1 \
         closed by ≥ 0.5 (e0 = {e0} → e1 = {e1}). The threshold scales \
         with the approach: the source canUse gate only requires ≥ 2.0 \
         (LlamaFollowCaravanGoal.java:69-70 `closestDistSquare < 4.0`), \
         and the 2.75 convergence bound leaves at most e0−2.75 of \
         closure — the 0.5 floor proves self-navigation without \
         demanding the full approach. (The LONG approach — e0 ≈ 5.4 — \
         stalls deterministically at ≈ 3.27 after ~20 ticks of travel; \
         see OQ-3.)"
    );

    // The join-target discriminator: f2 converged to F1, not to the
    // head. f2 was summoned on the FAR side of f1 from the head
    // ((11.0, 4.5) vs head (6, 2) — f1 at (8.36, 2.51), deterministic
    // across rounds 2-5), so a far-side convergence puts f2 ≈
    // (f1→head) + (f2→f1) ≈ 4.8 from the head; a head-joiner would
    // sit ~2.0-2.4 from it. The 3.5 bound discriminates the two with
    // a wide margin; the anchor assert below independently pins the
    // head at its summon spot.
    let head_end = pos3(s, head_sel).await;
    let f1_end = pos3(s, f1_sel).await;
    let f2_end = pos3(s, f2_sel).await;
    assert!(
        dist3(f2_end, head_end) >= 3.5,
        "vanilla: f2 joined F1's tail, not the head — pass 1 prefers the \
         inCaravan && !hasCaravanTail candidate (LlamaFollowCaravanGoal. \
         java:42-52) over the leashed-but-taken head; a head-joiner \
         would sit ~2.0-2.4 from it, while the fixture's far-side \
         convergence puts f2 ≈ 4.8 out; f2→head = {} (f2 = {f2_end:?}, \
         head = {head_end:?}, f1 = {f1_end:?})",
        dist3(f2_end, head_end)
    );

    // ---- The anchor never moved (the convergence is provably the
    // followers'). ----
    assert!(
        dist3(head_end, head_pos) <= 1.0,
        "vanilla: the NoAI leashed head stays put (its goals are frozen; \
         the leash has no movement source) — spawn {head_pos:?} vs end \
         {head_end:?}"
    );
    a.assert_healthy();
}

/// VANILLA: the single-spit retaliation unwind. The provocation chain:
/// player punch → `HurtByTargetGoal.canUse` (timestamp change +
/// `canAttack`; UNIVERSAL_ANGER default FALSE — GameRules.java:82) →
/// `Llama.LlamaHurtByTargetGoal` (Llama.java:504-523) sets the target →
/// `RangedAttackGoal(this, 1.25, 40, 20.0)` (Llama.java:123) counts down
/// from -1 to 40 (RangedAttackGoal.java:29, 91-103 — the edge_proj3 J25
/// witness verified the ~41-tick cadence against stock) →
/// `performRangedAttack` → `spit` (Llama.java:349-366: LlamaSpit +
/// `entity.llama.spit` sound 1.0/(0.8,1.2) + **`didSpit = true`**).
/// The unwind: `LlamaHurtByTargetGoal.canContinueToUse` (510-522):
/// `didSpit → setDidSpit(false) + return false` → the target goal stops →
/// `TargetGoal.stop` (TargetGoal.java:88-91) `setTarget(null)` →
/// `RangedAttackGoal` loses its target; at point-blank range its
/// navigation is ALREADY stopped (distSqr ≤ 400 + seeTime ≥ 5 →
/// `navigation.stop`, RangedAttackGoal.java:84-86), so
/// `canContinueToUse` (`canUse() || target.isAlive() && !navigation.isDone()`)
/// fails too. Net contract: **exactly ONE spit per provocation** — a
/// second spit would need the goal still running 40 ticks later, which
/// the unwind forecloses. edge_proj3 J25 pinned the first spit's FLIGHT
/// LAW and explicitly did not pin the count over a long window; this row
/// does (the didSpit/reset leg is the subject).
/// PATH: op attacker at point-blank (the proj3 geometry: llama
/// [0.5,64,8.5], attacker [0.5,64,7.5]); real no-NBT llama (AI +
/// finalize); one `out::attack` → DamageEvent player_attack (the positive
/// punch evidence) → 150-tick window (chunk 10).
/// EXPECT: exactly one `llama_spit` AddEntity AND exactly one
/// `entity.llama.spit` sound within 150 ticks of the punch — the first
/// spit lands ~41 ticks in; a second spit (which a dropped didSpit/reset
/// would allow at ~81 ticks) is caught by the same window.
/// WHY: the punch → target → 40-tick countdown → spit chain is
/// deterministic at point-blank (LOS open, nav stopped); the ONLY
/// randomness is the spit's AIM (uncertainty 10 — which affects where it
/// flies, NOT whether it fires: the sound + AddEntity are unconditional
/// on the firing branch, Llama.java:349-366).
/// DETECTS: a retaliation that spits twice per provocation (the didSpit
/// gate or the TargetGoal.stop target-clear dropped), a llama that never
/// retaliates (the hurt-by-target chain broken), a spit without its sound
/// (or vice versa), or a punch that lands without targeting.
/// LIMITS: the spit's HIT outcome is RNG (uncertainty 10 — the owner of
/// this branch is L4/L5, which pin it deterministically via direct NBT
/// summons); the llama's own position is not asserted (its goals hold it
/// at range, but position claims are out of this slice's scope); the
/// 150-tick window bounds the "exactly once" claim (a pathological
/// re-arm slower than 150 ticks would escape — 40-tick re-arm is the
/// source maximum and is covered).
async fn sc_angered_llama_spits_exactly_once(b: &Backend) {
    let a = rig(b, OP_SPIT, [0.5, 64.0, 7.5]).await;
    let (_, llama, _, _) = summon_wait_frac(b, &a, "llama", [0.5, 64.0, 8.5], "").await;
    steps(b, SETTLE).await;

    // The punch — DamageEvent player_attack is the positive evidence.
    let mp = a.mark();
    a.send(out::attack(llama));
    let pa_idx = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:player_attack")
        .expect("the synced damage_type registry carries minecraft:player_attack");
    await_event(
        b,
        &a,
        mp,
        10,
        "the player_attack DamageEvent on the provoked llama",
        |ev| {
            ev.iter().any(|e| {
                matches!(&e.pkt, Cb::DamageEvent { id, source_type, .. }
                    if *id == llama && *source_type == pa_idx)
            })
        },
    )
    .await;

    // The 150-tick retaliation window (no early exit — the FULL window
    // is the discipline: a forbidden second spit at ~81 ticks must have
    // the whole 150 to appear before the count assertions run).
    let ms = a.mark();
    let mut spits: Vec<u64> = Vec::new();
    let mut sounds: Vec<u64> = Vec::new();
    for _ in 0..15 {
        bulk_steps(b, 10, 10).await;
        let ev = a.events_since(ms);
        spits = added(&ev, vanilla::entity_type("llama_spit"))
            .into_iter()
            .map(|(t, _, _, _)| t)
            .collect();
        sounds = sounds_named(&ev, "entity.llama.spit")
            .into_iter()
            .map(|(t, _)| t)
            .collect();
    }
    assert_eq!(
        spits.len(),
        1,
        "vanilla: the angered llama spits EXACTLY ONCE per provocation \
         (didSpit → LlamaHurtByTargetGoal.canContinueToUse false → \
         TargetGoal.stop clears the target — Llama.java:510-522, \
         TargetGoal.java:88-91): llama_spit AddEntities = {spits:?}\n{}",
        fmt_events(&a.events_since(ms))
    );
    assert_eq!(
        sounds.len(),
        1,
        "vanilla: exactly one entity.llama.spit sound pairs the one spit \
         (Llama.java:361-363 — unconditional on the firing branch): \
         sounds = {sounds:?}"
    );
    a.assert_healthy();
}

/// VANILLA: the owner-gated spit-hit damage POSITIVE.
/// `LlamaSpit.onHitEntity` (LlamaSpit.java:70-86): `Entity target =
/// this.getOwner(); if (target instanceof LivingEntity livingOwner) { ...
/// target.hurtServer(serverLevel, damageSources().spit(this, livingOwner),
/// 1.0F) }` — the damage is EXACTLY 1.0F with the `minecraft:spit` damage
/// type and the OWNER as the causing entity — but ONLY when the owner
/// resolves to a LivingEntity. The owner arrives through the NBT:
/// `Projectile.readAdditionalSaveData` reads `Owner` via
/// `EntityReference.read` (Projectile.java:52, 117-122) =
/// `UUIDUtil.CODEC` — the fixed-size-4 int array
/// (`[I;mostHigh,mostLow,leastHigh,leastLow]` — UUIDUtil.java:24-25,
/// 64-66). The fixture summons the spit DIRECTLY with explicit `Pos` +
/// `Motion` NBT (Entity.java:2328 reads `Motion` via Vec3.CODEC) — no aim
/// RNG: `Motion [0,0,-1]` from [4, 65, 3.5] flies a deterministic
/// drag/gravity path (the J25 law — cited, not re-pinned) that crosses
/// the cow's bbox on tick 3 (the trajectory arithmetic is in the row's
/// WHY). `Projectile.canHitEntity` (Projectile.java:368-374) allows the
/// hit: `owner == null || leftOwner || !owner.isPassengerOfSameVehicle`
/// — here the owner (the player) is not a passenger of the cow.
/// PATH: op owner player; `{NoAI}` cow victim at [4, 64, 0.5] (fresh
/// health read H0); summon `llama_spit {Motion:[0,0,-1],Owner:<uuid>}`
/// at [4, 65, 3.5]; bounded 20-tick window.
/// EXPECT: the spit AddEntity; a DamageEvent on the cow with
/// source_type = the synced `minecraft:spit` registry index, cause = the
/// owner's entity id, direct = the spit's entity id; the fresh cow health
/// == H0 − 1.0 exactly (float wire ±1e-4).
/// WHY: the 1.0F literal (LlamaSpit.java:80) + the UUID→owner resolution
/// + the DamageEvent field wiring (causingEntity = the owner —
/// `damageSources().spit(this, livingOwner)`, DamageSources.java:220) are
/// all exact; the trajectory is deterministic (no RNG in the flight —
/// drag 0.99 / gravity 0.06 constants, cited from J25).
/// DETECTS: a spit hit that deals the wrong damage (≠ 1.0), the wrong
/// damage type (source_type ≠ spit), a missing/wrong causing entity
/// (cause ≠ owner), a spit that never hits its deterministic target, or
/// an owner NBT that fails to resolve (no DamageEvent at all).
/// LIMITS: the cow's BASE health is an attribute fact (the victim row is
/// relative: H0 → H0 − 1.0); the `spit` damage TYPE semantics (exhaustion
/// 0.1, death message) are the combat area's (`edge_audit_exhaustion` /
/// `generated_damage_types`) — CITED; the ownerless negative is the L5
/// companion row (the A/B pair is what isolates the owner gate).
async fn sc_llama_spit_owner_hit_deals_one(b: &Backend) {
    let a = rig(b, OP_SPO, [2.5, 64.0, 0.5]).await;
    let (_, cow, _, _) = summon_wait_frac(b, &a, "cow", [4.0, 64.0, 0.5], "{NoAI:1b}").await;
    steps(b, SETTLE).await;

    // The victim's fresh health (the tracking snapshot carries it: the
    // accessor default is 1.0F — LivingEntity.java:331 — and the NBT
    // cow sits at its constructor max, so index 9 is non-default).
    let h0 = meta_float(&a, cow, 9).unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the cow's index-9 health must be synced \
             (non-default vs the 1.0F accessor default):\n{}",
            fmt_events(&a.events_since(0))
        )
    });
    assert!(
        h0 >= 2.0,
        "PRECONDITION: the victim health {h0} must admit a 1.0 hit"
    );

    let owner = uuid_nbt_ints(&a.uuid());
    let spit_nbt = format!("{{Motion:[0.0d,0.0d,-1.0d],Owner:{owner}}}");
    let ms = a.mark();
    let (spit_tick, spit, _, _) =
        summon_wait_frac(b, &a, "llama_spit", [4.0, 65.0, 3.5], &spit_nbt).await;
    steps(b, SETTLE).await;

    let spit_idx = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:spit")
        .expect("the synced damage_type registry carries minecraft:spit");
    let owner_id = a.entity();
    let mut hit: Option<(u64, i32, i32)> = None;
    for _ in 0..4 {
        bulk_steps(b, 5, 5).await;
        hit = a.events_since(ms).iter().find_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                ..
            } if *id == cow && *source_type == spit_idx => Some((e.tick, *cause, *direct)),
            _ => None,
        });
        if hit.is_some() {
            break;
        }
    }
    let (hit_tick, cause, direct) = hit.unwrap_or_else(|| {
        panic!(
            "vanilla: the owned spit must hit the cow and emit the spit \
             DamageEvent within 20 ticks (LlamaSpit.onHitEntity \
             70-86 — the deterministic tick-3 trajectory):\n{}",
            fmt_events(&a.events_since(ms))
        )
    });
    assert!(
        hit_tick >= spit_tick,
        "internal: the hit tick {hit_tick} must not precede the spit's \
         own AddEntity tick {spit_tick}"
    );
    assert_eq!(
        cause, owner_id,
        "vanilla: the DamageEvent's causing entity is the SPIT'S OWNER \
         (`damageSources().spit(this, livingOwner)` — DamageSources.java:220 \
         + LlamaSpit.java:74-80); cause = {cause}, owner id = {owner_id}"
    );
    assert_eq!(
        direct, spit,
        "vanilla: the DamageEvent's direct entity is the spit projectile \
         itself (the DamageSource's direct entity — LlamaSpit.java:76)"
    );
    let h1 = meta_float(&a, cow, 9).expect("the post-hit health report synced");
    assert!(
        (h1 - (h0 - 1.0)).abs() < 1e-4,
        "vanilla: the spit hit deals EXACTLY 1.0F (LlamaSpit.java:80 \
         `hurtServer(serverLevel, damageSource, 1.0F)`): {h0} → {h1}"
    );
    a.assert_healthy();
}

/// VANILLA: the owner-gated spit-hit damage NEGATIVE — the same
/// deterministic trajectory WITHOUT the `Owner` NBT.
/// `LlamaSpit.onHitEntity` (LlamaSpit.java:70-86) gates the whole damage
/// block on `this.getOwner() instanceof LivingEntity` — `getOwner()`
/// resolves the `Owner` reference through the level
/// (Projectile.java:92-94); with NO owner NBT the reference stays null
/// (`Projectile.readAdditionalSaveData` 117-122 reads it optional) → the
/// gate FAILS → NO damage, NO DamageEvent — while the raycast itself
/// still "hits" (Projectile.canHitEntity 368-374: `owner == null` passes)
/// and the projectile PASSES THROUGH (onHitEntity does not discard —
/// only block/water/no-air terminate, 51-57, 89-95).
/// PATH: the L4 companion — same geometry, same `Motion [0,0,-1]`, NO
/// Owner key; 30-tick window (the spit also needs time to fall to the
/// grass and terminate after passing the cow).
/// EXPECT: NO DamageEvent on the cow in the window; the fresh cow health
/// unchanged (== H0); the spit REMOVED within the window (the terminal
/// ground contact — the positive evidence that it travelled the same
/// deterministic path and ended).
/// WHY: the A/B pair with L4 (identical fixture except the Owner key) is
/// what isolates the gate: L4 proves the trajectory hits and damages;
/// this row proves the damage is the OWNER's, not the projectile's.
/// DETECTS: an ownerless spit that still damages (the gate inverted or
/// defaulted), a phantom DamageEvent on the cow, or a spit that dies
/// early (before reaching the cow — the travel evidence).
/// LIMITS: the pass-through itself has no wire signature (the hit is
/// server-side only — the projectile simply continues); the termination
/// is the terminal-discard law (cited from J25); the health-unchanged
/// leg rides the same index-9 reader as L4.
async fn sc_llama_spit_ownerless_hit_deals_nothing(b: &Backend) {
    let a = rig(b, OP_SPX, [2.5, 64.0, 0.5]).await;
    let (_, cow, _, _) = summon_wait_frac(b, &a, "cow", [4.0, 64.0, 0.5], "{NoAI:1b}").await;
    steps(b, SETTLE).await;
    let h0 = meta_float(&a, cow, 9).expect("the cow's health pre-sync");
    assert!(
        h0 >= 2.0,
        "PRECONDITION: the victim health {h0} must admit a 1.0 hit"
    );

    let spit_nbt = "{Motion:[0.0d,0.0d,-1.0d]}".to_string();
    let ms = a.mark();
    let (spit_tick, spit, _, _) =
        summon_wait_frac(b, &a, "llama_spit", [4.0, 65.0, 3.5], &spit_nbt).await;

    let spit_idx = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:spit")
        .expect("the synced damage_type registry carries minecraft:spit");
    let mut removed: Option<u64> = None;
    let mut damage: Option<u64> = None;
    for _ in 0..6 {
        bulk_steps(b, 5, 5).await;
        let ev = a.events_since(ms);
        if damage.is_none() {
            damage = ev.iter().find_map(|e| match &e.pkt {
                Cb::DamageEvent {
                    id, source_type, ..
                } if *id == cow && *source_type == spit_idx => Some(e.tick),
                _ => None,
            });
        }
        if removed.is_none() {
            removed = ev.iter().find_map(|e| match &e.pkt {
                Cb::RemoveEntities { ids } if ids.contains(&spit) => Some(e.tick),
                _ => None,
            });
        }
        if removed.is_some() {
            break;
        }
    }
    assert!(
        damage.is_none(),
        "vanilla: the OWNERLESS spit deals NO damage — the \
         `getOwner() instanceof LivingEntity` gate (LlamaSpit.java:72-74) \
         fails with no Owner NBT:\n{}",
        fmt_events(&a.events_since(ms))
    );
    let h1 = meta_float(&a, cow, 9).expect("the cow's health post-window read");
    assert!(
        (h1 - h0).abs() < 1e-4,
        "vanilla: the cow's health is UNCHANGED ({h0} → {h1}) — the \
         ownerless spit passed through the hit without damage"
    );
    let rem = removed.unwrap_or_else(|| {
        panic!(
            "vanilla: the ownerless spit must TERMINATE within the window \
             (the terminal discard law — LlamaSpit.java:51-57, 89-95; it \
             flew the same deterministic path past the cow and fell to \
             the grass):\n{}",
            fmt_events(&a.events_since(ms))
        )
    });
    assert!(
        rem >= spit_tick,
        "internal: the removal tick {rem} must not precede the spit's own \
         AddEntity tick {spit_tick}"
    );
    a.assert_healthy();
}

dual! {
    llama_eating_haystack_flag_never_clears / stock_llama_eating_haystack_flag_never_clears => sc_llama_eating_haystack_flag_never_clears();
    llama_caravan_chain_follows_leashed_head / stock_llama_caravan_chain_follows_leashed_head => sc_llama_caravan_chain_follows_leashed_head();
    angered_llama_spits_exactly_once / stock_angered_llama_spits_exactly_once => sc_angered_llama_spits_exactly_once();
    llama_spit_owner_hit_deals_one / stock_llama_spit_owner_hit_deals_one => sc_llama_spit_owner_hit_deals_one();
    llama_spit_ownerless_hit_deals_nothing / stock_llama_spit_ownerless_hit_deals_nothing => sc_llama_spit_ownerless_hit_deals_nothing();
}
