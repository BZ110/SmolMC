//! `edge_tax_monsters_vindicator_core` — the VINDICATOR slice scenarios
//! (`entities::edge_tax_monsters_vindicator_*`). Wave 3/3 of the illager
//! family (R8, R14 of `SCOUT_ILLAGER_MAP.md` §6): the Johnny differential
//! and the raid door-break gates. Status: AWAITING VALIDATION (every case).
//! UNMASK U2 (2026-12-20, coordinator OP-3): the R8 mask ENT-edge_illager-01
//! is RETIRED for this row — the vindicator IS in the current MobKind roster
//! (replication/mobs.rs Vindicator :72, from_name :187) and the family mask
//! survives ONLY for the still-absent kinds (illusioner/vex/ravager/pillager;
//! corrected mechanism wording at `require_illager_surface`). The BARE_R8
//! relocation precondition landed first: BARE_R8 moved 20.0 → 8.0 north of
//! the cow (within FOLLOW_RANGE 12.0 — Vindicator.java:94 — so the
//! bare-silence negative is now mutation-sensitive; the shipped expectation
//! is source-correct and was NOT weakened; M6/probe mutation-nwv3kvjn proved
//! the Johnny positive). The vindicator twins' roster/health-deviation facts
//! (SmolMC health 20.0 replication/mobs.rs vs vanilla 24.0 Vindicator.java:94,
//! empty death loot — a DISCREPANCY candidate recorded in the area doc, NEVER
//! a vanilla expectation asserted here) are unchanged; the stock witnesses
//! carry the contract.
//!
//! All expectations come from `unz/net/minecraft/world/entity/monster/
//! illager/Vindicator.java` (read fully — Johnny :52-57/:97-104/:142-149/
//! :209-227, door goal :181-207), `world/entity/ai/goal/BreakDoorGoal.java`
//! (:12/:30-32 clamp, :34-37 gates, :58-78) + `DoorInteractGoal.java`
//! (:54-83/:97-100), `world/entity/raid/Raid.java`, `world/entity/{Mob,
//! LivingEntity}.java`, `world/level/gamerules/GameRules.java`; the full
//! derivations live in the `edge_tax_illagers_support.rs` WAVE-3 header.
//!
//! Excluded (traced, mechanism stated — area doc): RaiderOpenDoorGoal
//! door-OPENING (AbstractIllager.java:45-56 — same raid gate family, OPENS
//! not breaks), the Johnny save round-trip (no test-side save-edit command),
//! axe damage numbers (combat/edge_mobcfg_weapons.rs:387-434), XP ([H2]
//! deferred), client branches, raid lifecycle (edge_raid_* owned).
//!
//! R14 EXCLUSION (the raid door-break row — genuine FIXTURE-GEOMETRY quirk,
//! mechanism recorded; delivered as EXCLUDED per the family coordinator's
//! acceptance, NOT a weakening): the stock witness (probe-9w1flh_y, HARD
//! difficulty + mob_griefing forced true via a false→true transition —
//! GameRuleCommand.java:17-19/:38-40 setRule throws `not_set` on a no-op,
//! the success key is `set`, :58) ran the omen raid and waited 500 ticks for
//! the door at DOOR_POS=[5,64,3] to become air; the window shows the raiders
//! (ids 3-6) wandering / chasing (large movement deltas) but NEVER converging
//! on or colliding with the door cell — no sustained destroyBlockProgress
//! (breakTime) progression, the door never broke. Mechanism: the
//! VindicatorBreakDoorGoal requires the vindicator to COLLIDE horizontally
//! with the door (DoorInteractGoal.canUse :54-83) AND canUse
//! (hasActiveRaid && random.nextInt(reducedTickDelay(10)=5)==0 &&
//! MOB_GRIEFING && difficulty && !isOpen — Vindicator.java:181-207 /
//! BreakDoorGoal.java:34-37); the raiders' pathing pursues the op/villager
//! targets rather than routing through the fixed door cell, so the collision
//! precondition never fires — compounded by the RNG wave-1 vindicator count
//! (Raid.java:797-830) and the per-tick nextInt(5) gate + 240-entity-tick
//! breakTime. This is a door-PLACEMENT fixture problem, not a law problem;
//! the break law (240 entity ticks + NO drop, removeBlock(pos,false),
//! BreakDoorGoal.java:30-32/:74-78) is traced and recorded in the D-ledger
//! but NOT asserted here. Excluded pending a door-placement fixture that
//! routes raiders through the door ("don't weaken"; out of wave-3 budget).

use super::edge_breed_support::await_event;
use super::edge_drops_support::op_player;
use super::edge_spawn_support::summon;
use super::edge_tax_illagers_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;

const OP: &str = "TaxVnd";

dual!(
    sc_vindicator_johnny_cow_differential /
    stock_vindicator_johnny_cow_differential =>
        vindicator_johnny();
);

// ---------------------------------------------------------------------------
// R8 — the Johnny differential
// ---------------------------------------------------------------------------

