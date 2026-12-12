//! Equine breeding core (horse×horse): the full breeding lifecycle off the
//! NBT love rig, the `canParent` HEALTH-clause isolation with its heal
//! repair, and the `isInLove` BOTH-SIDES clause ordering. Awaiting
//! validation.
//!
//! The full source inventory lives in `edge_breed2_support` (module doc)
//! and is repeated per test in the VANILLA blocks below.
//!
//! Already covered elsewhere and NOT repeated here: the horse FEED love
//! entry (`edge_tame2` r5 B-3 — golden_carrot → consume + eat + one 18;
//! this slice uses the NBT `InLove` rig as its love PRECONDITION and
//! reserves feeds for clause isolation only), horse raw Variant NBT
//! pass-through (`edge_spawn_nbt::int_variant_tags` — index 19 raw values;
//! this slice asserts the INHERITED foal packing), initial-horse health
//! randomization (`attributes_matrix`), the generic Animal/BreedGoal
//! lifecycle for cows/pigs (`mobs_deep`, `edge_breed_breeding`), the llama
//! breeding offspring (`edge_tame2`).
//!
//! RIG (the slice's fixture contract): the love precondition comes from
//! the vanilla save/load path — `Animal.readAdditionalSaveData` 110-114
//! reads `InLove`, `AbstractHorse.readAdditionalSaveData` 846 reads
//! `Tame` — so `/summon minecraft:horse … {Tame:1b,InLove:600}` produces
//! a tamed, in-love, adult, full-health parent with NO feeding (feeds
//! would re-pin the `edge_tame2` love entry). NBT summons skip
//! `finalizeSpawn` (`SummonCommand.createEntity` 50-83 `finalize = false`)
//! → the 53.0 attribute base survives (`AbstractHorse.createBaseHorse-
//! Attributes` 405-407) → `canParent`'s `health >= maxHealth` clause
//! holds at summon (53 ≥ 53). Each pair sits in its own `pen3` (the
//! smallest pen hosting the rig wall-clear — the `edge_tame2` r3
//! geometry); the pen contains the stroll/BreedGoal drift so the foal
//! position assertions stay drift-proof.
use super::edge_breed2_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::MetaValue;

const OP_LIFE: &str = "B2Life";
const OP_HEALTH: &str = "B2Health";
const OP_LOVE: &str = "B2Love";

