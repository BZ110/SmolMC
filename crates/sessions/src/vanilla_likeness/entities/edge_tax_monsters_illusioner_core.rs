//! `edge_tax_monsters_illusioner_core` — the ILLUSIONER slice scenarios
//! (`entities::edge_tax_monsters_illusioner_*`).
//!
//! IL1 mirror (DISAPPEAR byte 4 → idx-0 bit-5 flip, INVISIBILITY 1200
//! self-effect, recast blocked while active), IL2a/IL2b blindness
//! (HARD-only gate + UpdateMobEffect duration 400 on the player +
//! lastTargetId recast block; negative on normal), IL3 bow (precondition
//! mainhand BOW + first arrow + SKELETON_SHOOT pitch band — minimal per
//! map R13).
//! Status: AWAITING VALIDATION (every case; the illusioner is absent from
//! SmolMC's MobKind roster — uniform D1 `MISSING FUNCTIONALITY` mask at
//! the summon precondition; the stock witnesses carry the contract).
//!
//! All expectations come from `unz/net/minecraft/world/entity/monster/
//! illager/Illusioner.java` (goals :67-75, attributes/finalizeSpawn :85-92,
//! mirror :202-238, blindness :240-289, performRangedAttack :179-195),
//! `SpellcasterIllager.java`, `LivingEntity.java` (onEffectAdded
//! :1120-1127, updateInvisibilityStatus :925-933), `ServerPlayer.java`
//! (:1851-1860), `Entity.java` (setInvisible :3059-3061 → shared flag 5),
//! `Monster.getProjectile :135-144` and the support header's derivations.

use super::edge_spawn_support::{equipment, summon};
use super::edge_tax_illagers_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla;

const OP: &str = "TaxIl";

dual!(
    sc_illusioner_mirror_disappear_flag_flip_recast_blocked /
    stock_illusioner_mirror_disappear_flag_flip_recast_blocked =>
        illusioner_mirror_disappear_flag_flip_recast_blocked();
    sc_illusioner_blindness_hard_only_effect_400_last_target_block /
    stock_illusioner_blindness_hard_only_effect_400_last_target_block =>
        illusioner_blindness_hard_only_effect_400_last_target_block();
    sc_illusioner_blindness_negative_normal_difficulty /
    stock_illusioner_blindness_negative_normal_difficulty =>
        illusioner_blindness_negative_normal_difficulty();
    sc_illusioner_bow_precondition_first_arrow_pitch_band /
    stock_illusioner_bow_precondition_first_arrow_pitch_band =>
        illusioner_bow_precondition_first_arrow_pitch_band();
);

// ---------------------------------------------------------------------------
// IL1 — mirror: byte 4 (DISAPPEAR) at T_s, PREPARE_MIRROR, the idx-0
// bit-5 (0x20) shared-flag flip at the cast tick T_s+18 (the SELF
// invisibility effect is NOT packet-observable — onEffectAdded sends
// UpdateMobEffect only to player passengers — the wire-visible
// consequence is the flag), byte → 0 at T_s+20, and the recast block
// (interval 340 > window AND the 1200-tick effect blocks canUse).
// ---------------------------------------------------------------------------

