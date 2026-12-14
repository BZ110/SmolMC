//! `edge_tax_small_animals` FOX rows — the trusted-list NBT wire matrix
//! (S-F1), the spawn-egg trust offspring contract (S-F2) and the berry
//! breeding trust + variant inheritance (S-F3). Status: AWAITING VALIDATION.
//!
//! The full wire-shape inventory (indices 18-21, flag bits, NBT-load
//! contracts, the spawn-egg/breeding trust chains) lives in
//! `edge_tax_small_animals_support` and is repeated per test in the
//! VANILLA blocks below. Dedup citations: the fox `Type` variant sync
//! (index 18, red-default/snow=1) is `edge_spawn_nbt::int_variant_tags`;
//! the breeding lifecycle machinery (love entry, BreedGoal, offspring
//! spawn) is the `edge_breed*` family for cow/pig/sheep et al. — this
//! slice owns the fox-SPECIFIC trust/variant legs only; the generic
//! breeding lifecycle is not re-pinned.

use super::edge_spawn_support::summon;
use super::edge_tax_small_animals_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::vanilla;

const OP_TRUSTED: &str = "TaxSaFox1";
const OP_EGG: &str = "TaxSaFox2";
const OP_BREED: &str = "TaxSaFox3";

/// `Fox.DATA_TYPE_ID` (Fox.java:114) — cited: the variant sync itself is
/// `edge_spawn_nbt::int_variant_tags`; this slice uses it only as a
/// fixture/inheritance surface.
const FOX_IDX_VARIANT: u8 = 18;

/// VANILLA: `Fox.readAdditionalSaveData` (`Fox.java:444-457`) reads the
/// `Trusted` list through `TRUSTED_LIST_CODEC` (`Fox.java:144`:
/// `EntityReference.codec().listOf()` — a LIST of raw UUID int arrays
/// `[I;a,b,c,d]`, `UUIDUtil.CODEC`) and fills the slots IN ORDER via
/// `addTrustedEntity` (`Fox.java:425-432`: slot 0 first, then slot 1).
/// Both accessors are OPTIONAL_LIVING_ENTITY_REFERENCE → harness
/// `MetaValue::OptUuid` (packets.rs:910); the defaults (empty) are OMITTED
/// from pairing (`ServerEntity.java:97` getNonDefaultValues). `trusts()`
/// (`Fox.java:714-718`) matches any slot reference against an entity.
/// PATH: a cow (second-reference subject) + three foxes — single Trusted
/// (the player), double Trusted (player + cow), no Trusted key; per fox:
/// summon → settle → fresh pairing-window reads of indices 20/21.
/// EXPECT: single → index 20 = OptUuid(player), index 21 ABSENT; double →
/// 20 = OptUuid(player), 21 = OptUuid(cow) IN LIST ORDER; none → BOTH
/// absent.
/// WHY: the slot order is the literal fill order of `addTrustedEntity`
/// (426-430: first element → slot 0 because slot 0 is empty, second →
/// slot 1); a build that filled slot 1 first or reversed the list would
/// swap the two UUIDs.
/// DETECTS: a trusted row that never fires, a reversed slot order, a
/// second-reference slot written for the single case, a default (empty)
/// reference synced on load, a wrong index (20/21 vs the TamableAnimal
/// 19 owner layout).
/// LIMITS: the behavioral consumers of trusting (the player-avoid
/// exemption `Fox.java:190-193`, DefendTrustedTargetGoal 212-216, the
/// prey-targeting exclusion 1618) are position/AI-bound — recorded, NOT
/// asserted; a THIRD list element would OVERWRITE slot 1 (the fill has no
/// capacity check — `Fox.java:426-430`) — edge case recorded, not asserted.
async fn sc_fox_trusted_nbt_wire_matrix(b: &Backend) {
    let a = rig(b, OP_TRUSTED, [8.5, 64.0, 8.5]).await;
    let uuid = { a.st().uuid };
    // The second-reference subject: a cow (its AddEntity UUID).
    let cow = summon(b, &a, "cow", [6.5, 64.0, 6.5], "{}").await;
    let single = summon(
        b,
        &a,
        "fox",
        [10.5, 64.0, 8.5],
        &format!("{{Trusted:{}}}", trusted_nbt(&[uuid])),
    )
    .await;
    let double = summon(
        b,
        &a,
        "fox",
        [12.5, 64.0, 8.5],
        &format!("{{Trusted:{}}}", trusted_nbt(&[uuid, cow.uuid])),
    )
    .await;
    let none = summon(b, &a, "fox", [10.5, 64.0, 10.5], "{}").await;
    steps(b, SETTLE).await;
    let ev = a.events_since(0);

    // Row 1: single trusted (the player).
    assert_eq!(
        paired_meta(&ev, single.id, IDX_FOX_TRUSTED_0),
        Some(MetaValue::OptUuid(Some(uuid))),
        "vanilla: the single-Trusted fox must pair index 20 = OptUuid(player) \
         (Fox.java:425-431 fill order + 448 read):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        paired_meta(&ev, single.id, IDX_FOX_TRUSTED_1),
        None,
        "vanilla: the single-Trusted fox must NOT write index 21 (the slot \
         stays empty-default — ServerEntity.java:97)"
    );
    // Row 2: double trusted — player then cow, IN ORDER.
    assert_eq!(
        paired_meta(&ev, double.id, IDX_FOX_TRUSTED_0),
        Some(MetaValue::OptUuid(Some(uuid))),
        "vanilla: slot 0 must be the FIRST list element (the player — \
         Fox.java:426-430)"
    );
    assert_eq!(
        paired_meta(&ev, double.id, IDX_FOX_TRUSTED_1),
        Some(MetaValue::OptUuid(Some(cow.uuid))),
        "vanilla: slot 1 must be the SECOND list element (the cow — \
         Fox.java:426-428)"
    );
    // Row 3: no Trusted key → both indices absent.
    assert_eq!(
        paired_meta(&ev, none.id, IDX_FOX_TRUSTED_0),
        None,
        "vanilla: the untrusted fox must omit index 20 (default empty — \
         ServerEntity.java:97)"
    );
    assert_eq!(
        paired_meta(&ev, none.id, IDX_FOX_TRUSTED_1),
        None,
        "vanilla: the untrusted fox must omit index 21"
    );
    a.assert_healthy();
}