/// VANILLA: `world/entity/animal/Animal.java:215-242` —
/// `spawnChildFromBreeding` (215-224): `getBreedOffspring` →
/// `setBaby(true)` (219) → `snapTo(this position)` (220) → finalize →
/// `addFreshEntityWithPassengers` (222); `finalizeSpawnChildFromBreeding`
/// (226-242): both parents `setAge(6000)` (233-234) + `resetLove`
/// (235-236), the breeding broadcast EntityEvent 18 on the BREEDER (237),
/// one `ExperienceOrb` `nextInt(7)+1` under MOB_DROPS (default true —
/// `GameRules.java:54`) at the breeder position (238-240).
/// `world/entity/animal/equine/Horse.java:192-235` — horse×horse →
/// HORSE foal; variant `nextInt(9)` <4 self / <8 partner / else random
/// (207-216); markings `nextInt(5)` <2 self / <4 partner / else random
/// (218-227); `setVariantAndMarkings` 92-94 packs
/// `variant & 255 | markings << 8 & 0xFF00` into index 19.
/// `world/entity/animal/equine/AbstractHorse.java:855-857` (`canParent`
/// six clauses — all satisfied by the rig), 868-872 + 880-903
/// (`setOffspringAttributes` → MAX_HEALTH [27.75, 30] for two 53.0
/// parents), 850-853 (`canMate` base false — NOT in play here: Horse
/// overrides 187-190), 187-190 (`Horse.canMate` — partner instanceof
/// Horse ✓ both `canParent`).
/// `world/entity/ai/goal/BreedGoal.java:34-42,55-64,66-82` — the goal
/// starts when both sides pass `canMate` (each `canParent` includes
/// `isInLove`), breeds at `loveTime >= 30` goal ticks (~58-61 real ticks
/// — parity AI, `Mob.serverAiStep` 784-806).
/// `world/entity/AgeableMob.java:116-139,145-154,260-275` — foal age
/// -24000, baby flag flips on the 0-boundary.
/// PATH: two {Tame:1b,InLove:600} horses adjacent in one pen3 →
/// BreedGoal (registered `AbstractHorse.registerGoals` 161, partnerClass
/// AbstractHorse) → canMate both ways → breed → foal AddEntity + the
/// breeding 18 + the ExperienceOrb → post-breeding re-feed rejection
/// (the wire consequence of `setAge(6000)`).
/// EXPECT: exactly one horse foal within the bounded window: baby flag
/// true (index 16), WILD (index-18 bit 0x02 clear), UNBRED (bit 0x08
/// clear — no `setBred(true)` caller exists), settled index-9 health in
/// [27.75, 30], position at the breeder (y 64.0, x/z inside the pen
/// footprint); exactly ONE EntityEvent 18 total (NBT love emits none at
/// start — `setInLove` is never called; the single 18 IS the breeding
/// broadcast, Animal.java:237); exactly one ExperienceOrb with value in
/// [1, 7] (index 8); the foal's index 19 (when synced — `SynchedEntityData`
/// omits the default 0) decomposes into valid Variant/Markings ids; a
/// post-breeding golden-carrot re-feed of parent A consumes NOTHING,
/// plays no eat sound and emits no 18 (the love clause's `getAge() == 0`
/// fails on the new age 6000 — `AbstractHorse.handleEating` 479-482;
/// heal/ageUp/temper gates all skip → PASS, `fedFood` 443); and no
/// second foal or second 18 in a further 150-tick quiet window.
/// WHY: the parents carry DIFFERENT packed variants (A `Variant:257` =
/// variant 1/markings 1, B `Variant:516` = variant 4/markings 2 —
/// `Horse.readAdditionalSaveData` 79-82 reads the raw int), so the
/// foal's self/partner branches exercise both parents; the 1/1575 chance
/// of a packed 0 (both random branches landing on 0) is the ONLY
/// omission case and is source-justified (dirty-only sync — the
/// `edge_spawn_nbt` pattern). The re-feed rejection isolates `setAge(6000)`
/// as the SOLE blocker: `resetLove` (235-236) makes `canFallInLove` true
/// again.
/// DETECTS: missing foal; wrong foal type; non-baby foal; a tamed or
/// BRED-flagged foal; offspring health outside the createOffspringAttribute
/// fold; missing/extra breeding 18 (the `edge_tame2` r2 left:3/right:2
/// lesson — the breeding broadcast is real); a missing ExperienceOrb or an
/// out-of-range orb value; a re-feed that consumes or re-loves (a mutant
/// dropping `setAge(6000)` emits a second 18 HERE); a second foal in the
/// quiet window.
/// LIMITS: which parent breeds first (the foal's exact snapTo position
/// and the 18's recipient) is RNG — the totals and the pen footprint are
/// the invariants; the foal's inherited variant value is RNG (the random
/// branches) — only the packing ranges are asserted; `inLove` itself has
/// no wire surface (plain field, Animal.java:49) — the rig's love state
/// is proven by the NBT load path + the breeding outcome; the 6000-tick
/// cooldown is asserted through the re-feed rejection, not the age field.
async fn sc_horse_breeding_full_lifecycle(b: &Backend) {
    let a = rig(b, OP_LIFE, [2.5, 64.0, 2.5]).await;
    pen3(b, 2, 2).await;
    let (_, ha, _, _) = summon_wait_frac(
        b,
        &a,
        "horse",
        [2.8, 64.0, 4.2],
        "{Tame:1b,InLove:600,Variant:257}",
    )
    .await;
    let (_, hb, _, _) = summon_wait_frac(
        b,
        &a,
        "horse",
        [4.2, 64.0, 2.8],
        "{Tame:1b,InLove:600,Variant:516}",
    )
    .await;
    steps(b, SETTLE).await;

    // Preconditions (fresh): both tamed (NBT `Tame` — AbstractHorse.java
    // 846 → setTamed 215-217), both unbred (bit 0x08 clear), both at the
    // 53.0 attribute base (NBT summon skips finalizeSpawn — no
    // randomization).
    assert_tamed_bit(&a, ha, "lifecycle parent A");
    assert_tamed_bit(&a, hb, "lifecycle parent B");
    for (id, name) in [(ha, "A"), (hb, "B")] {
        let flags = horse_flags(&a, id).unwrap_or(0);
        assert!(
            flags & HORSE_FLAG_BRED == 0,
            "vanilla: parent {name} is unbred before breeding (no \
             setBred(true) caller exists — grep of unz/; only the NBT \
             `Bred` key AbstractHorse.java:844): flags = {flags:#010b}"
        );
        let h = meta_float(&a, id, IDX_HEALTH).unwrap_or(f32::NAN);
        assert!(
            (h - 53.0).abs() < 1e-4,
            "vanilla: the NBT summon keeps the 53.0 MAX_HEALTH base for \
             parent {name} (AbstractHorse.createBaseHorseAttributes \
             405-407; SummonCommand.createEntity 50-83 skips \
             finalizeSpawn): got {h}"
        );
    }

    // The breeding window: both parents in love from the NBT load,
    // adjacent (distance √(1.4² + 1.4²) = 1.98 < 3 — the breed gate),
    // pen-contained.
    let horse_kind = crate::vanilla_likeness::vanilla::entity_type("horse");
    let m0 = a.mark();
    await_event_bulk(b, &a, m0, 300, 25, "the breeding foal AddEntity", |ev| {
        !added(ev, horse_kind).is_empty()
    })
    .await;
    steps(b, 4).await;
    let all = a.events_since(m0);
    let adds = added(&all, horse_kind);
    assert_eq!(
        adds.len(),
        1,
        "vanilla: exactly ONE foal — the pair breeds once (both parents' \
         love resets and age 6000 blocks any re-breeding; the foal is a \
         wild baby): {} registered, got {}",
        1,
        adds.len()
    );
    let foal = adds[0].1;
    let foal_pos = adds[0].2;

    // Foal metadata: baby + wild + unbred.
    assert_foal_wild_baby_unbred(&a, foal, "the lifecycle foal");
    // Foal variant packing (index 19): the random branches make the
    // VALUE rng — only the decomposition ranges are per-seed invariants;
    // the ABSENCE case is the dirty-only sync contract (a packed 0 equals
    // the default → never synced; P ≈ 1/1575 with these parents).
    match paired_meta(&all, foal, IDX_HORSE_VARIANT) {
        Some(MetaValue::Int(raw)) => {
            assert_packed_variant_in_range(raw, "the lifecycle foal");
        }
        Some(other) => panic!(
            "vanilla: index 19 (Horse.DATA_ID_TYPE_VARIANT, Horse.java:44) \
             is an INT: got {other:?}"
        ),
        None => {
            // The only self-consistent value is the default 0 (variant
            // 0 + markings 0) — both random branches landing on 0
            // (Horse.java 215/226): P = (1/9 × 1/7) × (1/5 × 1/5) =
            // 1/1575. The omission itself is the established dirty-only
            // sync contract (edge_spawn_nbt `Variant:0` → absent).
        }
    }
    // Foal MAX_HEALTH: [27.75, 30] (createOffspringAttribute chain —
    // support module doc; the settled index-9 float after the first
    // attribute refresh clamps the constructor 53.0 down).
    assert_offspring_health(&a, foal, "the lifecycle foal");
    // Foal position: the breeder's snapTo position (Animal.java:220).
    assert_pos_in_pen(foal_pos, 2.0, 2.0, "the lifecycle foal");

    // Exactly ONE EntityEvent 18 in the whole window: NBT love emits
    // nothing at start (`setInLove` 182-189 is never called — `inLove`
    // comes from the NBT read); the single 18 IS the breeding broadcast
    // (Animal.java:237). Which parent emits it is RNG — the total is the
    // invariant (the edge_tame2 r2 left:3/right:2 lesson).
    let love_total = event_codes(&all, ha)
        .iter()
        .filter(|c| **c == EVT_IN_LOVE)
        .count()
        + event_codes(&all, hb)
            .iter()
            .filter(|c| **c == EVT_IN_LOVE)
            .count();
    assert_eq!(
        love_total,
        1,
        "vanilla: exactly one EntityEvent 18 — the breeding broadcast \
         (Animal.java:237); the NBT love rig emits none at start: got \
         {love_total}\n{}",
        fmt_events(&all)
    );

    // ExperienceOrb: exactly one, value [1, 7], at the breeder.
    let orb_kind = crate::vanilla_likeness::vanilla::entity_type("experience_orb");
    let orbs = added(&all, orb_kind);
    assert_eq!(
        orbs.len(),
        1,
        "vanilla: breeding spawns exactly one ExperienceOrb (MOB_DROPS \
         gamerule default true — GameRules.java:54; Animal.java:238-240)"
    );
    assert_orb_value(&all, orbs[0].1, "the lifecycle breeding orb");
    assert_pos_in_pen(orbs[0].2, 2.0, 2.0, "the lifecycle breeding orb");

    // The cooldown leg: setAge(6000) on BOTH parents (Animal.java
    // 233-234) — the wire-observable consequence is the re-feed
    // rejection. A's love was reset (235-236 → canFallInLove true
    // again) and A is at full health (never damaged) — the love clause's
    // `getAge() == 0` (AbstractHorse.java:479) is the SOLE blocker: a
    // mutant dropping setAge(6000) emits a second 18 HERE.
    inventory(b, &a, OP_LIFE, &[(0, "golden_carrot", 2)]).await;
    let m1 = a.mark();
    let ev1 = feed(b, &a, m1, ha).await;
    assert_eq!(
        slot(&a, 36).count,
        2,
        "vanilla: the post-breeding re-feed consumes NOTHING — the love \
         clause fails on age 6000 ≠ 0 (AbstractHorse.java:479-482), the \
         heal gate skips at full health (493-496), ageUp skips (adult, \
         498-504), the temper gate skips (tamed && !itemUsed, 506-509) \
         → itemUsed false → PASS (fedFood 443)"
    );
    assert!(
        sounds_named(&ev1, "entity.horse.eat").is_empty(),
        "vanilla: the refused post-breeding re-feed plays no eat sound \
         (itemUsed false — AbstractHorse.java:511-514):\n{}",
        fmt_events(&ev1)
    );
    assert!(
        !event_codes(&ev1, ha).contains(&EVT_IN_LOVE),
        "vanilla: the refused post-breeding re-feed emits no EntityEvent \
         18 (the age clause blocks setInLove — Animal.java:233-234): \
         {:?}",
        event_codes(&ev1, ha)
    );

    // Extended quiet window: no second foal, no second 18 (the foal is a
    // wild baby; both parents are age-6000 and love-less).
    bulk_steps(b, 150, 25).await;
    let final_all = a.events_since(m0);
    assert_eq!(
        added(&final_all, horse_kind).len(),
        1,
        "vanilla: still exactly one foal after the quiet window — the \
         wild baby and the age-6000 parents cannot breed again"
    );
    let love_final = event_codes(&final_all, ha)
        .iter()
        .filter(|c| **c == EVT_IN_LOVE)
        .count()
        + event_codes(&final_all, hb)
            .iter()
            .filter(|c| **c == EVT_IN_LOVE)
            .count();
    assert_eq!(
        love_final, 1,
        "vanilla: still exactly one EntityEvent 18 after the quiet \
         window — no re-love (the re-feed above was rejected)"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/equine/AbstractHorse.java:855-857` —
/// `canParent` clause 5: `getHealth() >= getMaxHealth()`. The clause is
/// isolated here: parent A is damaged (the `/damage` generic source —
/// `DamageCommand.java:28` — also cancels any love via
/// `Animal.actuallyHurt` 91-95, a no-op on a love-less A), enters love
/// through the feed AFTER the damage (so love persists while health is
/// below max — the only ordering that isolates the clause), and the pair
/// must NOT breed until a second feed heals A back to max.
/// Parent B (NBT love) is fully qualified from the start — a build
/// missing the health clause would breed ~60 ticks into the blocked
/// window (B's 600-tick love is still alive).
/// `AbstractHorse.handleEating` 475-482 (the GOLDEN_CARROT love branch:
/// `isTamed && getAge() == 0 && !isInLove` → `itemUsed` + `setInLove`) +
/// 493-496 (the heal gate: `health < maxHealth && heal > 0` →
/// `heal(4.0)` + `itemUsed`) + `Animal.setInLove` 182-189 (inLove = 600
/// + broadcast 18). `/damage 8` on a 53.0-base horse → 45.0 (the tame2
/// heal-matrix arithmetic pattern); golden carrot heals 4.0 → 49.0,
/// then → 53.0. CAVEAT (gate-1 fix R-1): the mid-scenario floats are
/// NOT pinned exact — `AbstractHorse.aiStep` 570-572 rolls
/// `nextInt(900) == 0` EVERY server tick and heals 1.0 while below max
/// (wire-visible; heal clamps at max only when full), so A's health can
/// drift up between steps (~0.3% per short window, ~14.4% over the
/// 140-tick blocked window); the assertions bound those floats
/// ([45.0, 53.0) after the hit, [49.0, 53.0) after feed #1 / the
/// window) and the final 53.0 IS clamp-exact.
/// PATH: summon A {Tame:1b} → /damage A 8 (A is the ONLY horse — the
/// selector is unambiguous) → summon B {Tame:1b,InLove:600} → feed A
/// (love + heal to 49) → blocked window (no foal) → feed A again (heal
/// to 53; NO 18 — the love branch's `!isInLove()` is closed) → breeding.
/// EXPECT: DamageEvent for A + index 9 ∈ [45.0, 53.0) after the hit
/// (the exact 45.0 is regen-exposed — see the CAVEAT above); feed #1:
/// consumed + eat sound + exactly one 18 on A + index 9 ∈ [49.0, 53.0);
/// the 140-tick blocked window contains NO foal (A in love but below
/// max); feed #2: consumed + eat sound + ZERO 18 on A + index 9 == 53.0
/// CLAMP-EXACT (the heal gate lifts from any h ∈ [49, 53) and setHealth
/// clamps at max); the breeding window then produces exactly one foal
/// (baby/wild/health range/pen position).
/// WHY: 53.0 − 8 = 45.0 and 45.0 + 4 = 49.0 and 49.0 + 4 = 53.0 are
/// the heal-matrix arithmetic (the heal constants come from the
/// handleEating table 475-476; the damage from DamageCommand's generic
/// source 28) — but the passive-regen roll (AbstractHorse 570-572:
/// `nextInt(900) == 0 && deathTime == 0` → `heal(1.0)`, EVERY server
/// tick, wire-visible below max) makes the mid-scenario floats
/// NON-guaranteed: P(≥1 fire) ≈ 0.3% over a short read window and
/// ≈ 14.4% over the 140-tick window (1−(899/900)^140) — the old
/// exact-49.0 post-window assertion was a ~15%-per-run false-red risk
/// on a CORRECT build (gate-1 fix R-1). The bounds still carry the
/// contract: the lower edges are the heal-gate proofs (45.0 = max−8,
/// 49.0 = +4 heal), the upper edge keeps "below max" live (reaching 53
/// in-window needs ≥4 heals ≈ 2e-5 — and the no-foal assertion would
/// fail first if the precondition ever collapsed). The blocked window
/// is long enough for a health-clause-free build to breed (~58-61 real
/// ticks after the goal would start).
/// DETECTS: a missing/weakened health clause (breeding during the
/// blocked window); a heal constant error (the index-9 floats); the love
/// branch firing while already in love (feed #2's 18); damage not
/// landing (the DamageEvent/health legs).
/// LIMITS: `/damage` cancels love (actuallyHurt 91-95) — the scenario
/// orders the damage BEFORE the love feed so the blocked window has the
/// love clause SATISFIED and the health clause as the sole blocker; the
/// love clause's own isolation is `sc_horse_breeding_love_clause_both_
/// sides`; `inLove` has no wire surface — the 18s carry the love state.
/// PASSIVE REGEN (gate-1 fix R-1, disclosed): `AbstractHorse.aiStep`
/// 570-572 rolls `nextInt(900) == 0` every server tick and heals 1.0
/// while below max — a heal source the old "no heal source ran"
/// rationale ignored. The h1/h2/h3 assertions therefore BOUND
/// ([45,53) / [49,53) / [49,53)) instead of pinning; h4's exact 53.0
/// stays exact because the heal-gate clamp makes it RNG-proof.
async fn sc_horse_breeding_health_clause_and_repair(b: &Backend) {
    let a = rig(b, OP_HEALTH, [2.5, 64.0, 2.5]).await;
    pen3(b, 2, 2).await;
    // A: tamed, NOT in love (fresh). Summoned FIRST so it is the only
    // horse in the world when the /damage selector runs.
    let (_, ha, _, _) = summon_wait_frac(b, &a, "horse", [2.8, 64.0, 4.2], "{Tame:1b}").await;
    steps(b, SETTLE).await;
    assert_tamed_bit(&a, ha, "health-clause parent A");
    let h0 = meta_float(&a, ha, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (h0 - 53.0).abs() < 1e-4,
        "vanilla: parent A starts at the 53.0 base: got {h0}"
    );

    // The damage: A is the only horse → `limit=1` is unambiguous. The
    // generic source is not a panic cause (panic_causes tag lacks
    // minecraft:generic) → no panic disturbs the later breeding.
    let m0 = a.mark();
    cmd(
        b,
        &a,
        "damage @e[type=minecraft:horse,limit=1] 8",
        "commands.damage.success",
    )
    .await;
    steps(b, 3).await;
    assert_eq!(
        damage_events_for(&a.events_since(m0), ha).len(),
        1,
        "vanilla: the /damage lands as a DamageEvent for A (positive \
         evidence the hit executed — LivingEntity.hurtServer \
         broadcastDamageEvent)"
    );
    let h1 = meta_float(&a, ha, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (45.0..53.0).contains(&h1),
        "vanilla: /damage 8 on the 53.0-base A leaves it in [45.0, \
         53.0) (index 9): the passive-regen roll (AbstractHorse.java:570-572 \
         — every server tick, `nextInt(900) == 0` → `heal(1.0)` while \
         below max) can lift A between the hit and this read (~0.3% per \
         run), so the exact 45.0 is NOT guaranteed; the DamageEvent \
         count above carries the damage-landed proof: got {h1}"
    );

    // B: the fully-qualified partner (NBT love + tamed + 53.0).
    let (_, hb, _, _) =
        summon_wait_frac(b, &a, "horse", [4.2, 64.0, 2.8], "{Tame:1b,InLove:600}").await;
    steps(b, SETTLE).await;
    assert_tamed_bit(&a, hb, "health-clause parent B");
    let hb_h = meta_float(&a, hb, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (hb_h - 53.0).abs() < 1e-4,
        "vanilla: parent B starts at the 53.0 base: got {hb_h}"
    );

    // Feed #1 to A: the love branch fires (tamed + adult + not in love)
    // and the heal gate lifts 45.0 → 49.0 — still BELOW max.
    inventory(b, &a, OP_HEALTH, &[(0, "golden_carrot", 2)]).await;
    let m1 = a.mark();
    let ev1 = feed(b, &a, m1, ha).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: golden_carrot #1 is consumed 1 (the love branch sets \
         itemUsed — AbstractHorse.java:479-482 → fedFood 440)"
    );
    assert_one_eat_sound(
        &ev1,
        "entity.horse.eat",
        "the health-clause love feed (feed #1)",
    );
    let codes1 = event_codes(&ev1, ha);
    assert_eq!(
        codes1.iter().filter(|c| **c == EVT_IN_LOVE).count(),
        1,
        "vanilla: feed #1 puts A in love — exactly one EntityEvent 18 \
         (AbstractHorse.java:479-482 → Animal.setInLove 182-189): \
         {codes1:?}"
    );
    let h2 = meta_float(&a, ha, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (49.0..53.0).contains(&h2),
        "vanilla: the heal gate lifts 45.0 + 4.0 = 49.0 (the GOLDEN_\
         CARROT heal constant, AbstractHorse.java:476/493-496) — h2 ∈ \
         [49.0, 53.0): the lower edge IS the heal-gate proof; the \
         passive-regen roll (AbstractHorse.java:570-572) can only lift \
         A toward max, never past it (the setHealth clamp): got {h2}"
    );

    // The BLOCKED window: A is in love (the 18 above) but 49.0 < 53.0 →
    // `canParent` clause 5 fails (AbstractHorse.java:856) → canMate is
    // false both ways (Horse.canMate 188-190) → no BreedGoal can start.
    // B is fully qualified AND in love (~440 ticks remaining) — a build
    // missing the health clause would breed ~58-61 ticks into this
    // window.
    bulk_steps(b, 140, 20).await;
    let blocked = a.events_since(m1);
    assert!(
        added(
            &blocked,
            crate::vanilla_likeness::vanilla::entity_type("horse")
        )
        .is_empty(),
        "vanilla: NO foal while A is below max health — the `health >= \
         getMaxHealth()` clause (AbstractHorse.java:856) gates canMate \
         both ways (Horse.java:188-190) even though BOTH sides are in \
         love and adjacent:\n{}",
        fmt_events(&blocked)
    );
    let h3 = meta_float(&a, ha, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (49.0..53.0).contains(&h3),
        "vanilla: A is still BELOW MAX after the blocked window — the \
         health clause's blocker stays live: h3 ∈ [49.0, 53.0). The \
         passive-regen roll (AbstractHorse.java:570-572 — every server \
         tick, `nextInt(900) == 0 && deathTime == 0` → `heal(1.0)`) CAN \
         fire inside the 140-tick window (P(≥1 fire) = 1−(899/900)^140 \
         ≈ 14.4%), so an exact 49.0 reading is a non-guaranteed RNG \
         outcome; the no-foal assertion above carries the contract \
         (reaching max needs ≥4 heals in-window: ≈2e-5): got {h3}"
    );

    // Feed #2: the heal gate lifts 49.0 + 4.0 = 53.0 → max — but the
    // LOVE branch is CLOSED (`!isInLove()` fails — A is still in love,
    // ~460 ticks remaining): consumed + eat sound, NO 18.
    let m2 = a.mark();
    let ev2 = feed(b, &a, m2, ha).await;
    assert_eq!(
        slot(&a, 36).count,
        0,
        "vanilla: golden_carrot #2 is consumed 1 (the heal gate sets \
         itemUsed — AbstractHorse.java:493-496 → fedFood 440)"
    );
    assert_one_eat_sound(
        &ev2,
        "entity.horse.eat",
        "the health-clause repair feed (feed #2)",
    );
    let codes2 = event_codes(&ev2, ha);
    assert!(
        !codes2.contains(&EVT_IN_LOVE),
        "vanilla: feed #2 emits NO EntityEvent 18 — A is already in \
         love, the love clause's `!isInLove()` is closed \
         (AbstractHorse.java:479): {codes2:?}"
    );
    let h4 = meta_float(&a, ha, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (h4 - 53.0).abs() < 1e-4,
        "vanilla: the repair feed restores A to exactly 53.0 (49.0 + \
         4.0, clamped at max — LivingEntity.heal/setHealth): got {h4}"
    );

    // The breeding window: both sides now pass canParent → the foal.
    let horse_kind = crate::vanilla_likeness::vanilla::entity_type("horse");
    let m3 = a.mark();
    await_event_bulk(
        b,
        &a,
        m3,
        200,
        25,
        "the repaired-pair foal AddEntity",
        |ev| !added(ev, horse_kind).is_empty(),
    )
    .await;
    steps(b, 4).await;
    let all3 = a.events_since(m3);
    let adds = added(&all3, horse_kind);
    assert_eq!(
        adds.len(),
        1,
        "vanilla: the repaired pair breeds exactly one foal"
    );
    assert_foal_wild_baby_unbred(&a, adds[0].1, "the repaired-pair foal");
    assert_offspring_health(&a, adds[0].1, "the repaired-pair foal");
    assert_pos_in_pen(adds[0].2, 2.0, 2.0, "the repaired-pair foal");
    let love3 = event_codes(&all3, ha)
        .iter()
        .filter(|c| **c == EVT_IN_LOVE)
        .count()
        + event_codes(&all3, hb)
            .iter()
            .filter(|c| **c == EVT_IN_LOVE)
            .count();
    assert_eq!(
        love3, 1,
        "vanilla: exactly one EntityEvent 18 in the breeding window — \
         the breeding broadcast (Animal.java:237)"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/equine/AbstractHorse.java:855-857` —
/// `canParent` clause 6: `isInLove()` — and `Horse.canMate` 187-190
/// requires `this.canParent() && ((AbstractHorse) partner).canParent()`:
/// the love gate is BOTH-SIDES (each side's `canParent` embeds
/// `isInLove`). `world/entity/ai/goal/BreedGoal.java:34-42` (`canUse`
/// starts at `isInLove` + a partner), 66-82 (`getFreePartner` filters by
/// `canMate`), 75 (the filter call).
/// PATH: two tamed, adult, full-health, adjacent horses with NO love →
/// no foal (W1); feed A → one 18 (love observable) → still no foal
/// (W2 — B lacks love); feed B → one 18 → breeding → the foal.
/// EXPECT: W1 (130 ticks): no foal AddEntity; feed A: consumed + eat +
/// exactly one 18 on A; W2 (130 ticks): still no foal; feed B: consumed
/// + eat + exactly one 18 on B; then exactly one foal (baby/wild/health
/// range/pen position) within the breeding window.
/// WHY: `inLove` has NO wire surface (plain field — Animal.java:49), so
/// the two 18 broadcasts + the no-foal→foal transition keyed to them
/// carry the clause; the windows are long enough for a one-sided-love
/// mutant to breed (~58-61 real ticks < 130). Both parents are otherwise
/// fully qualified from the start (fresh tamed-bit + 53.0 health reads).
/// DETECTS: one-sided love breeding (a canMate mutant dropping the
/// partner's canParent check); a love-feed that fails to emit 18; a
/// breeding that never happens once both sides love.
/// LIMITS: the love STATE itself is unobservable (plain field) — the
/// 18s are the only love signal and the foal transition is the outcome
/// proof; the foal's variant packing is NOT asserted here (parents carry
/// the default 0/0 pack → index 19 would be omitted ~76% of runs — the
/// inheritance ranges belong to `sc_horse_breeding_full_lifecycle`).
async fn sc_horse_breeding_love_clause_both_sides(b: &Backend) {
    let a = rig(b, OP_LOVE, [2.5, 64.0, 2.5]).await;
    pen3(b, 2, 2).await;
    let (_, ha, _, _) = summon_wait_frac(b, &a, "horse", [2.8, 64.0, 4.2], "{Tame:1b}").await;
    let (_, hb, _, _) = summon_wait_frac(b, &a, "horse", [4.2, 64.0, 2.8], "{Tame:1b}").await;
    steps(b, SETTLE).await;
    // Preconditions (fresh): both tamed + both at 53.0 — everything
    // except love is satisfied from the start.
    assert_tamed_bit(&a, ha, "love-clause parent A");
    assert_tamed_bit(&a, hb, "love-clause parent B");
    for (id, name) in [(ha, "A"), (hb, "B")] {
        let h = meta_float(&a, id, IDX_HEALTH).unwrap_or(f32::NAN);
        assert!(
            (h - 53.0).abs() < 1e-4,
            "vanilla: love-clause parent {name} starts at the 53.0 base: \
             got {h}"
        );
    }

    let horse_kind = crate::vanilla_likeness::vanilla::entity_type("horse");

    // W1: NEITHER side is in love → canMate false both ways → no goal
    // can start (BreedGoal.canUse 36 needs isInLove on the GOAL owner)
    // → no foal.
    let m0 = a.mark();
    bulk_steps(b, 130, 20).await;
    assert!(
        added(&a.events_since(m0), horse_kind).is_empty(),
        "vanilla: two tamed, adult, full-health horses WITHOUT love do \
         not breed — canMate requires both canParent (Horse.java \
         188-190) and canParent embeds isInLove (AbstractHorse.java \
         856):\n{}",
        fmt_events(&a.events_since(m0))
    );

    // Feed A → love (the observable 18).
    inventory(b, &a, OP_LOVE, &[(0, "golden_carrot", 2)]).await;
    let m1 = a.mark();
    let ev1 = feed(b, &a, m1, ha).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: golden_carrot #1 is consumed 1 (the love branch — \
         AbstractHorse.java:479-482)"
    );
    assert_one_eat_sound(&ev1, "entity.horse.eat", "the love-clause feed #1 (A)");
    let codes1 = event_codes(&ev1, ha);
    assert_eq!(
        codes1.iter().filter(|c| **c == EVT_IN_LOVE).count(),
        1,
        "vanilla: feed #1 puts A in love — exactly one EntityEvent 18: \
         {codes1:?}"
    );

    // W2: A in love, B NOT → canMate(A,B) still false (B.canParent fails
    // its own isInLove clause) → still no foal. This is the BOTH-SIDES
    // proof: one-sided love breeds nothing.
    bulk_steps(b, 130, 20).await;
    assert!(
        added(&a.events_since(m0), horse_kind).is_empty(),
        "vanilla: one-sided love breeds NOTHING — B is not in love, so \
         B.canParent fails (AbstractHorse.java:856) and canMate is false \
         both ways (Horse.java:188-190; BreedGoal.java:75):\n{}",
        fmt_events(&a.events_since(m0))
    );
    let b_codes = event_codes(&a.events_since(m1), hb);
    assert!(
        !b_codes.contains(&EVT_IN_LOVE),
        "vanilla: B emitted no EntityEvent 18 during W2 (B was never \
         fed and holds no love NBT): {b_codes:?}"
    );

    // Feed B → both sides in love → breeding.
    let m3 = a.mark();
    let ev2 = feed(b, &a, m3, hb).await;
    assert_eq!(
        slot(&a, 36).count,
        0,
        "vanilla: golden_carrot #2 is consumed 1 (the love branch — \
         AbstractHorse.java:479-482)"
    );
    assert_one_eat_sound(&ev2, "entity.horse.eat", "the love-clause feed #2 (B)");
    let codes2 = event_codes(&ev2, hb);
    assert_eq!(
        codes2.iter().filter(|c| **c == EVT_IN_LOVE).count(),
        1,
        "vanilla: feed #2 puts B in love — exactly one EntityEvent 18: \
         {codes2:?}"
    );

    // The breeding window: both canParent pass → the foal.
    await_event_bulk(
        b,
        &a,
        m3,
        200,
        25,
        "the both-sides-love foal AddEntity",
        |ev| !added(ev, horse_kind).is_empty(),
    )
    .await;
    steps(b, 4).await;
    let all3 = a.events_since(m3);
    let adds = added(&all3, horse_kind);
    assert_eq!(
        adds.len(),
        1,
        "vanilla: once BOTH sides are in love the pair breeds exactly \
         one foal"
    );
    assert_foal_wild_baby_unbred(&a, adds[0].1, "the both-sides-love foal");
    assert_offspring_health(&a, adds[0].1, "the both-sides-love foal");
    assert_pos_in_pen(adds[0].2, 2.0, 2.0, "the both-sides-love foal");
    a.assert_healthy();
}

dual! {
    horse_breeding_full_lifecycle / stock_horse_breeding_full_lifecycle => sc_horse_breeding_full_lifecycle();
    horse_breeding_health_clause_and_repair / stock_horse_breeding_health_clause_and_repair => sc_horse_breeding_health_clause_and_repair();
    horse_breeding_love_clause_both_sides / stock_horse_breeding_love_clause_both_sides => sc_horse_breeding_love_clause_both_sides();
}
