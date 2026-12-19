//! `edge_tax_land_parrot` WIRE rows — the PARROT slice of the trio
//! (uniform setup mask ENT-edge_polarbear_panda_parrot-01). Status: AWAITING
//! VALIDATION. PR1 variant pairing + CLAMP law, PR2 tame/sit/owner pairing,
//! PR3 the empty checkFallDamage law.
//!
//! The full wire-index inventory (RE-DERIVED chain), the mask class and the
//! shared constants live in `edge_tax_land_polarbear_support`.
//!
//! # PR3 scope note (glide exclusion)
//!
//! The parrot's glide damping (`Parrot.java:218-227`: `movement.multiply(1.0,
//! 0.6, 1.0)` while falling) lives inside the AI step and overlaps the
//! edge_phys velocity-law family — PR3 asserts ONLY the AI-independent
//! `checkFallDamage` override (empty body: `Parrot.java:305-306` — the
//! parrot NEVER takes fall damage), with NoAI setup.

use super::edge_spawn_support::summon;
use super::edge_tax_land_polarbear_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};

const OP_PARROT: &str = "TaxLaParrotOp";

/// `Owner:[I;...]` of a UUID (`UUIDUtil.uuidToIntArray`: four big-endian
/// ints — the pattern of combat/edge_audit_events.rs:390-396).
fn uuid_ints(u: [u8; 16]) -> String {
    let w: Vec<String> = u
        .chunks(4)
        .map(|c| i32::from_be_bytes([c[0], c[1], c[2], c[3]]).to_string())
        .collect();
    format!("[I;{}]", w.join(","))
}

// ---------------------------------------------------------------------------
// PR1 — variant pairing + CLAMP law
// ---------------------------------------------------------------------------

