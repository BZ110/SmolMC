//! `edge_tax_small_animals` RABBIT rows — the killer-rabbit attribute/name
//! wire contract (S-R1), the EVIL console attribute matrix (S-R1b), the
//! killer engagement damage + hop cycle (S-R2) and the brown-rabbit no-
//! attack control with the love positive trigger (S-R3). Status:
//! AWAITING VALIDATION.
//!
//! The full wire-shape inventory (the EVIL `setVariant` contract, the
//! MeleeAttackGoal cadence, the difficulty damage formulae, the jump
//! cycle) lives in `edge_tax_small_animals_support` and is repeated per
//! test in the VANILLA blocks below. Dedup citations: the `RabbitType`
//! wire rows (0-5/99/7 at index 18, unknown → BROWN default-omitted) are
//! `edge_spawn_nbt::int_variant_tags`; the BROWN rabbit's attribute bases
//! (armor 0.0, attack_damage 3.0, movement_speed 0.3, max_health 3.0 —
//! `attr_base_rows.rs:10138+`) AND their console `base get` witnesses are
//! the `attr_base` family (rabbit is among the 84 stock-only species of
//! `supplier_base_get_chunk`) — this slice pins ONLY the EVIL overrides
//! and the behavioral contract. The rabbit loot tables (rabbit hide /
//! rabbit foot) are the `edge_loot2` data catalog — cited.

use super::edge_spawn_support::summon;
use super::edge_tax_small_animals_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::MetaValue;
use crate::vanilla_likeness::vanilla;

const OP_ATTRS: &str = "TaxSaRab1";
const OP_CONSOLE: &str = "TaxSaRab1c";
const OP_ENGAGE: &str = "TaxSaRab2";
const OP_CONTROL: &str = "TaxSaRab3";

/// `Rabbit.DATA_TYPE_ID` (Rabbit.java:98) — cited `edge_spawn_nbt`
/// (RabbitType rows); used here only as a fixture proof.
const RABBIT_IDX_VARIANT: u8 = 18;
/// `Rabbit.Variant.EVIL.id` (Rabbit.java:700 — EVIL(99, "evil")).
const RABBIT_EVIL: i32 = 99;
/// `Rabbit.DEFAULT_ATTACK_POWER` (Rabbit.java:105) +
/// `EVIL_ATTACK_POWER_INCREMENT` (106) — the base contract 3 + 5.
const RABBIT_ATK_BASE: f64 = 3.0;
const RABBIT_EVIL_ATK: f64 = 8.0;
/// `Rabbit.EVIL_ARMOR_VALUE` (Rabbit.java:108).
const RABBIT_EVIL_ARMOR: f64 = 8.0;

