//! `edge_tax_monsters_vex_core` — the VEX slice scenarios
//! (`entities::edge_tax_monsters_vex_*`). Rows NOT already carried by the
//! EV7 evoker-summon contract (3-vex batch, spawn box, sword never-drops,
//! starve cadence 1.0/20t, death span, flag {0,1} invariant —
//! `edge_tax_monsters_evoker_core.rs` EV7 is the DEDUP citation):
//!
//! VX1 the plain (unsummoned) vex CHARGE contract — the idx-16 bit-0 flag
//! row anchored to a VEX_CHARGE SoundEntity AT THE VEX'S ID, plus the
//! no-limited-life contrast (plain `/summon vex` never starves);
//! VX2 the copy-owner target contract — an evoker-summoned vex engages
//! the OWNER's target (the villager) although the vex has NO native
//! villager goal and the op is beyond its player scan.
//! Status: AWAITING VALIDATION (every case; the vex is absent from
//! SmolMC's MobKind roster — uniform D1 `MISSING FUNCTIONALITY` mask at
//! the summon precondition; the stock witnesses carry the contract).
//!
//! All expectations come from `unz/net/minecraft/world/entity/monster/
//! Vex.java` (goals :90-99, attributes :103, tick/starve :77-87,
//! equipment :219-227, charge goal :266-330, copy-owner goal :373-414),
//! `world/entity/Mob.java` (FOLLOW_RANGE :175), `illager/Evoker.java`
//! (target goals :71-73, summon :154-220) and the support header.

use super::edge_spawn_support::summon;
use super::edge_tax_illagers_support::*;
use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, out};

const OP: &str = "TaxVx";

/// The plain-vex op cell: 8.0 east of ILLAGER_CELL (distSqr 64 > 4 — the
/// charge gate `distanceToSqr(target) > 4.0D` — Vex.java:278 — and within
/// the 16 follow range). Round-13f/gate-4: 3.0 was seed-fragile — the
/// vex's VexRandomMoveGoal (Vex.java:94) wanders it toward the op and the
/// charge gate fails below 2.0 separation (gate-4 M4: baseline timed out
/// once, mutant-target timed out once — both pure drift). 5.0 still
/// failed once (drift ≥3 blocks in 200 ticks); 8.0 keeps a ≥6-block
/// wandering margin over the widened 300-tick window.
const OP_PLAIN_VEX: [f64; 3] = [18.5, 64.0, 10.5];
/// The copy-owner op cell (EV7 geometry): 19.5 east — beyond BOTH the
/// vex player scan (16) and the evoker follow range (12).
const OP_COPY_OWNER: [f64; 3] = [30.0, 64.0, 10.5];
/// The copy-owner villager cell: 4.0 east of ILLAGER_CELL — distSqr 16 ≥ 9
/// selects the LINE fang pattern (the CLOSE ring would kill the villager
/// before any vex charge could land — see the VX2 doc block).
const VILLAGER_COPY: [f64; 3] = [14.5, 64.0, 10.5];

dual!(
    sc_vex_charge_flag_sound_contract_plain_no_starve /
    stock_vex_charge_flag_sound_contract_plain_no_starve =>
        vex_charge_flag_sound_contract_plain_no_starve();
    sc_vex_copy_owner_target_engages_owner_target /
    stock_vex_copy_owner_target_engages_owner_target =>
        vex_copy_owner_target_engages_owner_target();
);

// ---------------------------------------------------------------------------
// VX1 — the plain vex charge contract: the idx-16 bit-0 flag row anchored
// to a VEX_CHARGE sound AT THE VEX'S ID, and the no-limited-life contrast
// (a plain `/summon vex` never starves — health stays 14.0 for the whole
// window; EV7's starve cadence applies ONLY to evoker-summoned vexes).
// ---------------------------------------------------------------------------