/// VANILLA: `Parrot.DATA_VARIANT_ID` INT (`Parrot.java:81`, define
///   :429-432) at wire index **20** (RE-DERIVED chain: Entity 0-7 +
///   LivingEntity 8-14 + Mob 15 + AgeableMob 16-17 + TamableAnimal 18-19 +
///   the one Parrot define; ShoulderRidingEntity defines none). Default
///   RED_BLUE id 0 (`Parrot.java:467` DEFAULT; `Variant` enum `:465`:
///   RED_BLUE 0, BLUE 1, GREEN 2, YELLOW_BLUE 3, GRAY 4 — FIVE variants).
///   `finalizeSpawn` randomizes the variant (`:149-150`) — but `/summon`
///   with NBT passes finalize=false (`SummonCommand.java:45-46`) → the NBT
///   value pairs EXACTLY. `Variant.byId` uses `ByIdMap.continuous` with
///   `OutOfBoundsStrategy.CLAMP` (`:469`) → out-of-range ints clamp to the
///   nearest bound; a clamped-to-0 result equals the default → OMITTED
///   (`ServerEntity.java:97` default-omission sentinel).
/// PATH: op player; per row `/summon minecraft:parrot <pos> <nbt>`; bounded
///   pairing wait for the first idx-20 row (present rows) or a 5-tick
///   absence window (omitted rows).
/// EXPECT: `{Variant:2}` → Int(2); `{Variant:99}` → CLAMP Int(4) (GRAY is
///   the max id); `{Variant:-1}` → CLAMP to 0 = default → OMITTED; `{}` →
///   OMITTED.
/// WHY: the enum is closed (5 ids); CLAMP is structural; the omission rule
///   makes 0 the absent sentinel.
/// DETECTS: the wrong VARIANT index (the memo's chain error forms), the
///   variant re-randomized by finalizeSpawn (the NBT leg), CLAMP read as
///   wrap/None, a spurious row for the default.
/// LIMITS: the variant→texture/sound legs are client-side; the baby gate
///   (`canBeABaby` false, `:159-160`) is AgeableMob-suite territory.
async fn sc_parrot_variant_pairing_and_clamp(b: &Backend) {
    require_pbp_surface(b, "parrot variant pairing");
    b.freeze().await;
    let a = op_player(b, OP_PARROT, [8.5, 64.0, 8.5]).await;
    let rows: [(&str, Option<i32>); 4] = [
        (r#"{Variant:2}"#, Some(2)),
        (r#"{Variant:99}"#, Some(4)),
        (r#"{Variant:-1}"#, None),
        ("{}", None),
    ];
    for (i, (nbt, want)) in rows.into_iter().enumerate() {
        let pos = [12.5 + 3.0 * i as f64, 64.0, 8.5];
        let m = a.mark();
        let s = summon(b, &a, "parrot", pos, nbt).await;
        match want {
            Some(wv) => {
                let ev = await_event(
                    b,
                    &a,
                    m,
                    5,
                    &format!("the variant pairing of {nbt}"),
                    |ev| !int_rows(ev, s.id, PARROT_VARIANT).is_empty(),
                )
                .await;
                assert_eq!(
                    last_int(&ev, s.id, PARROT_VARIANT),
                    Some(wv),
                    "vanilla: {nbt} must pair DATA_VARIANT(20) = Int({wv}) \
                     (Parrot.java:81,:465-470 — CLAMP for out-of-range; the \
                     NBT summon path skips finalizeSpawn randomization), got \
                     {:?}:\n{}",
                    last_int(&ev, s.id, PARROT_VARIANT),
                    fmt_events(&ev)
                );
            }
            None => {
                steps(b, 5).await;
                let ev = a.events_since(m);
                assert!(
                    int_rows(&ev, s.id, PARROT_VARIANT).is_empty(),
                    "vanilla: {nbt} clamps/defaults to RED_BLUE 0 = DEFAULT → \
                     OMITTED (Parrot.java:467,469 CLAMP; ServerEntity.java:97), \
                     got:\n{}",
                    fmt_events(&ev)
                );
            }
        }
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// PR2 — tame / sit / owner pairing
// ---------------------------------------------------------------------------

/// VANILLA: `TamableAnimal` accessors at wire indices FLAGS **18** (BYTE)
///   and OWNER **19** (OPT ENTITY REF — `TamableAnimal.java:42-43`, define
///   :51-55; RE-DERIVED chain — Animal/PathfinderMob/ShoulderRidingEntity
///   define no synched data). Flag bits: sit = bit 0 (`:154-163`), tame =
///   bit 2 (`:125-138`). `readAdditionalSaveData` (`:66-85`): a resolvable
///   `Owner` int-array UUID (legacy conversion) sets DATA_OWNERUUID and
///   `setTame(true, false)`; `Sitting` sets the sitting pose (flag bit 0).
///   The owner must resolve against a LOADED player
///   (`EntityReference.readWithOldOwnerConversion`) — the op player is.
///   The wire owner value pairs as `MetaValue::OptUuid(Some(uuid))` (the
///   edge_breed_tame.rs:436 wolf-owner pattern).
/// PATH: op player; per row `/summon minecraft:parrot <pos> <nbt>` with the
///   player's own uuid (uuid_ints, combat/edge_audit_events.rs:390-396);
///   bounded pairing waits + exact asserts; a 10-tick settle window proves
///   the paired state persists (no goal churns the flags).
/// EXPECT: `{Owner:[I;u],Sitting:true}` → idx18 Byte(5) (sit|tame), idx19
///   OptUuid(Some(player uuid)); `{Sitting:true}` (no owner) → idx18
///   Byte(1), NO idx19 row; `{}` → NEITHER row (both defaults omitted).
/// WHY: the NBT load path is deterministic; the flag byte is the exact
///   OR of the two bits; the unset owner stays at the Optional.empty
///   default → omitted.
/// DETECTS: the wrong FLAGS/OWNER indices, the sit/tame bit mapping
///   (1 vs 2 vs 4), an owner that fails to resolve (setTame(false) leg),
///   a spurious owner row on the unowned parrot.
/// LIMITS: the follow/sit BEHAVIOR goals (SitWhenOrderedToGoal, Temptation)
///   are AI-slice territory; the shoulder-riding legs are excluded (E3).
async fn sc_parrot_tame_sit_owner_pairing(b: &Backend) {
    require_pbp_surface(b, "parrot tame/sit/owner pairing");
    b.freeze().await;
    let a = op_player(b, OP_PARROT, [8.5, 64.0, 8.5]).await;
    let owner = uuid_ints(a.uuid());
    // Row A: owned + sitting → Byte(5) + owner UUID.
    let m = a.mark();
    let pos_a = [12.5, 64.0, 8.5];
    let s = summon(
        b,
        &a,
        "parrot",
        pos_a,
        &format!(r#"{{Owner:{owner},Sitting:true}}"#),
    )
    .await;
    let ev = await_event(b, &a, m, 5, "the owned+sitting pairing bundle", |ev| {
        byte_rows(ev, s.id, PARROT_FLAGS).len() > 0
            && meta_reports(ev, s.id, PARROT_OWNER).len() > 0
    })
    .await;
    assert_eq!(
        last_byte(&ev, s.id, PARROT_FLAGS),
        Some(5),
        "vanilla: Owner resolves → setTame(true) (bit 2) + Sitting (bit 0) → \
         FLAGS(18) = Byte(5) (TamableAnimal.java:66-85,125-138,154-163), got \
         {:?}:\n{}",
        last_byte(&ev, s.id, PARROT_FLAGS),
        fmt_events(&ev)
    );
    let owner_rows = meta_reports(&ev, s.id, PARROT_OWNER);
    assert!(
        owner_rows
            .iter()
            .any(|(_, v)| { matches!(v, MetaValue::OptUuid(Some(u)) if *u == a.uuid()) }),
        "vanilla: OWNER(19) must pair OptUuid(Some(player uuid)) — the \
         legacy int-array Owner resolved against the loaded op player \
         (TamableAnimal.java:70-73), got {owner_rows:?}:\n{}",
        fmt_events(&ev)
    );
    // Persistence: 10 settle ticks, no flag churn (the pair stays 5).
    let m1 = a.mark();
    steps(b, 10).await;
    let later = a.events_since(m1);
    assert!(
        byte_rows(&later, s.id, PARROT_FLAGS)
            .iter()
            .all(|(_, v)| *v == 5),
        "vanilla: the paired tame+sit state must persist over 10 ticks (no \
         goal flips a bit without a command), got:\n{}",
        fmt_events(&later)
    );
    // Row B: sitting WITHOUT an owner → Byte(1), no owner row.
    let m2 = a.mark();
    let pos_b = [15.5, 64.0, 8.5];
    let s2 = summon(b, &a, "parrot", pos_b, r#"{Sitting:true}"#).await;
    let ev2 = await_event(b, &a, m2, 5, "the sit-only pairing", |ev| {
        !byte_rows(ev, s2.id, PARROT_FLAGS).is_empty()
    })
    .await;
    assert_eq!(
        last_byte(&ev2, s2.id, PARROT_FLAGS),
        Some(1),
        "vanilla: Sitting:true without Owner → ONLY the sit bit (TamableAnimal.java:83-84 \
         orderedToSit; no setTame leg — :75-78), got {:?}:\n{}",
        last_byte(&ev2, s2.id, PARROT_FLAGS),
        fmt_events(&ev2)
    );
    assert!(
        meta_reports(&ev2, s2.id, PARROT_OWNER).is_empty(),
        "vanilla: an unowned parrot keeps OWNER(19) at Optional.empty = \
         default → OMITTED (TamableAnimal.java:76-77; ServerEntity.java:97), \
         got:\n{}",
        fmt_events(&ev2)
    );
    // Row C: bare summon → NEITHER row.
    let m3 = a.mark();
    let pos_c = [18.5, 64.0, 8.5];
    let s3 = summon(b, &a, "parrot", pos_c, "{}").await;
    steps(b, 5).await;
    let ev3 = a.events_since(m3);
    assert!(
        byte_rows(&ev3, s3.id, PARROT_FLAGS).is_empty()
            && meta_reports(&ev3, s3.id, PARROT_OWNER).is_empty(),
        "vanilla: a bare parrot pairs NEITHER FLAGS(18) nor OWNER(19) (both \
         defaults omitted — ServerEntity.java:97), got:\n{}",
        fmt_events(&ev3)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// PR3 — empty checkFallDamage law
// ---------------------------------------------------------------------------

/// VANILLA: `Parrot.checkFallDamage` is an EMPTY override
///   (`Parrot.java:305-306` — `protected void checkFallDamage(...) {}`):
///   the parrot NEVER takes fall damage, at any height, regardless of AI.
///   (The glide damping `:218-227` lives in the AI step — EXCLUDED per the
///   module scope note; this law is AI-independent.) Health surface:
///   `LivingEntity` idx **9** FLOAT — the constructor sets health = max
///   health (`LivingEntity.java:292`) and the parrot's max is 6.0
///   (`Parrot.java:176` MAX_HEALTH 6.0) → the paired value is 6.0, NOT the
///   1.0F default, and damage would rewrite it.
/// PATH: op player; summon `{}` parrot at y=72.0 (8 blocks of air above the
///   y=64 floor) — NO NoAI: `LivingEntity.aiStep` gates `travel(input)`
///   with `isEffectiveAi()` (LivingEntity.java:3317) and
///   `Mob.isEffectiveAi = !isNoAi()` (Mob.java:1419), so a NoAI mob has
///   NO gravity at all (probe/shard 9lfbf96j red form: the NoAI parrot
///   floated frozen at y=72 — D14). AI-enabled, the parrot falls under
///   gravity; bounded wait for landing (last MoveEntity row on_ground =
///   true, ≤ 200 ticks); then exact asserts.
/// EXPECT: ZERO DamageEvents attributed to the parrot in the fall+landing
///   window; the paired idx-9 health stays 6.0; the parrot lands (on_ground
///   true) at y ∈ [64.0, 65.5].
/// WHY: the override is unconditional — the negative is structural; AI
///   wander adds at most horizontal drift (the fall is vertical).
/// DETECTS: fall damage applied despite the override (the 8-block fall
///   would deal 5 → health 1.0 or a DamageEvent), the wrong health index,
///   a parrot that never lands (physics break), the NoAI-freeze form (the
///   parrot stays airborne — the D14 error).
/// LIMITS: the glide-damping velocity law is excluded (module note —
///   edge_phys family); the hurt-sound family is out of scope; the fall is
///   from a flat floor (no block interaction mid-fall).
async fn sc_parrot_no_fall_damage(b: &Backend) {
    require_pbp_surface(b, "parrot no fall damage");
    b.freeze().await;
    let a = op_player(b, OP_PARROT, [8.5, 64.0, 8.5]).await;
    let m = a.mark();
    let s = summon(b, &a, "parrot", [12.5, 72.0, 8.5], "{}").await;
    // The spawn pairing proves the health index + value (6.0, non-default).
    let pair = await_event(b, &a, m, 5, "the parrot spawn pairing bundle", |ev| {
        last_float(ev, s.id, LE_HEALTH).is_some()
    })
    .await;
    let h0 = last_float(&pair, s.id, LE_HEALTH).unwrap();
    assert!(
        (h0 - 6.0).abs() < 1e-6,
        "vanilla: the parrot constructor sets health = MAX_HEALTH 6.0 \
         (LivingEntity.java:292; Parrot.java:176) → idx {LE_HEALTH} pairs \
         6.0, got {h0}:\n{}",
        fmt_events(&pair)
    );
    // Bounded landing wait: the last MoveEntity row must show on_ground.
    let mut landed: Option<u64> = None;
    for _ in 0..20 {
        steps(b, 10).await;
        let ev = a.events_since(m);
        let last_move = ev
            .iter()
            .rev()
            .find(|e| matches!(&e.pkt, Cb::MoveEntity { id, .. } if *id == s.id));
        if let Some(e) = last_move {
            if let Cb::MoveEntity { on_ground, .. } = &e.pkt {
                if *on_ground {
                    landed = Some(e.tick);
                    break;
                }
            }
        }
    }
    let lt = landed.unwrap_or_else(|| {
        panic!(
            "vanilla: the parrot must land within 200 ticks of an 8-block \
             fall (gravity), got no on_ground MoveEntity row:\n{}",
            fmt_events(&a.events_since(m))
        )
    });
    let _ = lt;
    let ev = a.events_since(m);
    let dmg: Vec<&crate::vanilla_likeness::harness::Event> = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == s.id))
        .collect();
    assert!(
        dmg.is_empty(),
        "vanilla: checkFallDamage is an EMPTY override (Parrot.java:305-306) \
         — the 8-block fall (which would deal 5 damage to any other mob) \
         must produce ZERO DamageEvents on the parrot:\n{}",
        fmt_events(&ev)
    );
    let h1 = last_float(&ev, s.id, LE_HEALTH);
    assert!(
        h1.is_none() || (h1.unwrap() - 6.0).abs() < 1e-6,
        "vanilla: no health row may appear after the fall (no damage → no \
         dirty index-9 rewrite), got {h1:?}:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

dual! {
    parrot_variant_pairing_and_clamp / stock_parrot_variant_pairing_and_clamp => sc_parrot_variant_pairing_and_clamp();
    parrot_tame_sit_owner_pairing / stock_parrot_tame_sit_owner_pairing => sc_parrot_tame_sit_owner_pairing();
    parrot_no_fall_damage / stock_parrot_no_fall_damage => sc_parrot_no_fall_damage();
}