/// VANILLA: the EVIL (`RabbitType:99`) load-time attribute/name contract —
/// `Rabbit.readAdditionalSaveData` (`Rabbit.java:323-328`) → `setVariant`
/// (`Rabbit.java:400-416`): the EVIL branch runs `ARMOR.setBaseValue(8.0)`
/// (402 — `EVIL_ARMOR_VALUE`, `Rabbit.java:108`; ARMOR is SYNCABLE
/// `Attributes.java:12` → the instance MATERIALIZES AT LOAD → the pairing
/// bundle `ServerEntity.java:344-352` (non-empty syncable instances only)
/// carries it) + the transient `"evil"` ATTACK_DAMAGE modifier +5.0
/// (407 — `EVIL_ATTACK_POWER_INCREMENT`; TRANSIENT modifiers do NOT touch
/// the BASE, and ATTACK_DAMAGE is NOT syncable `Attributes.java:14` →
/// excluded from the bundle) + the goals (403-406) + the custom name
/// `entity.minecraft.killer_bunny` when unnamed (408-410 — ENTITY DATA
/// index 2, OPTIONAL_COMPONENT; set at load → non-default → in the
/// pairing SetEntityData bundle). The BROWN control (`RabbitType:0` — the
/// else branch 412 only `removeModifier`s, materializing NO syncable
/// instance) pairs an EMPTY attribute bundle (NO UpdateAttributes packet
/// at pairing) and NO name row.
/// PATH: EVIL + BROWN rabbits summoned 2/4 blocks out; per rabbit: the
/// AddEntity tick is the pairing anchor — UpdateAttributes packets AT that
/// tick + index-2 rows; fresh reads after settle.
/// EXPECT: EVIL: ≥ 1 UpdateAttributes AT the AddEntity tick whose FLATTENED
/// snapshots are all attribute `armor`, base 8.0, empty modifiers (the
/// observed form is the pairing bundle + the same-tick dirty re-send — TWO
/// identical bundles, smallanimals_stock1.log S-R1; the exact-count claim
/// was REFUTED by that run) — + index 2 = OptText(Some) whose translate
/// key is `entity.minecraft.killer_bunny` (`Util.makeDescriptionId("entity",
/// KILLER_BUNNY)` — `Util.java:190-192`); BROWN: ZERO UpdateAttributes at
/// its AddEntity tick + index 2 ABSENT.
/// WHY: the pairing bundle is non-default/non-empty ONLY
/// (`ServerEntity.java:97,344-352`) — the EVIL/BROWN contrast IS the
/// contract (the lazy-instance pattern the equine H6 established); the
/// attack_damage +5 has NO wire surface (non-syncable + transient) — its
/// only observable is the engagement damage (S-R2); the name key is the
/// literal description id.
/// DETECTS: an armor bundle that never fires, a wrong armor base (0.0 or
/// 15), an attack_damage snapshot leaking into the bundle, a name row on
/// the brown rabbit, a missing name on EVIL, a wrong translate key, an
/// UpdateAttributes misattributed to the wrong tick (the later
/// movement_speed dirty sync is the attr_base 1-packet class — CITED, and
/// this row filters to the AddEntity tick precisely to exclude it).
/// LIMITS: the variant wire value 99 itself is `edge_spawn_nbt`-cited (not
/// re-pinned); the goals (MeleeAttackGoal 1.4 / target goals) have NO wire
/// surface — S-R2 owns their behavioral contract; the EVIL rabbit WILL
/// engage the player during this row (harmless to the filtered
/// assertions); the custom-name content assertion uses the harness
/// `Text::translate_key` reader (codec.rs:379-381 — the "translate" NBT
/// key the combat area already matches on 26.3).
async fn sc_killer_rabbit_attribute_and_name_contract(b: &Backend) {
    let a = rig(b, OP_ATTRS, [8.5, 64.0, 8.5]).await;
    let evil = summon(b, &a, "rabbit", [10.5, 64.0, 8.5], "{RabbitType:99}").await;
    let brown = summon(b, &a, "rabbit", [12.5, 64.0, 8.5], "{RabbitType:0}").await;
    steps(b, SETTLE).await;
    let all = a.events_since(0);

    // Fixture proof: both variants loaded (cited edge_spawn_nbt sync —
    // used here only as the precondition anchor).
    assert_eq!(
        paired_meta(&all, evil.id, RABBIT_IDX_VARIANT),
        Some(MetaValue::Int(RABBIT_EVIL)),
        "PRECONDITION: the EVIL rabbit pairs variant 99 (index 18 — \
         edge_spawn_nbt::int_variant_tags pins this sync)"
    );
    assert_eq!(
        paired_meta(&all, brown.id, RABBIT_IDX_VARIANT),
        None,
        "PRECONDITION: the BROWN rabbit omits the default variant (index 18)"
    );

    // The EVIL pairing data AT the AddEntity tick: the materialized ARMOR
    // instance (8.0, no modifiers) must appear. The OBSERVED form is the
    // pairing bundle + the same-tick dirty re-send (TWO identical bundles
    // — smallanimals_stock1.log S-R1; the exact-count claim was REFUTED by
    // that run), so the contract is asserted over the FLATTENED snapshot
    // set: every snapshot is ARMOR/8.0/no-modifiers, and none is any other
    // attribute.
    let evil_bundles_all = attr_bundles(&all, evil.id);
    let evil_bundles: Vec<_> = evil_bundles_all
        .iter()
        .filter(|(t, _)| *t == evil.tick)
        .collect();
    assert!(
        !evil_bundles.is_empty(),
        "vanilla: the EVIL rabbit must send UpdateAttributes AT its AddEntity \
         tick (the pairing bundle carries the materialized ARMOR instance — \
         ServerEntity.java:331-352; Rabbit.java:402), got {} bundles",
        evil_bundles.len()
    );
    let snapshots: Vec<&(i32, f64, Vec<(String, f64, i32)>)> = evil_bundles
        .iter()
        .flat_map(|(_, snaps)| snaps.iter())
        .collect();
    assert!(
        !snapshots.is_empty(),
        "vanilla: the EVIL AddEntity-tick bundles must carry the ARMOR \
         snapshot (setVariant materialized it — Rabbit.java:402), got \
         {evil_bundles:?}",
    );
    for (name, base, mods) in &snapshots {
        assert_eq!(
            *name,
            vanilla::attribute("armor"),
            "vanilla: the ONLY syncable attribute in the EVIL pairing data \
             is ARMOR (ATTACK_DAMAGE is non-syncable Attributes.java:14 — \
             the transient evil +5 has NO wire surface), got {name:?} in \
             {snapshots:?}",
        );
        assert!(
            (*base - RABBIT_EVIL_ARMOR).abs() < 1e-6,
            "vanilla: the EVIL armor base is 8.0 (Rabbit.java:108,402 \
             EVIL_ARMOR_VALUE), got {base}",
        );
        assert!(
            mods.is_empty(),
            "vanilla: the armor instance carries NO modifiers (setBaseValue \
             — Rabbit.java:402), got {mods:?}",
        );
    }
    // The EVIL name: index 2 present with the killer_bunny key.
    let name = paired_meta(&all, evil.id, IDX_CUSTOM_NAME);
    match name {
        Some(MetaValue::OptText(Some(t))) => assert_eq!(
            t.translate_key(),
            Some("entity.minecraft.killer_bunny"),
            "vanilla: the EVIL rabbit's name is the killer_bunny \
             description id (Rabbit.java:104,408-410 + \
             Util.java:190-192), got {}",
            t.plain()
        ),
        other => panic!(
            "vanilla: the EVIL rabbit must carry the killer_bunny custom \
             name (index 2 OPTIONAL_COMPONENT — set at load, non-default \
             → pairing bundle), got {other:?}"
        ),
    }
    // The BROWN control: NO UpdateAttributes at its AddEntity tick + NO
    // name row.
    let brown_bundles_all = attr_bundles(&all, brown.id);
    let brown_bundles: Vec<_> = brown_bundles_all
        .iter()
        .filter(|(t, _)| *t == brown.tick)
        .collect();
    assert!(
        brown_bundles.is_empty(),
        "vanilla: the BROWN rabbit pairs an EMPTY attribute bundle (the \
         else branch materializes no syncable instance — Rabbit.java:412; \
         ServerEntity.java:348 sends only non-empty), got {} bundles at \
         tick {}",
        brown_bundles.len(),
        brown.tick
    );
    assert_eq!(
        paired_meta(&all, brown.id, IDX_CUSTOM_NAME),
        None,
        "vanilla: the BROWN rabbit carries NO custom name (index 2 \
         default-omitted — ServerEntity.java:97)"
    );
    a.assert_healthy();
}

