//! `edge_tax_small_animals` CAT + OCELOT rows — the collar dye/sit-toggle
//! matrix (S-C1), the collar NBT-load matrix incl. the `ByIdMap.ZERO`
//! out-of-range contract (S-C2), the beg-for-food cadence + tame gate
//! (S-C3), the lie-on-bed goal + purr window (S-C4) and the ocelot trusting
//! NBT flag (S-C5). Status: AWAITING VALIDATION.
//!
//! The full wire-shape inventory (indices, flag bits, NBT-load contracts,
//! tickCount arithmetic) lives in `edge_tax_small_animals_support` and is
//! repeated per test in the VANILLA blocks below. Dedup citations: the
//! `cat_variant` registry sync (11 values at index 20) is
//! `edge_spawn_nbt::registry_variant_tags`; the cat FEED-taming 1/3 contract
//! + EntityEvent 6/7 + the ocelot trust feed path (1/3, events 40/41,
//! DATA_TRUSTING 18) are `edge_breed_tame` — NONE re-pinned here; this slice
//! owns the NBT-load paths, the collar index 23, the lying index 21, the
//! purr/beg-for-food sound contracts and the bed goal.

use super::edge_tax_small_animals_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::MetaValue;

const OP_DYE: &str = "TaxSaDye";
const OP_NBT: &str = "TaxSaNbt";
const OP_TEMPT: &str = "TaxSaTempt";
const OP_BED: &str = "TaxSaBed";
const OP_OCELOT: &str = "TaxSaucer";

/// The tamed+owned cat NBT: `Owner` alone tames (`TamableAnimal.java:67-85`
/// — owner present → `setTame(true, false)`), so every fixture here is
/// deterministic with NO feed RNG (the `edge_breed_tame` 1/3 path stays
/// cited, never re-run).
fn owner_nbt(player_uuid: &[u8; 16]) -> String {
    format!("Owner:{}", uuid_nbt_ints(player_uuid))
}

