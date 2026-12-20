//! `edge_tax_decor_mann` — Mannequin laws (REMAINDER cluster). Every row is
//! a stock-only witness under the uniform ENT-edge_remn-01 mask
//! (`edge_tax_remn_support::require_remn_surface`). Status: AWAITING
//! VALIDATION.
//!
//! Wire-index inventory, D-ledger and exclusion mechanism wording live in
//! `edge_tax_remn_support.rs`. The mannequin chain: Entity 0-7 +
//! LivingEntity 8-14 + Avatar 15-16 (NO Mob hop — `Avatar extends
//! LivingEntity`, `Avatar.java:13`) + Mannequin 17-19. Pairing law: a value
//! pairs at AddEntity iff it differs from its `define` default
//! (`ServerEntity.java:97`; the ItemStack reference-identity double-pairing
//! law does NOT apply to these scalar accessors).

use super::edge_breed_support::{damage_type_id, set_difficulty, steps};
use super::edge_drops_support::{added, dual, place, removed_at};
use super::edge_phys_support::{GROUND, gamerule};
use super::edge_tame2_support::{rig, summon_wait_trim};
use super::edge_tax_cubes_support::{sound_full, sword_kill_until_gone};
use super::edge_tax_remn_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::vanilla;

/// The `Cb::DamageEvent` rows of victim `id` as (tick, source_type, cause,
/// direct).
fn damage_rows(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
) -> Vec<(u64, i32, i32, i32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id: d,
                source_type,
                cause,
                direct,
                ..
            } if *d == id => Some((e.tick, *source_type, *cause, *direct)),
            _ => None,
        })
        .collect()
}

