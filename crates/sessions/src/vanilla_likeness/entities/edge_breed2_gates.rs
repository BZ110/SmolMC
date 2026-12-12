//! `canParent` clause isolation (the TAME clause, the VEHICLE clause via
//! a live mount) and the undead-horse breeding impossibility (zombie +
//! skeleton pairs vs a horse control). Awaiting validation.
//!
//! The full source inventory lives in `edge_breed2_support` (module doc).
//! Same NBT love rig as the sibling files; one `pen3` per pair, pairs 20
//! blocks apart (partner range 8 — no cross-pair contamination).
use super::edge_breed2_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;

const OP_TAME: &str = "B2Tame";
const OP_VEH: &str = "B2Vehicle";
const OP_UNDEAD: &str = "B2Undead";

/// VANILLA: `world/entity/animal/equine/AbstractHorse.java:855-857` —
/// `canParent` clause 3: `isTamed()`. `Horse.canMate` 187-190 requires
/// `this.canParent() && ((AbstractHorse) partner).canParent()` — the tame
/// gate is BOTH-SIDES like every canParent clause. The untamed side's
/// state IS wire-observable: the tamed flag is bit 0x02 of index 18
/// (`AbstractHorse.FLAG_TAME` 123, set only via `setTamed` 215-217 —
/// `tameWithName` 746-755 or the `Tame` NBT 846) — an NBT-less summon
/// keeps the default 0 → the index-18 entry is OMITTED (dirty-only sync)
/// → the fresh read is 0.
/// `world/entity/animal/Animal.java:110-114` — the `InLove` NBT load
/// applies to an UNtamed horse too (the field is read regardless) →
/// U1 is in love but untamed: the ONLY failing clause.
/// `world/entity/ai/goal/BreedGoal.java:34-42,66-82` — without a
/// `canMate`-passing partner no goal can start.
/// PATH: pair U (pen3 cx=2): U1 `{InLove:600}` (untamed) + U2
/// `{Tame:1b,InLove:600}` adjacent; pair C control (pen3 cx=22): two
/// `{Tame:1b,InLove:600}` horses → the control breeds.
/// EXPECT: U1's fresh index-18 read shows 0x02 CLEAR (the untamed
/// precondition, observed) while U2's shows it SET; the 200-tick window
/// contains exactly ONE foal AddEntity — the control's (inside the C
/// pen, baby/wild/health-range); ZERO foals attributable to the U pair
/// (the single foal is in the C pen footprint — the 20-block-separated
/// pen footprints are disjoint); exactly one EntityEvent 18 (the
/// control breeding); one ExperienceOrb with value [1, 7].
/// WHY: U1 fails EXACTLY ONE observable clause (untamed) — every other
/// canParent clause holds by construction (NBT love, adult, 53.0 ≥ 53.0,
/// not vehicle/passenger) — so the U pair's silence is attributable to
/// the tame clause; the control pair is the required positive trigger
/// evidence (AUTHORING.md: a negative needs the trigger proven in the
/// same scenario).
/// DETECTS: an untamed-but-in-love pair breeding (a canParent mutant
/// dropping isTamed); a control pair that fails to breed (rig failure —
/// would make the negative vacuous); a wrong foal type/position.
/// LIMITS: the love state has no wire surface (plain field —
/// Animal.java:49); the NBT load path + the control outcome carry it.
async fn sc_canparent_tame_clause_and_control(b: &Backend) {
    let a = rig(b, OP_TAME, [2.5, 64.0, 2.5]).await;
    pen3(b, 2, 2).await;
    pen3(b, 22, 2).await;

    // Pair U: U1 untamed + in love (the clause-isolating fixture); U2
    // fully qualified. Pair C: the control.
    let (_, u1, _, _) = summon_wait_frac(b, &a, "horse", [2.8, 64.0, 4.2], "{InLove:600}").await;
    let (_, u2, _, _) =
        summon_wait_frac(b, &a, "horse", [4.2, 64.0, 2.8], "{Tame:1b,InLove:600}").await;
    let (_, c1, _, _) =
        summon_wait_frac(b, &a, "horse", [22.8, 64.0, 4.2], "{Tame:1b,InLove:600}").await;
    let (_, c2, _, _) =
        summon_wait_frac(b, &a, "horse", [24.2, 64.0, 2.8], "{Tame:1b,InLove:600}").await;
    steps(b, SETTLE).await;

    // Preconditions (fresh): U1 UNTAMED (0x02 clear — the observable
    // clause), U2/C1/C2 tamed, all four at the 53.0 base.
    let u1_flags = horse_flags(&a, u1).unwrap_or(0);
    assert!(
        u1_flags & HORSE_FLAG_TAME == 0,
        "vanilla: U1 is UNTAMED — the Tame NBT is absent and nothing \
         tamed it (AbstractHorse.java:846/215-217); the fresh index-18 \
         read is the observable precondition for the clause test: flags \
         = {u1_flags:#010b}"
    );
    assert_tamed_bit(&a, u2, "tame-clause parent U2");
    assert_tamed_bit(&a, c1, "tame-clause control C1");
    assert_tamed_bit(&a, c2, "tame-clause control C2");
    for (id, name) in [(u1, "U1"), (u2, "U2"), (c1, "C1"), (c2, "C2")] {
        let h = meta_float(&a, id, IDX_HEALTH).unwrap_or(f32::NAN);
        assert!(
            (h - 53.0).abs() < 1e-4,
            "vanilla: tame-clause parent {name} starts at the 53.0 base: \
             got {h}"
        );
    }

    // The window: the control breeds ~58-61 ticks in; the U pair must
    // stay silent for the whole 200 (their NBT love is alive until
    // ~600 — no expiry excuse).
    let m0 = a.mark();
    let horse_kind = crate::vanilla_likeness::vanilla::entity_type("horse");
    await_event_bulk(
        b,
        &a,
        m0,
        200,
        25,
        "the control-pair foal AddEntity",
        |ev| !added(ev, horse_kind).is_empty(),
    )
    .await;
    steps(b, 40).await; // slack for the phase-delayed U pair (a buggy
    // build would breed within a few ticks)
    steps(b, 4).await; // offspring attribute-refresh settle
    let all = a.events_since(m0);

    let horses = added(&all, horse_kind);
    assert_eq!(
        horses.len(),
        1,
        "vanilla: the CONTROL pair breeds exactly one foal (the rig is \
         alive); the untamed+in-love U1 must NOT breed with the qualified \
         U2 — canParent's isTamed clause (AbstractHorse.java:856) gates \
         canMate both ways (Horse.java:188-190; BreedGoal.java:75): got {}",
        horses.len()
    );
    // The single foal belongs to the CONTROL pen (the U-pen footprints
    // are disjoint — 20 blocks apart): no foal in the U pen.
    assert!(
        pos_in_pen(horses[0].2, 22.0, 2.0),
        "vanilla: the only foal is inside the CONTROL pen (cx=22) — the \
         U pair (pen cx=2) produced nothing: got {:?}",
        horses[0].2
    );
    assert!(!pos_in_pen(horses[0].2, 2.0, 2.0));
    assert_foal_wild_baby_unbred(&a, horses[0].1, "the tame-clause control foal");
    assert_offspring_health(&a, horses[0].1, "the tame-clause control foal");

    // Exactly one breeding broadcast (the control) + one orb.
    let love_total: usize = [u1, u2, c1, c2]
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
         breeding broadcast (Animal.java:237); the U pair emits none: \
         got {love_total}"
    );
    let orb_kind = crate::vanilla_likeness::vanilla::entity_type("experience_orb");
    let orbs = added(&all, orb_kind);
    assert_eq!(
        orbs.len(),
        1,
        "vanilla: exactly one ExperienceOrb — the control breeding: got {}",
        orbs.len()
    );
    assert_orb_value(&all, orbs[0].1, "the tame-clause control orb");
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/equine/AbstractHorse.java:855-857` —
/// `canParent` clause 1 (`!isVehicle()`). SCOPE (gate-1 fix R-4): this
/// scenario exercises the VEHICLE leg ONLY — clause 2 (`!isPassenger()`,
/// the horse-as-passenger leg) is NOT exercised here (exotic for horses;
/// deferred in the area doc's Not-covered list). The clause is enforced
/// at GOAL START: `BreedGoal.canUse` 34-42 →
/// `getFreePartner` 66-82 filters candidates through `canMate`
/// (`Horse.canMate` 187-190: both sides' `canParent`) — a ridden horse
/// fails `canParent`, so NO goal can start while it is mounted.
/// ENFORCEMENT POINT (the stock1-run finding, trap 10):
/// `canContinueToUse` 44-47 checks ONLY `partner.isAlive() &&
/// partner.isInLove() && loveTime < 60 && !partner.isPanicking()` — it
/// does NOT re-validate `canMate`/`canParent`. The stock1 run observed a
/// mid-goal mount NOT preventing the breeding (the foal appeared while
/// the player rode the parent) — so this scenario mounts BEFORE either
/// side can love, which makes the goal-start gate the deterministic
/// enforcement point:
/// - feed W1 first (love #1 — W1's OWN goal still cannot start:
///   `canMate(W1,W2)` needs BOTH `canParent`, and W2 fails its own
///   `isInLove` clause until its feed),
/// - clear the hand + mount W1 (empty-hand interact — the tamed NBT
///   horse mounts; `SetPassengers` is the action evidence),
/// - feed W2 (love #2 — now both sides love, but W1 is a vehicle:
///   `canMate` fails both ways AT START, so no goal ever runs).
/// The mount is a REAL action with wire evidence: an empty-hand interact
/// on a tamed adult reaches `doPlayerRide` (`Horse.mobInteract` 164-185:
/// empty hand → `super.mobInteract` → `Animal.mobInteract` 143-174 →
/// `AbstractHorse.mobInteract` 674-702 → `doPlayerRide` 519-528 →
/// `player.startRiding`) → the `ClientboundSetPassengersPacket`
/// (vehicle + passenger array — `edge_ride_support::set_passengers_events`
/// decode) proves the ride.
/// PATH: pen3 (cx=2) hosts the player + W1 `{Tame:1b}` + W2 `{Tame:1b}`
/// (NO InLove NBT — love comes from the two feeds, in the order above);
/// the control pair (pen3 cx=22) carries the NBT love rig and breeds on
/// schedule.
/// EXPECT: feed W1: consumed + eat sound + exactly one 18 on W1 (health
/// stays 53.0 — the heal gate skips at full health); the mount
/// SetPassengers observed; feed W2: consumed + eat sound + exactly one
/// 18 on W2; then the window contains exactly ONE foal AddEntity — the
/// control's (inside the C pen, baby/wild/health-range) — and ZERO for
/// the W pair (fresh: the W pair emits NO EntityEvent 18 inside the
/// window — no breeding broadcast; W1's tamed bit still set after the
/// mount + window); exactly one EntityEvent 18 total (the control
/// breeding, Animal.java:237); one ExperienceOrb with value [1, 7].
/// WHY: the mount packet is the positive trigger evidence for the
/// vehicle state (the clause has no dedicated wire field — `isVehicle`
/// derives from the passenger list the packet carries); the two feed 18s
/// prove both sides love (the clause's only rival satisfier); the
/// control pair is the rig-alive proof. Timing calibration (the stock1
/// run): the control breeds ~m0+41..60; a build missing the `!isVehicle`
/// clause would start W1's goal at feed #2 and breed ~m0+55..100 — the
/// post-await slack (80 ticks) covers BOTH inside the scan window, and
/// the W pair's love (~600 from the feeds) is alive across the whole
/// scan (no expiry excuse).
/// DETECTS: a ridden pair breeding at goal start (a canParent mutant
/// dropping the isVehicle/isPassenger clauses — the mutant foal lands
/// inside the scan window and breaks the exact count); a mount that
/// silently fails (the SetPassengers wait panics — no vacuous pass); a
/// control failure (vacuity mask); a feed that fails to emit 18.
/// LIMITS: the CONTINUATION leg (a goal already running when the mount
/// happens) is NOT asserted — `canContinueToUse` 44-47 does not
/// re-validate `canMate` (trap 10), and a deterministic witness would
/// need a guaranteed goal-start-before-mount ordering that the parity/
/// sweep latencies do not give (recorded, not guessed). The player stays
/// mounted at the end (`assert_healthy` covers the connection; the
/// dismount plumbing belongs to the `edge_ride` slice).
async fn sc_canparent_vehicle_clause_mount_blocks(b: &Backend) {
    let a = rig(b, OP_VEH, [2.5, 64.0, 2.5]).await;
    pen3(b, 2, 2).await;
    pen3(b, 22, 2).await;

    // The W pair: tamed but NOT in love (no InLove NBT — love comes from
    // the two feeds, in the order that keeps the goal-start gate the
    // deterministic enforcement point). The control: the NBT love rig.
    let (_, w1, _, _) = summon_wait_frac(b, &a, "horse", [2.8, 64.0, 4.2], "{Tame:1b}").await;
    let (_, w2, _, _) = summon_wait_frac(b, &a, "horse", [4.2, 64.0, 2.8], "{Tame:1b}").await;
    let (_, c1, _, _) =
        summon_wait_frac(b, &a, "horse", [22.8, 64.0, 4.2], "{Tame:1b,InLove:600}").await;
    let (_, c2, _, _) =
        summon_wait_frac(b, &a, "horse", [24.2, 64.0, 2.8], "{Tame:1b,InLove:600}").await;
    steps(b, SETTLE).await;
    assert_tamed_bit(&a, w1, "vehicle-clause parent W1");
    assert_tamed_bit(&a, w2, "vehicle-clause parent W2");
    assert_tamed_bit(&a, c1, "vehicle-clause control C1");
    assert_tamed_bit(&a, c2, "vehicle-clause control C2");
    for (id, name) in [(w1, "W1"), (w2, "W2")] {
        let h = meta_float(&a, id, IDX_HEALTH).unwrap_or(f32::NAN);
        assert!(
            (h - 53.0).abs() < 1e-4,
            "vanilla: vehicle-clause parent {name} starts at the 53.0 \
             base: got {h}"
        );
    }

    // Feed W1 FIRST (love #1). W1's own goal still cannot start:
    // `canMate(W1,W2)` needs BOTH `canParent`, and W2 fails its own
    // `isInLove` clause until its feed (AbstractHorse.java:856).
    inventory(b, &a, OP_VEH, &[(0, "golden_carrot", 2)]).await;
    let m1 = a.mark();
    let ev1 = feed(b, &a, m1, w1).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: golden_carrot #1 is consumed 1 (the love branch — \
         AbstractHorse.java:479-482 → fedFood 440)"
    );
    assert_one_eat_sound(
        &ev1,
        "entity.horse.eat",
        "the vehicle-clause love feed #1 (W1)",
    );
    let codes1 = event_codes(&ev1, w1);
    assert_eq!(
        codes1.iter().filter(|c| **c == EVT_IN_LOVE).count(),
        1,
        "vanilla: feed #1 puts W1 in love — exactly one EntityEvent 18 \
         (AbstractHorse.java:479-482 → Animal.setInLove 182-189): \
         {codes1:?}"
    );
    let w1_h = meta_float(&a, w1, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (w1_h - 53.0).abs() < 1e-4,
        "vanilla: W1 is at full health (53.0) — the heal gate skips \
         (AbstractHorse.java:493-496), so the love branch is the feed's \
         only itemUsed source: got {w1_h}"
    );

    // Clear the hand (a held golden_carrot would FEED instead of mount —
    // Horse.mobInteract 170-173), then mount W1: the SetPassengers
    // packet is the action evidence.
    clear(b, &a, OP_VEH).await;
    let rider = a.entity();
    let m2 = a.mark();
    poke(b, &a, w1).await;
    await_passengers(b, &a, m2, w1, &[rider], 10, "the mount onto W1").await;

    // Feed W2 (love #2) — NOW both sides love, but W1 is a vehicle:
    // `canMate` fails both ways AT GOAL START (canParent's `!isVehicle()`
    // clause — AbstractHorse.java:856; Horse.canMate 188-190) → no goal
    // ever runs for the W pair.
    inventory(b, &a, OP_VEH, &[(0, "golden_carrot", 1)]).await;
    let m3 = a.mark();
    let ev2 = feed(b, &a, m3, w2).await;
    assert_eq!(
        slot(&a, 36).count,
        0,
        "vanilla: golden_carrot #2 is consumed 1 (the love branch — \
         AbstractHorse.java:479-482)"
    );
    assert_one_eat_sound(
        &ev2,
        "entity.horse.eat",
        "the vehicle-clause love feed #2 (W2)",
    );
    let codes2 = event_codes(&ev2, w2);
    assert_eq!(
        codes2.iter().filter(|c| **c == EVT_IN_LOVE).count(),
        1,
        "vanilla: feed #2 puts W2 in love — exactly one EntityEvent 18: \
         {codes2:?}"
    );

    // The window: the control breeds ~m0+41..60 (stock1 calibration); a
    // build missing the `!isVehicle` clause would start W1's goal at
    // feed #2 and breed ~m0+55..100 — the post-await slack (80) covers
    // BOTH inside the scan window. The W pair's love (~600 from the two
    // feeds) is alive across the whole scan — no expiry excuse.
    let m0 = a.mark();
    let horse_kind = crate::vanilla_likeness::vanilla::entity_type("horse");
    await_event_bulk(
        b,
        &a,
        m0,
        200,
        25,
        "the control-pair foal AddEntity",
        |ev| !added(ev, horse_kind).is_empty(),
    )
    .await;
    steps(b, 80).await; // slack — a clause-free build's W-pair foal
    // lands inside the scan window too
    steps(b, 4).await; // offspring attribute-refresh settle
    let all = a.events_since(m0);
    let horses = added(&all, horse_kind);
    assert_eq!(
        horses.len(),
        1,
        "vanilla: exactly one foal in the window — the CONTROL's; the \
         ridden W1 must NOT breed with the qualified, in-love W2: the \
         `!isVehicle()` clause (AbstractHorse.java:856) gates canMate \
         both ways AT GOAL START (BreedGoal.java:34-42/66-82; Horse.canMate \
         188-190) and both sides love (the two feed 18s above): got {}",
        horses.len()
    );
    assert!(
        pos_in_pen(horses[0].2, 22.0, 2.0),
        "vanilla: the only foal is inside the CONTROL pen (cx=22) — the \
         W pair (pen cx=2) produced nothing: got {:?}",
        horses[0].2
    );
    assert_foal_wild_baby_unbred(&a, horses[0].1, "the vehicle-clause control foal");
    assert_offspring_health(&a, horses[0].1, "the vehicle-clause control foal");

    // The W pair emitted NO EntityEvent 18 inside the window (no
    // breeding broadcast — Animal.java:237 never ran for them); the
    // control emitted exactly one. Fresh post-window read: the mount +
    // window never untamed W1.
    let love_total: usize = [w1, w2, c1, c2]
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
        1,
        "vanilla: exactly one EntityEvent 18 in the window — the \
         control pair's breeding broadcast (Animal.java:237); the W pair \
         (both in love since the feeds, one mounted) emits none — the \
         goal never started: got {love_total}\n{}",
        fmt_events(&all)
    );
    assert_tamed_bit(&a, w1, "W1 after the mounted blocked window");

    let orb_kind = crate::vanilla_likeness::vanilla::entity_type("experience_orb");
    let orbs = added(&all, orb_kind);
    assert_eq!(
        orbs.len(),
        1,
        "vanilla: exactly one ExperienceOrb — the control breeding \
         (Animal.java:238-240): got {}",
        orbs.len()
    );
    assert_orb_value(&all, orbs[0].1, "the vehicle-clause control orb");
    a.assert_healthy();
}