/// VANILLA: `Cat.mobInteract` (`Cat.java:417-469`) tame+owned branch — the
/// if/else-if chain: (1) `ItemTags.CAT_COLLAR_DYES` (= `#minecraft:dyes`,
/// 16 items — `data/minecraft/tags/item/cat_collar_dyes.json`) with
/// `DataComponents.DYE` color != current collar → `setCollarColor`
/// (`Cat.java:198-200` — index 23 INT = `DyeColor.getId()`, RED 14 default
/// `Cat.java:90,215`) + `consume(1)` + `setPersistenceRequired` + SUCCESS
/// (424-435); (2) ELSE IF `isFood` (CAT_FOOD cod/salmon) && health < max →
/// feed; (3) ELSE fall through: `super.mobInteract` (no consumption for a
/// dye/empty hand) → `!consumesAction` → `setOrderedToSit(!isOrderedToSit)`
/// + SUCCESS (444-448) — the SIT toggle (flag 0x01 of index 18,
/// `TamableAnimal.java:42`). A SAME-COLOR dye takes branch (3) — the inner
/// `color != getCollarColor()` guard (427) fails and the else-if FOOD branch
/// is SKIPPED (dye is not CAT_FOOD) — so the observable is the sit toggle,
/// NOT a collar row and NOT consumption. An UNOWNED cat (no `Owner` NBT →
/// untamed, `TamableAnimal.java:78-81`) exits at the top `isTame()` guard
/// (422) → food check fails → `super.mobInteract` → PASS → no state change
/// (463-468).
/// PATH: op + inventory (blue/green/red dyes in slot 0, replaced between
/// legs); tamed owned cat (Owner NBT); four poke legs (blue → same-blue →
/// green → red) each: mark → poke → settle → fresh event + inventory reads;
/// unowned control cat: one red-dye poke leg.
/// EXPECT: leg 1: exactly one index-23 row = 11 (BLUE) + slot-0 count
/// 64→63; leg 2: ZERO index-23 rows + flag 0x04→0x05 (sit toggle) + slot
/// stays 63; leg 3: index-23 = 13 (GREEN) + slot 63; leg 4: index-23 = 14
/// (RED) + slot 63; control: ZERO index-23 rows for the control cat + slot
/// stays 64 (the poke mechanism is proven live by legs 1-4 in the same
/// scenario).
/// WHY: the branch order is the contract — a same-color dye must NOT be
/// treated as food and MUST toggle sit; the collar ids are the exact
/// `DyeColor` enum ids (`DyeColor.java:33`: BLUE 11, GREEN 13, RED 14);
/// `consume(1)` decrements exactly one per successful dye.
/// DETECTS: a collar write on same-color dye, a food-branch fall-through
/// eating the dye, a missing consume, a sit toggle that also changes the
/// collar, an unowned cat that dyes anyway, a wrong DyeColor id mapping.
/// LIMITS: the control cat's untamed state is proven by the ABSENCE of the
/// owner/tame pairing rows (its flags stay default-omitted) — the same
/// absence family `edge_spawn_nbt` relies on; slot reads go through
/// `refresh_inventory` (the authoritative stale-stateId snapshot).
async fn sc_cat_collar_dye_and_sit_toggle_matrix(b: &Backend) {
    let a = rig(b, OP_DYE, [8.5, 64.0, 8.5]).await;
    let uuid = { a.st().uuid };
    inventory(b, &a, OP_DYE, &[(0, "blue_dye", 64)]).await;

    // The tamed+owned subject cat and the unowned control cat. The control
    // carries an EXPLICIT empty compound (`{}`) — any NBT argument skips
    // finalizeSpawn (SummonCommand.java:41-46, tame2 trap 5) so neither cat
    // draws a random sound variant (the S-C3 row depends on the CLASSIC
    // default standing for its own subject; uniformity here).
    let (_, cat, _, _) = summon_wait_trim(
        b,
        &a,
        "cat",
        [10.5, 64.0, 8.5],
        &format!("{{{}}}", owner_nbt(&uuid)),
    )
    .await;
    let (_, ctrl, _, _) = summon_wait_trim(b, &a, "cat", [6.5, 64.0, 8.5], "{}").await;
    steps(b, SETTLE).await;

    // Precondition proof: the subject is tamed + owned (fresh reads); the
    // control carries NEITHER (default flags/owner are omitted — a fresh
    // read of `None` IS the untamed contract, `SynchedEntityData.set`
    // dirties only on change).
    assert_eq!(
        meta_byte(&a, cat, IDX_TAMABLE_FLAGS),
        Some(TAMABLE_FLAG_TAMED),
        "PRECONDITION: the Owner-NBT cat must pair tamed (0x04 of index 18 — \
         TamableAnimal.java:74 setTame(true, false)):\n{:?}",
        meta_byte(&a, cat, IDX_TAMABLE_FLAGS)
    );
    assert_eq!(
        paired_meta(&a.events_since(0), cat, IDX_TAMABLE_OWNER),
        Some(MetaValue::OptUuid(Some(uuid))),
        "PRECONDITION: the owner reference must pair (index 19 OptUuid)"
    );
    assert_eq!(
        meta_byte(&a, ctrl, IDX_TAMABLE_FLAGS),
        None,
        "PRECONDITION: the control cat must be untamed (flags default 0 — \
         omitted; TamableAnimal.java:78-81 with no Owner NBT)"
    );

    // Leg 1: blue dye on the RED-default collar → index 23 = 11 + consume.
    let m = a.mark();
    poke(b, &a, cat).await;
    steps(b, 4).await;
    let ev = a.events_since(m);
    let rows = meta_rows(&ev, cat, IDX_CAT_COLLAR);
    assert_eq!(
        rows.len(),
        1,
        "vanilla: leg 1 — exactly one index-23 collar row (Cat.java:429), \
         got {rows:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        rows[0].1,
        MetaValue::Int(DYE_BLUE),
        "vanilla: leg 1 — collar must be BLUE (11 — DyeColor.java:33; \
         Cat.java:425,429 setCollarColor(itemStack.get(DYE)))"
    );
    b.refresh_inventory(&a).await;
    assert_eq!(
        slot(&a, 36).count,
        63,
        "vanilla: leg 1 — the dye is consumed exactly once (Cat.java:430 \
         itemStack.consume(1, player))"
    );

    // Leg 2: SAME blue dye → no collar row, no consume, SIT toggle 0x04→0x05.
    let m = a.mark();
    poke(b, &a, cat).await;
    steps(b, 4).await;
    let ev = a.events_since(m);
    assert!(
        meta_rows(&ev, cat, IDX_CAT_COLLAR).is_empty(),
        "vanilla: leg 2 — a same-color dye must NOT write the collar \
         (Cat.java:427 color != getCollarColor() guard fails):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        meta_byte(&a, cat, IDX_TAMABLE_FLAGS),
        Some(TAMABLE_FLAG_TAMED | TAMABLE_FLAG_SITTING),
        "vanilla: leg 2 — the fall-through sit toggle (Cat.java:444-448 \
         setOrderedToSit(!isOrderedToSit)) must set 0x01 of index 18"
    );
    b.refresh_inventory(&a).await;
    assert_eq!(slot(&a, 36).count, 63, "vanilla: leg 2 — no consumption");

    // Leg 3: green dye (replaces slot 0) → index 23 = 13.
    inventory(b, &a, OP_DYE, &[(0, "green_dye", 64)]).await;
    let m = a.mark();
    poke(b, &a, cat).await;
    steps(b, 4).await;
    let ev = a.events_since(m);
    let rows = meta_rows(&ev, cat, IDX_CAT_COLLAR);
    assert_eq!(
        rows.len(),
        1,
        "vanilla: leg 3 — exactly one collar row, got {rows:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        rows[0].1,
        MetaValue::Int(DYE_GREEN),
        "vanilla: leg 3 — GREEN (13)"
    );
    b.refresh_inventory(&a).await;
    assert_eq!(slot(&a, 36).count, 63, "vanilla: leg 3 — consumed once");

    // Leg 4: red dye → index 23 = 14 (the default value, now an explicit
    // non-default TRANSITION from GREEN — the change row still fires).
    inventory(b, &a, OP_DYE, &[(0, "red_dye", 64)]).await;
    let m = a.mark();
    poke(b, &a, cat).await;
    steps(b, 4).await;
    let ev = a.events_since(m);
    let rows = meta_rows(&ev, cat, IDX_CAT_COLLAR);
    assert_eq!(
        rows.len(),
        1,
        "vanilla: leg 4 — exactly one collar row, got {rows:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        rows[0].1,
        MetaValue::Int(DYE_RED),
        "vanilla: leg 4 — RED (14)"
    );
    b.refresh_inventory(&a).await;
    assert_eq!(slot(&a, 36).count, 63, "vanilla: leg 4 — consumed once");

    // Control leg: the UNOWNED cat + red dye in hand → nothing at all.
    let m = a.mark();
    poke(b, &a, ctrl).await;
    steps(b, 4).await;
    let ev = a.events_since(m);
    assert!(
        meta_rows(&ev, ctrl, IDX_CAT_COLLAR).is_empty(),
        "vanilla: control — an unowned cat must not dye (Cat.java:422 \
         isTame() guard exits to the no-op tail 463-468):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        meta_byte(&a, ctrl, IDX_TAMABLE_FLAGS),
        None,
        "vanilla: control — flags stay default-omitted (no sit toggle \
         either: the tame+owned branch is the only toggle path)"
    );
    b.refresh_inventory(&a).await;
    assert_eq!(
        slot(&a, 36).count,
        63,
        "vanilla: control — the dye is NOT consumed on an unowned cat"
    );
    a.assert_healthy();
}

