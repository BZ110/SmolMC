//! `edge_tax_small_animals` BEE rows — the sting full contract on NORMAL
//! (S-B1), the difficulty poison/damage legs (S-B2) and the anger/nectar
//! flag wire matrix (S-B3). Status: AWAITING VALIDATION.
//!
//! The full wire-shape inventory (indices 18/19, flag bits, the anger NBT
//! contract, the sting chain, the rolling geometry) lives in
//! `edge_tax_small_animals_support` and is repeated per test in the
//! VANILLA blocks below. Dedup citations: the `minecraft:sting` DAMAGE TYPE
//! semantics (message_id/exhaustion/scaling) are the combat area's damage
//! matrix family — this slice owns the CODE path (the `doHurtTarget`
//! stinger/poison/flag/anger wiring) only; the `attr_base` attribute rows
//! for bee (attack_damage 2.0 etc.) are cited, not re-pinned; the hive/
//! honey-level and pollinate-crop families are deferred (documented in the
//! area doc — RNG/design-bound, see its "Not yet covered").
//!
//! POISON-TICK INTERFERENCE (the load-bearing fixture fact): POISON ticks
//! `1.0` magic damage whenever the REMAINING duration hits a multiple of
//! 25 (`PoisonMobEffect.java`: DAMAGE_INTERVAL 25 + `MobEffectInstance.
//! tickServer:206` uses `this.duration` as the tickCount for finite
//! effects) — the FIRST attempt (duration 200, one tick after the sting)
//! is NULLIFIED by the hurt-cooldown delta rule (`LivingEntity.
//! hurtServer:1293-1300`: cooldown > 10 → `damage <= lastHurt` → false,
//! 1.0 ≤ 2.0), but the SECOND (duration 175, ~26 ticks later) would land.
//! Both sting rows therefore CLEAR the poison IMMEDIATELY after the sting
//! is observed (`effect clear <player> minecraft:poison` — the exact 26.3
//! single-target key `commands.effect.clear.specific.success.single`,
//! `EffectCommands.java:42-43`, stock-verified 2026-12-13), ≥ 20 ticks before the second tick
//! could land, keeping every health read exact.

use super::edge_spawn_support::summon;
use super::edge_tax_small_animals_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::MetaValue;
use crate::vanilla_likeness::vanilla;

const OP_STING: &str = "TaxSaBee1";
const OP_DIFF: &str = "TaxSaBee2";
const OP_WIRE: &str = "TaxSaBee3";

/// The stock world ships `difficulty=easy` (server.properties — the
/// edge_proj3 shulker-row finding; `DedicatedServerProperties.java:125` —
/// EASY is the dedicated-server DEFAULT): NORMAL/HARD rows pin the
/// difficulty EXPLICITLY (a real change — vanilla accepts it) and
/// `natural_health_regeneration false` (the FoodData.tick regen branches
/// would otherwise drift the exact health read — the same decomposition the
/// shulker row documents). The EASY leg CANNOT set the difficulty: vanilla
/// rejects a no-op change (`ERROR_ALREADY_SAME_DIFFICULTY` —
/// `DifficultyCommand.java:15-17,44-48` → `commands.difficulty.failure`
/// with the `options.difficulty.<name>` arg), so the leg PINS the default
/// via the join-time wire packet instead (the combat
/// `edge_mobs_support::set_difficulty` pattern — observed live on the
/// first SmolMC shard run, 2026-12-13).
async fn pin_damage_fixture(b: &Backend, a: &crate::vanilla_likeness::harness::Client) {
    gamerule(b, a, "natural_health_regeneration", "false").await;
}

/// The EASY-leg difficulty pin: on stock, a joining player receives
/// `ClientboundChangeDifficultyPacket(EASY = 1)` (`PlayerList.java:168`) —
/// observed on the wire. SmolMC does not send ChangeDifficulty at join (the
/// combat-area finding — gating an EASY result on that packet would hide it
/// behind one protocol defect); it DOES emit one after an explicit
/// `/difficulty`, so the claim holds for the join-time pin only
/// (validator U3 finding 1), and its leg relies on the vanilla default and an
/// internal non-EASY difficulty would surface as a damage discrepancy.
fn pin_easy_leg(b: &Backend, a: &crate::vanilla_likeness::harness::Client) {
    if b.is_stock() {
        assert_eq!(
            a.observed_difficulty(),
            Some(1),
            "PRECONDITION: a joining player receives ChangeDifficulty(EASY = 1)"
        );
    }
}