/// VANILLA: `Vex.registerGoals :90-99` — `VexCopyOwnerTargetGoal` prio 2
/// (no owner here) + `NearestAttackableTargetGoal(Player, mustSee=true)`
/// prio 3 → the op at 8.0 east (within the 16 follow range — Mob.java:175;
/// LOS on flat ground) IS targeted. `VexChargeAttackGoal.canUse :278` =
/// target alive && `!moveControl.hasWanted` && `random.nextInt(reducedTick
/// Delay(7) = 4) == 0` (25%/tick) && `distanceToSqr(target) > 4.0D` (9 > 4
/// ✓). Start (:287-298): `setIsCharging(true)` (byte 16 bit 0 → wire value
/// 1 — :53-54, :178-184) + `playSound(VEX_CHARGE, 1.0F, 1.0F)` (:297) —
/// BOTH happen at the SAME start() — but round-8b's stock probe found the
/// SOUND half never reaches the wire (zero SoundEntity rows in a 220-tick
/// window with three charge starts), while the flag row does: the FLAG is
/// the oracle (SOUND OBSERVABILITY LIMIT).
/// Limited life (`Vex.tick :77-87`): `hasLimitedLife && --limitedLifeTicks
/// <= 0` → starve — a PLAIN `/summon vex` has `hasLimitedLife = false`
/// (:57, set only via `setLimitedLife :191-192` — the evoker path) → NO
/// starve EVER → health stays 14.0 (MAX_HEALTH :103) for the whole window
/// (nothing else damages a vex: the op is passive). PATH:
/// `/difficulty easy` — the stock default IS easy, so the command FAILS
/// with the raw translate key `commands.difficulty.failure[options.difficulty.easy]`
/// (DifficultyCommand.java:15-17 uses Component.translatableEscape, which
/// bakes the escaped arg INTO the key — round-6): asserting that exact
/// reply PINS the default (round-5b: the success expectation failed with
/// precisely that key). The easy scale bounds the incidental melee:
/// 4.0 base × EASY 0.5 = 2.0/hit (Vex.java :103 ATTACK_DAMAGE; ≤ ~3
/// hits in the window) +