/// VANILLA: `Cat.readAdditionalSaveData` (`Cat.java:229-236`) reads
/// `CollarColor` through `DyeColor.LEGACY_ID_CODEC` = `Codec.BYTE.xmap(DyeColor::byId,
/// ...)` (`DyeColor.java:48-50`); `DyeColor.BY_ID` = `ByIdMap.continuous(...,
/// OutOfBoundsStrategy.ZERO)` (`DyeColor.java:36-38`) — `ByIdMap.java:83-95`
/// case 0: `idx >= 0 && idx < length ? sortedValues[idx] : sortedValues[0]`
/// → EVERY out-of-range id maps to WHITE (0), and `byId` NEVER returns null
/// → `.orElse(DEFAULT)` (`Cat.java:235`) is unreachable for any byte. The
/// default RED (14, `Cat.java:90,215`) is OMITTED from pairing (non-default
/// values only — `ServerEntity.java:97`); every other value syncs at index
/// 23 in the pairing bundle. The `Owner` NBT leg tames + owns every fixture
/// (`TamableAnimal.java:67-85`) — the uniform precondition.
/// PATH: five `{Owner:...}` cats with CollarColor 0 / 15 / 99 / -1 / absent;
/// per cat: summon → settle → fresh pairing-window reads of index 23 +
/// flags/owner precondition rows.
/// EXPECT: cat(0) → index 23 = 0; cat(15) → 15; cat(99) → 0 (the ZERO
/// strategy — NOT 14 and NOT 15); cat(-1) → 0; cat(absent) → NO index-23
/// row at all; all five carry flags 0x04 + owner OptUuid (precondition).
/// WHY: the out-of-range rows are the discriminators — a build that
/// clamped to BLACK would report 15, one that fell back to the default would
/// report 14 (or omit), the real ZERO strategy reports WHITE 0; `-1` proves
/// the `idx >= 0` clause of the strategy (`ByIdMap.java:93`).
/// DETECTS: clamp instead of ZERO, default-fallback on unknown ids, a
/// written default (cat 5), a wrong enum-id mapping, an owner/tame row that
/// never fires.
/// LIMITS: the variant axis (index 20, the 11-registry `cat_variant` sync)
/// is `edge_spawn_nbt::registry_variant_tags` — CITED, not re-pinned; no
/// `variant` key is given here, so the pairing omits index 20 for all five
/// (BLACK default — also cited).
async fn sc_cat_collar_nbt_load_matrix(b: &Backend) {
    let a = rig(b, OP_NBT, [8.5, 64.0, 8.5]).await;
    let uuid = { a.st().uuid };
    let owner = owner_nbt(&uuid);
    // Two rows of three (x ≤ 13.5 — the fixture bound).
    let positions = [
        [10.5, 64.0, 6.5],
        [12.5, 64.0, 6.5],
        [13.5, 64.0, 10.5],
        [9.5, 64.0, 10.5],
        [11.5, 64.0, 10.5],
    ];
    let collars = ["0", "15", "99", "-1", ""];
    let expected = [
        Some(DYE_WHITE),
        Some(DYE_BLACK),
        Some(DYE_WHITE),
        Some(DYE_WHITE),
        None,
    ];
    for (i, (pos, (nbt_extra, want))) in positions
        .iter()
        .zip(collars.iter().zip(expected.iter()))
        .enumerate()
    {
        let nbt = if nbt_extra.is_empty() {
            format!("{{{owner}}}")
        } else {
            format!("{{{owner},CollarColor:{nbt_extra}}}")
        };
        let (_, cat, _, _) = summon_wait_trim(b, &a, "cat", *pos, &nbt).await;
        steps(b, SETTLE).await;
        let ev = a.events_since(0);
        // Precondition rows (uniform for all five).
        assert_eq!(
            meta_byte(&a, cat, IDX_TAMABLE_FLAGS),
            Some(TAMABLE_FLAG_TAMED),
            "PRECONDITION cat {i} ({nbt}): tamed flag 0x04 must pair"
        );
        assert_eq!(
            paired_meta(&ev, cat, IDX_TAMABLE_OWNER),
            Some(MetaValue::OptUuid(Some(uuid))),
            "PRECONDITION cat {i} ({nbt}): owner reference must pair"
        );
        let rows = meta_rows(&ev, cat, IDX_CAT_COLLAR);
        match want {
            Some(v) => {
                assert!(
                    !rows.is_empty(),
                    "vanilla: cat {i} ({nbt}) — index 23 must pair at least \
                     once, got {rows:?}:\n{}",
                    fmt_events(&ev)
                );
                assert!(
                    rows.iter().all(|(_, val)| *val == MetaValue::Int(*v)),
                    "vanilla: cat {i} ({nbt}) — EVERY index-23 row must be \
                     {v} (DyeColor.LEGACY_ID_CODEC + ByIdMap ZERO — \
                     DyeColor.java:36-38,48-50; Cat.java:235; the observed \
                     form is the pairing bundle + the same-tick dirty \
                     re-send — two identical rows, trap 13), got {rows:?}:\n{}",
                    fmt_events(&ev)
                );
            }
            None => assert!(
                rows.is_empty(),
                "vanilla: cat {i} ({nbt}) — the DEFAULT collar (RED 14) must \
                 be OMITTED from pairing (ServerEntity.java:97 \
                 getNonDefaultValues):\n{}",
                fmt_events(&ev)
            ),
        }
    }
    a.assert_healthy();
}