/// Removes the poison effect the moment a sting is observed (the
/// module-doc interference fix). The key is the EXACT 26.3 single-target
/// form `commands.effect.clear.specific.success.single`
/// (`EffectCommands.java:42-43` — `CommandResponseTracker.messages` renders
/// `.single` for one entity, `.multiple` for many; stock-verified on the
/// 2026-12-13 first stock run, which replied
/// `commands.effect.clear.specific.success.single[effect.minecraft.poison,<name>]`).
async fn clear_poison(b: &Backend, a: &crate::vanilla_likeness::harness::Client) {
    let name = { a.st().name.clone() };
    cmd(
        b,
        a,
        &format!("effect clear {name} minecraft:poison"),
        "commands.effect.clear.specific.success.single",
    )
    .await;
}

/// VANILLA: the bee sting chain — `Bee.doHurtTarget` (`Bee.java:232-262`):
/// dmg = `(int) getAttributeValue(ATTACK_DAMAGE)` = 2 (base 2.0 —
/// `Bee.java:548`; the difficulty scaling lives in `Player.hurtServer`
/// :689-700 for `WHEN_CAUSED_BY_LIVING_NON_PLAYER` sources — `sting.json`
/// scaling: on NORMAL the multiplier is 1.0 → 2.0 exactly); on wasHurt:
/// stinger count +1 on the target (242 — `LivingEntity.DATA_STINGER_COUNT_ID`
/// index 13, SYNCABLE INT — the player's own entity data, self-tracked);
/// POISON `poisonTime·20` ticks amplifier 0: NORMAL 10s → 200 (243-253);
/// `setHasStung(true)` (256 — flag 0x04 of index 18); `stopBeingAngry()`
/// (257 — `NeutralMob.java:158-163`: anger end −1, target null);
/// `BEE_STING` 1.0/1.0 (258 — `SoundEvents.java:185`). ONE sting per bee:
/// `BeeAttackGoal` gates `isAngry && !hasStung` (`Bee.java:731,736`).
/// Rolling pre-state: `Bee.aiStep` (`Bee.java:484-486`) sets flag 0x02
/// while `isAngry && !hasStung && target && distSqr < 4` — an approaching
/// bee (spawned ≥ 2 blocks out) rolls for several ticks before the melee
/// range (≈1.404 center distance — bee half-width 0.275
/// `EntityTypes.java:170` + player 0.3 + reach 0.82829 `Mob.java:117`)
/// closes.
/// Anger fixture: `{AngerTime:600, angry_at:[I;<player>]}` —
/// `NeutralMob.readPersistentAngerSaveData` (`NeutralMob.java:42-61`):
/// AngerTime → endTime = gameTime + 600 at load; angry_at → target = the
/// player resolved at load (server-side, 57-60).
/// PATH: op + regen off + difficulty normal; summon the angry bee ≈2.5
/// blocks out; awaited window for the first health drop; poison cleared
/// IMMEDIATELY (the module-doc interference fix); settle; full scan +
/// fresh reads; quiet window.
/// EXPECT: ≥ 1 rolling row (index 18 & 0x02) in the stream BEFORE the
/// sting; exactly one BEE_STING (1.0/1.0); the first health drop EXACTLY
/// 18.0 (20 − 2.0) and NO other drop in the sting window (the poison's
/// first tick attempt is cooldown-nullified — 1.0 ≤ lastHurt 2.0 — and
/// the second is blocked by the clear); exactly one poison row (amplifier
/// 0, duration 200); the player's stinger count index 13 = 1; the bee's
/// final flags EXACTLY 0x04 (rolling cleared after stopBeingAngry); the
/// bee's anger end final −1 (fresh); the quiet window (100 ticks): no
/// second sting/damage/poison row.
/// WHY: the 2.0 is the `(int)` cast of the 2.0 base under the NORMAL
/// multiplier (the EASY formula min(d/2+1, d) is a no-op at d = 2 — the
/// HARD ×1.5 and EASY poison-0 legs live in S-B2); 200 = 10·20 ticks;
/// the rolling-before-sting order follows the aiStep geometry (the bee
/// must cross the d < 2 annulus before the melee range) + the goal
/// throttle (MeleeAttackGoal canUse 20-tick gate —
/// `MeleeAttackGoal.java:35-53`).
/// DETECTS: a missing poison, a wrong poison duration, a missing stinger
/// increment, a second sting (the !hasStung gate), a bee that stays angry
/// after stinging, a rolling flag that never appears or is never cleared,
/// wrong damage (a 1.0 or 3.0 read), a missing BEE_STING sound, an
/// un-cleared poison leaking tick damage into the window.
/// LIMITS: the difficulty pin is load-bearing (the stock default is EASY —
/// the shulker-row finding); the bee's flight path on the flat profile is
/// unobstructed; the poison FLAGS byte is not asserted (the add-row shape
/// is the contract); sound attribution is by name (BEE_STING is bee-only);
/// the stinger DECAY (580 ticks for count 1 — `LivingEntity.java:2930-2941`)
/// is beyond every window here — cited in the support doc.
async fn sc_bee_sting_player_full_contract_normal(b: &Backend) {
    let a = rig(b, OP_STING, [8.5, 64.0, 8.5]).await;
    let uuid = { a.st().uuid };
    let player = { a.st().entity };
    pin_damage_fixture(b, &a).await;
    set_difficulty(b, &a, "normal", 2).await;
    // DRAIN the setup broadcasts (the gamerule + difficulty admin-chat
    // copies) BEFORE the first command mark — a queued broadcast inside a
    // command's reply window fails the exact-key asserts (trap 16).
    steps(b, 10).await;
    let bee = summon(
        b,
        &a,
        "bee",
        [11.0, 64.5, 8.5],
        &format!("{{AngerTime:600,angry_at:{}}}", uuid_nbt_ints(&uuid)),
    )
    .await;
    steps(b, SETTLE).await;
    // Precondition: the anger end time paired as a FUTURE long (the
    // AngerTime form — gameTime + 600 at load; the absolute value is
    // unknowable client-side, the positivity is the contract).
    let ev0 = a.events_since(0);
    let anger_rows = meta_rows(&ev0, bee.id, IDX_BEE_ANGER_END);
    assert!(
        anger_rows
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Long(t) if *t > 0)),
        "PRECONDITION: the AngerTime fixture must pair a positive anger \
         end (index 19 — NeutralMob.java:48-51 setTimeToRemainAngry): \
         {anger_rows:?}"
    );
    // The sting window: the first health drop.
    let m = a.mark();
    await_event(
        b,
        &a,
        m,
        200,
        "the sting's first health drop (the angry bee reaching the player)",
        |ev| health_rows(ev).iter().any(|(_, h)| *h < 20.0),
    )
    .await;
    // The poison-interference fix: clear IMMEDIATELY (≥ 20 ticks before
    // the second poison tick could land at duration 175).
    clear_poison(b, &a).await;
    steps(b, 20).await;
    let ev = a.events_since(m);
    // The sting sound: exactly one, exact literals.
    let stings = sound_reports(&ev, "entity.bee.sting");
    assert_eq!(
        stings.len(),
        1,
        "vanilla: exactly ONE BEE_STING per stung bee (Bee.java:258; the \
         !hasStung gates 731/736 forbid a second), got {stings:?}:\n{}",
        fmt_events(&ev)
    );
    let (_, v, p) = stings[0];
    assert!(
        (v - 1.0).abs() < 1e-6 && (p - 1.0).abs() < 1e-6,
        "vanilla: BEE_STING carries 1.0/1.0 (Bee.java:258 playSound(BEE_STING, \
         1.0F, 1.0F)), got {v}/{p}"
    );
    // The damage: exactly one drop, EXACTLY 18.0 = 20 − 2.0.
    let drops: Vec<(u64, f32)> = health_rows(&ev)
        .into_iter()
        .filter(|(_, h)| *h < 20.0)
        .collect();
    assert_eq!(
        drops.len(),
        1,
        "vanilla: exactly ONE health drop from the sting (the second attack \
         is gated by !hasStung; the poison's first tick is cooldown-\n\
         nullified 1.0 ≤ 2.0 — LivingEntity.java:1293-1300 — and the \
         second is cleared), got {drops:?}"
    );
    assert!(
        (drops[0].1 - 18.0).abs() < f32::EPSILON,
        "vanilla: the first drop is EXACTLY 18.0 = 20 − (int)2.0 under the \
         NORMAL multiplier (Bee.java:235 + Player.java:689-700 — sting \
         scales when_caused_by_living_non_player; EASY min(2/2+1,2)=2 is a \
         no-op, HARD would be 3.0), got {}",
        drops[0].1
    );
    // The poison: exactly one row, amplifier 0, duration 200 (NORMAL).
    let poison = effect_rows(&ev, player, vanilla::mob_effect("poison"));
    assert_eq!(
        poison.len(),
        1,
        "vanilla: exactly ONE poison add (Bee.java:252 addEffect POISON \
         10·20 ticks on NORMAL), got {poison:?}"
    );
    assert_eq!(
        (poison[0].1, poison[0].2),
        (0, 200),
        "vanilla: poison amplifier 0, duration 200 ticks (Bee.java:245-246 \
         NORMAL poisonTime 10 → 10·20), got {}/{}",
        poison[0].1,
        poison[0].2
    );
    // The stinger count: index 13 = 1 on the PLAYER's own entity data.
    let stinger = meta_rows(&ev, player, IDX_STINGER_COUNT);
    assert!(
        stinger.iter().any(|(_, v)| *v == MetaValue::Int(1)),
        "vanilla: the stung player's stinger count steps to 1 (index 13 — \
         Bee.java:242 setStingerCount(+1); LivingEntity.java:189 SYNCABLE), \
         got {stinger:?}"
    );
    // The rolling pre-state: ≥ 1 row with bit 0x02 (the approach window).
    let all = a.events_since(0);
    let flags = meta_rows(&all, bee.id, IDX_BEE_FLAGS);
    assert!(
        flags
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Byte(f) if f & BEE_FLAG_ROLLING != 0)),
        "vanilla: the approaching angry bee must roll (index 18 bit 0x02 — \
         Bee.java:484-486 shouldRoll while distSqr < 4; the melee range \
         ≈1.404 is INSIDE the rolling radius 2.0, so the bee crosses the \
         annulus first), flags {flags:?}"
    );
    // The bee's FINAL state (fresh reads): flags 0x04, anger end −1.
    assert_flag_byte(&a, bee.id, IDX_BEE_FLAGS, BEE_FLAG_STUNG, "the stung bee");
    let anger_final = meta_rows(&all, bee.id, IDX_BEE_ANGER_END);
    assert!(
        anger_final
            .last()
            .is_some_and(|(_, v)| *v == MetaValue::Long(ANGER_END_NONE)),
        "vanilla: stopBeingAngry (Bee.java:257 — NeutralMob.java:162 \
         anger end −1) must leave the final anger-end row at −1, last \
         rows: {:?}",
        &anger_final[anger_final.len().saturating_sub(2)..]
    );
    // The quiet window: 100 ticks, no second sting/damage/poison.
    let m2 = a.mark();
    steps(b, 100).await;
    let ev2 = a.events_since(m2);
    assert!(
        sound_reports(&ev2, "entity.bee.sting").is_empty(),
        "vanilla: no second BEE_STING after the first (the !hasStung gates \
         — Bee.java:731,736):\n{}",
        fmt_events(&ev2)
    );
    assert!(
        health_rows(&ev2).iter().all(|(_, h)| *h >= 18.0),
        "vanilla: no second health drop in the quiet window"
    );
    assert!(
        effect_rows(&ev2, player, vanilla::mob_effect("poison")).is_empty(),
        "vanilla: no poison refresh in the quiet window (the effect was \
         added ONCE — Bee.java:252 runs only inside the wasHurt branch)"
    );
    a.assert_healthy();
}