/// VANILLA: the EVIL attribute bases on the CONSOLE surface —
/// `/attribute <sel> minecraft:armor base get` →
/// `AttributeCommand.getAttributeBase` (117-125) → `AttributeMap.
/// getBaseValue` (72-76: instance ? instance base : supplier base). The
/// EVIL rabbit's ARMOR INSTANCE was created at load (`setBaseValue(8.0)` —
/// `Rabbit.java:402`) → the read reports **8.0** (the cited BROWN supplier
/// 0.0 — `attr_base` stock witness). The ATTACK_DAMAGE base read reports
/// **3.0** — the `"evil"` +5.0 is a TRANSIENT INSTANCE modifier
/// (`Rabbit.java:407`), NOT part of the base — the read pins the
/// base-vs-modifier distinction (the final 8.0 is observable only through
/// real damage — S-R2). `NoAI:1b` keeps the fixture calm (goals never
/// run — `LivingEntity.aiStep` isEffectiveAi gate 3260-3264) without
/// touching the load-time setVariant (NBT read — not AI-gated).
/// PATH: op; ONE EVIL rabbit `{RabbitType:99,NoAI:1b}`; console
/// armor + attack_damage base gets via the `@e[type=minecraft:rabbit,
/// limit=1]` selector (the ONLY rabbit in the scenario).
/// EXPECT: armor base 8.0 ±1e-6; attack_damage base 3.0 ±1e-6.
/// WHY: the armor instance base is the literal 8.0; the attack base is
/// the supplier literal 3.0 (`Rabbit.createAttributes` 312-314) — a build
/// that folded the transient modifier into the base would report 8.0 for
/// attack_damage too and fail this row.
/// DETECTS: a missing armor override (0.0 read), a base that absorbed the
/// transient +5 (8.0 attack read), a wrong attribute mapping.
/// LIMITS: the BROWN console companions (armor 0.0 / attack_damage 3.0 /
/// movement_speed 0.3 / max_health 3.0) are the `attr_base`
/// `supplier_base_get_chunk` stock witnesses (rabbit among the 84
/// stock-only species) — CITED, not re-run here; the SmolMC leg masks at
/// the rabbit summon (the console section is stock-only via the
/// `Backend::Stock` extraction AFTER the summon — the equine H6 pattern).
async fn sc_killer_rabbit_console_attribute_matrix(b: &Backend) {
    let a = rig(b, OP_CONSOLE, [8.5, 64.0, 8.5]).await;
    let _rabbit = summon(
        b,
        &a,
        "rabbit",
        [10.5, 64.0, 8.5],
        "{RabbitType:99,NoAI:1b}",
    )
    .await;
    steps(b, SETTLE).await;
    // The SmolMC leg masks HERE (the rabbit summon replies
    // `commands.summon.failed`); the stock-only handle is extracted after.
    let Backend::Stock(s) = &b else {
        panic!("stock only: the attribute bases are console reads");
    };
    async fn base_get(
        s: &crate::vanilla_likeness::harness::stock::Stock,
        attr: &str,
        what: &str,
    ) -> f64 {
        let line = s
            .run(
                &format!("attribute @e[type=minecraft:rabbit,limit=1] minecraft:{attr} base get"),
                "The base value of attribute",
            )
            .await;
        let (_, value) = line.rsplit_once(" is ").unwrap_or_else(|| {
            panic!("PRECONDITION: the {what} base-get line must carry the value template: {line:?}")
        });
        value.trim().parse().unwrap_or_else(|e| {
            panic!("PRECONDITION: the {what} base value must parse as f64 ({e}): {line:?}")
        })
    }
    let armor = base_get(s, "armor", "EVIL rabbit armor").await;
    assert!(
        (armor - RABBIT_EVIL_ARMOR).abs() < 1e-6,
        "vanilla: the EVIL rabbit's ARMOR base is 8.0 (Rabbit.java:108,402 \
         — the load-created instance; the cited BROWN supplier is 0.0 — \
         attr_base), got {armor}"
    );
    let atk = base_get(s, "attack_damage", "EVIL rabbit attack_damage").await;
    assert!(
        (atk - RABBIT_ATK_BASE).abs() < 1e-6,
        "vanilla: the EVIL rabbit's ATTACK_DAMAGE BASE stays 3.0 \
         (Rabbit.createAttributes 312-314 — the `evil` +5.0 is a TRANSIENT \
         instance modifier Rabbit.java:407, NOT the base; the final 8.0 \
         is observable only via real damage — S-R2), got {atk}"
    );
    a.assert_healthy();
}