/// VANILLA: `Cat.tick` (`Cat.java:299-306`): while
/// `temptGoal.isRunning() && !isTame() && tickCount % 100 == 0` →
/// `getSoundSet().begForFoodSound()` at volume 1.0 / pitch 1.0 EXACT
/// (301-303; the CLASSIC sound set — an NBT summon skips `finalizeSpawn`
/// (`SummonCommand.java:41-46`, tame2 trap 5) so the define-time default
/// `CatSoundVariants.CLASSIC` stands (`Cat.java:208-212`) → id
/// `entity.cat.beg_for_food` (`CatSoundVariants.java` SoundSet.CLASSIC
/// ("classic","cat") + `SoundEvents.java:2014-2017`). The goal:
/// `CatTemptGoal.canUse` = `TemptGoal.canUse && !isTame`
/// (`Cat.java:541-544`); `TemptGoal.canUse` (`TemptGoal.java:56-64`) finds
/// the nearest player within TEMPT_RANGE (cat 10.0 — attr_base row) whose
/// main/off hand passes CAT_FOOD (cod — `cat_food.json`); `isRunning` =
/// started-not-stopped (99-112,133-135); the scare stop conditions
/// (71-92) need player movement > 0.01 or rotation > 5° — the harness
/// player is idle, so the goal runs continuously. tickCount arithmetic:
/// `commonTick` increments FIRST (`Entity.java:542-553`) and the entity's
/// first tick is the server tick AFTER the summon (edge_drops_support
/// comment) → the k-th beg-for-food of a cat summoned at server tick T
/// lands at T + 100k EXACTLY. A TAMED cat (Owner NBT) can never run the
/// goal (`!isTame` gate) → zero sounds from it.
/// PATH: op + cod in slot 0; summon the wild cat (explicit `{}` — finalize
/// skipped, CLASSIC sound variant stands) and the tamed cat (Owner NBT);
/// one PER-TICK 230-tick window from a pre-summon mark (exact stamps —
/// stock `step(1)` per tick); classify every `entity.cat.beg_for_food` row.
/// EXPECT: EXACTLY TWO beg-for-food rows, at ticks T_w+100 and T_w+200
/// (T_w = the wild cat's AddEntity tick), each volume 1.0 / pitch 1.0; the
/// tamed cat contributes ZERO (the count-2-not-4 assertion IS the tame
/// gate — if the tamed cat also sounded, four rows would land).
/// WHY: the 100-tick cadence is the literal `tickCount % 100 == 0` gate;
/// the T+100k mapping follows from the increment-first commonTick + the
/// next-server-tick first-entity-tick rule; the goal runs uninterrupted
/// (no higher-priority goal can start: Float/Panic idle, SitWhenOrderedTo
/// false, CatRelaxOnOwner needs a sleeping owner; the avoid-players goal
/// (priority 4, added AFTER the tempt goal at 4 — `Cat.java:104,494`)
/// conflicts on MOVE+LOOK flags and cannot displace it).
/// DETECTS: a wrong cadence (any non-100 period), a sound at tick 0 or an
/// off-by-one tick, a tamed cat that begs anyway, wrong volume/pitch, a
/// beg-for-food that fires without food in hand (the negative leg is the
/// tamed cat — the food-in-hand positive is the wild cat's own rows).
/// LIMITS: sound packets carry no entity id — attribution is by the
/// T_w congruence + the count (the tamed cat's ticks T_t+100k would break
/// congruence unless T_t == T_w, and the count-2 assertion discriminates
/// that case too); the window covers exactly two multiples of 100 past
/// T_w (T_w ≤ mark+12 by the summon waits; the 230-tick window ends ≥
/// T_w+200 and < T_w+300). The `{}`-summoned wild cat skips the finalize
/// sound-variant draw (Cat.java:413) — a no-NBT summon would draw
/// classic/royal 50/50 and could sound `entity.cat_royal.beg_for_food`.
async fn sc_cat_beg_for_food_cadence_and_tame_gate(b: &Backend) {
    let a = rig(b, OP_TEMPT, [8.5, 64.0, 8.5]).await;
    let uuid = { a.st().uuid };
    inventory(b, &a, OP_TEMPT, &[(0, "cod", 64)]).await;
    let m = a.mark();
    // EXPLICIT empty compound: any NBT argument skips finalizeSpawn
    // (SummonCommand.java:41-46 — tame2 trap 5), so the wild cat keeps the
    // define-time CLASSIC sound-variant default (Cat.java:208-212) instead
    // of the 50/50 classic/royal finalize draw (Cat.java:413) — the sound
    // id assertion below depends on it.
    let (t_wild, _wild, _, _) = summon_wait_trim(b, &a, "cat", [10.5, 64.0, 8.5], "{}").await;
    let (_, tamed, _, _) = summon_wait_trim(
        b,
        &a,
        "cat",
        [12.5, 64.0, 8.5],
        &format!("{{{}}}", owner_nbt(&uuid)),
    )
    .await;
    // One PER-TICK window (exact stamps — stock `step(1)` per tick): 230
    // ticks cover T_w+100/T_w+200 with margin and exclude T_w+300.
    steps(b, 230).await;
    let ev = a.events_since(m);
    let sounds = sound_reports(&ev, "entity.cat.beg_for_food");
    assert_eq!(
        sounds.len(),
        2,
        "vanilla: EXACTLY two beg-for-food rows in the 230-tick window — \
         the wild cat sounds at T_w+100/T_w+200 and the TAMED cat must \
         contribute ZERO (Cat.java:543 !isTame gate; four rows would mean \
         the tame gate leaked), got {sounds:?}:\n{}",
        fmt_events(&ev)
    );
    for &(tick, v, p) in &sounds {
        assert!(
            tick > t_wild && (tick - t_wild) % 100 == 0,
            "vanilla: every beg-for-food must land at T_w + 100k (tickCount \
             % 100 == 0 — Cat.java:301; commonTick increments first — \
             Entity.java:552; first entity tick = the server tick after the \
             summon), T_w = {t_wild}, got tick {tick}"
        );
        assert!(
            (v - 1.0).abs() < 1e-6 && (p - 1.0).abs() < 1e-6,
            "vanilla: beg-for-food carries the exact literals 1.0/1.0 \
             (Cat.java:302 playSound(..., 1.0F, 1.0F)), got {v}/{p}"
        );
    }
    let ticks: Vec<u64> = sounds.iter().map(|s| s.0).collect();
    assert_eq!(
        ticks,
        vec![t_wild + 100, t_wild + 200],
        "vanilla: the two rows must be EXACTLY T_w+100 and T_w+200"
    );
    // The tamed cat must have paired tamed (the gate precondition is live).
    assert_eq!(
        meta_byte(&a, tamed, IDX_TAMABLE_FLAGS),
        Some(TAMABLE_FLAG_TAMED),
        "PRECONDITION: the control cat is tamed (Owner NBT — \
         TamableAnimal.java:74)"
    );
    a.assert_healthy();
}