/// VANILLA: the bare-mannequin pairing inventory. The ctor sets
/// `DATA_PLAYER_MODE_CUSTOMISATION = ALL_LAYERS` (`Mannequin.java:68` —
/// 127 = OR of the seven `PlayerModelPart` masks, `PlayerModelPart.java:9/:19`),
/// overriding the Avatar `define` default 0 (`Avatar.java:35`) → idx-16
/// pairs. `LivingEntity`'s ctor sets health to max (`LivingEntity.java:290`
/// `setHealth(getMaxHealth())` — 20.0 via `DefaultAttributes.java:100`
/// MANNEQUIN → createLivingAttributes, MAX_HEALTH default 20.0
/// `Attributes.java:34`) over the 1.0F default (`LivingEntity.java:185`) →
/// idx-9 pairs Float(20.0). EVERYTHING ELSE stays at its default and never
/// pairs: idx-15 MAIN_HAND = RIGHT (`Avatar.java:34`), idx-6 POSE =
/// STANDING (`Entity.java:344`), idx-17 PROFILE = `Static.EMPTY`
/// (`Mannequin.java:82`), idx-18 IMMOVABLE = false (`:83`), idx-19
/// DESCRIPTION = `Optional.of(DEFAULT_DESCRIPTION)` (`:84`).
/// PATH: bare `/summon minecraft:mannequin <pos>` at T; window 2 ticks.
/// EXPECT: idx-9 == [(T, 20.0), (T, 20.0)] (the R-D6 double pairing —
///   initial bundle + dirty resend); idx-16 == [(T, 127), (T, 127)]; idx
///   6/15/17/18/19 EMPTY window-wide.
/// WHY: the pairing law is "non-default pairs, default never pairs" — the
///   bare mannequin is the minimal probe of the whole 15-19 + 9 + 6 chain.
/// DETECTS: a wrong index (the Q1 probe), an extra pairing (a default
///   leaking), a missing ALL_LAYERS override, a missing health init.
/// LIMITS: single-entity scene; the profile CONTENT law is not exercised
///   (the default EMPTY never pairs — the NBT-driven profile pairing is a
///   follow-up behind the OQ-1 probe).
async fn sc_mann_bare_pairing(b: &Backend) {
    require_remn_surface(b, "bare pairing");
    let c = rig(b, "MannBare", [10.5, GROUND, 10.5]).await;
    let m = c.mark();
    let (t, id, _, _) = summon_wait_trim(b, &c, "mannequin", [10.5, GROUND, 10.5], "").await;
    steps(b, 2).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let hp = float_rows(&ev, id, LE_HEALTH);
    assert_eq!(
        hp,
        vec![(t, 20.0), (t, 20.0)],
        "vanilla: the ctor health init (LivingEntity.java:290 — 20.0 via \
         DefaultAttributes.java:100) is the ONLY health law on a bare \
         mannequin — paired TWICE at T (R-D6: initial bundle + dirty \
         resend; the bat B4 [1,1,0] law), got {hp:?}:\n{}",
        fmt_events(&ev)
    );
    let custom = byte_rows(&ev, id, AV_CUSTOM);
    assert_eq!(
        custom,
        vec![(t, ALL_LAYERS), (t, ALL_LAYERS)],
        "vanilla: ALL_LAYERS=127 overrides the Avatar default 0 \
         (Mannequin.java:68/:35) — the only non-default scalar at T, paired \
         twice (R-D6), got {custom:?}:\n{}",
        fmt_events(&ev)
    );
    for idx in [ENT_POSE, AV_HAND, MN_PROFILE, MN_IMMOVABLE, MN_DESC] {
        assert!(
            meta_rows(&ev, id, idx).is_empty(),
            "vanilla: idx-{idx} stays at its define default (Entity.java:344 \
             / Avatar.java:34 / Mannequin.java:82-84) → NEVER pairs:\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

/// VANILLA: the NBT-driven re-pairing matrix. `readAdditionalSaveData`
/// (`Mannequin.java:153-162`) reads: `main_hand` (HumanoidArm.CODEC —
/// "left" → LEFT id 0, `HumanoidArm.java:13/:18`), `hidden_layers`
/// (LAYERS_CODEC `:42-50` — `["hat","jacket"]` removes bits 6|1 → 127 &
/// ~64 & ~2 = 61), `pose` (POSE_CODEC validate `:37-41` — "crouching" is
/// in VALID_POSES `:36` → setPose(CROUCHING=5) writes the synched
/// `Entity.DATA_POSE` idx 6, `Entity.java:469-471`), `immovable`
/// (getBooleanOr `:159` → idx-18 Bool(true)). The NEGATIVE twin: "roaring"
/// is a VALID `Pose` name but NOT in VALID_POSES → the codec validate FAILS
/// → `orElse(Pose.STANDING)` (`:158`) → idx-6 stays default → never pairs.
/// PATH: two mannequins 8 apart — A `{main_hand:"left",
///   hidden_layers:["hat","jacket"],immovable:true,pose:"crouching"}`,
///   B `{pose:"roaring"}` — at T; window 2 ticks.
/// EXPECT: A pairs idx-15 Int(0), idx-16 Byte(61), idx-6 Pose(5), idx-18
///   Bool(true), idx-9 Float(20.0) — every row DOUBLED at T (R-D6); B pairs
///   idx-9 + idx-16 Byte(127) (its hidden_layers fallback re-sets the
///   ctor's 127 — still non-default vs the define default 0, so it pairs;
///   doubled by R-D6) and its idx-6 is EMPTY window-wide (the invalid-pose
///   negative).
/// WHY: the matrix pins four indices in one scene plus the invalid-pose
///   orElse branch — the Q1 probe of 15/16/18/6 and the codec-validate law.
/// DETECTS: a wrong hand id, a wrong layer mask arithmetic, a pose that
///   pairs when invalid, a missing immovable pairing.
/// LIMITS: two-entity scene — every row is attributed by entity id; the
///   profile/description surfaces are covered by their own rows.
async fn sc_mann_nbt_repair(b: &Backend) {
    require_remn_surface(b, "NBT re-pairing");
    let c = rig(b, "MannNbt", [30.5, GROUND, 30.5]).await;
    let m = c.mark();
    let (t, id_a, _, _) = summon_wait_trim(
        b,
        &c,
        "mannequin",
        [30.5, GROUND, 30.5],
        "{main_hand:\"left\",hidden_layers:[\"hat\",\"jacket\"],immovable:true,pose:\"crouching\"}",
    )
    .await;
    let (_, id_b, _, _) = summon_wait_trim(
        b,
        &c,
        "mannequin",
        [38.5, GROUND, 38.5],
        "{pose:\"roaring\"}",
    )
    .await;
    steps(b, 2).await;
    b.quiet().await;
    let ev = c.events_since(m);
    // A: the four non-default scalars pair.
    assert_eq!(
        int_rows(&ev, id_a, AV_HAND),
        vec![(t, ARM_LEFT), (t, ARM_LEFT)],
        "vanilla: main_hand \"left\" pairs idx-15 as Int(0) (LEFT id — \
         HumanoidArm.java:13, Mannequin.java:157), doubled at T (R-D6):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        byte_rows(&ev, id_a, AV_CUSTOM),
        vec![(t, (ALL_LAYERS as i32 & !64 & !2) as i8); 2],
        "vanilla: hidden_layers [hat,jacket] removes bits 6|1 → 61 \
         (Mannequin.java:42-50 LAYERS_CODEC), doubled at T (R-D6):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        pose_rows(&ev, id_a, ENT_POSE),
        vec![(t, POSE_CROUCHING), (t, POSE_CROUCHING)],
        "vanilla: pose \"crouching\" is in VALID_POSES (Mannequin.java:36) \
         → setPose writes synched DATA_POSE idx 6 as Pose(5) \
         (Entity.java:469-471, Pose.java:13), doubled at T (R-D6):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        bool_rows(&ev, id_a, MN_IMMOVABLE),
        vec![(t, true), (t, true)],
        "vanilla: immovable:true pairs idx-18 as Bool(true) \
         (Mannequin.java:159), doubled at T (R-D6):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        float_rows(&ev, id_a, LE_HEALTH),
        vec![(t, 20.0), (t, 20.0)],
        "PRECONDITION: A's health init (same law as the bare row, R-D6):\n{}",
        fmt_events(&ev)
    );
    // B: the invalid pose NEVER pairs; the layer fallback re-sets 127
    // (same value → no second pair) so B's only row is the health init.
    assert!(
        pose_rows(&ev, id_b, ENT_POSE).is_empty(),
        "vanilla: \"roaring\" is a valid Pose name but NOT in VALID_POSES \
         → POSE_CODEC validate fails → orElse(STANDING) \
         (Mannequin.java:37-41/:158) → idx-6 stays default, never pairs:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        byte_rows(&ev, id_b, AV_CUSTOM),
        vec![(t, ALL_LAYERS), (t, ALL_LAYERS)],
        "vanilla: B's hidden_layers fallback re-sets the ctor ALL_LAYERS \
         (Mannequin.java:156 orElse ALL_LAYERS) — paired twice at T \
         (R-D6), same law:\n{}",
        fmt_events(&ev)
    );
    assert!(
        meta_rows(&ev, id_b, AV_HAND).is_empty() && meta_rows(&ev, id_b, MN_IMMOVABLE).is_empty(),
        "vanilla: B's hand/immovable stay default → never pair:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the description law. `readAdditionalSaveData` reads
/// `hide_description` FIRST (`Mannequin.java:160`) then `description`
/// (`:161`); `setDescription`/`setHideDescription` both funnel through
/// `updateDescription` (`:118-120`) → `entityData.set(DATA_DESCRIPTION,
/// hide ? Optional.empty() : Optional.of(description))`. A custom
/// `description:{text:"Manne"}` → idx-19 pairs `OptText(Some)`;
/// `hide_description:true` → idx-19 pairs `OptText(None)` (the default
/// `Optional.of(DEFAULT_DESCRIPTION)` `:84` becomes empty → dirty). For
/// the hide-only twin, the later `setDescription(DEFAULT)` (no `description`
/// key → `:161` orElse) re-runs updateDescription with hide=true →
/// Optional.empty() AGAIN (same value → no second pair).
/// PATH: two mannequins 8 apart — A `{description:{text:"Manne"}}`, B
///   `{hide_description:true}` — at T; window 2 ticks.
/// EXPECT: A pairs idx-19 `OptText(Some)` plain "Manne" (TWO rows — the
///   R-D6 double pairing); B pairs idx-19 `OptText(None)` (TWO rows);
///   both idx-9 = 20.0 doubled.
/// WHY: the OPTIONAL_COMPONENT serializer decode + the updateDescription
///   funnel + the read-order law in one scene.
/// DETECTS: a missing description pairing, a hide that fails to empty the
///   Optional, a double pair from the read order, a wrong component decode.
/// LIMITS: two-entity scene (id attribution); the component TEXT form is
///   the plain `{text:...}` shape — styled-component variants are out of
///   scope for this lane.
async fn sc_mann_description_law(b: &Backend) {
    require_remn_surface(b, "description law");
    let c = rig(b, "MannDesc", [30.5, GROUND, 30.5]).await;
    let m = c.mark();
    let (t, id_a, _, _) = summon_wait_trim(
        b,
        &c,
        "mannequin",
        [30.5, GROUND, 30.5],
        "{description:{text:\"Manne\"}}",
    )
    .await;
    let (_, id_b, _, _) = summon_wait_trim(
        b,
        &c,
        "mannequin",
        [38.5, GROUND, 38.5],
        "{hide_description:true}",
    )
    .await;
    steps(b, 2).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let rows_a = meta_rows(&ev, id_a, MN_DESC);
    assert_eq!(
        rows_a.len(),
        2,
        "vanilla: A pairs idx-19 TWICE at T (the updateDescription funnel — \
         Mannequin.java:108-120 — paired twice by R-D6), got {}:\n{}",
        rows_a.len(),
        fmt_events(&ev)
    );
    assert!(
        rows_a
            .iter()
            .all(|(_, v)| matches!(v, MetaValue::OptText(Some(t)) if t.plain() == "Manne")),
        "vanilla: both A rows are OptText(Some) plain \"Manne\" \
         (Mannequin.java:161 → :119), got {:?}:\n{}",
        rows_a,
        fmt_events(&ev)
    );
    let rows_b = meta_rows(&ev, id_b, MN_DESC);
    assert_eq!(
        rows_b.len(),
        2,
        "vanilla: B pairs idx-19 TWICE at T (R-D6) — the later \
         setDescription (no key → DEFAULT) re-runs updateDescription with \
         hide=true → Optional.empty() AGAIN (same value → not dirty, so \
         no THIRD row), got {}:\n{}",
        rows_b.len(),
        fmt_events(&ev)
    );
    assert!(
        rows_b
            .iter()
            .all(|(_, v)| matches!(v, MetaValue::OptText(None))),
        "vanilla: both B rows are OptText(None) — hide_description:true \
         empties the Optional (Mannequin.java:119/:160), got {:?}:\n{}",
        rows_b,
        fmt_events(&ev)
    );
    assert_eq!(
        float_rows(&ev, id_a, LE_HEALTH),
        vec![(t, 20.0), (t, 20.0)],
        "PRECONDITION: A's health init (R-D6):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the sword-kill no-drops/no-orbs law. The mannequin is NOT a Mob
/// (`Avatar extends LivingEntity` — `Avatar.java:13`), so
/// `getBaseExperienceReward` stays the LivingEntity 0 default
/// (`LivingEntity.java:617-619`) → ZERO orbs (the `Mob.xpReward` field
/// `Mob.java:129` does not exist here); `mannequin.json` is the entity
/// table with ZERO pools → ZERO item drops. Health ladder: diamond sword =
/// player base 1.0 (`Player.java:210`) + sword modifier 3.0+3.0 = 6.0
/// (`Items.java:1322` + `ToolMaterial.java:26/:51`) → 7.0 per landed hit;
/// 20.0 max health → 3 landed hits (16-tick cadence vs the 20-tick hurt
/// cooldown, `LivingEntity.java:1293-1296`). Sound law: hits 1-2 are
/// NON-lethal full-damage → `entity.generic.hurt` (LivingEntity default
/// `:1771-1773`, no mannequin override); hit 3 is lethal →
/// `entity.generic.death` ONLY (`:1330-1336` — the isDeadOrDying branch
/// excludes the hurt sound; `:1775-1777`). Pitch band (0.8, 1.2) —
/// `(r-r)*0.2+1.0`, no voice-pitch factor for the mannequin.
/// Precondition discipline: difficulty normal + `natural_health_regeneration
/// false` (the health-delta scenes); the sword is given BEFORE the mark
/// (give-item noise exclusion); adjacent geometry (the cube-XP precedent).
/// PATH: op player + clear + give diamond_sword + place at [9.0,64,8.5];
///   mannequin at [10.5,64,8.5] (distance 1.5); `sword_kill_until_gone`;
///   window = kill + 10 ticks.
/// EXPECT: `removed_at` present (the positive control); exactly 3
///   DamageEvents (player_attack, cause = direct = player); idx-9 == the
///   EXACT ladder [20.0, 20.0, 13.0, 6.0, 0.0] (R-D6 double init + three
///   7.0-damage hits + the 0.0 death clamp); ZERO orbs; ZERO items;
///   exactly 2 `entity.generic.hurt` + exactly 1 `entity.generic.death`
///   (pitch inside (0.8, 1.2)).
/// WHY: the kill laws are deterministic zeros (no RNG in the zero paths);
///   the hurt/death split is the :1330-1342 branch law; the 3-hit ladder
///   pins the 7.0 damage and the cooldown cadence together.
/// DETECTS: a nonzero xp path, a loot-table regression, a missing death
///   sound, a hurt sound on the lethal hit, a wrong damage per hit, a
///   wrong index.
/// LIMITS: the orb channel's positivity is NOT re-proven here (the cube XP
///   scene carries it); sounds attributed by NAME (generic — the scene has
///   no other sound emitters); knockback drift is the cube-XP precedent
///   (4-hit slime, same geometry).
async fn sc_mann_sword_kill(b: &Backend) {
    require_remn_surface(b, "sword-kill");
    let c = rig(b, "MannKillOp", [9.0, GROUND, 8.5]).await;
    let Backend::Stock(s) = b else {
        unreachable!("the mask panics on SmolMC")
    };
    set_difficulty(b, &c, "normal", 2).await;
    gamerule(b, &c, "natural_health_regeneration", "false").await;
    s.clear("MannKillOp").await;
    // The give noise lands BEFORE the mark (give-item noise exclusion).
    s.give("MannKillOp", "diamond_sword", 1).await;
    place(b, &c, "MannKillOp", [9.0, GROUND, 8.5]).await;
    steps(b, 2).await; // the admin replies must not race into the window
    let me = c.entity();
    let patk = damage_type_id(&c, "minecraft:player_attack");
    let orb_kind = vanilla::entity_type("experience_orb");
    let item_kind = vanilla::entity_type("item");
    let m = c.mark();
    let (_, id, _, _) = summon_wait_trim(b, &c, "mannequin", [10.5, GROUND, 8.5], "").await;
    assert!(
        sword_kill_until_gone(b, &c, id).await,
        "PRECONDITION: the 20.0-max mannequin #{id} must die to the \
         diamond sword (7.0 per landed hit — 3 hits)"
    );
    steps(b, 10).await;
    b.quiet().await;
    let ev = c.events_since(m);
    assert!(
        removed_at(&ev, id).is_some(),
        "vanilla: the killed mannequin is removed (the positive control \
         for the zero laws below):\n{}",
        fmt_events(&ev)
    );
    let dmg = damage_rows(&ev, id);
    assert_eq!(
        dmg.len(),
        3,
        "vanilla: 3 landed hits kill the 20.0-max mannequin at 7.0 per hit \
         (Player.java:210 base 1.0 + ToolMaterial.java:26/:51 modifier \
         6.0; the 16-tick cadence vs the 20-tick hurt cooldown — \
         LivingEntity.java:1293-1296), got {}:\n{}",
        dmg.len(),
        fmt_events(&ev)
    );
    assert!(
        dmg.iter()
            .all(|(_, st, cause, direct)| *st == patk && *cause == me && *direct == me),
        "vanilla: every hit is attributed to the player:\n{}",
        fmt_events(&ev)
    );
    let hp = float_rows(&ev, id, LE_HEALTH);
    let ladder: Vec<f32> = hp.iter().map(|(_, v)| *v).collect();
    assert_eq!(
        ladder,
        vec![20.0, 20.0, 13.0, 6.0, 0.0],
        "vanilla: the EXACT health ladder — R-D6 double init (20.0, 20.0) \
         then three 7.0-damage hits (Player.java:210 base 1.0 + \
         ToolMaterial.java:26/:51 modifier 6.0) with the 16-tick cadence \
         vs the 20-tick hurt cooldown (LivingEntity.java:1293-1296); the \
         death row clamps to 0.0 (setHealth Mth.clamp, \
         LivingEntity.java:1241-1243 — never negative), got {ladder:?}:\n{}",
        fmt_events(&ev)
    );
    let orbs = added(&ev, orb_kind);
    assert!(
        orbs.is_empty(),
        "vanilla: the mannequin is NOT a Mob (Avatar.java:13) → \
         getBaseExperienceReward stays the LivingEntity 0 default \
         (LivingEntity.java:617-619) → ZERO orbs, got {}:\n{}",
        orbs.len(),
        fmt_events(&ev)
    );
    let items = added(&ev, item_kind);
    assert!(
        items.is_empty(),
        "vanilla: mannequin.json is the entity table with ZERO pools → \
         ZERO item drops, got {}:\n{}",
        items.len(),
        fmt_events(&ev)
    );
    let ds = sound_full(&ev, "entity.generic.death");
    assert_eq!(
        ds.len(),
        1,
        "vanilla: the lethal hit plays entity.generic.death EXACTLY ONCE \
         (LivingEntity.java:1330-1336 isDeadOrDying branch; :1775-1777 \
         default — no mannequin override), got {ds:?}:\n{}",
        fmt_events(&ev)
    );
    assert!(
        ds.iter().all(|(_, _, pitch, _)| (0.8..1.2).contains(pitch)),
        "vanilla: the death pitch = (r-r)*0.2+1.0 over (0.8, 1.2) \
         (LivingEntity.java:2204 — no voice-pitch factor), got {ds:?}:\n{}",
        fmt_events(&ev)
    );
    let hs = sound_full(&ev, "entity.generic.hurt");
    assert_eq!(
        hs.len(),
        2,
        "vanilla: the two NON-lethal hits play entity.generic.hurt \
         (LivingEntity.java:1340-1341 tookFullDamage branch; :1771-1773), \
         the lethal hit EXCLUDES it, got {hs:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    decor_mann_bare_pairing / stock_decor_mann_bare_pairing => sc_mann_bare_pairing();
    decor_mann_nbt_repair / stock_decor_mann_nbt_repair => sc_mann_nbt_repair();
    decor_mann_description_law / stock_decor_mann_description_law => sc_mann_description_law();
    decor_mann_sword_kill / stock_decor_mann_sword_kill => sc_mann_sword_kill();
}
