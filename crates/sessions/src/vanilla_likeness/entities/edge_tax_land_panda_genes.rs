//! `edge_tax_land_panda` GENE/FLAG rows — the PANDA slice of the trio
//! (uniform setup mask ENT-edge_polarbear_panda_parrot-01). Status: AWAITING
//! VALIDATION. PD1 gene pairing + attribute deviation, PD2 worried+thunder
//! sit, PD3 unhappy cascade, PD4 baby sneeze cascade, PD5 playful cliff roll.
//!
//! The full wire-index inventory (RE-DERIVED chain), the mask class and the
//! shared constants live in `edge_tax_land_polarbear_support` and are
//! repeated per test in the VANILLA blocks below.
//!
//! Scenario order (coordinator ruling): PD1 first; PD2 after PB4; the
//! conditional PD3 (setInLove wire observability TRACED — `Animal.setInLove`
//! broadcasts EntityEvent 18, `Animal.java:182-189`, so the love precondition
//! IS observable and PD3 ships with the EntityEvent-18 proof), PD4, PD5 in
//! the RNG tail.

use super::edge_spawn_support::summon;
use super::edge_tax_land_polarbear_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::MetaValue;

const OP_PANDA: &str = "TaxLaPdOp";

/// The first EntityData row carrying index 21 or 22 (the gene bytes) of
/// entity `id` — the pairing bundle ships every non-default accessor value
/// at tracking start (`ServerEntity.java:97,331-352`).
fn gene_pair(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
) -> Option<(MetaValue, MetaValue)> {
    let st = ev.iter().find(|e| match &e.pkt {
        crate::vanilla_likeness::harness::packets::Cb::EntityData { id: i, values } => {
            *i == id
                && values
                    .iter()
                    .any(|(k, _)| *k == PANDA_MAIN_GENE || *k == PANDA_HIDDEN_GENE)
        }
        _ => false,
    })?;
    match &st.pkt {
        crate::vanilla_likeness::harness::packets::Cb::EntityData { values, .. } => {
            let main = values
                .iter()
                .find(|(k, _)| *k == PANDA_MAIN_GENE)
                .map(|(_, v)| v.clone());
            let hidden = values
                .iter()
                .find(|(k, _)| *k == PANDA_HIDDEN_GENE)
                .map(|(_, v)| v.clone());
            Some((main?, hidden?))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// PD1 — gene pairing + attribute deviation
// ---------------------------------------------------------------------------

/// VANILLA: `Panda.readAdditionalSaveData` (`Panda.java:246-250`): `MainGene`
///   /`HiddenGene` via `Panda.Gene.CODEC` (`StringRepresentable.fromEnum`,
///   `:742`; names `:740`: normal/lazy/worried/playful/brown/weak/aggressive,
///   ids 0..6) → `setMainGene`/`setHiddenGene` (`:184-202`); invalid or
///   absent name → `.orElse(Panda.Gene.NORMAL)` (`:248-249`). Wire indices
///   RE-DERIVED from the declaration order (`Panda.java:79-84`, wire index =
///   static declaration order per `ClassTreeIdRegistry` +
///   `SynchedEntityData.Builder.define`): MAIN_GENE **21**, HIDDEN_GENE
///   **22** — NOT the memo's 20/21 (that order came from `defineSynchedData`
///   `:213-221`; `EAT_COUNTER` is declared at `:81` BEFORE `MAIN_GENE_ID` at
///   `:82`). `finalizeSpawn` (`:566-577`) randomizes BOTH genes and runs
///   `setAttributes()` (`:610-619`: isWeak → MAX_HEALTH 10, isLazy → speed
///   0.07) — but `/summon <e> <pos> <nbt>` passes `finalize=false`
///   (`SummonCommand.java:45-46` vs `:42/:44`) → the NBT genes pair EXACTLY
///   and the attributes NEVER change: health stays 20.0 (default MAX_HEALTH;
///   `Panda.createAttributes` `:292-294` adds no MAX_HEALTH) even for
///   weak-weak genes that WOULD set 10.0 under finalize. The health wire
///   surface is `LivingEntity` index **9** (FLOAT, default 1.0F —
///   `LivingEntity.java:185,:331`; the constructor sets health = max health
///   `:292`, so 20.0 ≠ default → paired).
/// PATH: op player; per row `/summon minecraft:panda <pos> <nbt>`; the FIRST
///   EntityData bundle carrying index 21/22 pins the gene values + the index
///   9 health; absent rows assert the default-omission sentinel.
/// EXPECT: weak+weak → 21=Byte(5), 22=Byte(5), health 20.0; aggressive+weak
///   → 21=Byte(6), 22=Byte(5), health 20.0; main-only weak → 21=Byte(5),
///   22 OMITTED; invalid gene name → 21 AND 22 OMITTED (orElse NORMAL);
///   empty NBT → both OMITTED. Health 20.0 in every row.
/// WHY: the string codec maps exactly the seven enum names; ids are the
///   enum `id` fields; the default-omission rule (`ServerEntity.java:97`)
///   makes 0 the absent sentinel; health 20.0 = `Mth.clamp(20.0, 0, 20)` at
///   construction, float-exact on the wire.
/// DETECTS: the memo's wrong 20/21 indices, genes silently re-randomized by
///   finalizeSpawn, `setAttributes` running on the NBT path (health 10.0),
///   the invalid-name fallback, dirty-flag leaks.
/// LIMITS: the variant→behavior legs (isWeak/isAggressive effects) are the
///   PD2/PD5 rows' territory; this row pins the wire pairing + attribute
///   deviation only.
async fn sc_panda_gene_pairing_and_health_deviation(b: &Backend) {
    require_pbp_surface(b, "panda gene pairing");
    b.freeze().await;
    let a = op_player(b, OP_PANDA, [8.5, 64.0, 8.5]).await;
    let rows: [(&str, Option<i8>, Option<i8>); 5] = [
        (
            r#"{MainGene:"weak",HiddenGene:"weak"}"#,
            Some(GENE_WEAK),
            Some(GENE_WEAK),
        ),
        (
            r#"{MainGene:"aggressive",HiddenGene:"weak"}"#,
            Some(GENE_AGGRESSIVE),
            Some(GENE_WEAK),
        ),
        (r#"{MainGene:"weak"}"#, Some(GENE_WEAK), None),
        (r#"{MainGene:"not_a_gene"}"#, None, None),
        ("{}", None, None),
    ];
    for (i, (nbt, want_main, want_hidden)) in rows.into_iter().enumerate() {
        let pos = [12.5 + 3.0 * i as f64, 64.0, 8.5];
        let m = a.mark();
        let s = summon(b, &a, "panda", pos, nbt).await;
        match (want_main, want_hidden) {
            (Some(wm), Some(wh)) => {
                let ev = await_event(
                    b,
                    &a,
                    m,
                    5,
                    &format!("the gene pairing bundle of {nbt}"),
                    |ev| gene_pair(ev, s.id).is_some(),
                )
                .await;
                let (main, hidden) = gene_pair(&ev, s.id).unwrap();
                assert_eq!(
                    main,
                    MetaValue::Byte(wm),
                    "vanilla: {nbt} must pair MAIN_GENE(21) = Byte({wm}) \
                     (Panda.java:79,:82,:248 — declaration-order chain), got {main:?}:\n{}",
                    fmt_events(&ev)
                );
                assert_eq!(
                    hidden,
                    MetaValue::Byte(wh),
                    "vanilla: {nbt} must pair HIDDEN_GENE(22) = Byte({wh}), got {hidden:?}:\n{}",
                    fmt_events(&ev)
                );
                let health = last_float(&ev, s.id, LE_HEALTH);
                assert!(
                    (health.unwrap_or(f32::NAN) - 20.0).abs() < 1e-6,
                    "vanilla: the NBT-summon path skips finalizeSpawn \
                     (SummonCommand.java:45-46) → setAttributes never runs → \
                     health stays 20.0 (NOT 10.0 — the weak-gene deviation), \
                     got {health:?} at index {LE_HEALTH}:\n{}",
                    fmt_events(&ev)
                );
            }
            (Some(wm), None) => {
                let ev = await_event(
                    b,
                    &a,
                    m,
                    5,
                    &format!("the main-gene pairing of {nbt}"),
                    |ev| {
                        byte_rows(ev, s.id, PANDA_MAIN_GENE).len()
                            + byte_rows(ev, s.id, PANDA_HIDDEN_GENE).len()
                            > 0
                    },
                )
                .await;
                assert_eq!(
                    last_byte(&ev, s.id, PANDA_MAIN_GENE),
                    Some(wm),
                    "vanilla: {nbt} pairs MAIN_GENE(21) = Byte({wm}), got {:?}:\n{}",
                    last_byte(&ev, s.id, PANDA_MAIN_GENE),
                    fmt_events(&ev)
                );
                assert!(
                    byte_rows(&ev, s.id, PANDA_HIDDEN_GENE).is_empty(),
                    "vanilla: an absent HiddenGene falls back to NORMAL 0 = \
                     DEFAULT → OMITTED (Panda.java:249 orElse; ServerEntity.java:97), got:\n{}",
                    fmt_events(&ev)
                );
            }
            (None, None) => {
                steps(b, 3).await;
                let ev = a.events_since(m);
                assert!(
                    byte_rows(&ev, s.id, PANDA_MAIN_GENE).is_empty()
                        && byte_rows(&ev, s.id, PANDA_HIDDEN_GENE).is_empty(),
                    "vanilla: {nbt} pairs NO gene bytes (NORMAL 0 = default is \
                     omitted — Panda.java:248-249 orElse, ServerEntity.java:97), got:\n{}",
                    fmt_events(&ev)
                );
                assert!(
                    last_float(&ev, s.id, LE_HEALTH).is_some(),
                    "vanilla: the health row (index {LE_HEALTH} = 20.0, non-default \
                     vs 1.0F) must pair for {nbt}:\n{}",
                    fmt_events(&ev)
                );
                assert!(
                    (last_float(&ev, s.id, LE_HEALTH).unwrap() - 20.0).abs() < 1e-6,
                    "vanilla: health 20.0 for {nbt}"
                );
            }
            (None, Some(_)) => {
                unreachable!("the PD1 row matrix never pairs a hidden gene without a main gene")
            }
        }
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// PD2 — worried panda sits in thunder
// ---------------------------------------------------------------------------

/// VANILLA: `Panda.tick` (`Panda.java:345-354`): a WORRIED panda (variant ==
///   WORRIED — `isWorried` `:304-306` ← `getVariantFromGenes` `:768-770`:
///   main non-recessive → main; WORRIED id 2 `:740`) that is `isThundering()`
///   ∧ !isInWater → `sit(true)` + `eat(false)` EVERY tick; else if !isEating
///   → `sit(false)`. `sit` = FLAGS bit 3 (`:136-138`, bit literal `:89`) at
///   wire index **23** (declaration order `:84`); `eat(false)` sets EAT
///   (index 20) to 0 — already 0 → NO dirty row. `/weather thunder` is
///   deterministic (the thunder flag; `WeatherCommand.java:28-31,55-58`
///   replies `commands.weather.set.thunder`). The panda is placed 9.5 blocks
///   from the player — outside `PandaAvoidGoal`'s 8-block player radius
///   (`:872-885`, canUse requires isWorried ∧ canPerformAction ∧ super) so
///   nothing moves it; `PandaSitGoal` stays off (empty hand + no bamboo
///   ItemEntity nearby, `:897-900`).
/// PATH: op player; `/summon minecraft:panda <pos> {MainGene:"worried"}` →
///   the pairing pairs MAIN_GENE(21)=Byte(2) (positive tracking evidence +
///   the worried-law leg); baseline 20 ticks clear (NO index-23 row);
///   `/weather thunder` → bounded wait for the index-23 Byte(8) row;
///   `/weather clear` → bounded wait for the index-23 Byte(0) row.
/// EXPECT: pairing 21=Byte(2); NO index-23 row in the 20-tick clear
///   baseline; Byte(8) within 130 ticks of `/weather thunder` — the ramp is
///   QUADRATIC: `isThundering()` = `thunderLevel × rainLevel > 0.9`
///   (`Level.java:746-748`) and both levels ramp +0.01/tick from clear
///   (`ServerLevel.java:786-800`) → the product crosses 0.9 at ~95 ticks
///   (probe P-F red form: a 10-tick window saw nothing); Byte(0) within
///   10 ticks of `/weather clear` (the ramp DOWN crosses at ~6 ticks); NO
///   index-20 (EAT) row at any point (eat(false) on a 0 counter is not
///   dirty).
/// WHY: `setFlag` (`:227-236`) dirties only on change (`SynchedEntityData.set`
///   notEqual, `SynchedEntityData.java:66-77`); the sit law is per-tick and
///   weather is a server flag — fully deterministic.
/// DETECTS: the wrong FLAGS index (20 vs 23 — the memo's defineSynchedData
///   order), sit not firing in thunder, sit persisting after clear, a spurious
///   EAT row, the worried variant not pairing.
/// LIMITS: the `isScared` mobInteract gate (`:634-635`) and the rain-level
///   shake family are other slices'; only the sit law is asserted here.
async fn sc_panda_worried_thunder_sits(b: &Backend) {
    require_pbp_surface(b, "panda worried+thunder");
    b.freeze().await;
    let a = op_player(b, OP_PANDA, [8.5, 64.0, 8.5]).await;
    let pos = [8.5, 64.0, 18.0];
    let m = a.mark();
    let s = summon(b, &a, "panda", pos, r#"{MainGene:"worried"}"#).await;
    let ev = await_event(b, &a, m, 5, "the worried-gene pairing bundle", |ev| {
        byte_rows(ev, s.id, PANDA_MAIN_GENE).len() > 0
    })
    .await;
    assert_eq!(
        last_byte(&ev, s.id, PANDA_MAIN_GENE),
        Some(2),
        "vanilla: MainGene \"worried\" pairs MAIN_GENE(21) = Byte(2) \
         (Panda.java:740,:248), got {:?}:\n{}",
        last_byte(&ev, s.id, PANDA_MAIN_GENE),
        fmt_events(&ev)
    );
    // Clear-weather baseline: no FLAGS row at all.
    let m0 = a.mark();
    steps(b, 20).await;
    let base = a.events_since(m0);
    assert!(
        byte_rows(&base, s.id, PANDA_FLAGS).is_empty(),
        "vanilla: a worried panda in CLEAR weather must NOT sync the FLAGS \
         index (sit off = default 0 omitted — Panda.java:351-353, \
         ServerEntity.java:97), got:\n{}",
        fmt_events(&base)
    );
    // Thunder → sit bit ON.
    cmd(b, &a, "weather thunder", "commands.weather.set.thunder").await;
    let m1 = a.mark();
    let ev1 = await_event(
        b,
        &a,
        m1,
        130,
        "the thunder sit bit (FLAGS 23 bit 3)",
        |ev| {
            byte_rows(ev, s.id, PANDA_FLAGS)
                .iter()
                .any(|(_, v)| *v & PANDA_FLAG_SIT != 0)
        },
    )
    .await;
    let sit_rows = byte_rows(&ev1, s.id, PANDA_FLAGS)
        .into_iter()
        .filter(|(_, v)| *v & PANDA_FLAG_SIT != 0)
        .collect::<Vec<_>>();
    assert!(
        sit_rows.iter().all(|(_, v)| *v == PANDA_FLAG_SIT),
        "vanilla: the thunder row must carry EXACTLY the SIT bit 8 (Panda.java:349 \
         sit(true) only — eat(false) keeps EAT 0), got {sit_rows:?}:\n{}",
        fmt_events(&ev1)
    );
    assert!(
        byte_rows(&ev1, s.id, PANDA_EAT).is_empty(),
        "vanilla: eat(false) on a 0 EAT counter is NOT dirty (SynchedEntityData.java:66-77) \
         — no index-{PANDA_EAT} row may appear:\n{}",
        fmt_events(&ev1)
    );
    // Clear → sit bit OFF.
    cmd(b, &a, "weather clear", "commands.weather.set.clear").await;
    let m2 = a.mark();
    let ev2 = await_event(
        b,
        &a,
        m2,
        10,
        "the clear-weather sit release (FLAGS 23 byte 0)",
        |ev| {
            byte_rows(ev, s.id, PANDA_FLAGS)
                .iter()
                .any(|(_, v)| *v == 0)
        },
    )
    .await;
    let off = byte_rows(&ev2, s.id, PANDA_FLAGS)
        .into_iter()
        .find(|(_, v)| *v == 0)
        .unwrap();
    let base = ev2.first().map(|e| e.tick).unwrap_or(0);
    assert!(
        off.0 <= base + 10,
        "vanilla: sit(false) must land within 10 ticks of the weather clear \
         (Panda.java:351-353 runs every tick), got {:?}",
        off
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// PD3 — unhappy cascade (conditional: setInLove traced observable)
// ---------------------------------------------------------------------------

/// VANILLA: TWO in-love adults with NO bamboo block in the scan ring take
///   the unhappy cascade instead of breeding. `Animal.setInLove`
///   (`Animal.java:182-189`) sets `inLove = 600` and BROADCASTS EntityEvent
///   18 — the wire-observable love precondition (the PD3 conditional is
///   RESOLVED: observable, so PD3 ships). `PandaBreedGoal.canUse`
///   (`Panda.java:813-834`): `super.canUse()` (BreedGoal: in love ∧ free
///   partner within inflate(8) — `BreedGoal.java` getFreePartner) ∧
///   `getUnhappyCounter() == 0` ∧ `!canFindBamboo()` (scan y+0..2, ring r<8
///   for BAMBOO blocks — `:836-854`; flat world + stone pen = none) →
///   `setUnhappyCounter(32)` (`:818`, TOTAL_UNHAPPY_TIME `:93`) + cooldown
///   `tickCount+600` and RETURN FALSE (the goal never starts → no breeding).
///   `Panda.tick` (`:363-373`): while counter > 0 — `PANDA_CANT_BREED`
///   (playSound 1.0/1.0, `:368-370`) EXACTLY at counter == 29 and == 14,
///   decrement per tick. TIMING: the goal runs INSIDE `super.tick()`
///   (`Panda.java:346` → LivingEntity.tick → serverAiStep → goals) and the
///   counter block runs AFTER → at the trigger tick T the set(32) and the
///   decrement to 31 coalesce into ONE packed row (ServerEntity packs dirty
///   values once per tick) → the first index-18 row is **31** at T, then
///   31-n at T+n (n = 0..31, 32 rows), and the sounds land at T+3 (counter
///   29) and T+18 (counter 14).
/// PATH: pen2 rig (player + both pandas share the 2x2 room — the SmolMC
///   visible_line interact gate parity); bamboo in hand; SIMULTANEOUS feeds
///   — mark → poke A → EntityEvent 18 proof, then mark → poke B → proof
///   (mark BEFORE each poke: `poke`'s trailing quiet() would drain the
///   broadcast). BOTH must be in love: `BreedGoal.canUse` requires a free
///   in-love partner (BreedGoal.java:35-42), so a staggered feed never
///   cascades. Both goals evaluate on the same server tick → shared anchor
///   T expected. Bounded wait for the first index-18 row per panda; exact
///   row-sequence + sound-MULTISET asserts.
/// EXPECT: per panda (anchor T = its first index-18 row, value 31): rows
///   31,30,...,0 at T..T+31 (32 rows, step -1); EXACTLY four
///   `entity.panda.cant_breed` (1.0/1.0) in the window — the MULTISET
///   {T_A+3, T_B+3, T_A+18, T_B+18} over both anchors (two emitters, one
///   law each); NO baby panda AddEntity in the whole window (the cascade
///   blocked breeding).
/// WHY: the counter is a synched INT (index 18, declaration order
///   `Panda.java:79`); the goal-then-tick ordering within one server tick
///   is deterministic; the sound offsets follow the counter law exactly.
/// DETECTS: the wrong UNHAPPY index, the cascade not firing, a breeding
///   attempt instead (baby spawns), sound offsets off by the coalescing
///   tick (T+2/T+17 vs T+3/T+18 — the first-row-32 error form), the
///   600-tick cooldown re-triggering inside the window.
/// LIMITS: the lookAt rotation (`:364-366`) is not wire-asserted; the
///   second cascade after the 600-tick cooldown is outside the window;
///   heart particles are client-side (the EntityEvent 18 broadcast IS the
///   observable — edge_breed_breeding.rs documents the same).
async fn sc_panda_unhappy_cascade_no_bamboo(b: &Backend) {
    require_pbp_surface(b, "panda unhappy cascade");
    b.freeze().await;
    let a = op_player(b, OP_PANDA, [1.5, 64.0, 0.5]).await;
    pen2(b, 1, 0).await;
    inventory(b, &a, OP_PANDA, &[(0, "bamboo", 4)]).await;
    let (_, pa, _, _) = summon_wait(b, &a, "panda", [2.5, 64.0, 0.5], "{}").await;
    let (_, pb, _, _) = summon_wait(b, &a, "panda", [1.5, 64.0, 1.5], "{}").await;
    b.tick(2).await;
    let want_ty = crate::vanilla_likeness::vanilla::entity_type("panda");
    let m_start = a.mark();
    // SIMULTANEOUS feeds: `BreedGoal.canUse` requires the animal to be in
    // love AND a FREE in-love partner (BreedGoal.java:35-42), so the cascade
    // precondition needs BOTH pandas in love — a staggered feed never
    // cascades (shard pvdaap_5 red form: "first UNHAPPY row" never came).
    // Both goals evaluate on the same server tick → both counters set 32
    // together. Sound attribution: the scene holds exactly TWO emitters of
    // `cant_breed`, so the law is the MULTISET over both anchors.
    // ORDER: mark BEFORE each poke (the breed-lane ordering — `poke`'s
    // trailing `quiet()` would drain EntityEvent 18; shard 4mbc74iz).
    let mut anchors: Vec<(i32, u64)> = Vec::new();
    for (id, name) in [(pa, "A"), (pb, "B")] {
        let mlove = a.mark();
        poke(b, &a, id).await;
        await_event(
            b,
            &a,
            mlove,
            10,
            &format!("EntityEvent 18 on panda {name} (setInLove)"),
            |ev| has_event(ev, id, 18),
        )
        .await;
    }
    for (id, name) in [(pa, "A"), (pb, "B")] {
        let ev = await_event(
            b,
            &a,
            m_start,
            10,
            &format!("the first UNHAPPY row of panda {name}"),
            |ev| !int_rows(ev, id, PANDA_UNHAPPY).is_empty(),
        )
        .await;
        let rows = int_rows(&ev, id, PANDA_UNHAPPY);
        assert_eq!(
            rows[0].1,
            PANDA_UNHAPPY_START - 1,
            "vanilla: the first UNHAPPY row of {name} must be 31 — the goal sets 32 \
             (Panda.java:818) and Panda.tick's decrement (:372) coalesces in the same \
             server tick (Panda.java:346 super-first ordering; ServerEntity packs once \
             per tick), got {:?}:\n{}",
            rows,
            fmt_events(&ev)
        );
        anchors.push((id, rows[0].0));
    }
    // Advance past the sound offsets AND the full ramp end (T+31), then
    // re-read the FULL shared window and assert both ramps + the sound
    // multiset together.
    steps(b, 40).await;
    let all = a.events_since(m_start);
    for (id, name) in [(pa, "A"), (pb, "B")] {
        let t0 = anchors
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, t)| *t)
            .unwrap();
        let rows = int_rows(&all, id, PANDA_UNHAPPY);
        assert_eq!(
            rows.iter().map(|r| r.1).collect::<Vec<_>>(),
            (0..32).rev().collect::<Vec<i32>>(),
            "vanilla: the UNHAPPY ramp of {name} must be 31..0 one row per tick \
             (Panda.java:363-373; first row 31 = the coalesced set+decrement), \
             got {rows:?}:\n{}",
            fmt_events(&all)
        );
        assert_eq!(
            rows.first().map(|r| r.0),
            Some(t0),
            "vanilla: {name}'s ramp must start at its first row tick {t0}, got {:?}:\n{}",
            rows.first(),
            fmt_events(&all)
        );
    }
    // The CANT_BREED sounds — MULTISET law: one emitter per cascading panda
    // (exactly two here), each firing at (its anchor T)+3 (counter 29) and
    // T+18 (counter 14) (Panda.java:368-370).
    let snd = scene_sounds(&all, "entity.panda.cant_breed");
    let mut ticks: Vec<u64> = snd.iter().map(|r| r.0).collect();
    ticks.sort_unstable();
    let mut want: Vec<u64> = anchors.iter().flat_map(|&(_, t)| [t + 3, t + 18]).collect();
    want.sort_unstable();
    assert_eq!(
        ticks,
        want,
        "vanilla: PANDA_CANT_BREED fires EXACTLY at counter 29 (T+3) and 14 (T+18) \
         (Panda.java:368-370) for EACH cascading panda — the multiset over both \
         anchors, got {snd:?} (want {want:?}):\n{}",
        fmt_events(&all)
    );
    for r in &snd {
        assert!(
            (r.1 - 1.0).abs() < 1e-6 && (r.2 - 1.0).abs() < 1e-6,
            "vanilla: cant_breed is playSound(event, 1.0F, 1.0F) (Panda.java:369), \
             got {}/{}",
            r.1,
            r.2
        );
    }
    // No breeding: no third panda AddEntity in the whole window.
    steps(b, 8).await;
    let all = a.events_since(m_start);
    let pandas = added(&all, want_ty);
    assert_eq!(
        pandas.len(),
        0,
        "vanilla: the cascade returns false from canUse (Panda.java:827) — the goal \
         never starts, so NO baby panda may spawn in the window:\n{}",
        fmt_events(&all)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// PD4 — baby sneeze cascade (RNG tail: bounded retry)
// ---------------------------------------------------------------------------

/// VANILLA: a WEAK baby panda sneezes. `PandaSneezeGoal.canUse`
///   (`Panda.java:986-989`): isBaby ∧ canPerformAction (`:711-713`) ∧
///   (isWeak ∧ `nextInt(reducedTickDelay(500)) == 1` → 1/250 eligible tick;
///   else `nextInt(reducedTickDelay(6000)) == 1` → 1/3000; `Goal.reducedTickDelay`
///   = ceil(t/2) — `Goal.java:52-54`). isWeak holds for weak+weak genes
///   (`getVariantFromGenes` `:768-770`: main recessive ∧ main == hidden →
///   main = WEAK). `start()` → `sneeze(true)` (`:997-999` → `:164-170`:
///   FLAGS bit 1 at index **23**, counter untouched). `Panda.tick`
///   (`:375-383`): per tick counter++ (index **19**); at counter == 1 →
///   `PANDA_PRE_SNEEZE` (1.0/1.0, `:381`); at counter > 20 → `sneeze(false)`
///   (flag OFF + counter 0 — coalesced) + `afterSneeze()` (`:518-543`:
///   SNEEZE particle + `PANDA_SNEEZE` 1.0/1.0 `:523` + nearby adult grounded
///   pandas jump + the 1/700 slime-ball gift drop — EXCLUDED, extreme RNG).
///   With the flag ON at trigger tick S: rows idx 19 = 1..20 at S..S+19,
///   idx 23 = 2 at S and 0 at S+20; PRE_SNEEZE at S; SNEEZE at S+20.
/// PATH: op player; `/summon minecraft:panda <pos> {Age:-24000,MainGene:"weak",
///   HiddenGene:"weak"}` (AI ON — the goal must run); bounded retry in 100-tick
///   chunks up to 6000 ticks for the first idx-23 Byte(2) row (P(miss) over
///   6000 eligible ticks ≈ (249/250)^6000 ≈ 3.6e-11 — a justified bound, not
///   an assumed outcome); exact window asserts after.
/// EXPECT: baby pairing pairs BABY(16)=true (the Age leg); the flag-2 row at
///   S; PRE_SNEEZE (1.0/1.0, scene-isolated window match — one panda in
///   the scene, probe P-E D10) at S — exactly ONE inside the first sequence
///   window [S, S+20]; idx-19 rows 1..20 at S..S+19;
///   idx-23 Byte(0) AND idx-19 Int(0) rows at S+20; SNEEZE (1.0/1.0)
///   at S+20 — exactly ONE inside the first sequence window. RE-TRIGGER
///   LAW: a weak baby's goal re-rolls 1/250 per eligible tick, so later
///   sequences MAY follow; each consecutive PRE_SNEEZE/SNEEZE pair is ≥ 21
///   ticks apart (F1: the goal has NO cooldown — canUse re-rolls at S+21,
///   Panda.java:988; canPerformAction is always-true for the fixture
///   :711-713). The COUNT is RNG; the spacing is the law.
/// WHY: the counter/flag laws are exact once the goal fires; the goal roll is
///   the only RNG and is bounded by the retry window.
/// DETECTS: the wrong SNEEZE index (memo's 19 stands; the EAT/genes legs are
///   PD1's), the ramp ending early/late, the PRE_SNEEZE offset, the flag not
///   clearing, a non-baby sneezing (canUse's isBaby leg).
/// LIMITS: the 1/700 gift drop is EXCLUDED (VanillaGiftLoot/PANDA_SNEEZE
///   table — extreme RNG); the nearby-adult-jump leg has no adult in the
///   scene (scene isolation); the non-weak 1/3000 path is not asserted.
async fn sc_panda_baby_sneeze_cascade(b: &Backend) {
    require_pbp_surface(b, "panda baby sneeze");
    b.freeze().await;
    let a = op_player(b, OP_PANDA, [8.5, 64.0, 8.5]).await;
    let pos = [11.5, 64.0, 8.5];
    let m = a.mark();
    let s = summon(
        b,
        &a,
        "panda",
        pos,
        r#"{Age:-24000,MainGene:"weak",HiddenGene:"weak"}"#,
    )
    .await;
    // The Age leg: BABY(16) pairs BOOL true (non-default; probe P-A proved
    // the boolean pairing is MetaValue::Bool).
    let pair = await_event(b, &a, m, 5, "the baby panda pairing bundle", |ev| {
        bool_rows(ev, s.id, AGE_BABY).iter().any(|(_, v)| *v)
    })
    .await;
    assert!(
        bool_rows(&pair, s.id, AGE_BABY).iter().any(|(_, v)| *v),
        "vanilla: {{Age:-24000}} must pair BABY(16) = true (AgeableMob.java:30,104 — \
         declaration-order chain; the trio chain has no AgeableMob skip), got:\n{}",
        fmt_events(&pair)
    );
    // Bounded retry for the goal roll (1/250 per eligible tick).
    let mut trigger: Option<(u64, i8)> = None;
    for _ in 0..(PD4_MAX_TICKS / 100) {
        steps(b, 100).await;
        let ev = a.events_since(m);
        if let Some(row) = byte_rows(&ev, s.id, PANDA_FLAGS)
            .into_iter()
            .find(|(_, v)| *v & PANDA_FLAG_SNEEZE != 0)
        {
            trigger = Some(row);
            break;
        }
    }
    let (ts, _byte) = trigger.unwrap_or_else(|| {
        panic!(
            "vanilla: a weak baby panda must sneeze within {PD4_MAX_TICKS} ticks \
             (1/250 per eligible tick — Panda.java:988, Goal.java:52-54); P(miss) \
             ≈ 3.6e-11 — this bound failing is a real discrepancy:\n{}",
            fmt_events(&a.events_since(m))
        )
    });
    assert_eq!(
        _byte, PANDA_FLAG_SNEEZE,
        "vanilla: the sneeze row carries EXACTLY FLAG bit 2 (Panda.java:165,87), \
         got {_byte}"
    );
    // The exact window: S..S+20.
    steps(b, 24).await;
    let ev = a.events_since(m);
    let ramp = int_rows(&ev, s.id, PANDA_SNEEZE)
        .into_iter()
        // F1: window [S, S+20] — the first sequence ends at the S+20 flag
        // clear; a legal re-roll at S+21 (no cooldown) starts sequence 2.
        .filter(|(t, _)| *t >= ts && *t <= ts + 20)
        .collect::<Vec<_>>();
    assert_eq!(
        ramp.len(),
        21,
        "vanilla: the SNEEZE counter (index {PANDA_SNEEZE}) must ramp 1..20 at \
         S..S+19 then reset 0 at S+20 (Panda.java:375-383) — 21 rows, got {ramp:?}:\n{}",
        fmt_events(&ev)
    );
    for (n, row) in ramp.iter().take(20).enumerate() {
        assert_eq!(
            row.0,
            ts + n as u64,
            "vanilla: SNEEZE counter row {n} must land at S+{n} (Panda.java:376), \
             got {ramp:?}"
        );
        assert_eq!(
            row.1,
            n as i32 + 1,
            "vanilla: SNEEZE counter row {n} must be {}/{} (the ++ ramp), got {ramp:?}",
            n + 1,
            n + 1
        );
    }
    assert_eq!(
        ramp[20],
        (ts + 20, 0),
        "vanilla: counter 21 > 20 at S+20 → sneeze(false) resets the counter to 0 \
         (Panda.java:377-378,166-168), got {ramp:?}"
    );
    let flags = byte_rows(&ev, s.id, PANDA_FLAGS)
        .into_iter()
        .filter(|(t, _)| *t >= ts && *t <= ts + 21)
        .collect::<Vec<_>>();
    assert_eq!(
        flags.first().map(|r| (r.0, r.1)),
        Some((ts, PANDA_FLAG_SNEEZE)),
        "vanilla: the flag-2 row is at S with EXACTLY bit 2 (Panda.java:165,998), \
         got {flags:?}"
    );
    let off = flags.iter().find(|r| r.1 == 0).map(|r| r.0);
    assert_eq!(
        off,
        Some(ts + 20),
        "vanilla: counter > 20 at S+20 → sneeze(false) clears the flag (Panda.java:377-378), \
         got {flags:?}"
    );
    let pre = scene_sounds(&ev, "entity.panda.pre_sneeze");
    let pre_first: Vec<u64> = pre
        .iter()
        .map(|r| r.0)
        .filter(|t| *t >= ts && *t <= ts + 20)
        .collect();
    assert_eq!(
        pre_first,
        vec![ts],
        "vanilla: PANDA_PRE_SNEEZE (1.0/1.0) fires at counter == 1 = S (Panda.java:380-381) \
         — exactly ONE inside the first sequence window; got {pre:?}",
        pre = pre
    );
    // RE-TRIGGER LAW: a weak baby's PandaSneezeGoal re-rolls 1/250 per
    // eligible tick (Panda.java:988), so consecutive sequences may follow —
    // each needs the counter reset (S+20) + a fresh roll, hence spacing ≥ 21
    // (F1: NO cooldown — canUse re-rolls at S+21, Panda.java:988).
    // The COUNT is RNG; the spacing is the law.
    for w in pre.windows(2) {
        assert!(
            w[1].0 >= w[0].0 + 21,
            "vanilla: consecutive PRE_SNEEZE sequences must be ≥ 21 ticks apart \
             (counter reset at S+20 + fresh goal roll), got {pre:?}",
            pre = pre
        );
    }
    let end = scene_sounds(&ev, "entity.panda.sneeze");
    let end_first: Vec<u64> = end
        .iter()
        .map(|r| r.0)
        .filter(|t| *t >= ts && *t <= ts + 20)
        .collect();
    assert_eq!(
        end_first,
        vec![ts + 20],
        "vanilla: PANDA_SNEEZE (1.0/1.0) fires with afterSneeze at counter > 20 = S+20 \
         (Panda.java:377-379,523) — exactly ONE inside the first sequence window; \
         got {end:?}",
        end = end
    );
    for w in end.windows(2) {
        assert!(
            w[1].0 >= w[0].0 + 21,
            "vanilla: consecutive afterSneeze sounds must be ≥ 21 ticks apart \
             (one per sequence), got {end:?}",
            end = end
        );
    }
    for r in pre.iter().chain(end.iter()) {
        assert!(
            (r.1 - 1.0).abs() < 1e-6 && (r.2 - 1.0).abs() < 1.0 - 1e-6 && r.2 > 1e-6,
            "vanilla: the sneeze sounds are playSound(event, 1.0F, 1.0F) \
             (Panda.java:381,523), got {}/{}",
            r.1,
            r.2
        );
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// PD5 — playful cliff-edge roll (deterministic first branch)
// ---------------------------------------------------------------------------

/// VANILLA: a PLAYFUL panda at a cliff edge rolls WITHOUT any RNG.
///   `PandaRollGoal.canUse` (`Panda.java:1059-1076`): (isBaby ∨ isPlayful) ∧
///   onGround ∧ canPerformAction (`:711-713`) ∧ — the FIRST branch `:1071` —
///   the block at `blockPosition().offset(xStep, -1, zStep)` isAir → TRUE
///   (no roll at all otherwise: playful 1/30 via `nextInt(reducedTickDelay(60))`,
///   baby 1/250). xStep/zStep come from the yaw (`:1065-1069`): yaw 0 →
///   zDir = cos 0 = 1 → zStep +1, xStep 0 → the checked block is
///   (px, 63, pz+1). `start()` → `roll(true)` (FLAGS bit 2 at index **23**).
///   `handleRoll` (`:494-516`): counter++ per tick; at counter > 32 →
///   roll(false) — the counter reaches 33 at R+32 → the OFF row lands at
///   **R+32 EXACTLY**; at counter == 1 the impulse `rollDelta + (0, 0.27, 0)`
///   with multiplier 0.2 adult (`:502-507`) — applied from the NEXT tick's
///   travel (handleRoll runs AFTER super.tick() moves); counters 7/15/23 zero
///   horizontal + vy 0.27 iff onGround (`:508-512`).
/// PATH: op player; carve (px, 63, pz+1) to air; `/summon minecraft:panda
///   <pos> {MainGene:"playful",Rotation:[0.0f,0.0f]}`; settle 5; bounded wait
///   for the first idx-23 Byte(4) row (≤ 10 ticks — deterministic first
///   branch); exact window asserts.
/// EXPECT: the flag-4 row at R; NO flag-4 row in (R, R+32); the first flag-0
///   row at R+32 EXACTLY; the cumulative Y rise over (R, R+5] ∈ [0.2, 0.65]
///   (the 0.27 impulse + gravity 0.08/tick + 1/4096 quantization).
/// WHY: the air-below-step branch is RNG-free; the roll window is the exact
///   counter law; the rise band covers the impulse/gravity ordering and the
///   VecDeltaCodec 1/4096 rounding (≤ 1/8192 per row).
/// DETECTS: the wrong FLAGS index/bit, the roll window off by the coalescing
///   tick (R+31 vs R+32), the impulse never applying (flat Y), the playful
///   gate not pairing.
/// LIMITS: the horizontal impulse direction/zeroing law overlaps
///   edge_phys (membership cite only — not re-asserted); the re-roll after
///   R+32 is outside the window; the fall into the carved notch is harmless
///   (1 block < safe-fall 3).
async fn sc_panda_playful_roll_cliff_edge(b: &Backend) {
    require_pbp_surface(b, "panda playful roll");
    b.freeze().await;
    let a = op_player(b, OP_PANDA, [8.5, 64.0, 8.5]).await;
    let px = 12;
    let pz = 8;
    // Carve the step-below block to air (the RNG-free first branch).
    b.set_block([px, 63, pz + 1], "air", &[]).await;
    // D8 settle: the setblock admin reply races into the NEXT mark window
    // (shard 4mbc74iz red form — the summon success window saw a
    // setblock.success line and the helper rejected it).
    steps(b, 2).await;
    let pos = [px as f64 + 0.5, 64.0, pz as f64 + 0.5];
    let s = summon(
        b,
        &a,
        "panda",
        pos,
        r#"{MainGene:"playful",Rotation:[0.0f,0.0f]}"#,
    )
    .await;
    // Mark BEFORE the settle: the cliff-edge first branch (PandaRollGoal
    // canUse, Panda.java:1061-1071) is RNG-free and fires on the FIRST
    // eligible tick — a settle window taken before the mark would MISS the
    // flag-on row (shard pvdaap_5 red form: the roll fired during the
    // 5-tick settle; both flag rows fell outside the later window).
    let m2 = a.mark();
    steps(b, 5).await; // settle onGround.
    let ev = await_event(b, &a, m2, 10, "the first roll flag (idx 23 bit 2)", |ev| {
        byte_rows(ev, s.id, PANDA_FLAGS)
            .iter()
            .any(|(_, v)| *v & PANDA_FLAG_ROLL != 0)
    })
    .await;
    let on = byte_rows(&ev, s.id, PANDA_FLAGS)
        .into_iter()
        .find(|(_, v)| *v & PANDA_FLAG_ROLL != 0)
        .unwrap();
    let r = on.0;
    assert_eq!(
        on.1, PANDA_FLAG_ROLL,
        "vanilla: the roll row carries EXACTLY FLAG bit 4 (Panda.java:209,1085), \
         got {:?}",
        on
    );
    steps(b, 40).await;
    let all = a.events_since(m2);
    let rows = byte_rows(&all, s.id, PANDA_FLAGS)
        .into_iter()
        .filter(|(t, _)| *t >= r)
        .collect::<Vec<_>>();
    assert!(
        rows.iter()
            .skip(1)
            .all(|(t, _)| *t > r + PANDA_ROLL_WINDOW - 1),
        "vanilla: no flag-4 row may appear inside the 32-tick window \
         (Panda.java:494-497 holds the flag), got {rows:?}"
    );
    let off = rows.iter().find(|(_, v)| *v == 0).map(|x| x.0);
    assert_eq!(
        off,
        Some(r + PANDA_ROLL_WINDOW),
        "vanilla: rollCounter reaches 33 at R+32 → roll(false) (Panda.java:495-497), \
         got {rows:?}"
    );
    // The impulse: cumulative Y rise over (R, R+5] (delta = 1/4096 units).
    let mut rise = 0.0f64;
    for e in &all {
        if let crate::vanilla_likeness::harness::packets::Cb::MoveEntity {
            id,
            delta: Some(d),
            ..
        } = &e.pkt
        {
            if *id == s.id && e.tick > r && e.tick <= r + 5 {
                rise += f64::from(d[1]) / 4096.0;
            }
        }
    }
    assert!(
        rise >= 0.2 && rise <= 0.65,
        "vanilla: the counter-1 impulse (vy +0.27, Panda.java:507) applied from the \
         next tick's travel must lift the panda 0.2..0.65 blocks over (R, R+5] \
         (gravity 0.08/tick), got {rise}"
    );
    a.assert_healthy();
}

dual! {
    panda_gene_pairing_and_health_deviation / stock_panda_gene_pairing_and_health_deviation => sc_panda_gene_pairing_and_health_deviation();
    panda_worried_thunder_sits / stock_panda_worried_thunder_sits => sc_panda_worried_thunder_sits();
    panda_unhappy_cascade_no_bamboo / stock_panda_unhappy_cascade_no_bamboo => sc_panda_unhappy_cascade_no_bamboo();
    panda_baby_sneeze_cascade / stock_panda_baby_sneeze_cascade => sc_panda_baby_sneeze_cascade();
    panda_playful_roll_cliff_edge / stock_panda_playful_roll_cliff_edge => sc_panda_playful_roll_cliff_edge();
}
