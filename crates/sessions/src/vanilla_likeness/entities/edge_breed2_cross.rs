//! Equine CROSS breeding (horse×donkey → mule, donkey×donkey → donkey)
//! and the mule/hybrid sterility matrix (mule×mule, horse×mule,
//! donkey×mule — all blocked; a horse×horse control pair carries the
//! trigger evidence). Awaiting validation.
//!
//! The full source inventory lives in `edge_breed2_support` (module doc).
//! The rig is the same NBT love rig as `edge_breed2_breeding` (the love
//! precondition comes from the vanilla save/load path —
//! `Animal.readAdditionalSaveData` 110-114 — so no feeding re-pins the
//! `edge_tame2` love entry), one `pen3` per pair, pairs 20 blocks apart
//! (the partner-discovery range is 8 — `BreedGoal.PARTNER_TARGETING`
//! 14 + the bbox inflate 8.0 at 67 — so no cross-pair contamination).
use super::edge_breed2_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;

const OP_CROSS: &str = "B2Cross";
const OP_STERILE: &str = "B2Sterile";

/// VANILLA: `world/entity/animal/equine/Horse.java:192-201` —
/// `getBreedOffspring`: `partner instanceof Donkey` →
/// `EntityTypes.MULE.create(level, BREEDING)` + `setOffspringAttributes`
/// (NO variant/markings — the mule branch never touches them);
/// `world/entity/animal/equine/Donkey.java:56-66` —
/// `getBreedOffspring`: `partner instanceof Horse ? MULE : DONKEY` +
/// `setOffspringAttributes`. The cross is DIRECTION-INVARIANT: whichever
/// parent's BreedGoal reaches `loveTime >= 30` first (RNG — both goals
/// run, `AbstractHorse.registerGoals` 161 registers one per entity), the
/// offspring is the SAME mule. `Horse.canMate` 187-190 /
/// `Donkey.canMate` 46-49 accept Donkey|Horse partners;
/// `canParent` (AbstractHorse 855-857) is satisfied by the rig.
/// `world/entity/ai/goal/BreedGoal.java:66-82` — partner discovery is
/// instanceof-based (`EntityTypeTest.forClass` —
/// `world/level/entity/EntityTypeTest.java:7-19` `cls.isInstance`) over
/// the `AbstractHorse.class` partnerClass — a horse's goal FINDS the
/// donkey and vice versa; `canMate` decides.
/// `world/entity/animal/Animal.java:215-242` — the shared birth
/// pipeline (foal at the breeder, breeding 18 at 237, ExperienceOrb
/// 238-240, parents age 6000).
/// `world/entity/animal/equine/AbstractHorse.java:868-872` + 880-903 —
/// `setOffspringAttributes`: MAX_HEALTH [27.75, 30] for two 53.0-base
/// parents (DONKEY base is also 53.0 — `createBaseChestedHorseAttributes`
/// AbstractChestedHorse.java:61-63 keeps the horse base).
/// PATH: three pairs, each in its own pen3 20 blocks apart: (horse +
/// donkey), (donkey + horse), (donkey + donkey) — all
/// {Tame:1b,InLove:600} → each pair breeds once.
/// EXPECT: exactly TWO mule AddEntities (the two cross pairs — type id
/// from the registry), exactly ONE donkey AddEntity (the donkey×donkey
/// pair — `Donkey.getBreedOffspring` 58: the partner is not a Horse),
/// ZERO horse AddEntities (no horse×horse contamination); every foal is
/// a baby (index 16), WILD (0x02 clear) and UNBRED (0x08 clear), with
/// settled index-9 health in [27.75, 30] and its position inside its
/// OWN pair's pen footprint; exactly THREE EntityEvent 18 total (one
/// breeding broadcast per pair — Animal.java:237; the recipient within
/// each pair is RNG); exactly THREE ExperienceOrbs, each with value in
/// [1, 7].
/// WHY: the mule/donkey/horse distinction is carried by the AddEntity
/// type id (the registry is the type system — `EntityTypes.java` 208/238/
/// 267); the counts are exact because each pair can breed at most once
/// (post-breeding `setAge(6000)` + love reset blocks re-breeding; the
/// foals are wild babies). The foal health window follows the same
/// createOffspringAttribute chain as the horse×horse case (both parents
/// 53.0-base regardless of species).
/// DETECTS: a wrong offspring type (the core mule-cross contract — a
/// horse×donkey pair emitting a horse or a donkey); a missing second
/// cross direction; a donkey×donkey pair emitting a mule (the
/// `instanceof Horse` ternary inverted); cross-pair contamination; a
/// missing/extra breeding 18 or orb.
/// LIMITS: WHICH parent of each cross pair breeds first (and thus whose
/// `getBreedOffspring` ran) is RNG — both implementations return the
/// same mule, so the direction-specific branches
/// (Horse.java:194-201 vs Donkey.java:58 horse-branch) are NOT
/// wire-separable; only the pair-level outcome is asserted. The mule/
/// donkey foals carry NO variant data (index 19 is
/// `AbstractChestedHorse.DATA_ID_CHEST` for them — default false →
/// omitted): the type id carries the species proof instead.
async fn sc_equine_cross_breeding_mule_and_donkey(b: &Backend) {
    let a = rig(b, OP_CROSS, [-1.5, 64.0, 2.5]).await;
    // Pens 12 blocks apart — the SmolMC flat template is FINITE
    // (x/z ∈ [−32, 31] — `generator.rs` 182-186); 12 keeps every pen
    // block in bounds AND the worst between-pair parent distance at
    // 10.6 > 8.0 (the partner-discovery range — BreedGoal.java:14).
    pen3(b, -14, 2).await;
    pen3(b, -2, 2).await;
    pen3(b, 10, 2).await;

    // Pair X (cx=-14): horse + donkey. Pair Y (cx=-2): donkey + horse.
    // Pair Z (cx=10): donkey + donkey. Same relative geometry as the
    // lifecycle rig (distance 1.98 — no bbox overlap, inside the breed
    // gate; both wall-clear inside the pen3 interior).
    let (_, hx, _, _) =
        summon_wait_frac(b, &a, "horse", [-13.2, 64.0, 4.2], "{Tame:1b,InLove:600}").await;
    let (_, dx, _, _) =
        summon_wait_frac(b, &a, "donkey", [-11.8, 64.0, 2.8], "{Tame:1b,InLove:600}").await;
    let (_, dy, _, _) =
        summon_wait_frac(b, &a, "donkey", [-1.2, 64.0, 4.2], "{Tame:1b,InLove:600}").await;
    let (_, hy, _, _) =
        summon_wait_frac(b, &a, "horse", [0.2, 64.0, 2.8], "{Tame:1b,InLove:600}").await;
    let (_, dz, _, _) =
        summon_wait_frac(b, &a, "donkey", [10.8, 64.0, 4.2], "{Tame:1b,InLove:600}").await;
    let (_, dz2, _, _) =
        summon_wait_frac(b, &a, "donkey", [12.2, 64.0, 2.8], "{Tame:1b,InLove:600}").await;
    steps(b, SETTLE).await;

    // Preconditions (fresh): all six parents tamed + at the 53.0 base
    // (horse: createBaseHorseAttributes 405-407; donkey:
    // createBaseChestedHorseAttributes 61-63 keeps MAX_HEALTH 53.0).
    let parents = [
        (hx, "X-horse"),
        (dx, "X-donkey"),
        (dy, "Y-donkey"),
        (hy, "Y-horse"),
        (dz, "Z-donkey-1"),
        (dz2, "Z-donkey-2"),
    ];
    for (id, name) in parents {
        assert_tamed_bit(&a, id, &format!("cross-bred parent {name}"));
        let h = meta_float(&a, id, IDX_HEALTH).unwrap_or(f32::NAN);
        assert!(
            (h - 53.0).abs() < 1e-4,
            "vanilla: cross-bred parent {name} starts at the 53.0 base \
             (AbstractHorse.createBaseHorseAttributes 405-407; the chested \
             subclass keeps it — AbstractChestedHorse.java:61-63): got {h}"
        );
    }

    // The breeding window: all three pairs start together, but each
    // pair's goal parity phase depends on its entity ids
    // (`(tickCount + id) % 2` — Mob.serverAiStep 790), so the three
    // breedings land within a few ticks of each other (~58-63 real
    // ticks). Wait until BOTH mules AND the donkey foal are present
    // (positives only — the horse-contamination check is a separate
    // assertion below).
    let m0 = a.mark();
    let horse_kind = crate::vanilla_likeness::vanilla::entity_type("horse");
    let donkey_kind = crate::vanilla_likeness::vanilla::entity_type("donkey");
    let mule_kind = crate::vanilla_likeness::vanilla::entity_type("mule");
    await_event_bulk(
        b,
        &a,
        m0,
        300,
        25,
        "all three cross-breed foals (two mules + one donkey)",
        |ev| added(ev, mule_kind).len() == 2 && added(ev, donkey_kind).len() == 1,
    )
    .await;
    steps(b, 4).await; // offspring attribute-refresh settle
    let all = a.events_since(m0);

    // Exact per-type counts: two mules (the cross pairs), one donkey
    // (the donkey×donkey pair), ZERO horses (no contamination).
    let mules = added(&all, mule_kind);
    let donkeys = added(&all, donkey_kind);
    let horses = added(&all, horse_kind);
    assert_eq!(
        mules.len(),
        2,
        "vanilla: BOTH cross pairs (horse+donkey, donkey+horse) each \
         breed exactly one MULE — Horse.getBreedOffspring 194-201 and \
         Donkey.getBreedOffspring 58 both return MULE for the cross \
         regardless of which parent breeds first: got {}",
        mules.len()
    );
    assert_eq!(
        donkeys.len(),
        1,
        "vanilla: the donkey×donkey pair breeds exactly one DONKEY \
         (Donkey.getBreedOffspring 58 — the partner is not a Horse): \
         got {}",
        donkeys.len()
    );
    assert_eq!(
        horses.len(),
        0,
        "vanilla: no horse foal — the three pairs are horse+donkey, \
         donkey+horse and donkey+donkey; a horse AddEntity would mean \
         cross-pair contamination or a wrong offspring type: got {}",
        horses.len()
    );

    // Per-foal invariants + pen attribution. The two mule foals'
    // ARRIVAL order is RNG (both pairs breed in the same phase band) —
    // attribute each to its pair by its pen footprint instead.
    let mules_in_x = mules.iter().filter(|m| pos_in_pen(m.2, -14.0, 2.0)).count();
    let mules_in_y = mules.iter().filter(|m| pos_in_pen(m.2, -2.0, 2.0)).count();
    assert_eq!(
        (mules_in_x, mules_in_y),
        (1, 1),
        "vanilla: one mule foal per cross pair, attributed by pen — \
         pair X (cx=-14) and pair Y (cx=-2) each produced exactly one \
         (the arrival order within the list is RNG): X got {mules_in_x}, \
         Y got {mules_in_y}"
    );
    let donkeys_in_z = donkeys
        .iter()
        .filter(|d| pos_in_pen(d.2, 10.0, 2.0))
        .count();
    assert_eq!(
        donkeys_in_z, 1,
        "vanilla: the donkey foal is inside the Z pair's pen (cx=10)"
    );
    for (foal, ctx) in [
        (mules[0].1, "a cross-pair mule foal"),
        (mules[1].1, "a cross-pair mule foal"),
        (donkeys[0].1, "the donkey×donkey foal"),
    ] {
        assert_foal_wild_baby_unbred(&a, foal, ctx);
        assert_offspring_health(&a, foal, ctx);
    }
    // Every foal's y is the ground level and its x/z inside its OWN pen
    // (the per-pair attribution above already proved the footprints).
    for m in mules.iter().chain(donkeys.iter()) {
        assert!(
            (m.2[1] - 64.0).abs() < 1e-3,
            "vanilla: the foal spawns at the breeder's ground level \
             (snapTo — Animal.java:220): got {:?}",
            m.2
        );
    }
    // The mule/donkey foals carry no variant index (19 = the chest flag
    // for the chested subclasses — default false → omitted): the type id
    // IS the species proof. (Documented, not asserted.)

    // Exactly three breeding broadcasts (Animal.java:237) — one per
    // pair; the recipient within each pair is RNG.
    let love_total: usize = [hx, dx, dy, hy, dz, dz2]
        .iter()
        .map(|id| {
            event_codes(&all, *id)
                .iter()
                .filter(|c| **c == EVT_IN_LOVE)
                .count()
        })
        .sum();
    assert_eq!(
        love_total,
        3,
        "vanilla: exactly three EntityEvent 18 — one breeding \
         broadcast per pair (Animal.java:237); the NBT love rig emits \
         none at start: got {love_total}\n{}",
        fmt_events(&all)
    );

    // Exactly three ExperienceOrbs (one per breeding), values [1, 7].
    let orb_kind = crate::vanilla_likeness::vanilla::entity_type("experience_orb");
    let orbs = added(&all, orb_kind);
    assert_eq!(
        orbs.len(),
        3,
        "vanilla: each breeding spawns one ExperienceOrb (MOB_DROPS \
         default true — GameRules.java:54; Animal.java:238-240): got {}",
        orbs.len()
    );
    for (i, orb) in orbs.iter().enumerate() {
        assert_orb_value(&all, orb.1, &format!("cross-breed orb #{i}"));
    }
    a.assert_healthy();
}