/// VANILLA: the spawn-egg-on-mob path — `Mob.mobInteract`
/// (`Mob.java:1262-1276`): held item instanceof SpawnEggItem →
/// `SpawnEggItem.spawnOffspringFromSpawnEgg(player, parent, parentType, ...)`
/// (`SpawnEggItem.java:168-194`): the parent (a fox) instanceof AgeableMob
/// → `parent.getBreedOffspring(level, PARENT_ITSELF)` →
/// `Fox.getBreedOffspring` (`Fox.java:322-331`): baby variant =
/// `nextBoolean ? this.getVariant() : partner.getVariant()` — partner IS
/// the parent → **the offspring variant EQUALS the parent's** (the
/// coin-flip is degenerate); `setBaby(true)` (185) + snapTo +
/// `addFreshEntityWithPassengers` + `consume(1)` (189-192); back in
/// `Mob.mobInteract`: `onOffspringSpawnedFromEgg(player, offspring)`
/// (1270-1272) → `Fox.onOffspringSpawnedFromEgg` (`Fox.java:607-610`) →
/// the offspring trusts the spawner (trusted slot 0, index 20).
/// PATH: op + fox_spawn_egg ×64 in slot 0; summon the SNOW parent
/// (`{Type:"snow"}` — the variant precondition row is the cited
/// `edge_spawn_nbt` sync, used here only as fixture proof); ONE poke with
/// the egg in hand; awaited window for the second fox AddEntity.
/// EXPECT: exactly ONE offspring fox AddEntity; its pairing carries baby
/// (index 16 = true), variant index 18 = 1 (SNOW — EQUAL to the parent,
/// the degenerate coin-flip), trusted index 20 = OptUuid(player), index
/// 21 ABSENT (one trusted entity); the egg stack 64→63 (refresh read);
/// the parent survives untouched (its pairing rows stay valid).
/// WHY: the variant equality is deterministic (partner == this — both
/// branches of `nextBoolean` return the same holder); the baby bit is the
/// literal `setBaby(true)` (SpawnEggItem.java:185); the single trusted
/// entry is `addTrustedEntity` on an empty fox (slot 0).
/// DETECTS: an egg that spawns nothing, an adult offspring (missing baby
/// bit), a variant drawn instead of inherited (a random biome variant
/// would break index 18 = 1), a missing trusted row (the egg path forgetting
/// `onOffspringSpawnedFromEgg`), an unconsumed egg, a second trusted slot.
/// LIMITS: the offspring's own AI is not exercised (the contract is the
/// spawn+trust wiring); `spawnsEntity(stack, type)` (SpawnEggItem.java:169)
/// matches the fox egg to the fox type — a wrong-type egg returns empty
/// (not exercised here); the parent's survival is proven by the absence of
/// any removal for its id in the window (positive evidence = the offspring
/// AddEntity itself, which only exists if the interact ran).
async fn sc_fox_spawn_egg_trust_offspring(b: &Backend) {
    let a = rig(b, OP_EGG, [8.5, 64.0, 8.5]).await;
    let uuid = { a.st().uuid };
    inventory(b, &a, OP_EGG, &[(0, "fox_spawn_egg", 64)]).await;
    // The SNOW parent — variant precondition (cited edge_spawn_nbt sync).
    let parent = summon(b, &a, "fox", [10.5, 64.0, 8.5], "{Type:\"snow\"}").await;
    steps(b, SETTLE).await;
    let ev0 = a.events_since(0);
    assert_eq!(
        paired_meta(&ev0, parent.id, FOX_IDX_VARIANT),
        Some(MetaValue::Int(1)),
        "PRECONDITION: the parent must be SNOW (index 18 = 1 — \
         edge_spawn_nbt::int_variant_tags pins this sync; used here as the \
         fixture proof)"
    );
    // The egg poke → the offspring.
    let m = a.mark();
    poke(b, &a, parent.id).await;
    let ev = await_event(
        b,
        &a,
        m,
        20,
        "the spawn-egg offspring AddEntity (the second fox)",
        |ev| {
            // The mark predates the poke: the window holds ONLY the
            // offspring's AddEntity (the parent paired before the mark).
            !added(ev, vanilla::entity_type("fox")).is_empty()
        },
    )
    .await;
    steps(b, SETTLE).await;
    let all = a.events_since(0);
    let foxes = added(&all, vanilla::entity_type("fox"));
    assert_eq!(
        foxes.len(),
        2,
        "vanilla: exactly TWO fox AddEntities (parent + ONE offspring — \
         SpawnEggItem.java:191 addFreshEntityWithPassengers), got {foxes:?}"
    );
    let offspring = foxes
        .iter()
        .find(|f| f.1 != parent.id)
        .map(|f| f.1)
        .expect("two foxes, one is the parent");
    // The offspring's pairing rows.
    assert_eq!(
        paired_meta(&all, offspring, IDX_BABY),
        Some(MetaValue::Bool(true)),
        "vanilla: the offspring is a BABY (SpawnEggItem.java:185 \
         setBaby(true) — index 16)"
    );
    assert_eq!(
        paired_meta(&all, offspring, FOX_IDX_VARIANT),
        Some(MetaValue::Int(1)),
        "vanilla: the offspring variant EQUALS the parent's (SNOW = 1 — \
         Fox.java:322-331 getBreedOffspring with partner == parent makes \
         the nextBoolean degenerate)"
    );
    assert_eq!(
        paired_meta(&all, offspring, IDX_FOX_TRUSTED_0),
        Some(MetaValue::OptUuid(Some(uuid))),
        "vanilla: the offspring trusts the spawner (Fox.java:607-610 \
         onOffspringSpawnedFromEgg — index 20)"
    );
    assert_eq!(
        paired_meta(&all, offspring, IDX_FOX_TRUSTED_1),
        None,
        "vanilla: ONE trusted entity only (index 21 stays default-omitted)"
    );
    // The egg consumption.
    b.refresh_inventory(&a).await;
    assert_eq!(
        slot(&a, 36).count,
        63,
        "vanilla: the egg is consumed exactly once (SpawnEggItem.java:192)"
    );
    // The parent survives (no removal for its id in the window).
    assert!(
        !ev.iter()
            .chain(all.iter())
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&parent.id))),
        "vanilla: the parent must SURVIVE the egg use (only the offspring \
         spawns)"
    );
    a.assert_healthy();
}