/// VANILLA: the stock-REFUTED lying contract — a SAME-LEVEL bed is NOT a
/// lying target for a tamed cat in 26.3, because the goal's scan never
/// sees it: `CatLieOnBlockGoal` sets `verticalSearchStart = -2`
/// (`CatLieOnBlockGoal.java:17`), and `MoveToBlockGoal.findNearestBlock`
/// (`MoveToBlockGoal.java:113`) alternates `y = y > 0 ? -y : 1 - y` from
/// that start while `y <= 6` — the simulated y-offsets scanned are
/// **{-3, 2, -4, 3, -5, 4, -6, 5, -7}**, which SKIP 0 and +1: a bed at
/// the cat's own level is never a target, `findNearestBlock` never
/// returns true, the goal never starts, the cat never lies. The second
/// `setLying(true)` caller (`CatRelaxOnOwnerGoal` — `Cat.java:662`)
/// requires the owner SLEEPING — the harness has no bed/sleep support
/// (open question 1). Stock evidence (2026-12-13, TWO runs, different
/// worlds): the bed placement CONFIRMED ("Changed the block at 12, 64, 9"
/// — the test server's world log `target/vl-reference/*/logs/latest.log`),
/// the tamed precondition CONFIRMED (flag 0x04 pairs — the same Owner-NBT
/// path S-C2 proves), and over 200+ ticks the tamed cat NEVER moved
/// (MoveEntity delta [0,0,0]) with ZERO index-21 rows.
/// PATH: op + red_bed at [12,64,9] (SAME level as the cat, within the
/// searchRange 8 — `Cat.java:117`); tamed cat (Owner NBT) at
/// [10.5,64,8.5]; wild control cat at [6.5,64,8.5]; one 200-tick window.
/// EXPECT: ZERO index-21 (IS_LYING) rows for the tamed cat AND the wild
/// control in the whole window; ZERO purr sounds (the purr needs
/// `isLying() || isRelaxStateOne()` — `Cat.java:308-311` — neither is
/// reachable here); the tamed precondition live (flag 0x04).
/// WHY: the scan-offset arithmetic is exact (the loop trace above —
/// simulated, not estimated); the negative is structural: a build whose
/// cat DOES lie on a same-level bed fails this row — the parity direction
/// pins observed 26.3 behavior, bug or not.
/// DETECTS: a lying row for a same-level bed (a build that changed the
/// scan or the lying trigger), a purr from nowhere, a dead tamed
/// precondition (the Owner-NBT path broken), a wild cat that lies (the
/// canUse isTame gate inverted).
/// LIMITS: the positive lying mechanism is UNREACHABLE at any flat-profile
/// geometry (every scannable offset — +2..+5 / -3..-7 — is unreachable by
/// cat pathfinding on a flat world: a 2-block climb exceeds the cat jump);
/// the staircase/pillar fixture that could expose the positive path (and
/// the purr cadence behind it) is out of this slice's budget — recorded
/// in "Not yet covered", not asserted. The bed's existence is proven by
/// the server-side log, not by a wire row (block state has no wire surface
/// here — the placement command's success was gated by `set_block`).
async fn sc_cat_same_level_bed_not_lying_target(b: &Backend) {
    let a = rig(b, OP_BED, [8.5, 64.0, 8.5]).await;
    let uuid = { a.st().uuid };
    b.set_block([12, 64, 9], "red_bed", &[]).await;
    let (_, tamed, _, _) = summon_wait_trim(
        b,
        &a,
        "cat",
        [10.5, 64.0, 8.5],
        &format!("{{{}}}", owner_nbt(&uuid)),
    )
    .await;
    let (_, wild, _, _) = summon_wait_trim(b, &a, "cat", [6.5, 64.0, 8.5], "{}").await;
    // PRECONDITION: the tamed flag pairs (the Owner-NBT path is live —
    // the same mechanism S-C2 proves; the lying negative below is only
    // meaningful for a genuinely tamed cat).
    assert_eq!(
        meta_byte(&a, tamed, IDX_TAMABLE_FLAGS),
        Some(TAMABLE_FLAG_TAMED),
        "PRECONDITION: the bed-scenario cat is tamed (Owner NBT — \
         TamableAnimal.java:74)"
    );
    // The window: 200 ticks, then fresh negative scans.
    let m = a.mark();
    steps(b, 200).await;
    let ev = a.events_since(m);
    let lying = meta_rows(&ev, tamed, IDX_CAT_LYING);
    assert!(
        lying.is_empty(),
        "vanilla: a SAME-LEVEL bed is NOT a lying target — the scan skips \
         offsets 0/+1 (CatLieOnBlockGoal.java:17 verticalSearchStart = -2 \
         + MoveToBlockGoal.java:113 `y = y > 0 ? -y : 1 - y` → offsets \
         {{-3, 2, -4, 3, -5, 4, -6, 5, -7}}); stock kept the cat stationary \
         for 200+ ticks across two runs — a lying row here means the build \
         changed the scan/trigger: {lying:?}:\n{}",
        fmt_events(&ev)
    );
    let purrs = sound_reports(&ev, "entity.cat.purr");
    assert!(
        purrs.is_empty(),
        "vanilla: no purr is possible without isLying/isRelaxStateOne \
         (Cat.java:308-311 — neither reachable: the same-level bed is not \
         a scan target and the owner never sleeps), got {purrs:?}:\n{}",
        fmt_events(&ev)
    );
    // The wild control: never lies (the canUse isTame gate — independent
    // of the scan fact; whole-window fresh scan).
    let all = a.events_since(0);
    let wild_rows = meta_rows(&all, wild, IDX_CAT_LYING);
    assert!(
        wild_rows.is_empty(),
        "vanilla: the UNTAMED control cat must never lie (CatLieOnBlockGoal \
         canUse isTame gate — CatLieOnBlockGoal.java:23):\n{}",
        fmt_events(&all)
    );
    a.assert_healthy();
}