/// VANILLA: the STERILITY matrix — `world/entity/animal/equine/Mule.java`
/// has NO `canMate` override → it inherits `AbstractHorse.canMate` 850-853
/// which returns **false**: a mule can never find a partner (the
/// BreedGoal partner gate at 75 filters on `canMate`). The HYBRID pairs
/// are blocked from the OTHER side: `Horse.canMate` 187-190 and
/// `Donkey.canMate` 46-49 accept only `partner instanceof Donkey ||
/// partner instanceof Horse` — a Mule is NEITHER (`Mule extends
/// AbstractChestedHorse`, Mule.java:14). `Mule.getBreedOffspring` 55-58
/// (returning a MULE) is DEAD CODE behind the false `canMate`.
/// PATH: four pairs, each in its own pen3 20 blocks apart: (mule+mule),
/// (horse+mule), (donkey+mule), and the CONTROL (horse+horse) — all
/// {Tame:1b,InLove:600} (the identical love precondition for every
/// pair).
/// EXPECT: exactly ONE foal AddEntity total — the CONTROL pair's horse
/// (baby/wild/health-range/its-own-pen-footprint); ZERO mule AddEntities
/// and ZERO donkey AddEntities; exactly ONE EntityEvent 18 (the control
/// breeding broadcast); exactly ONE ExperienceOrb with value [1, 7].
/// WHY: the control pair is the trigger evidence AUTHORING.md demands
/// for a negative: the same rig, the same NBT love precondition, the
/// same adjacency and the same window produce a foal for the horse pair
/// — so the three sterile pairs' silence is attributable to the
/// `canMate` locks (fresh tamed-bit reads prove the love-side
/// preconditions loaded). The 300-tick window covers the control's
/// ~58-61-tick breeding with slack; the sterile pairs' 600-tick NBT love
/// is still alive throughout (no expiry excuse).
/// DETECTS: a mule that CAN breed (a mutant restoring Animal.canMate's
/// class-equality for mules — mule×mule would emit a mule foal); a
/// horse/donkey that accepts a mule partner (the instanceof gates
/// inverted); a control pair that fails to breed (rig failure — would
/// mask the negatives as vacuous).
/// LIMITS: the love STATE has no wire surface (plain field —
/// Animal.java:49); the NBT `InLove` load path (Animal.java:112) + the
/// control's breeding outcome carry the precondition. Natural-spawn
/// pollution inside the window is the shared flat-world risk documented
/// for every exact-count scenario in this suite.
async fn sc_mule_and_hybrid_breeding_impossible(b: &Backend) {
    let a = rig(b, OP_STERILE, [-13.5, 64.0, 2.5]).await;
    // Pens 12 blocks apart — the SmolMC flat template is FINITE
    // (x/z ∈ [−32, 31] — `generator.rs` 182-186); 12 keeps every pen
    // block in bounds AND the worst between-pair parent distance at
    // 10.6 > 8.0 (the partner-discovery range — BreedGoal.java:14).
    pen3(b, -26, 2).await;
    pen3(b, -14, 2).await;
    pen3(b, -2, 2).await;
    pen3(b, 10, 2).await;

    // Pair M (cx=-26): mule+mule. Pair HM (cx=-14): horse+mule.
    // Pair DM (cx=-2): donkey+mule. Pair C (cx=10): horse+horse control.
    let (_, m1, _, _) =
        summon_wait_frac(b, &a, "mule", [-25.2, 64.0, 4.2], "{Tame:1b,InLove:600}").await;
    let (_, m2, _, _) =
        summon_wait_frac(b, &a, "mule", [-23.8, 64.0, 2.8], "{Tame:1b,InLove:600}").await;
    let (_, h3, _, _) =
        summon_wait_frac(b, &a, "horse", [-13.2, 64.0, 4.2], "{Tame:1b,InLove:600}").await;
    let (_, m3, _, _) =
        summon_wait_frac(b, &a, "mule", [-11.8, 64.0, 2.8], "{Tame:1b,InLove:600}").await;
    let (_, d5, _, _) =
        summon_wait_frac(b, &a, "donkey", [-1.2, 64.0, 4.2], "{Tame:1b,InLove:600}").await;
    let (_, m4, _, _) =
        summon_wait_frac(b, &a, "mule", [0.2, 64.0, 2.8], "{Tame:1b,InLove:600}").await;
    let (_, c1, _, _) =
        summon_wait_frac(b, &a, "horse", [10.8, 64.0, 4.2], "{Tame:1b,InLove:600}").await;
    let (_, c2, _, _) =
        summon_wait_frac(b, &a, "horse", [12.2, 64.0, 2.8], "{Tame:1b,InLove:600}").await;
    steps(b, SETTLE).await;

    // Preconditions (fresh): all eight parents tamed (the NBT `Tame`
    // loaded — AbstractHorse.java:846) + at the 53.0 base (the mule
    // included — createBaseChestedHorseAttributes 61-63).
    let parents = [
        (m1, "M-mule-1"),
        (m2, "M-mule-2"),
        (h3, "HM-horse"),
        (m3, "HM-mule"),
        (d5, "DM-donkey"),
        (m4, "DM-mule"),
        (c1, "C-horse-1"),
        (c2, "C-horse-2"),
    ];
    for (id, name) in parents {
        assert_tamed_bit(&a, id, &format!("sterility-matrix parent {name}"));
        let h = meta_float(&a, id, IDX_HEALTH).unwrap_or(f32::NAN);
        assert!(
            (h - 53.0).abs() < 1e-4,
            "vanilla: sterility-matrix parent {name} starts at the 53.0 \
             base: got {h}"
        );
    }

    // The window: the control pair breeds ~58-61 ticks in; the sterile
    // pairs must stay silent for the whole 300 (their love is alive
    // until ~600 — no expiry excuse).
    let m0 = a.mark();
    let horse_kind = crate::vanilla_likeness::vanilla::entity_type("horse");
    let mule_kind = crate::vanilla_likeness::vanilla::entity_type("mule");
    let donkey_kind = crate::vanilla_likeness::vanilla::entity_type("donkey");
    await_event_bulk(
        b,
        &a,
        m0,
        300,
        25,
        "the control-pair foal AddEntity",
        |ev| !added(ev, horse_kind).is_empty(),
    )
    .await;
    // Slack for the phase-delayed pairs: a build where a sterile pair
    // COULD breed would emit its foal within a few ticks of the control
    // (~58-63 real ticks); 40 extra ticks cover every parity phase.
    steps(b, 40).await;
    steps(b, 4).await; // offspring attribute-refresh settle
    let all = a.events_since(m0);

    // The control foal + the sterility negatives.
    let horses = added(&all, horse_kind);
    assert_eq!(
        horses.len(),
        1,
        "vanilla: the CONTROL horse pair breeds exactly one foal — the \
         rig is alive (a zero here would make every negative below \
         vacuous): got {}",
        horses.len()
    );
    assert_eq!(
        added(&all, mule_kind).len(),
        0,
        "vanilla: NO mule foal — the mule+mule pair is sterile \
         (`AbstractHorse.canMate` 850-853 false, inherited by Mule.java) \
         and the horse+mule / donkey+mule pairs are blocked from the \
         other side (Horse.canMate 187-190 / Donkey.canMate 46-49 — a \
         mule is neither Donkey nor Horse, Mule.java:14)"
    );
    assert_eq!(
        added(&all, donkey_kind).len(),
        0,
        "vanilla: no donkey foal — the only donkey-capable pair is the \
         DM pair (donkey+mule), blocked by the same instanceof gates"
    );
    let foal = horses[0].1;
    assert_foal_wild_baby_unbred(&a, foal, "the sterility-matrix control foal");
    assert_offspring_health(&a, foal, "the sterility-matrix control foal");
    assert_pos_in_pen(horses[0].2, 10.0, 2.0, "the sterility-matrix control foal");

    // Exactly one breeding broadcast (the control) + one orb.
    let love_total: usize = [c1, c2]
        .iter()
        .map(|id| {
            event_codes(&all, *id)
                .iter()
                .filter(|c| **c == EVT_IN_LOVE)
                .count()
        })
        .sum();
    assert_eq!(
        love_total, 1,
        "vanilla: exactly one EntityEvent 18 — the control pair's \
         breeding broadcast (Animal.java:237); the sterile pairs emit \
         none (no breeding): got {love_total}"
    );
    let orb_kind = crate::vanilla_likeness::vanilla::entity_type("experience_orb");
    let orbs = added(&all, orb_kind);
    assert_eq!(
        orbs.len(),
        1,
        "vanilla: exactly one ExperienceOrb — the control breeding \
         (Animal.java:238-240): got {}",
        orbs.len()
    );
    assert_orb_value(&all, orbs[0].1, "the sterility-matrix control orb");
    a.assert_healthy();
}

dual! {
    equine_cross_breeding_mule_and_donkey / stock_equine_cross_breeding_mule_and_donkey => sc_equine_cross_breeding_mule_and_donkey();
    mule_and_hybrid_breeding_impossible / stock_mule_and_hybrid_breeding_impossible => sc_mule_and_hybrid_breeding_impossible();
}