/// VANILLA: the berry-breeding trust chain — `Animal.mobInteract`
/// (`Animal.java:144-174`): full-health adult + FOX_FOOD (sweet_berries —
/// `data/minecraft/tags/item/fox_food.json`) + `canFallInLove` (inLove ≤ 0
/// — 178-180) → `setInLove(player)` (182-188: inLove 600 + loveCause =
/// the player reference + **EntityEvent 18** broadcast) + `playEatingSound`
/// → `Fox.playEatingSound` = **FOX_EAT 1.0/1.0 EXACT** (`Fox.java:378-381`)
/// + `usePlayerItem` (consume 1). `FoxBreedGoal.breed`
/// (`Fox.java:909-935`): the offspring (`Fox.getBreedOffspring` — variant
/// `nextBoolean ? this : partner` → ∈ {snow, red} for snow+red parents)
/// trusts `animalLoveCause` (919-921) and `partnerLoveCause` ONLY when the
/// two DIFFER (922-927) — ONE player feeding BOTH parents → animalLoveCause
/// == partnerLoveCause → **EXACTLY ONE trusted entry** (slot 0); parents
/// `setAge(6000)` + `resetLove` (933-935). The breeding lifecycle machinery
/// itself is the `edge_breed*` family (cited); this row owns the fox
/// trust-inheritance + degenerate-variant legs.
/// PATH: op + sweet_berries ×64 in slot 0; summon the SNOW parent
/// (`{Type:"snow"}`) + the RED parent (`{}` — finalize skipped, the
/// define-time RED default stands) ADJACENT; poke each (love ×2); awaited
/// window for the offspring AddEntity (BreedGoal pairing).
/// EXPECT: exactly TWO EntityEvent 18 rows (one per parent) + exactly TWO
/// FOX_EAT sounds (1.0/1.0 each) + the berry stack 64→62; exactly ONE
/// offspring fox AddEntity within 300 ticks; its pairing carries baby
/// (16 = true), variant index 18 ∈ {ABSENT, 0, 1} (the disclosed 50/50
/// nextBoolean over {snow, red} — the WIRE form of RED (id 0 = the
/// default) is default-OMITTED, so ABSENT is a valid red draw; stock
/// observed ABSENT on the 2026-12-13 second run), trusted index 20 =
/// OptUuid(player), index 21 ABSENT (the single-love-cause contract).
/// WHY: the single trusted entry is the `!=` guard (922) — two different
/// players would produce TWO entries; the same player produces one no
/// matter which parent is `this`. The variant set {0, 1} is the exact
/// parent-variant set (a biome-random draw is impossible here —
/// getBreedOffspring never draws).
/// DETECTS: a missing love event, a wrong eat-sound shape, an unconsumed
/// berry, an offspring that trusts NOBODY (the egg/breed path forgetting
/// addTrustedEntity), a SECOND trusted slot for a single love cause, a
/// variant outside the parent set, a non-baby offspring.
/// LIMITS: the variant 50/50 is a DISCLOSED bounded invariant (one sample
/// per run — the row asserts membership, never a side); BreedGoal
/// proximity/pathfinding on the flat profile is trivial (the parents start
/// adjacent); the parents' post-breed state (age 6000 / love reset) has NO
/// wire surface (age-locked 17 stays clear — adults) and is not asserted;
/// heart particles are client-bound (excluded).
async fn sc_fox_berry_breeding_trust_and_variant_inheritance(b: &Backend) {
    let a = rig(b, OP_BREED, [8.5, 64.0, 8.5]).await;
    let uuid = { a.st().uuid };
    inventory(b, &a, OP_BREED, &[(0, "sweet_berries", 64)]).await;
    let snow = summon(b, &a, "fox", [10.5, 64.0, 8.5], "{Type:\"snow\"}").await;
    let red = summon(b, &a, "fox", [11.5, 64.0, 8.5], "{}").await;
    steps(b, SETTLE).await;
    // Feed BOTH parents (the love entries).
    let m = a.mark();
    poke(b, &a, snow.id).await;
    steps(b, 4).await;
    poke(b, &a, red.id).await;
    steps(b, 4).await;
    let ev = a.events_since(m);
    let love = event_codes(&ev, snow.id);
    let love2 = event_codes(&ev, red.id);
    assert_eq!(
        love.iter().filter(|c| **c == EVT_IN_LOVE).count(),
        1,
        "vanilla: the snow parent emits exactly ONE EntityEvent 18 (love \
         entry — Animal.java:188), codes {love:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        love2.iter().filter(|c| **c == EVT_IN_LOVE).count(),
        1,
        "vanilla: the red parent emits exactly ONE EntityEvent 18, \
         codes {love2:?}:\n{}",
        fmt_events(&ev)
    );
    let eats = sound_reports(&ev, "entity.fox.eat");
    assert_eq!(
        eats.len(),
        2,
        "vanilla: exactly TWO fox.eat sounds (one per feed — Fox.java:380), \
         got {eats:?}:\n{}",
        fmt_events(&ev)
    );
    for &(_, v, p) in &eats {
        assert!(
            (v - 1.0).abs() < 1e-6 && (p - 1.0).abs() < 1e-6,
            "vanilla: FOX_EAT carries the exact literals 1.0/1.0 \
             (Fox.java:380 playSound(FOX_EAT, 1.0F, 1.0F)), got {v}/{p}"
        );
    }
    b.refresh_inventory(&a).await;
    assert_eq!(
        slot(&a, 36).count,
        62,
        "vanilla: each love-feed consumes exactly one berry \
         (Animal.java:154 usePlayerItem)"
    );
    // The breeding window: the offspring AddEntity.
    let m2 = a.mark();
    let _ev2 = await_event(
        b,
        &a,
        m2,
        300,
        "the bred offspring fox AddEntity (FoxBreedGoal.breed — \
         Fox.java:909-935)",
        |ev| {
            // The mark postdates both parents: the window holds ONLY the
            // offspring's AddEntity.
            !added(ev, vanilla::entity_type("fox")).is_empty()
        },
    )
    .await;
    steps(b, SETTLE).await;
    let all = a.events_since(0);
    let foxes = added(&all, vanilla::entity_type("fox"));
    assert_eq!(
        foxes.len(),
        3,
        "vanilla: exactly THREE fox AddEntities (two parents + ONE \
         offspring), got {foxes:?}"
    );
    let offspring = foxes
        .iter()
        .find(|f| f.1 != snow.id && f.1 != red.id)
        .map(|f| f.1)
        .expect("three foxes, two are the parents");
    assert_eq!(
        paired_meta(&all, offspring, IDX_BABY),
        Some(MetaValue::Bool(true)),
        "vanilla: the bred offspring is a BABY (Fox.java:937 \
         setAge(-24000) → AgeableMob.setAge:145-154 — index 16)"
    );
    let variant = paired_meta(&all, offspring, FOX_IDX_VARIANT);
    assert!(
        matches!(
            variant,
            None | Some(MetaValue::Int(0)) | Some(MetaValue::Int(1))
        ),
        "vanilla: the offspring variant is one of the PARENT set \
         {{snow=1, red=0}} (Fox.java:322-331 nextBoolean over the two \
         parents — a biome draw is impossible in getBreedOffspring; the \
         WIRE form of RED (id 0 = the DEFAULT) is default-OMITTED — \
         ServerEntity.java:97 — so None IS a valid red draw; stock \
         observed None on the 2026-12-13 second run), got {variant:?}"
    );
    assert_eq!(
        paired_meta(&all, offspring, IDX_FOX_TRUSTED_0),
        Some(MetaValue::OptUuid(Some(uuid))),
        "vanilla: the offspring trusts its love cause (Fox.java:919-921 — \
         the feeding player)"
    );
    assert_eq!(
        paired_meta(&all, offspring, IDX_FOX_TRUSTED_1),
        None,
        "vanilla: ONE trusted entry — animalLoveCause == partnerLoveCause \
         (the same player fed both) so the `!=` guard (Fox.java:922) skips \
         the second slot"
    );
    a.assert_healthy();
}

dual! {
    fox_trusted_nbt_wire_matrix / stock_fox_trusted_nbt_wire_matrix => sc_fox_trusted_nbt_wire_matrix();
    fox_spawn_egg_trust_offspring / stock_fox_spawn_egg_trust_offspring => sc_fox_spawn_egg_trust_offspring();
    fox_berry_breeding_trust_and_variant_inheritance / stock_fox_berry_breeding_trust_and_variant_inheritance => sc_fox_berry_breeding_trust_and_variant_inheritance();
}