/// VANILLA: the difficulty legs of the SAME sting chain —
/// `Bee.doHurtTarget` (`Bee.java:232-262`): the poison time is
/// difficulty-branching (243-249: NORMAL 10s, HARD 18s, **EASY 0 — no
/// effect applied at all**, the `poisonTime > 0` guard 251) while the
/// DAMAGE scales in `Player.hurtServer` (`Player.java:689-700`,
/// `sting.json` scaling when_caused_by_living_non_player): EASY
/// min(2/2+1, 2) = **2.0** (the formula is a no-op at d = 2), NORMAL 2.0,
/// HARD 2·1.5 = **3.0**. The stinger count increments on EVERY wasHurt
/// (242) regardless of difficulty — leg 2 sees the player's count step
/// 1 → 2.
/// PATH: op + regen off; LEG 1: EASY pinned via the join-time
/// ChangeDifficulty(1) on stock (a no-op `/difficulty easy` is REJECTED by
/// vanilla itself — `ERROR_ALREADY_SAME_DIFFICULTY`,
/// `DifficultyCommand.java:44-48`; SmolMC relies on the vanilla default —
/// the combat `edge_mobs_support::set_difficulty` pattern) → fresh angry
/// bee → sting window → poison-clear (no-op on EASY — no effect exists; the
/// clear key requires the effect, so leg 1 skips it); LEG 2: difficulty
/// hard (a REAL change — vanilla accepts it) →
/// fresh angry bee (different spot) → sting window → poison cleared
/// immediately (the module-doc interference fix). Each leg scans against
/// its OWN mark.
/// EXPECT: LEG 1 (EASY): first drop EXACTLY 18.0; ZERO poison rows;
/// stinger 1; one BEE_STING. LEG 2 (HARD): first drop EXACTLY 15.0
/// (18 − 3.0); exactly one poison row duration 360 (18s·20); stinger row
/// Int(2); one BEE_STING in the leg window.
/// WHY: the EASY formula min(d/2+1, d) at d = 2 gives min(2, 2) = 2 — the
/// leg proves the formula is applied (a build skipping the EASY branch
/// would deal 2.0 too — the DISCRIMINATOR is the poison absence + the
/// stinger continuity; a build applying ×0.5 would read 17.0 and fail).
/// HARD ×3/2 at 2.0 = 3.0 exact (float-exact: 2.0·1.5 = 3.0).
/// DETECTS: poison applied on EASY, a wrong HARD duration (360 vs 200), a
/// missing stinger increment on the second sting, difficulty-branch
/// confusion between the legs, a wrong HARD damage (the ×1.5
/// misapplication), an un-cleared poison leaking tick damage into leg 2.
/// LIMITS: two FRESH bees (one sting per bee — the legs cannot share);
/// the player's health carries leg 1's 2.0 into leg 2 (18 → 15 — asserted
/// per-leg against the running total); leg 1 needs NO poison clear (EASY
/// applies none — the clear command's specific-success key would not
/// fire); the EASY leg pins the WORLD DEFAULT (both backends ship EASY —
/// `DedicatedServerProperties.java:125`; setting it is a vanilla-rejected
/// no-op), only HARD is explicitly set; the poison flags byte is not
/// asserted.
async fn sc_bee_sting_difficulty_poison_legs(b: &Backend) {
    let a = rig(b, OP_DIFF, [8.5, 64.0, 8.5]).await;
    let uuid = { a.st().uuid };
    let player = { a.st().entity };
    pin_damage_fixture(b, &a).await;

    // ---- LEG 1: EASY — damage 2.0 (formula no-op), NO poison. ----
    // EASY is the world default and a no-op `/difficulty easy` is REJECTED
    // by vanilla itself (`ERROR_ALREADY_SAME_DIFFICULTY` —
    // `DifficultyCommand.java:44-48`); the leg pins the default via
    // `pin_easy_leg` (the combat-area pattern) instead of setting it.
    pin_easy_leg(b, &a);
    // DRAIN the gamerule broadcast before the leg-1 mark (trap 16).
    steps(b, 10).await;
    let _bee1 = summon(
        b,
        &a,
        "bee",
        [11.0, 64.5, 8.5],
        &format!("{{AngerTime:600,angry_at:{}}}", uuid_nbt_ints(&uuid)),
    )
    .await;
    steps(b, SETTLE).await;
    let m = a.mark();
    await_event(
        b,
        &a,
        m,
        200,
        "LEG 1 (EASY): the sting's first health drop",
        |ev| health_rows(ev).iter().any(|(_, h)| *h < 20.0),
    )
    .await;
    steps(b, 20).await;
    let ev = a.events_since(m);
    let drops: Vec<(u64, f32)> = health_rows(&ev)
        .into_iter()
        .filter(|(_, h)| *h < 20.0)
        .collect();
    assert_eq!(drops.len(), 1, "vanilla: LEG 1 — one drop, got {drops:?}");
    assert!(
        (drops[0].1 - 18.0).abs() < f32::EPSILON,
        "vanilla: LEG 1 (EASY) — the sting damage is min(2/2+1, 2) = 2.0 \
         EXACTLY (Player.java:694-696 — the EASY formula is a no-op at \
         d = 2; a ×0.5 misapplication would read 17.0), got {}",
        drops[0].1
    );
    let poison = effect_rows(&ev, player, vanilla::mob_effect("poison"));
    assert!(
        poison.is_empty(),
        "vanilla: LEG 1 (EASY) — NO poison (Bee.java:243-251: EASY \
         poisonTime 0 → the `poisonTime > 0` guard skips addEffect), got \
         {poison:?}"
    );
    assert!(
        meta_rows(&ev, player, IDX_STINGER_COUNT)
            .iter()
            .any(|(_, v)| *v == MetaValue::Int(1)),
        "vanilla: LEG 1 — the stinger count still steps to 1 (Bee.java:242 \
         runs for every wasHurt regardless of difficulty)"
    );
    assert_eq!(
        sound_reports(&ev, "entity.bee.sting").len(),
        1,
        "vanilla: LEG 1 — one BEE_STING (Bee.java:258)"
    );

    // ---- LEG 2: HARD — damage 3.0 (×1.5), poison 360, stinger 2. ----
    set_difficulty(b, &a, "hard", 3).await;
    // DRAIN the difficulty broadcast before the leg-2 mark (trap 16).
    steps(b, 10).await;
    let _bee2 = summon(
        b,
        &a,
        "bee",
        [11.0, 64.5, 10.5],
        &format!("{{AngerTime:600,angry_at:{}}}", uuid_nbt_ints(&uuid)),
    )
    .await;
    steps(b, SETTLE).await;
    let m2 = a.mark();
    await_event(
        b,
        &a,
        m2,
        200,
        "LEG 2 (HARD): the sting's first health drop",
        |ev| health_rows(ev).iter().any(|(_, h)| *h < 18.0),
    )
    .await;
    // The poison-interference fix (leg 2 DOES apply poison — 360 ticks).
    clear_poison(b, &a).await;
    steps(b, 20).await;
    let ev2 = a.events_since(m2);
    let drops2: Vec<(u64, f32)> = health_rows(&ev2)
        .into_iter()
        .filter(|(_, h)| *h < 18.0)
        .collect();
    assert_eq!(
        drops2.len(),
        1,
        "vanilla: LEG 2 — one drop below 18, got {drops2:?}"
    );
    assert!(
        (drops2[0].1 - 15.0).abs() < f32::EPSILON,
        "vanilla: LEG 2 (HARD) — the sting damage is 2.0·1.5 = 3.0 EXACTLY \
         (Player.java:698-700 — HARD multiplies by 3/2), got {} (the \
         running total 18 − 3.0 = 15)",
        drops2[0].1
    );
    let poison2 = effect_rows(&ev2, player, vanilla::mob_effect("poison"));
    assert_eq!(
        poison2.len(),
        1,
        "vanilla: LEG 2 — exactly one poison add, got {poison2:?}"
    );
    assert_eq!(
        (poison2[0].1, poison2[0].2),
        (0, 360),
        "vanilla: LEG 2 (HARD) — poison amplifier 0, duration 360 ticks \
         (Bee.java:247-248 HARD poisonTime 18 → 18·20), got {}/{}",
        poison2[0].1,
        poison2[0].2
    );
    assert!(
        meta_rows(&ev2, player, IDX_STINGER_COUNT)
            .iter()
            .any(|(_, v)| *v == MetaValue::Int(2)),
        "vanilla: LEG 2 — the stinger count steps to 2 (Bee.java:242 \
         +1 on the second sting — the counter accumulates)"
    );
    assert_eq!(
        sound_reports(&ev2, "entity.bee.sting").len(),
        1,
        "vanilla: LEG 2 — one BEE_STING (Bee.java:258)"
    );
    a.assert_healthy();
}