/// VANILLA: the UNDEAD-HORSE breeding impossibility — two independent
/// locks, verified per species:
/// - ZOMBIE horse: `canFallInLove` FALSE (`ZombieHorse.java:122-125`) —
///   no love via any item path; AND its food is red mushroom only
///   (`isFood` 186-189 = `#minecraft:zombie_horse_food` —
///   `unz/data/minecraft/tags/item/zombie_horse_food.json`; the love
///   items golden carrot/apple are NOT food for it); AND — the lock this
///   scenario actually exercises — `canMate` is the `AbstractHorse` base
///   850-853 FALSE (no override): even the NBT `InLove` rig
///   (`Animal.readAdditionalSaveData` 112 — which BYPASSES
///   `canFallInLove`, the field is read verbatim) finds NO partner
///   (`BreedGoal.getFreePartner` 75 filters on `canMate`) →
///   `getBreedOffspring` 118-120 (returning a ZOMBIE_HORSE) is DEAD
///   CODE.
/// - SKELETON horse: `canMate` is the base FALSE (no override) → the
///   same partner lock with the same NBT rig; `getBreedOffspring`
///   170-173 (SKELETON_HORSE) is dead code. (Its `mobInteract` 175-177
///   PASS-while-untamed and empty `addBehaviourGoals` 63-64 are beside
///   the point: the NBT `Tame` load bypasses the interaction gate, and
///   the BreedGoal is registered by the base `registerGoals` 161 for
///   every AbstractHorse subclass.)
/// FIRE fixture: `zombie_horse` IS in `unz/data/minecraft/tags/entity_
/// type/burn_in_daylight.json` (the `edge_tame2` trap-17 sun-burn) —
/// the inline-summon + immediate `effect give … fire_resistance`
/// pattern (frozen server → the effect lands before the first tick;
/// `hurtServer` nullifies every on_fire tick) keeps the zombie horses
/// alive and undamaged (25.0 — `ZombieHorse.createAttributes` 53-55).
/// `skeleton_horse` is NOT in the tag → no fixture needed (15.0 —
/// `SkeletonHorse.createAttributes` 47-49).
/// PATH: zombie pair + skeleton pair + horse control, one pen3 each
/// (20 blocks apart), all {Tame:1b,InLove:600}.
/// EXPECT: exactly ONE foal AddEntity — the control's (inside the C
/// pen, baby/wild/health-range); ZERO zombie_horse AddEntities; ZERO
/// skeleton_horse AddEntities; fresh tamed-bit reads on all four undead
/// parents (the NBT `Tame` loaded — the interaction gate is bypassed);
/// zombie health 25.0 ×2 and skeleton health 15.0 ×2 (the fire fixture
/// + the attribute bases — zero hidden damage); exactly one
/// EntityEvent 18 (the control breeding); one ExperienceOrb [1, 7].
/// WHY: the control pair carries the required positive trigger evidence
/// (the same rig breeds for horses); the undead pairs share the EXACT
/// same NBT preconditions (fresh tamed reads prove they loaded), so
/// their silence is attributable to the `canMate` locks — not to a
/// missing precondition. The NBT rig deliberately bypasses
/// `canFallInLove` (the zombie's false override gates the ITEM path,
/// not the NBT read) so the exercised lock is the `canMate` one.
/// DETECTS: a zombie or skeleton horse foal (either lock inverted —
/// `canMate`, `canFallInLove`, or the `getBreedOffspring` dead code
/// becoming reachable); a control failure (vacuity mask); a sun-burned
/// zombie horse faking the negative (the 25.0 precondition legs).
/// LIMITS: the love state has no wire surface (plain field —
/// Animal.java:49); the NBT load + the control outcome carry it. The
/// golden-apple-on-zombie-horse food-refusal leg is NOT here (it routes
/// to `doPlayerRide` — the mount path — and the zombie-horse food tag
/// belongs to the `edge_tame2` feeding coverage).
async fn sc_undead_horse_breeding_impossible(b: &Backend) {
    let a = rig(b, OP_UNDEAD, [-1.5, 64.0, 2.5]).await;
    // Pens 12 blocks apart — the SmolMC flat template is FINITE
    // (x/z ∈ [−32, 31] — `generator.rs` 182-186); 12 keeps every pen
    // block in bounds AND the worst between-pair parent distance at
    // 10.6 > 8.0 (the partner-discovery range — BreedGoal.java:14).
    pen3(b, -14, 2).await;
    pen3(b, -2, 2).await;
    pen3(b, 10, 2).await;

    // The zombie pair (cx=-14): INLINE summons (no per-summon AddEntity wait) so
    // the fire-resistance effect lands before any game tick runs between
    // them — the proven edge_tame2 trap-17 fixture. Both summons + the
    // effect are chat commands on the frozen server; the effect's
    // selector now matches BOTH zombie horses → success.multiple.
    let zombie_kind = crate::vanilla_likeness::vanilla::entity_type("zombie_horse");
    let m_z = a.mark();
    cmd(
        b,
        &a,
        &format!(
            "summon minecraft:zombie_horse {} {} {} {{Tame:1b,InLove:600}}",
            frac_coord(-13.2),
            frac_coord(64.0),
            frac_coord(4.2)
        ),
        "commands.summon.success",
    )
    .await;
    cmd(
        b,
        &a,
        &format!(
            "summon minecraft:zombie_horse {} {} {} {{Tame:1b,InLove:600}}",
            frac_coord(-11.8),
            frac_coord(64.0),
            frac_coord(2.8)
        ),
        "commands.summon.success",
    )
    .await;
    cmd(
        b,
        &a,
        "effect give @e[type=minecraft:zombie_horse] minecraft:fire_resistance 10000 0 true",
        "commands.effect.give.success.multiple",
    )
    .await;
    let ev_z = await_event(b, &a, m_z, 10, "the two zombie_horse AddEntities", |ev| {
        added(ev, zombie_kind).len() == 2
    })
    .await;
    let z_adds = added(&ev_z, zombie_kind);
    let (z1, z2) = (z_adds[0].1, z_adds[1].1);

    // The skeleton pair (cx=-2) + the control (cx=10) — normal frac
    // summons.
    let (_, s1, _, _) = summon_wait_frac(
        b,
        &a,
        "skeleton_horse",
        [-1.2, 64.0, 4.2],
        "{Tame:1b,InLove:600}",
    )
    .await;
    let (_, s2, _, _) = summon_wait_frac(
        b,
        &a,
        "skeleton_horse",
        [0.2, 64.0, 2.8],
        "{Tame:1b,InLove:600}",
    )
    .await;
    let (_, c1, _, _) =
        summon_wait_frac(b, &a, "horse", [10.8, 64.0, 4.2], "{Tame:1b,InLove:600}").await;
    let (_, c2, _, _) =
        summon_wait_frac(b, &a, "horse", [12.2, 64.0, 2.8], "{Tame:1b,InLove:600}").await;
    steps(b, SETTLE).await;

    // Preconditions (fresh): all four undead parents tamed (the NBT
    // `Tame` loaded — AbstractHorse.java:846; the skeleton's
    // PASS-while-untamed interaction gate is bypassed by the flag) +
    // the exact attribute bases (the zombie pair proves the fire fixture
    // landed — zero burn damage; the skeleton pair needs none).
    for (id, name) in [(z1, "Z1"), (z2, "Z2")] {
        assert_tamed_bit(&a, id, &format!("undead parent {name}"));
        let h = meta_float(&a, id, IDX_HEALTH).unwrap_or(f32::NAN);
        assert!(
            (h - 25.0).abs() < 1e-4,
            "vanilla: zombie horse {name} is at the 25.0 base \
             (ZombieHorse.createAttributes 53-55) with ZERO burn damage — \
             the fire-resistance fixture landed before the first tick \
             (edge_tame2 trap-17 pattern): got {h}"
        );
    }
    for (id, name) in [(s1, "S1"), (s2, "S2")] {
        assert_tamed_bit(&a, id, &format!("undead parent {name}"));
        let h = meta_float(&a, id, IDX_HEALTH).unwrap_or(f32::NAN);
        assert!(
            (h - 15.0).abs() < 1e-4,
            "vanilla: skeleton horse {name} is at the 15.0 base \
             (SkeletonHorse.createAttributes 47-49): got {h}"
        );
    }
    assert_tamed_bit(&a, c1, "undead-control C1");
    assert_tamed_bit(&a, c2, "undead-control C2");

    // The window: the control breeds ~58-61 ticks in; the undead pairs
    // must stay silent for the whole 200 + slack (their NBT love is
    // alive until ~600 — no expiry excuse).
    let m0 = a.mark();
    let horse_kind = crate::vanilla_likeness::vanilla::entity_type("horse");
    let skeleton_kind = crate::vanilla_likeness::vanilla::entity_type("skeleton_horse");
    await_event_bulk(
        b,
        &a,
        m0,
        200,
        25,
        "the control-pair foal AddEntity",
        |ev| !added(ev, horse_kind).is_empty(),
    )
    .await;
    steps(b, 40).await; // slack for the phase-delayed undead pairs
    steps(b, 4).await; // offspring attribute-refresh settle
    let all = a.events_since(m0);

    let horses = added(&all, horse_kind);
    assert_eq!(
        horses.len(),
        1,
        "vanilla: the CONTROL pair breeds exactly one foal (the rig is \
         alive — a zero here would make both negatives vacuous): got {}",
        horses.len()
    );
    assert!(
        pos_in_pen(horses[0].2, 10.0, 2.0),
        "vanilla: the only foal is inside the CONTROL pen (cx=10): got {:?}",
        horses[0].2
    );
    assert_foal_wild_baby_unbred(&a, horses[0].1, "the undead-impossible control foal");
    assert_offspring_health(&a, horses[0].1, "the undead-impossible control foal");
    assert_eq!(
        added(&all, zombie_kind).len(),
        0,
        "vanilla: NO zombie_horse foal — the zombie pair is locked twice \
         over (`canFallInLove` false ZombieHorse.java:122-125 for the \
         item path; the NBT rig bypasses that but `canMate` is the \
         AbstractHorse base false — 850-853, no override → no partner \
         → getBreedOffspring 118-120 dead code)"
    );
    assert_eq!(
        added(&all, skeleton_kind).len(),
        0,
        "vanilla: NO skeleton_horse foal — `canMate` is the AbstractHorse \
         base false (850-853, no override) → getBreedOffspring 170-173 \
         dead code behind the same partner lock"
    );

    // Exactly one breeding broadcast (the control) + one orb.
    let love_total: usize = [z1, z2, s1, s2, c1, c2]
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
         breeding broadcast (Animal.java:237); the undead pairs emit \
         none: got {love_total}"
    );
    let orb_kind = crate::vanilla_likeness::vanilla::entity_type("experience_orb");
    let orbs = added(&all, orb_kind);
    assert_eq!(
        orbs.len(),
        1,
        "vanilla: exactly one ExperienceOrb — the control breeding: got {}",
        orbs.len()
    );
    assert_orb_value(&all, orbs[0].1, "the undead-impossible control orb");
    a.assert_healthy();
}

dual! {
    canparent_tame_clause_and_control / stock_canparent_tame_clause_and_control => sc_canparent_tame_clause_and_control();
    canparent_vehicle_clause_mount_blocks / stock_canparent_vehicle_clause_mount_blocks => sc_canparent_vehicle_clause_mount_blocks();
    undead_horse_breeding_impossible / stock_undead_horse_breeding_impossible => sc_undead_horse_breeding_impossible();
}