/// VANILLA: `IllusionerMirrorSpellGoal` (prio 4 — Illusioner.java:72):
/// canUse = super.canUse && `!hasEffect(INVISIBILITY)` (:211); CT 20
/// (:215-217), interval 340 (:220-222); `performSpellCasting :226` =
/// `addEffect(new MobEffectInstance(INVISIBILITY, 1200))` on SELF;
/// prepare ILLUSIONER_PREPARE_MIRROR (:231); spell DISAPPEAR = byte 4.
/// Observability: the self effect has NO UpdateMobEffect packet
/// (LivingEntity.onEffectAdded :1120-1127 sends to player PASSENGERS
/// only — the oracle gap); the same-tick `effectsDirty` →
/// updateDataBeforeSync (ServerEntity.sendChanges :101/:332) →
/// updateInvisibilityStatus (:925-933) → setInvisible(true) → Entity
/// .setInvisible :3059-3061 = shared flag bit 5 of wire idx 0 (0x20) —
/// synced the SAME tick. Warmup 20→adjusted 10 → cast at T_s+18
/// (CAST_WARMUP10 = 2·(10−1), parity-gated law — round-14 audit). Byte → 0 at
/// T_s+20 (CT — header derivation). Recast: interval 340 AND the effect
/// (1200 ticks) both block canUse → exactly one cast in any ≤ 260 window.
/// PATH: `/difficulty normal` (pins the blindness gate OFF so byte 4 is
/// the ONLY spell byte) + survival op 2.0 east (within the 18 follow
/// range, LOS — Illusioner has NO player-avoid goal, only Creaking :71)
/// + illusioner at ILLAGER_CELL; window 260 from the mark. EXPECT:
/// PREPARE_MIRROR at T_s; byte 4 at T_s (exactly one 4 row); first
/// idx-0 row = (T_s+18, 0x20); every later idx-0 row keeps bit 5 (no
/// clear — 1200 ≫ window); byte 0 at T_s+20; no second byte-4. WHY: the
/// flag flip is the ONLY wire trace of the mirror cast (the self effect
/// is unobservable); the single-cast row set pins the double block.
/// DETECTS: a mirror without the flag flip, a wrong cast tick (warmup
/// unhalved = +20), a byte that skips 4 or never clears, a recast inside
/// the window. LIMITS: the 1200-tick expiry (flag clear) is out of
/// budget (LIMITS — application row asserted, expiry not); the bow goal
/// co-starts harmlessly (arrow noise, no byte).
async fn illusioner_mirror_disappear_flag_flip_recast_blocked(b: &Backend) {
    require_illager_surface(b, "IL1 mirror");
    b.freeze().await;
    let a = op_player(b, OP, OP_MIRROR).await;
    cmd(b, &a, "difficulty normal", "commands.difficulty.success").await;
    let ilk = summon(
        b,
        &a,
        "illusioner",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Il\"}",
    )
    .await;
    let m0 = a.mark();
    let ev = await_event(b, &a, m0, 130, "the mirror cast (byte 4)", |ev| {
        first_spell_true(ev, ilk.id).is_some()
    })
    .await;
    let (t_s, spell) = first_spell_true(&ev, ilk.id).expect("byte 4");
    assert_eq!(
        spell, SPELL_DISAPPEAR,
        "vanilla: the only eligible spell on normal difficulty (with a \
         target) is MIRROR/DISAPPEAR (4 — Illusioner.java:202-238): {spell}"
    );
    let pm = sounds_named(&ev, "entity.illusioner.prepare_mirror");
    assert_eq!(
        pm.len(),
        1,
        "vanilla: PREPARE_MIRROR at the spell start \
         (Illusioner.java:231): {pm:?}"
    );
    assert_eq!(pm[0].0, t_s, "vanilla: PREPARE_MIRROR at the byte-4 tick");
    // The casting sound at T_s+18 — parity-gated — tracking-independent; if THIS lands
    // but the flag row does not, the gap is the data sync, not the cast.
    let ev_cs = await_event(
        b,
        &a,
        m0,
        130 + CAST_WARMUP10 + 5,
        "the mirror casting sound",
        |ev| !sounds_named(ev, "entity.illusioner.cast_spell").is_empty(),
    )
    .await;
    assert!(
        !sounds_named(&ev_cs, "entity.illusioner.cast_spell").is_empty(),
        "vanilla: ILLUSIONER_CAST_SPELL at the cast tick T_s+{CAST_WARMUP10} \
         (SpellcasterIllager.java:169):\n{}",
        fmt_events(&ev_cs)
    );
    // The flag flip at the cast tick (T_s+18 — parity-gated).
    let ev2 = await_event(
        b,
        &a,
        m0,
        130 + CAST_WARMUP10 + 5,
        "the idx-0 bit-5 flip",
        |ev| {
            shared_flag_rows(ev, ilk.id)
                .iter()
                .any(|(_, v)| *v & FLAG_INVISIBLE != 0)
        },
    )
    .await;
    let flags = shared_flag_rows(&ev2, ilk.id);
    let flip = flags
        .iter()
        .find(|(_, v)| *v & FLAG_INVISIBLE != 0)
        .expect("the 0x20 row");
    assert_eq!(
        flip.0,
        t_s + CAST_WARMUP10,
        "vanilla: the invisibility flag flips at EXACTLY the cast tick \
         T_s+{CAST_WARMUP10} (effectsDirty → updateDataBeforeSync → \
         setInvisible — LivingEntity.java:863-866,925-933 + \
         Entity.java:3059-3061): rows {flags:?}\n{}",
        fmt_events(&ev2)
    );
    // Byte → 0 at T_s+20 (CT_MIRROR).
    let ev3 = await_event(
        b,
        &a,
        m0,
        130 + CT_MIRROR + 5,
        "the byte-0 row at T_s+20",
        |ev| {
            spell_byte_rows(ev, ilk.id)
                .iter()
                .any(|(t, v)| *v == SPELL_NONE && *t >= t_s + CT_MIRROR)
        },
    )
    .await;
    let zero = spell_byte_rows(&ev3, ilk.id)
        .into_iter()
        .find(|(t, v)| *v == SPELL_NONE && *t >= t_s + CT_MIRROR)
        .expect("the 0 row");
    assert_eq!(
        zero.0,
        t_s + CT_MIRROR,
        "vanilla: byte → 0 at EXACTLY T_s+{CT_MIRROR} (CT_MIRROR — \
         header derivation): rows {:?}",
        spell_byte_rows(&ev3, ilk.id)
    );
    // The recast block: no second byte-4 and no flag clear in the window
    // (interval 340 > 260 AND the 1200-tick effect blocks canUse —
    // Illusioner.java:211,220-222).
    let all = a.events_since(m0);
    let fours: Vec<_> = spell_byte_rows(&all, ilk.id)
        .into_iter()
        .filter(|(_, v)| *v == SPELL_DISAPPEAR)
        .collect();
    assert_eq!(
        fours.len(),
        1,
        "vanilla: EXACTLY one mirror cast in the window (interval 340 + \
         the 1200-tick effect both block recast — Illusioner.java:211, \
         :220-222): {fours:?}"
    );
    assert!(
        shared_flag_rows(&all, ilk.id)
            .iter()
            .all(|(_, v)| *v & FLAG_INVISIBLE != 0),
        "vanilla: the invisibility flag never clears inside the window \
         (1200-tick effect — Illusioner.java:226): {flags:?}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// IL2a — blindness POSITIVE (HARD), SERIALIZED model (D3): the mirror
// goal (prio 4) starts FIRST — its CT-20 counter blocks blindness via
// isCastingSpell — so byte 4 @ T_s (mirror cast + idx-0 bit-5 flip @
// T_s+18),, byte 5 @ EXACTLY T_s+20 (same-tick overwrite, NO 0 row),
// UpdateMobEffect (blindness, 400) on the PLAYER op @ T_s+38, byte → 0 @
// T_s+40, and the lastTargetId recast block (no second effect/byte-5).
// ---------------------------------------------------------------------------

/// VANILLA: `IllusionerBlindnessSpellGoal` (prio 5 — Illusioner.java:73):
/// canUse = super.canUse && target != null && `target.getId() !=
/// lastTargetId` && `getCurrentDifficultyAt(pos).isHarderThan(NORMAL
/// .ordinal())` ⇒ HARD only (:251); start records lastTargetId (:257-263);
/// CT 20 (:266-268), interval 180 (:271-273); `performSpellCasting :276-279`
/// = `getTarget().addEffect(new MobEffectInstance(BLINDNESS, 400),
/// illusioner)`; prepare ILLUSIONER_PREPARE_BLINDNESS (:281-283); spell
/// BLINDNESS = byte 5. The target is the PLAYER op → the effect packet IS
/// observable: ServerPlayer.onEffectAdded :1851-1860 sends
/// `ClientboundUpdateMobEffectPacket` to the player ITSELF (harness
/// `Cb::UpdateMobEffect { effect, amplifier, duration, flags }`).
/// SERIALIZATION (D3 — round-2 correction): mirror (prio 4) starts at T_s
/// and its CT-20 counter blocks blindness via `isCastingSpell()`
/// (SpellcasterIllager.java:58-59, :139) — the co-fire model was wrong.
/// Sequence: byte 4 @ T_s (PREPARE_MIRROR; NO PREPARE_BLINDNESS); mirror
/// cast @ T_s+18 (CAST sound + idx-0 bit-5 flip — the self effect has NO
/// packet, LivingEntity.java:1120-1127); byte 5 @ EXACTLY T_s+20 (counter
/// 0 → mirror stops → blindness starts the SAME tick, byte overwrite
/// pre-sync — NO 0 row) + PREPARE_BLINDNESS @ T_s+20; blindness cast @
/// T_s+38 → the effect row on the op; byte 0 @ T_s+40 (blindness CT);
/// no recast (lastTargetId == op id forever + mirror INVISIBILITY 1200 ≫
/// window). PATH: `/difficulty hard` (`commands.difficulty.success`) +
/// survival op 10.0 east (OP_BLINDNESS — within 16+bonus, LOS) +
/// illusioner. EXPECT: first byte = 4; byte 5 at T_s+20 with NO 0 row
/// before it; exactly ONE UpdateMobEffect row on the op (effect =
/// vanilla::mob_effect("blindness"), duration 400, amplifier 0) at
/// T_s+38; byte 0 at T_s+40; no second effect/byte-5 in the window. WHY:
/// the HARD gate + lastTargetId + duration 400 + the serialization byte
/// order are the branch discriminators; the player-target packet path is
/// the only effect oracle. DETECTS: a co-firing implementation (byte 5 @
/// T_s), blindness on non-hard, a wrong duration, a recast at the same
/// target, a byte-5 that skips. LIMITS: the blindness effect's own
/// 400-tick expiry is out of budget (LIMITS); the op takes ≤ 1 bow shot
/// (the bow goal co-starts, prio 6).
async fn illusioner_blindness_hard_only_effect_400_last_target_block(b: &Backend) {
    require_illager_surface(b, "IL2a blindness hard");
    b.freeze().await;
    let a = op_player(b, OP, OP_BLINDNESS).await;
    cmd(b, &a, "difficulty hard", "commands.difficulty.success").await;
    let op_id = a.st().entity;
    let ilk = summon(
        b,
        &a,
        "illusioner",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Il\"}",
    )
    .await;
    let m0 = a.mark();
    // The FIRST byte under HARD is MIRROR (4): mirror (prio 4) starts at
    // T_s and its CT-20 counter blocks blindness (prio 5) via
    // isCastingSpell — D3 serialization.
    let ev = await_event(b, &a, m0, 130, "the first spell cast", |ev| {
        first_spell_true(ev, ilk.id).is_some()
    })
    .await;
    let (t_s, spell) = first_spell_true(&ev, ilk.id).expect("byte row");
    assert_eq!(
        spell, SPELL_DISAPPEAR,
        "vanilla: under HARD the mirror goal (prio 4 — Illusioner.java:72) \
         starts FIRST; its CT-20 counter blocks blindness (prio 5) via \
         isCastingSpell (SpellcasterIllager.java:58-59, :139): {spell}"
    );
    let pm = sounds_named(&ev, "entity.illusioner.prepare_mirror");
    assert_eq!(
        pm.len(),
        1,
        "vanilla: PREPARE_MIRROR at the mirror start (Illusioner.java:230-232): \
         {pm:?}"
    );
    let pb = sounds_named(&ev, "entity.illusioner.prepare_blindness");
    assert!(
        pb.is_empty(),
        "vanilla: NO PREPARE_BLINDNESS while the mirror cast runs \
         (isCastingSpell blocks the blindness goal — SpellcasterIllager.java:139): \
         {pb:?}"
    );
    // The mirror CAST at T_s+18: the self effect has NO packet (oracle
    // gap); the wire traces are the CAST sound + the idx-0 bit-5 flip.
    let ev_cs = await_event(
        b,
        &a,
        m0,
        130 + CAST_WARMUP10 + 5,
        "the mirror casting sound",
        |ev| !sounds_named(ev, "entity.illusioner.cast_spell").is_empty(),
    )
    .await;
    assert!(
        !sounds_named(&ev_cs, "entity.illusioner.cast_spell").is_empty(),
        "vanilla: ILLUSIONER_CAST_SPELL at the mirror cast tick \
         T_s+{CAST_WARMUP10} (SpellcasterIllager.java:169):\n{}",
        fmt_events(&ev_cs)
    );
    let flags = shared_flag_rows(&ev_cs, ilk.id);
    // The GAME-TICK law is exact (the mirror cast flips the flag at
    // T_s+{CAST_WARMUP10}); BOTH sides are EntityData proxies with the
    // documented ±1 sync lag (round-13: t_s itself lagged 1 — the flag
    // row at t_s+17 is the true cast tick + warmup; ceiling: the D13d
    // bulk-batch bound observed in EV7 — round-11b saw +1..+3).
    assert!(
        flags.iter().any(|(t, v)| *t >= t_s + CAST_WARMUP10 - 1
            && *t <= t_s + CAST_WARMUP10 + 49
            && *v & FLAG_INVISIBLE != 0),
        "vanilla: the mirror cast flips idx-0 bit 5 at T_s+{CAST_WARMUP10} \
         ± the documented sync lag (Illusioner.java:226 + LivingEntity.java:916-933 \
         + Entity.java:3059-3061; floor = post-tick sync, ceiling = D13d bulk \
         bound): {flags:?}"
    );
    // The blindness start at EXACTLY T_s+20 (mirror CT): the counter hits
    // 0, the mirror goal stops, blindness starts the SAME tick — byte 5
    // overwrites the NONE cleanup pre-sync (no 0 row between).
    let ev2 = await_event(
        b,
        &a,
        m0,
        130 + CT_MIRROR + 5,
        "the blindness cast (byte 5)",
        |ev| {
            spell_byte_rows(ev, ilk.id)
                .iter()
                .any(|(t, v)| *v == SPELL_BLINDNESS && *t >= t_s + CT_MIRROR)
        },
    )
    .await;
    let rows = spell_byte_rows(&ev2, ilk.id);
    let b5 = rows
        .iter()
        .find(|(t, v)| *v == SPELL_BLINDNESS && *t >= t_s + CT_MIRROR)
        .expect("the byte-5 row");
    assert_eq!(
        b5.0,
        t_s + CT_MIRROR,
        "vanilla: byte 5 at EXACTLY T_s+{CT_MIRROR} — the mirror counter \
         hits 0 at T_s+{CT_MIRROR} (customServerAiStep), the mirror goal \
         stops and blindness starts the SAME tick (byte overwrite \
         pre-sync): rows {rows:?}"
    );
    let zeros = rows
        .iter()
        .filter(|(t, v)| *v == SPELL_NONE && *t >= t_s)
        .count();
    assert_eq!(
        zeros, 0,
        "vanilla: NO byte-0 row between the casts (the mirror NONE cleanup \
         at T_s+{CT_MIRROR} is overwritten by the blindness start): \
         rows {rows:?}"
    );
    let pb2 = sounds_named(&ev2, "entity.illusioner.prepare_blindness");
    assert_eq!(
        pb2.len(),
        1,
        "vanilla: PREPARE_BLINDNESS at the blindness start tick \
         (Illusioner.java:281-283): {pb2:?}"
    );
    assert_eq!(
        pb2[0].0, b5.0,
        "vanilla: PREPARE_BLINDNESS at the byte-5 tick"
    );
    // The blindness effect on the OP at the blindness cast tick T_s+38
    // (the player-target packet path — ServerPlayer.onEffectAdded sends
    // UpdateMobEffect to the player ITSELF).
    let ev3 = await_event(
        b,
        &a,
        m0,
        130 + CT_MIRROR + CAST_WARMUP10 + 5,
        "the blindness UpdateMobEffect on the op",
        |ev| {
            effect_rows(ev, op_id)
                .iter()
                .any(|(_, e, _, d, _)| *e == vanilla::mob_effect("blindness") && *d == 400)
        },
    )
    .await;
    let eff = effect_rows(&ev3, op_id);
    let row = eff
        .iter()
        .find(|(_, e, _, d, _)| *e == vanilla::mob_effect("blindness") && *d == 400)
        .expect("the blindness row");
    assert_eq!(
        row.0,
        t_s + CT_MIRROR + CAST_WARMUP10,
        "vanilla: the effect lands at EXACTLY the blindness cast tick \
         T_s+{CT_MIRROR}+{CAST_WARMUP10} (Illusioner.java:276-279 → \
         ServerPlayer.onEffectAdded :1851-1860): rows {eff:?}\n{}",
        fmt_events(&ev3)
    );
    assert_eq!(
        row.2, 0,
        "vanilla: amplifier 0 (MobEffectInstance default — Illusioner.java:277)"
    );
    // Byte → 0 at T_s+40 (the blindness CT from its own start).
    let ev4 = await_event(
        b,
        &a,
        m0,
        130 + 2 * CT_MIRROR + 5,
        "the byte-0 row at T_s+40",
        |ev| {
            spell_byte_rows(ev, ilk.id)
                .iter()
                .any(|(t, v)| *v == SPELL_NONE && *t >= t_s + 2 * CT_MIRROR)
        },
    )
    .await;
    let zero = spell_byte_rows(&ev4, ilk.id)
        .into_iter()
        .find(|(t, v)| *v == SPELL_NONE && *t >= t_s + 2 * CT_MIRROR)
        .expect("the 0 row");
    assert_eq!(
        zero.0,
        t_s + 2 * CT_MIRROR,
        "vanilla: byte → 0 at T_s+2*{CT_MIRROR} (the blindness CT — \
         SpellcasterIllager.java:74-75)"
    );

    let all = a.events_since(m0);
    let eff_all = effect_rows(&all, op_id);
    let blinds: Vec<_> = eff_all
        .iter()
        .filter(|(_, e, _, d, _)| *e == vanilla::mob_effect("blindness") && *d == 400)
        .collect();
    assert_eq!(
        blinds.len(),
        1,
        "vanilla: EXACTLY one blindness effect in the window (lastTargetId \
         blocks any recast at the same target — Illusioner.java:251,260): \
         {eff_all:?}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// IL2b — blindness NEGATIVE (normal difficulty): the mirror cast is the
// positive trigger (byte 4 + flag flip — the spell machinery runs); the
// blindness byte 5, the PREPARE_BLINDNESS sound and the UpdateMobEffect
// NEVER appear (the HARD gate :251 refuses).
// ---------------------------------------------------------------------------

/// VANILLA: the blindness `canUse :251` requires
/// `getCurrentDifficultyAt(pos).isHarderThan(NORMAL.ordinal())` — on
/// NORMAL the goal NEVER starts, for any target. The mirror (prio 4, no
/// difficulty gate) fires → byte 4 + PREPARE_MIRROR + the flag flip prove
/// the spell machinery and the acquisition ran. PATH: `/difficulty normal`
/// + survival op 10.0 east + illusioner; window 150. EXPECT: byte 4 at
/// T_s (exactly one 4 row, no 5 row ever); PREPARE_MIRROR at T_s; the
/// flag flip at T_s+18; ZERO UpdateMobEffect blindness rows on the op;
/// zero PREPARE_BLINDNESS. WHY: the negative's silence plus the mirror
/// trigger isolates the difficulty branch (everything else identical to
/// IL2a). DETECTS: blindness on normal, a missing mirror trigger (which
/// would make the negative vacuous). LIMITS: the bow goal co-starts
/// (arrow noise); the op takes ≤ 1 shot.
async fn illusioner_blindness_negative_normal_difficulty(b: &Backend) {
    require_illager_surface(b, "IL2b blindness negative");
    b.freeze().await;
    let a = op_player(b, OP, OP_BLINDNESS).await;
    cmd(b, &a, "difficulty normal", "commands.difficulty.success").await;
    let op_id = a.st().entity;
    let ilk = summon(
        b,
        &a,
        "illusioner",
        ILLAGER_CELL,
        "{PersistenceRequired:1b,CustomName:\"Il\"}",
    )
    .await;
    let m0 = a.mark();
    // Positive trigger: the mirror cast (byte 4).
    let ev = await_event(b, &a, m0, 130, "the mirror cast (trigger)", |ev| {
        first_spell_true(ev, ilk.id).map(|(_, v)| v) == Some(SPELL_DISAPPEAR)
    })
    .await;
    let (t_s, _) = first_spell_true(&ev, ilk.id).expect("byte 4");
    let pm = sounds_named(&ev, "entity.illusioner.prepare_mirror");
    assert_eq!(
        pm.len(),
        1,
        "vanilla: PREPARE_MIRROR at T_s (trigger): {pm:?}"
    );
    assert_eq!(pm[0].0, t_s, "vanilla: PREPARE_MIRROR at the byte-4 tick");
    // The mirror casting sound at T_s+18 (the trigger's cast — sound is
    // tracking-independent; a missing cast here indicts the goal, a
    // present one with no flag row indicts the data sync).
    let ev_cs = await_event(
        b,
        &a,
        m0,
        130 + CAST_WARMUP10 + 5,
        "the mirror casting sound",
        |ev| !sounds_named(ev, "entity.illusioner.cast_spell").is_empty(),
    )
    .await;
    assert!(
        !sounds_named(&ev_cs, "entity.illusioner.cast_spell").is_empty(),
        "vanilla: ILLUSIONER_CAST_SPELL at the cast tick T_s+{CAST_WARMUP10} \
         (SpellcasterIllager.java:169):\n{}",
        fmt_events(&ev_cs)
    );
    // The flag flip (mirror co-fire trace).
    let ev2 = await_event(
        b,
        &a,
        m0,
        130 + CAST_WARMUP10 + 5,
        "the idx-0 flip (trigger)",
        |ev| {
            shared_flag_rows(ev, ilk.id)
                .iter()
                .any(|(_, v)| *v & FLAG_INVISIBLE != 0)
        },
    )
    .await;
    assert!(
        shared_flag_rows(&ev2, ilk.id)
            .iter()
            .any(|(_, v)| *v & FLAG_INVISIBLE != 0),
        "vanilla: the mirror flip landed"
    );
    // The negatives, across the whole window: no byte 5, no
    // PREPARE_BLINDNESS, no UpdateMobEffect on the op.
    let all = a.events_since(m0);
    let vals: Vec<i8> = spell_byte_rows(&all, ilk.id)
        .iter()
        .map(|(_, v)| *v)
        .collect();
    assert!(
        !vals.contains(&SPELL_BLINDNESS),
        "vanilla: NORMAL difficulty → the blindness goal NEVER starts \
         (isHarderThan(NORMAL.ordinal()) — Illusioner.java:251): {vals:?}"
    );
    assert!(
        sounds_named(&all, "entity.illusioner.prepare_blindness").is_empty(),
        "vanilla: no PREPARE_BLINDNESS on normal (Illusioner.java:282)"
    );
    assert!(
        effect_rows(&all, op_id).is_empty(),
        "vanilla: no effect packet on the op (the blindness never \
         applied — ServerPlayer.onEffectAdded :1851-1860): {:?}",
        effect_rows(&all, op_id)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// IL3 — bow (map R13 minimal): the MAINHAND BOW precondition (finalizeSpawn
/// Illusioner.java:90-91), the first arrow AddEntity + the SKELETON_SHOOT
/// sound pitch band (0.8333…, 1.25] (:194 — 1/(rand·0.4+0.8)); no cadence
/// assertion (R13 minimal per the map).
// ---------------------------------------------------------------------------

/// VANILLA: `finalizeSpawn :89-92` sets the MAINHAND BOW (precondition —
/// the spawn-equipment CONTRACT is deduped edge_spawn_summon.rs:245-294;
/// used here only as the scene precondition). `RangedBowAttackGoal(this,
/// 0.5, 20, 15.0F)` (prio 6 — :74): fires when the target is within 15
/// and visible → `performRangedAttack :179-195`: `getProjectile`
/// (Monster.java:135-144 — the ARROW when nothing is held... the BOW is
/// held, so the arrow comes from the bow) + `spawnProjectileUsingShoot`
/// (1.6F spread) + `playSound(SKELETON_SHOOT, 1.0F, 1/(rand·0.4+0.8))`
/// → pitch ∈ (1/1.2, 1/0.8] = (0.8333…, 1.25]. PATH: `/difficulty normal`
/// (blindness off — the mirror fires, harmless) + survival op 8.0 east
/// (OP_BOW — within 15 and 18) + illusioner; window 120 (acquisition ~5 +
/// bow charge 20 → the first shot ~T+30-45). EXPECT: the spawn Equipment
/// row carries (slot 0, "bow"); ≥ 1 arrow AddEntity; ≥ 1 SKELETON_SHOOT
/// sound with pitch in the band, vol 1.0. WHY: the pitch band is the
/// illusioner-specific shot trace (the band excludes the unhalved-
/// pitch-style 1.0); the arrow proves performRangedAttack ran. DETECTS:
/// a bowless illusioner, an off-band pitch, a missing arrow. LIMITS: no
/// shot cadence / damage assertion (R13 minimal per map); the mirror
/// co-starts (byte 4 + flag noise); the op may take ≤ 1 shot.
async fn illusioner_bow_precondition_first_arrow_pitch_band(b: &Backend) {
    require_illager_surface(b, "IL3 bow");
    b.freeze().await;
    let a = op_player(b, OP, OP_BOW).await;
    cmd(b, &a, "difficulty normal", "commands.difficulty.success").await;
    let m_eq = a.mark();
    // The mark BEFORE the summon: the Equipment row can land inside the
    // summon capture window OR after it — one window covers both
    // (round-5b: the capture carried AddEntity but no equipment row;
    // the post-summon-only await then missed the row entirely).
    let ilk = summon(b, &a, "illusioner", ILLAGER_CELL, "").await;
    // The summon MUST carry NO NBT: SummonCommand.register runs
    // finalizeSpawn only when the nbt argument is absent (the
    // edge_spawn_summon.rs:245-260 contract — with NBT,
    // populateDefaultEquipmentSlots/finalizeSpawn never run and the bow
    // is NEVER granted — round-8b: the `{PersistenceRequired,CustomName}`
    // summon synced NO equipment row within 200 ticks).
    // The precondition: the spawn stream carries the MAINHAND BOW.
    // Diagnostic: the AddEntity for the illusioner MUST be in the captured
    // stream — if it is and the equipment list is still empty, the server
    // genuinely did not sync the spawn equipment (oracle gap, not a
    // capture failure).
    assert!(
        ilk.events
            .iter()
            .any(|e| matches!(&e.pkt, Cb::AddEntity { id: i, .. } if *i == ilk.id)),
        "ENV: the illusioner AddEntity is in the captured spawn stream"
    );
    // The Equipment packet is a dirty-sync and can land AFTER the summon
    // capture window — await it explicitly (bounded). A missing
    // spawn-equipment sync would time out here — a VALID red (the bow is
    // the precondition of the whole shot contract; round-5b: the summon
    // capture carried the AddEntity but NO equipment row).
    let ev_eq = await_event(b, &a, m_eq, 200, "the illusioner MAINHAND bow", |ev| {
        equipment(ev, ilk.id)
            .iter()
            .any(|(s, n)| *s == 0 && n == "bow")
    })
    .await;
    let eq = equipment(&ev_eq, ilk.id);
    assert_eq!(
        eq.iter().find(|(s, _)| *s == 0).map(|(_, n)| n.as_str()),
        Some("bow"),
        "vanilla: the illusioner spawns with the MAINHAND BOW \
         (Illusioner.java:90-91): {eq:?}"
    );
    let m0 = a.mark();
    let ev = await_event(b, &a, m0, 120, "the first arrow", |ev| {
        !added(ev, arrow_kind()).is_empty()
    })
    .await;
    let arrows = added(&ev, arrow_kind());
    assert!(
        !arrows.is_empty(),
        "vanilla: performRangedAttack spawned an ARROW entity \
         (Illusioner.java:179-195 + Monster.getProjectile:135-144)"
    );
    let shots = sounds_named(&ev, "entity.skeleton.shoot");
    assert!(
        !shots.is_empty(),
        "vanilla: SKELETON_SHOOT plays at the shot (Illusioner.java:194)"
    );
    for (t, pkt) in &shots {
        let (vol, pitch) = match pkt {
            Cb::Sound { volume, pitch, .. } => (*volume, *pitch),
            Cb::SoundEntity { volume, pitch, .. } => (*volume, *pitch),
            _ => unreachable!("sounds_named filters"),
        };
        assert!(
            (vol - 1.0).abs() < 1e-4,
            "vanilla: the shot volume is 1.0 (Illusioner.java:194): {t} {vol}"
        );
        // 1/(rand·0.4+0.8), rand ∈ [0,1) → pitch ∈ (0.8333…, 1.25].
        assert!(
            pitch > 1.0 / 1.2 - 1e-4 && pitch <= 1.25 + 1e-4,
            "vanilla: the shot pitch is in (0.8333…, 1.25] \
             (Illusioner.java:194 — 1/(rand·0.4+0.8)): {t} {pitch}"
        );
    }
    a.assert_healthy();
}