/// VANILLA: the anger/state NBT wire matrix —
/// `Bee.readAdditionalSaveData` (`Bee.java:219-230`) +
/// `NeutralMob.readPersistentAngerSaveData` (`NeutralMob.java:42-61`):
/// `anger_end_time` LONG → index 19 as-is (the ABSOLUTE form — no gameTime
/// arithmetic needed); `HasNectar`/`HasStung` booleans → flags 0x08/0x04 of
/// index 18 (`Bee.java:222-223` → 502-520 setFlag); defaults (anger end
/// −1, flags 0) are OMITTED (`ServerEntity.java:97`). A target-less angry
/// bee stays calm: `Bee.aiStep` shouldRoll requires a non-null target
/// (`Bee.java:484`) and `BeeBecomeAngryTargetGoal` only targets players it
/// `isAngryAt` (`Bee.java:1401-1427` — the persistentAngerTarget reference
/// is absent here).
/// PATH: five bees — `{anger_end_time:1000000}`, `{HasNectar:1b}`,
/// `{HasNectar:1b,HasStung:1b}`, `{HasStung:1b}`, `{}` — each summoned,
/// settled, fresh-read at indices 18/19; the ids collected for the
/// scoped calm check.
/// EXPECT: bee 1: index 19 = Long(1000000) paired, index 18 ABSENT; bee 2:
/// index 18 = Byte(0x08), index 19 ABSENT; bee 3: index 18 = Byte(0x0C),
/// 19 ABSENT; bee 4: index 18 = Byte(0x04), 19 ABSENT; bee 5: BOTH absent;
/// and NO rolling row for ANY of the five bees (target-less → calm).
/// WHY: 1000000 is far beyond any test game-time → `isAngry()` stays true
/// (`NeutralMob.java:131-141`) for the whole scenario without RNG; the
/// flag bytes are the exact OR of the loaded bits; the omitted rows are
/// the getNonDefaultValues contract.
/// DETECTS: an anger row that never fires, a nectar/stung bit written to
/// the wrong index or value, a default synced on load, a combined byte
/// mis-ORed (0x0C vs 0x08/0x04 split), a calm bee that starts rolling
/// (target-less) or targeting the player.
/// LIMITS: the behavioral nectar consumers (hive entry, pollination) are
/// NOT exercised — the wire matrix only; `TicksSincePollination`/
/// `CropsGrownSincePollination`/`CannotEnterHiveTicks` are plain fields
/// with NO wire surface (`Bee.java:224-226` — recorded, not assertable);
/// the bees sit ≥ 2.5 blocks from the player so no engagement can start
/// even if a gate leaked.
async fn sc_bee_anger_and_nectar_flag_wire_matrix(b: &Backend) {
    let a = rig(b, OP_WIRE, [8.5, 64.0, 8.5]).await;
    let cases: [(&str, [f64; 3], Option<i64>, Option<i8>); 5] = [
        (
            "{anger_end_time:1000000}",
            [11.5, 64.5, 8.5],
            Some(1_000_000),
            None,
        ),
        (
            "{HasNectar:1b}",
            [13.5, 64.5, 8.5],
            None,
            Some(BEE_FLAG_NECTAR),
        ),
        (
            "{HasNectar:1b,HasStung:1b}",
            [11.5, 64.5, 10.5],
            None,
            Some(BEE_FLAG_NECTAR | BEE_FLAG_STUNG),
        ),
        (
            "{HasStung:1b}",
            [13.5, 64.5, 10.5],
            None,
            Some(BEE_FLAG_STUNG),
        ),
        ("{}", [11.5, 64.5, 12.5], None, None),
    ];
    let mut ids = Vec::new();
    for (nbt, pos, want_anger, want_flags) in cases {
        let bee = summon(b, &a, "bee", pos, nbt).await;
        ids.push(bee.id);
        steps(b, SETTLE).await;
        let ev = a.events_since(0);
        match want_anger {
            Some(v) => {
                let rows = meta_rows(&ev, bee.id, IDX_BEE_ANGER_END);
                assert!(
                    !rows.is_empty(),
                    "vanilla: {nbt} — index 19 must pair at least once (the \
                     loaded anger end — NeutralMob.java:43-46), got {rows:?}"
                );
                assert!(
                    rows.iter().all(|(_, val)| *val == MetaValue::Long(v)),
                    "vanilla: {nbt} — EVERY index-19 row must carry the loaded \
                     value (the observed form is the pairing bundle + the \
                     same-tick dirty re-send — TWO identical rows, \
                     smallanimals_stock1.log S-B3; the count claim was \
                     REFUTED by that run), got {rows:?}"
                );
            }
            None => assert!(
                meta_rows(&ev, bee.id, IDX_BEE_ANGER_END).is_empty(),
                "vanilla: {nbt} — the default anger end (−1) must be OMITTED \
                 (ServerEntity.java:97)"
            ),
        }
        match want_flags {
            Some(v) => {
                let rows = meta_rows(&ev, bee.id, IDX_BEE_FLAGS);
                assert!(
                    !rows.is_empty(),
                    "vanilla: {nbt} — index 18 must pair at least once (the \
                     loaded flags — Bee.java:222-223), got {rows:?}"
                );
                assert!(
                    rows.iter().all(|(_, val)| *val == MetaValue::Byte(v)),
                    "vanilla: {nbt} — EVERY index-18 row must carry the flag \
                     byte {v:#010b} (Bee.java:222-223 setHasNectar/setHasStung \
                     → 506-520; the pairing bundle + the same-tick dirty \
                     re-send are the observed form — the count claim was \
                     REFUTED by smallanimals_stock1.log S-B3), got {rows:?}"
                );
            }
            None => assert!(
                meta_rows(&ev, bee.id, IDX_BEE_FLAGS).is_empty(),
                "vanilla: {nbt} — the default flags (0) must be OMITTED"
            ),
        }
    }
    // The calm-bee invariant, SCOPED to the five bee ids: no rolling row.
    let all = a.events_since(0);
    for id in &ids {
        let rolling = meta_rows(&all, *id, IDX_BEE_FLAGS)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Byte(f) if f & BEE_FLAG_ROLLING != 0));
        assert!(
            !rolling,
            "vanilla: target-less bees never roll (Bee.java:484 shouldRoll \
             requires a non-null target) — bee #{id} rolled anyway:\n{}",
            fmt_events(&all)
        );
    }
    a.assert_healthy();
}

dual! {
    bee_sting_player_full_contract_normal / stock_bee_sting_player_full_contract_normal => sc_bee_sting_player_full_contract_normal();
    bee_sting_difficulty_poison_legs / stock_bee_sting_difficulty_poison_legs => sc_bee_sting_difficulty_poison_legs();
    bee_anger_and_nectar_flag_wire_matrix / stock_bee_anger_and_nectar_flag_wire_matrix => sc_bee_anger_and_nectar_flag_wire_matrix();
}