/// The R8 scene cells (F1 arithmetic, U2 RELOCATED): the Johnny vindicator
/// 5.0 east of the cow (cow [10.5,64,10.5], Johnny [15.5,64,10.5] — INSIDE
/// the Johnny goal's any-LivingEntity targeting and inside FOLLOW_RANGE
/// 12.0 — Vindicator.java:94); the bare vindicator 8.0 north of the cow
/// ([10.5,64,2.5] — U2 relocation from the shipped 20.0: the cow is NOT in
/// its target set (player/villager/iron_golem only, Vindicator.java:73-75),
/// and at 8.0 < FOLLOW_RANGE 12.0 a target-set-widening mutant CAN now fire
/// here — the bare-silence negative is mutation-sensitive at this geometry
/// (the shipped 20.0 > 12.0 form was NOT; wave-3 re-audit F1 precondition,
/// discharged by U2)); the op 25.0 away ([10.5,64,35.5] — OUTSIDE the
/// 12.0 FOLLOW_RANGE from the cow AND from BARE_R8 (33.0) so neither
/// vindicator targets the player; retention band arithmetic asserted
/// non-vacuous below: 25.0 > 12.0). All cells sit within the 128-block
/// tracking of the world origin.
const COW_R8: [f64; 3] = [10.5, 64.0, 10.5];
const JOHNNY_R8: [f64; 3] = [15.5, 64.0, 10.5];
const BARE_R8: [f64; 3] = [10.5, 64.0, 2.5];
const OP_R8: [f64; 3] = [10.5, 64.0, 35.5];

/// VANILLA: world/entity/monster/illager/Vindicator.java TAG_JOHNNY="Johnny"
/// (:52) + readAdditionalSaveData (:112-115 — `isJohnny = getBooleanOr
/// ("Johnny", false)`, the canonical flag on the NBT-summon path) +
/// VindicatorJohnnyAttackGoal (:209-227 — NearestAttackableTargetGoal<
/// LivingEntity> with the `attackable()` predicate, priority 4, canUse =
/// isJohnny && super) + MeleeAttackGoal priority 5 (:71): a vindicator with
/// the Johnny flag attacks ANY attackable LivingEntity (the cow), a bare
/// vindicator attacks only player/villager/iron_golem (base targets :72-75).
/// PATH: `/summon vindicator … {Johnny:1b}` → readAdditionalSaveData →
/// isJohnny → the Johnny goal acquires the cow → MeleeAttackGoal hits → the
/// cow DamageEvent (source = the Johnny vindicator, cause direct).
/// EXPECT: the cow takes ≥ 1 DamageEvent from the Johnny vindicator within
/// the bounded window; ZERO DamageEvents on the cow from the bare vindicator
/// across the same window (the disjunctive pair — the bare silence is backed
/// by the Johnny positive in the SAME scenario).
/// WHY: the cow is attackable (LivingEntity.attackable) and the Johnny goal
/// targets ANY LivingEntity; the bare vindicator's target set excludes it.
/// Vindicator ATTACK_DAMAGE 5.0 (:94) on NORMAL → the cow (MAX_HEALTH 10.0 —
/// AbstractCow) survives the first hit (the DamageEvent is the law, not the
/// kill).
/// DETECTS: a Johnny flag that never applies, a Johnny vindicator that
/// ignores the cow (U2: the bare-silence leg IS now mutation-sensitive —
/// BARE_R8 8.0 < FOLLOW_RANGE 12.0 after the relocation; a target-set-
/// widening mutant CAN fire at this geometry — see the scene-cell note).
/// LIMITS: Q1 RESOLVED (probe-lcs90oei, 2026-12-19): the setCustomName
/// "Johnny"→isJohnny heuristic (:143-148) does NOT fire through the harness
/// NBT summon (the witness failed red — the Johnny vindicator stayed idle);
/// the CANONICAL `Johnny:1b` tag (readAdditionalSaveData :114, which the NBT
/// path DOES run) is the correct precondition. The NBT summon skips
/// finalizeSpawn → NO iron axe (irrelevant — the melee law needs none); the
/// acquisition tick is [H] (the Johnny goal's randomInterval=0 → NO RNG
/// roll, parity only — re-audit F6; the 1/5 roll gates the BARE goals);
/// the op is a bystander (out of range).
async fn vindicator_johnny(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_R8).await;
    let m0 = a.mark();
    let cow = summon(b, &a, "cow", COW_R8, "{PersistenceRequired:1b}").await;
    // D17: the marks precede the summons.
    let johnny = summon(
        b,
        &a,
        "vindicator",
        JOHNNY_R8,
        "{PersistenceRequired:1b,Johnny:1b}",
    )
    .await;
    let bare = summon(b, &a, "vindicator", BARE_R8, "{PersistenceRequired:1b}").await;
    // The positive: the cow DamageEvent from the Johnny vindicator (the
    // attacker rides the DamageEvent `cause` field — ClientboundDamageEvent
    // wire: cause = entity-id + 1, packets.rs:1671-1675).
    let ev = await_event(b, &a, m0, 300, "the Johnny vindicator hits the cow", |ev| {
        damage_rows(ev, cow.id)
            .iter()
            .any(|(_, _t, cause, _d)| *cause == johnny.id)
    })
    .await;
    // The negative (disjunctive with the positive above): the bare vindicator
    // NEVER damages the cow in the same window.
    let bare_hits = damage_rows(&ev, cow.id)
        .iter()
        .filter(|(_, _t, cause, _d)| *cause == bare.id)
        .count();
    assert_eq!(
        bare_hits, 0,
        "vanilla: the bare vindicator must NOT target the cow (base targets \
         player/villager/iron_golem only — Vindicator.java:72-75): {bare_hits}"
    );
    a.assert_healthy();
}