/// VANILLA: `Ocelot.readAdditionalSaveData` (`Ocelot.java:88-94`) reads the
/// `Trusting` boolean → `setTrusting` (`Ocelot.java:80-82` — DATA_TRUSTING
/// index 18, `Ocelot.java:65`; default false OMITTED —
/// `ServerEntity.java:97`). The trusting flag's behavioral consumers
/// (avoid-players goal removal — `Ocelot.reassessTrustingGoals`
/// `Ocelot.java:223-234`; the 2400-tick despawn exemption
/// `Ocelot.java:141-144`) are position/time-bound — recorded, NOT asserted
/// (the FEED-taming path — 1/3 per cod + events 40/41 — is
/// `edge_breed_tame`, cited; this row owns only the NBT-load sync).
/// PATH: three ocelots — `{Trusting:1b}`, `{}` (absent), `{Trusting:0b}`;
/// per ocelot: summon → settle → fresh index-18 read.
/// EXPECT: trusting → index 18 = true in the pairing bundle; absent and
/// explicit-false → NO index-18 row (the default is omitted; `set` dirties
/// only on change — `SynchedEntityData.java:64-76`).
/// WHY: the explicit-false row discriminates a build that writes the
/// accessor unconditionally on load (it would sync 0/false... actually
/// SynchedEntityData.set skips no-change writes, so the discriminator is
/// the pairing-bundle content: getNonDefaultValues never carries false).
/// DETECTS: a trusting row that never fires, a false row synced on load,
/// a wrong index (18 vs the wolf/collar layouts).
/// LIMITS: the ocelot is a DISTINCT 26.3 entity type (attr_base carries its
/// own row; `Ocelot extends Animal`, NOT `TamableAnimal` —
/// `edge_breed_tame` source block); no variant/sound axis exists for it
/// here; the despawn-exemption and avoid-goal legs are documented, not
/// asserted (position/time-bound).
async fn sc_ocelot_trusting_nbt_flag_wire(b: &Backend) {
    let a = rig(b, OP_OCELOT, [8.5, 64.0, 8.5]).await;
    let cases = [
        ("{Trusting:1b}", [10.5, 64.0, 8.5], Some(true)),
        ("{}", [12.5, 64.0, 8.5], None),
        ("{Trusting:0b}", [10.5, 64.0, 10.5], None),
    ];
    for (nbt, pos, want) in cases {
        let (_, ocelot, _, _) = summon_wait_trim(b, &a, "ocelot", pos, nbt).await;
        steps(b, SETTLE).await;
        let ev = a.events_since(0);
        let rows = meta_rows(&ev, ocelot, IDX_OCELOT_TRUSTING);
        if want == Some(true) {
            assert!(
                rows.iter().any(|(_, v)| *v == MetaValue::Bool(true)),
                "vanilla: {{Trusting:1b}} must pair index 18 = true \
                 (Ocelot.java:94 readAdditionalSaveData → setTrusting):\n{}",
                fmt_events(&ev)
            );
        } else {
            assert!(
                rows.is_empty(),
                "vanilla: {nbt} — the default false must be OMITTED \
                 (ServerEntity.java:97 getNonDefaultValues; \
                 SynchedEntityData.set dirties only on change):\n{}",
                fmt_events(&ev)
            );
        }
    }
    a.assert_healthy();
}

dual! {
    cat_collar_dye_and_sit_toggle_matrix / stock_cat_collar_dye_and_sit_toggle_matrix => sc_cat_collar_dye_and_sit_toggle_matrix();
    cat_collar_nbt_load_matrix / stock_cat_collar_nbt_load_matrix => sc_cat_collar_nbt_load_matrix();
    cat_beg_for_food_cadence_and_tame_gate / stock_cat_beg_for_food_cadence_and_tame_gate => sc_cat_beg_for_food_cadence_and_tame_gate();
    cat_same_level_bed_not_lying_target / stock_cat_same_level_bed_not_lying_target => sc_cat_same_level_bed_not_lying_target();
    ocelot_trusting_nbt_flag_wire / stock_ocelot_trusting_nbt_flag_wire => sc_ocelot_trusting_nbt_flag_wire();
}