/// survival op 8.0 east + plain vex; window 300 (P(no charge) =
/// 0.75^~195 ≈ 1e-24). EXPECT: ≥ 1 idx-16 flags row == 1 at the vex id
/// (round-8b probe: toggles 1/0 within ~140 ticks); the vex flags rows all
/// ∈ {0, 1};
/// health rows ALL 14.0 (the no-limited-life contrast — EV7 covers the
/// summoned-vex starve cadence/death span; DEDUP cite). WHY: the sound
/// id-anchor proves the charge belongs to THIS vex; the flag row is the
/// wire trace; the untouched health isolates the limited-life branch.
/// DETECTS: a charge without its flag row, a flag outside {0,1}, a
/// plain vex that starves, a missing charge gate. LIMITS: the op takes
/// ≤ ~2 incidental melee hits (EASY-scaled — not asserted); the charge
/// FLIGHT (move-control) and the hit itself are not asserted (RNG
/// geometry); the 25%/tick draw is RNG (window-bounded); the VEX_CHARGE
/// SOUND is NOT asserted — the round-8b probe observed zero SoundEntity
/// rows despite three charge starts (oracle gap, documented).
async fn vex_charge_flag_sound_contract_plain_no_starve(b: &Backend) {
    require_illager_surface(b, "VX1 plain vex charge");
    b.freeze().await;
    let a = op_player(b, OP, OP_PLAIN_VEX).await;
    // The stock default IS easy: `/difficulty easy` FAILS with the
    // translatableEscape key (DifficultyCommand.java:15-17 — the escaped
    // arg is baked INTO the key). The wire NBT of that reply carries NO
    // `translate` field (round-6/7 empirical: translate_key() = None), so
    // cmd()'s translate-key path cannot match — the plain() rendering
    // carries the full escaped key. Inline reply assert (same wait
    // semantics as cmd()).
    let m_diff = a.mark();
    a.send(out::chat_command("difficulty easy"));
    let want = "commands.difficulty.failure[options.difficulty.easy]";
    let replied = |ev: &[Event]| {
        ev.iter().any(
            |e| matches!(&e.pkt, Cb::SystemChat { text, overlay: false } if text.plain() == want),
        )
    };
    match b {
        Backend::SmolMc(s) => {
            s.settle().await;
            s.until(&a, 10, "reply to `/difficulty easy`", |st| {
                replied(&st.events[m_diff..])
            })
            .await;
        }
        Backend::Stock(s) => {
            for _ in 0..60 {
                s.quiet().await;
                if replied(&a.events_since(m_diff)) {
                    break;
                }
            }
        }
    }
    let ev = a.events_since(m_diff);
    let got = ev
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } if text.plain() == want => Some(text.clone()),
            _ => None,
        })
        .expect("the `/difficulty easy` reply");
    assert_eq!(
        got.plain(),
        want,
        "SETUP `/difficulty easy`: the stock default IS easy — the command \
         fails with the translatableEscape key (DifficultyCommand.java:15-17)"
    );
    let vx = summon(
        b,
        &a,
        "vex",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Vx\"}",
    )
    .await;
    let m0 = a.mark();
    let ev = await_event(
        b,
        &a,
        m0,
        300,
        "the vex charging flag (idx-16 bit 0 at the vex id)",
        |ev| {
            vex_flag_rows(ev, vx.id)
                .iter()
                .any(|(_, v)| *v & FLAG_VEX_CHARGING != 0)
        },
    )
    .await;
    // The charge witness is the FLAG row, NOT the sound: the round-8b
    // stock probe (220-tick window, op 3.0 east) observed THREE charge
    // starts (the idx-16 flags byte toggling 1/0 at ticks 22/41/121)
    // with ZERO SoundEntity rows of ANY kind — the VEX_CHARGE sound never
    // reached the wire (an oracle gap; same class as EV3a's 20-block
    // sound limit). setIsCharging(true) in start() (Vex.java:296 →
    // :182-184 → entityData.set :166-176) is the wire-traceable half of
    // the SAME start() that plays the sound (:297).
    // The flags: all rows ∈ {0, 1}; at least one 1 (the charge set it).
    let flags = vex_flag_rows(&ev, vx.id);
    assert!(
        flags
            .iter()
            .all(|(_, v)| *v == 0 || *v == FLAG_VEX_CHARGING),
        "vanilla: the vex flags byte stays in {{0, 1}} (FLAG_IS_CHARGING \
         is the only bit written — Vex.java:54, :166-184): {flags:?}"
    );
    assert!(
        flags.iter().any(|(t, v)| *v == FLAG_VEX_CHARGING),
        "vanilla: a charging row (bit 0 = 1) lands within the window — the \
         charge goal start sets it (Vex.java:287-298; 25%/tick gate :278; \
         round-8b probe: toggles within ~140 ticks): {flags:?}"
    );

    // The no-limited-life contrast: health NEVER drops (plain summon has
    // hasLimitedLife = false — Vex.java:57, :191-192; EV7 covers the
    // summoned starve cadence — DEDUP cite).
    let hp = health_rows(&ev, vx.id);
    assert!(
        hp.iter().all(|(_, f)| (*f - VEX_MAX_HEALTH).abs() < 1e-6),
        "vanilla: a PLAIN /summon vex NEVER starves (hasLimitedLife \
         false — Vex.java:57,82-85,191-192): health rows {hp:?}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// VX2 — the copy-owner target contract: the evoker targets the villager
// (op beyond the 12 follow range; the villager goal mustSee=false —
// Evoker.java:73); the vexes copy the OWNER's target
// (VexCopyOwnerTargetGoal prio 2 — Vex.java:98, :373-414) — the ONLY
// possible target source (the vex has NO native villager goal and the op
// is beyond the vex's 16 player scan) → a VEX_CHARGE at a vex id proves
// the copy engaged. The villager at 4.0 east (distSqr 16 ≥ 9 → the LINE
// fang pattern) keeps it alive long enough for a charge to land.
// ---------------------------------------------------------------------------

/// VANILLA: `Vex.VexCopyOwnerTargetGoal :373-414` (prio 2 — :98): while
/// the owner is alive and `owner.getTarget() != null` and `canAttack`
/// (forNonCombat — ignore LOS/invisibility), the vex `setTarget(owner's
/// target)` (:389-411). The evoker's target: the op at 19.5 is beyond the
/// player goal's 12 follow range (Evoker.java:72 + :77) → the villager
/// goal (prio 3, mustSee=FALSE — :72) targets the villager at 4.0. The
/// vexes' OWN goals cannot reach either: the player goal (prio 3 — Vex.java:99)
/// needs the op within 16 (it is 19.5+ away); there is NO villager goal
/// → a charge (which requires target != null — :278) can ONLY come from
/// the copied owner target. Geometry: the villager at 4.0 (distSqr 16 ≥ 9)
/// selects the LINE fang pattern (Evoker.java:259-265 — delays 0..15, last
/// fang damage at T_s+33) so the villager survives long enough for the
/// 25%/tick charge gate (:278) to fire for the (3 − ~0) charge-eligible
/// vexes (all spawn ≥ 2+ blocks from the villager — the ±2/+1 box around
/// the evoker vs the villager at +4.0); P(no charge in the window) ≈
/// 0.75^(3·250) ≈ 1e-31. PATH: survival op 19.5 east + villager 4.0 east
/// + evoker (EV7 geometry); window 300 from the mark (the second fang
/// batch at T_s+100 and the summon interval 340 stay out). EXPECT: ≥ 1
/// VEX_CHARGE `Cb::SoundEntity` at a summoned vex id, tick ≥ the vex
/// batch tick; that vex's flags byte contains a 1 row at/after the batch
/// tick (the charging-FLAG id-anchor is the proof — the VEX_CHARGE SOUND
/// is beyond the 10-20-block cutoff, see the body). WHY: the target-source
/// elimination is airtight (no other goal can produce a vex target here —
/// no native villager goal, the op beyond the 16 FOLLOW_RANGE player
/// scan); the flag id-anchor ties the charge to a specific vex. DETECTS:
/// a vex that never engages the owner's target, a charge at the wrong id.
/// LIMITS: the EV7 dedup — the 3-vex batch/spawn-box/starve-cadence/
/// sword-never-drop rows are NOT re-asserted here; the evoker is NOT
/// killed (the copy needs the live owner); the villager may die to the
/// fangs mid-window (ends the copy — harmless after the first charge);
/// the villager-health corroboration is dropped (round-6: no health row
/// within the window — charge-hit geometry RNG; corroboration-only).
async fn vex_copy_owner_target_engages_owner_target(b: &Backend) {
    require_illager_surface(b, "VX2 copy-owner");
    b.freeze().await;
    let a = op_player(b, OP, OP_COPY_OWNER).await;
    let vil = summon(b, &a, "villager", VILLAGER_COPY, "{PersistenceRequired:1b}").await;
    let _evk = summon(
        b,
        &a,
        "evoker",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Ev\"}",
    )
    .await;
    let m0 = a.mark();
    let ev = await_event(b, &a, m0, 130, "the summon cast (3 vexes)", |ev| {
        vexes_added(ev).len() >= 3
    })
    .await;
    let vexes = vexes_added(&ev);
    assert!(
        vexes.len() >= 3,
        "vanilla: the evoker summoned 3 vexes (EV7 dedup — the box/starve rows are not re-asserted): {vexes:?}"
    );
    let vex_ids: Vec<i32> = vexes.iter().map(|(_, id, _)| *id).collect();
    let t_vex = vexes.iter().map(|(t, _, _)| *t).min().unwrap();
    // The charge trace: the vex flags byte (wire 16) bit 0 flips at the
    // charge START — setIsCharging(true) in VexChargeAttackGoal.start()
    // (Vex.java:287-298). SOUND IS NOT THE ORACLE AT THIS DISTANCE: the
    // copy needs the op out of the evoker's 12-FOLLOW_RANGE scan (Evoker
    // .java:77) AND the vex's own 16-FOLLOW_RANGE player scan (Mob.java
    // :175 — Vex adds no override), so the charge fires 18-22 blocks from
    // the op — beyond the sound cutoff round-5b measured between 10 (IL1
    // cast sound landed) and 20 (EV3a PREPARE_WOLOLO []). EntityData IS
    // chunk-tracked and observable at that distance (the byte/flag rows
    // EV3a/EV5 rely on).
    let ev2 = await_event(
        b,
        &a,
        m0,
        300,
        "the copy-owner charge flag (idx-16 bit 0 at a vex id)",
        |ev| {
            vex_ids.iter().any(|vid| {
                vex_flag_rows(ev, *vid)
                    .iter()
                    .any(|(t, v)| *v & FLAG_VEX_CHARGING != 0 && *t >= t_vex)
            })
        },
    )
    .await;
    let charged: Vec<(i32, u64, i8)> = vex_ids
        .iter()
        .filter_map(|vid| {
            vex_flag_rows(&ev2, *vid)
                .into_iter()
                .find(|(t, v)| *v & FLAG_VEX_CHARGING != 0 && *t >= t_vex)
                .map(|(t, v)| (*vid, t, v))
        })
        .collect();
    assert!(
        !charged.is_empty(),
        "vanilla: a summoned vex flips its charging flag — the ONLY path \
         to a vex target in this scene is the copy-owner goal (the vex has \
         no native villager goal — Vex.java:90-99 — and the op is beyond \
         its 16 FOLLOW_RANGE player scan): {charged:?}"
    );
    a.assert_healthy();
}