/// VANILLA: the EVIL engagement contract — target acquisition
/// (`Rabbit.java:405-406`: `NearestAttackableTargetGoal<Player>(mustSee)`
/// — ctor 23-25/35-41: randomInterval 10 → `reducedTickDelay(10)` = 5,
/// range = follow_range 32 default `Attributes.java:27`; canUse re-rolls
/// `nextInt(5) != 0` on each canUse evaluation (canUse runs on the EVEN id-based ticks only — `Mob.java:791-805`; 43-45) → `MeleeAttackGoal(this, 1.4, true)`
/// (`Rabbit.java:403`; `MeleeAttackGoal.java`: canUse 20-tick throttle
/// 35-53, first attack as soon as `ticksUntilNextAttack = 0` at start (85)
/// meets `isWithinMeleeAttackRange` (≈1.37 center distance for the rabbit
/// — half-width 0.245 `EntityTypes.java:302` + player 0.3 + reach 0.82829
/// `Mob.java:117`) + LOS (154-156)) → `Mob.doHurtTarget`
/// (`Mob.java:1493-1519`): dmg = `getAttributeValue(ATTACK_DAMAGE)` =
/// **8.0** (3 + the transient 5) under the NORMAL multiplier
/// (`Player.java:689-700` — `mob_attack.json` scaling
/// when_caused_by_living_non_player; EASY would be min(8/2+1, 8) = 5.0,
/// HARD 12.0) → health 20 → **12.0 EXACTLY**; `playAttackSound` (1514) →
/// EVIL-only `RABBIT_ATTACK` 1.0/((rand−rand)·0.2+1) ∈ (0.8,1.2)
/// (`Rabbit.java:350-355`). The EVIL jump-attack cycle
/// (`Rabbit.customServerAiStep` 240-249): onGround && EVIL &&
/// jumpDelayTicks == 0 && target && distSqr < 16 → face + moveControl +
/// `startJumping()` (209-213 → `setJumping(true)` → `RABBIT_JUMP`
/// 1.0/((rand−rand)·0.2+1)·0.8 ∈ (0.64, 0.96) OPEN — 200-207 +
/// `getSoundVolume` 1.0 default `LivingEntity.java:2453-2455`) +
/// `jumpFromGround` (173-189) broadcasts **EntityEvent 1** (185-187).
/// PATH: op + regen off + difficulty normal; EVIL rabbit 2 blocks out;
/// awaited window for the first health drop (≤ 300 ticks); tight scan
/// (damage lattice); +60-tick extension for the hop/sound inventory.
/// EXPECT: the first health drop EXACTLY 12.0 and NO second drop in the
/// tight window — it ends 2 ticks after the first drop (the next attack
/// attempt is `adjustedTickDelay(20)` later — `MeleeAttackGoal.java:147`,
/// + `causeExtraKnockback` `Mob.java:1505-1506`; later drops unasserted); ≥ 1 RABBIT_ATTACK (1.0, pitch
/// (0.8,1.2)); ≥ 1 RABBIT_JUMP (1.0, pitch (0.64,0.96) OPEN) + ≥ 1
/// EntityEvent 1 in the extended window.
/// WHY: 8.0 = 3 + 5 at the NORMAL multiplier (float-exact); the target
/// acquisition P(miss in 300 ticks) ≈ (4/5)^150 ≈ 3e-15 (≈150 canUse evaluations — the even-id-based-tick cadence, `Mob.java:791-805`); the hop/sound
/// counts are BOUNDED INVARIANTS (≥ 1 — the jump/path cadence is
/// navigation-dependent, exact counts are not derivable); the pitch
/// intervals are the two-sample arithmetic of the call sites.
/// DETECTS: a missing target acquisition, a wrong damage (3.0 — the
/// un-modified base — or 5.0/12.0 difficulty confusion), a RABBIT_ATTACK
/// from nowhere, a missing hop cycle (the EVIL jump branch dead), a
/// missing EntityEvent 1, a second drop inside the tight window (the
/// window/knockback guarantee broken).
/// LIMITS: the difficulty pin is load-bearing (the stock default is EASY —
/// the shulker-row finding: EASY would read 5.0); the hop invariants are
/// ≥ 1 by design (no exact-count claim); the rabbit's approach path on
/// the flat profile is unobstructed; sound attribution is by name
/// (RABBIT_ATTACK/JUMP are rabbit-only here — the scenario has ONE
/// rabbit); the invulnerability lattice beyond the first drop is NOT
/// claimed (the extended window may carry later drops — unasserted).
async fn sc_killer_rabbit_engagement_damage_and_hop_cycle(b: &Backend) {
    let a = rig(b, OP_ENGAGE, [8.5, 64.0, 8.5]).await;
    gamerule(b, &a, "natural_health_regeneration", "false").await;
    set_difficulty(b, &a, "normal", 2).await;
    // DRAIN the setup broadcasts (gamerule + difficulty admin-chat copies)
    // before the summon's reply window (trap 16).
    steps(b, 10).await;
    let rabbit = summon(b, &a, "rabbit", [10.5, 64.0, 8.5], "{RabbitType:99}").await;
    steps(b, SETTLE).await;
    let m = a.mark();
    await_event(
        b,
        &a,
        m,
        300,
        "the EVIL rabbit's first attack health drop",
        |ev| health_rows(ev).iter().any(|(_, h)| *h < 20.0),
    )
    .await;
    steps(b, 2).await;
    // The tight window: exactly one drop, EXACTLY 12.0.
    let ev = a.events_since(m);
    let drops: Vec<(u64, f32)> = health_rows(&ev)
        .into_iter()
        .filter(|(_, h)| *h < 20.0)
        .collect();
    assert_eq!(
        drops.len(),
        1,
        "vanilla: the tight window carries EXACTLY ONE health drop — \
         it ends 2 ticks after the first drop (the next attack attempt \
         is adjustedTickDelay(20) later — MeleeAttackGoal.java:147 — \
         + causeExtraKnockback Mob.java:1505-1506), got {drops:?}:\n{}",
        fmt_events(&ev)
    );
    assert!(
        (drops[0].1 - 12.0).abs() < f32::EPSILON,
        "vanilla: the first drop is EXACTLY 12.0 = 20 − 8.0 (the EVIL \
         attack damage 3 + 5 — Rabbit.java:105-106,407 — under the NORMAL \
         multiplier Player.java:689-700; EASY would read 15.0, HARD 8.0), \
         got {}",
        drops[0].1
    );
    // The extended window: the hop cycle + attack-sound inventory.
    steps(b, 60).await;
    let ev2 = a.events_since(m);
    let attacks = sound_reports(&ev2, "entity.rabbit.attack");
    assert!(
        !attacks.is_empty(),
        "vanilla: the EVIL rabbit's attack sounds (RABBIT_ATTACK — \
         Rabbit.java:350-355 via Mob.java:1514):\n{}",
        fmt_events(&ev2)
    );
    for &(_, v, p) in &attacks {
        assert!(
            (v - 1.0).abs() < 1e-6,
            "vanilla: RABBIT_ATTACK volume 1.0 (getSoundVolume default — \
             LivingEntity.java:2453-2455), got {v}"
        );
        assert!(
            p > 0.8 && p < 1.2,
            "vanilla: RABBIT_ATTACK pitch strictly inside (0.8, 1.2) \
             ((rand−rand)·0.2+1 — Rabbit.java:352), got {p}"
        );
    }
    let jumps = sound_reports(&ev2, "entity.rabbit.jump");
    assert!(
        !jumps.is_empty(),
        "vanilla: the EVIL jump-attack cycle must produce ≥ 1 RABBIT_JUMP \
         (customServerAiStep 240-249 → startJumping 209-213 → \
         setJumping 200-207):\n{}",
        fmt_events(&ev2)
    );
    for &(_, v, p) in &jumps {
        assert!(
            (v - 1.0).abs() < 1e-6,
            "vanilla: RABBIT_JUMP volume 1.0 (getSoundVolume default), got {v}"
        );
        assert!(
            p > 0.64 && p < 0.96,
            "vanilla: RABBIT_JUMP pitch strictly inside (0.64, 0.96) \
             (((rand−rand)·0.2+1)·0.8 — Rabbit.java:204), got {p}"
        );
    }
    let codes = event_codes(&ev2, rabbit.id);
    assert!(
        codes.contains(&1),
        "vanilla: the jumpFromGround broadcast EntityEvent 1 must appear \
         (Rabbit.java:185-187), codes {codes:?}"
    );
    a.assert_healthy();
}

/// VANILLA: the brown-rabbit control — the negative counterpart of S-R2.
/// A BROWN rabbit has NO MeleeAttackGoal and NO target goals (both are
/// added ONLY in the EVIL branch — `Rabbit.java:403-406`; the else branch
/// 412 removes nothing but the transient modifier) and `playAttackSound`
/// is EVIL-gated (351) — it can NEITHER target NOR attack NOR sound an
/// attack. The positive trigger in the SAME scenario: the carrot feed —
/// `Animal.mobInteract` (`Animal.java:144-174`): full-health adult +
/// RABBIT_FOOD (carrot — `rabbit_food.json`) + age == 0 + canFallInLove →
/// love entry → **EntityEvent 18** (`Animal.java:182-188`) + consume 1
/// (154 usePlayerItem) — NOTE: the rabbit has NO playEatingSound override
/// (`Animal.java:176` empty default) → the feed is SILENT (no eat-sound
/// assertion is possible or owed). The avoid-goal family (player 8.0 /
/// wolf 10.0 / monster 4.0 — `Rabbit.java:134-136`) IS active for brown
/// (canUse requires !EVIL — 608-611) but flees/avoids WITHOUT ever
/// attacking.
/// PATH: op + carrot ×64 in slot 0; BROWN rabbit (`{}` — finalize
/// skipped, the BROWN default stands) 2 blocks out; poke (the love
/// positive); 200-tick window.
/// EXPECT: the love EntityEvent 18 fires for the rabbit (the positive
/// trigger — the rabbit is alive, interactive, in range); the carrot
/// stack 64→63; over the following 200 ticks: ZERO RABBIT_ATTACK sounds,
/// ZERO health drops (health stays 20.0 fresh).
/// WHY: the structural guarantee (no attack goals/target goals/playAttack
/// sound for brown) makes the negative exact; the love event is the
/// in-scenario positive evidence that the trigger conditions (rabbit
/// present, carrot held, interact processed) were live.
/// DETECTS: an attack goal leaking into the non-EVIL branch, a
/// playAttackSound gate inversion, a health drop from nowhere, an
/// unconsumed carrot, a missing love event (the feed not registering).
/// LIMITS: the rabbit MAY hop/stroll/flee during the window (movement is
/// NOT asserted either way — RABBIT_JUMP presence is possible for a
/// strolling rabbit and deliberately NOT asserted absent); the tempt goal
/// (RABBIT_FOOD — `Rabbit.java:131-133`) makes the rabbit FOLLOW the
/// carrot holder — harmless to the negative; the in-love state expires
/// after 600 ticks (beyond the 200-tick window).
async fn sc_brown_rabbit_no_attack_control_with_love_positive(b: &Backend) {
    let a = rig(b, OP_CONTROL, [8.5, 64.0, 8.5]).await;
    let health0 = health_now(&a).expect("the joined player carries the initial vitals");
    inventory(b, &a, OP_CONTROL, &[(0, "carrot", 64)]).await;
    let rabbit = summon(b, &a, "rabbit", [10.5, 64.0, 8.5], "{}").await;
    steps(b, SETTLE).await;
    // The positive trigger: the carrot feed → love entry.
    let m = a.mark();
    poke(b, &a, rabbit.id).await;
    steps(b, 6).await;
    let ev = a.events_since(m);
    let codes = event_codes(&ev, rabbit.id);
    assert!(
        codes.contains(&EVT_IN_LOVE),
        "vanilla: the carrot feed must trigger the love entry (EntityEvent \
         18 — Animal.java:182-188; the positive trigger of this control), \
         codes {codes:?}:\n{}",
        fmt_events(&ev)
    );
    b.refresh_inventory(&a).await;
    assert_eq!(
        slot(&a, 36).count,
        63,
        "vanilla: the love feed consumes exactly one carrot (Animal.java:154 \
         usePlayerItem)"
    );
    // The negative window: 200 ticks, no attack, no damage.
    let m2 = a.mark();
    steps(b, 200).await;
    let ev2 = a.events_since(m2);
    let attacks = sound_reports(&ev2, "entity.rabbit.attack");
    assert!(
        attacks.is_empty(),
        "vanilla: a BROWN rabbit NEVER sounds an attack (playAttackSound \
         is EVIL-gated — Rabbit.java:350-355; no attack goals exist — \
         403-406 EVIL-only):\n{}",
        fmt_events(&ev2)
    );
    let drops: Vec<(u64, f32)> = health_rows(&ev2)
        .into_iter()
        .filter(|(_, h)| *h < health0)
        .collect();
    assert!(
        drops.is_empty(),
        "vanilla: a BROWN rabbit deals NO damage (no target goals — \
         Rabbit.java:405-406 EVIL-only), got {drops:?}"
    );
    let health1 = health_now(&a).expect("fresh vitals");
    assert!(
        (health1 - health0).abs() < f32::EPSILON,
        "vanilla: the control player's health is unchanged ({health0}), \
         got {health1}"
    );
    a.assert_healthy();
}

dual! {
    killer_rabbit_attribute_and_name_contract / stock_killer_rabbit_attribute_and_name_contract => sc_killer_rabbit_attribute_and_name_contract();
    killer_rabbit_console_attribute_matrix / stock_killer_rabbit_console_attribute_matrix => sc_killer_rabbit_console_attribute_matrix();
    killer_rabbit_engagement_damage_and_hop_cycle / stock_killer_rabbit_engagement_damage_and_hop_cycle => sc_killer_rabbit_engagement_damage_and_hop_cycle();
    brown_rabbit_no_attack_control_with_love_positive / stock_brown_rabbit_no_attack_control_with_love_positive => sc_brown_rabbit_no_attack_control_with_love_positive();
}
