//! `entities::edge_raid_omen` — the Bad Omen → Raid Omen → raid-start chain
//! at the EFFECT level (Awaiting validation).
//!
//! The conversion contract itself (`BadOmenMobEffect.applyEffectTick`,
//! `RaidOmenMobEffect.applyEffectTick`, `MobEffectInstance.tickServer`,
//! `LivingEntity.tickEffects`, `ServerPlayer.onEffectAdded/onEffectUpdated/
//! onEffectsRemoved`, the `ClientboundUpdateMobEffectPacket`/
//! `ClientboundRemoveMobEffectPacket` wire) is mapped in
//! `edge_raid_support.rs`; this file owns the observable field values and
//! the gate branches. The basic "omen expiry starts a raid + one boss-bar
//! ADD" flow with the world-slice field assertions belongs to
//! `world::edge_wres_misc_raids` (not duplicated here); the downstream raid
//! mechanics (countdown, waves, victory) live in `edge_raid_bossbar` /
//! `edge_raid_waves`.
//!
//! SmolMC: every village-based scenario fails at the fixture's villager
//! summon (`commands.summon.failed` — no villager/illager `MobKind`), a
//! uniform SETUP mask; the no-village scenario (`raid_omen_expiring_without_
//! omen_position_starts_no_raid`) is green-but-vacuous on SmolMC (its
//! negative holds because SmolMC has no raid surface at all) and its stock
//! witness carries the contract.

use super::edge_drops_support::cmd;
// The `/`-form `dual!` (SmolMC test + ignored stock witness per scenario)
// from `edge_phys_support`; the explicit import shadows the differently
// shaped `dual!` re-exported by the `edge_spawn_support` glob below.
use super::edge_phys_support::dual;
use super::edge_raid_support::*;
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::vanilla;

/// VANILLA: `world/effect/BadOmenMobEffect.java` `applyEffectTick` (:21-35):
/// a non-spectator player, difficulty ≠ PEACEFUL, standing in a village
/// (`ServerLevel.isVillage`), with no raid or omen level < 5, gets
/// `RAID_OMEN` for 600 ticks at the SAME amplifier and `setRaidOmenPosition`;
/// returning false makes `MobEffectInstance.tickServer` (:211) return false,
/// which asks `LivingEntity.tickEffects` (:1044-1068) to `iterator.remove()`
/// the Bad Omen. The converted instance is
/// `new MobEffectInstance(RAID_OMEN, 600, amplification)` — the 3-arg
/// constructor delegates to `(effect, duration, amplifier, false, true)` →
/// `(ambient=false, visible=true, showIcon=visible=true)`
/// (`MobEffectInstance.java:53-59`), so the own-player ADD packet
/// (`ServerPlayer.onEffectAdded` :1850-1853, blend=true) carries flags
/// 0|2|4|8 = 14 (`ClientboundUpdateMobEffectPacket` FLAG_* bits).
/// THE TWO-TICK CME CONTRACT: `tickEffects` iterates
/// `activeEffects.keySet()` (:873) and the conversion's `addEffect`
/// (`BadOmenMobEffect.java:27` → `LivingEntity.addEffect` :1068-1070) PUTS
/// `raid_omen` into that same map mid-iteration. At tick T the removal
/// therefore throws `ConcurrentModificationException` (the JDK map's key
/// iterator checks the modification count on `remove()` — verified on the
/// reference JVM) and the `catch` at :891-892 swallows it: Bad Omen SURVIVES
/// tick T and no RemoveMobEffect is sent yet. At tick T+1 the iteration sees
/// both effects; `raid_omen` is visited first (stable registry bucket order)
/// and `RaidOmenMobEffect.shouldApplyEffectTickThisTick`
/// (`remainingDuration == 1`, :16-18) is false at 600, so `tickServer` only
/// ticks its duration down to 599 (:214-219 else branch). Bad Omen then runs
/// its SECOND conversion: `addEffect` finds the existing 599 instance and
/// `MobEffectInstance.update` (:125-128: `isShorterDurationThan` →
/// duration = 600, changed) fires `onEffectUpdated` →
/// `ServerPlayer.onEffectUpdated` :1862-1866 sends the UPDATE packet with
/// blend hard-coded false → flags 2|4 = 6, duration refreshed to 600. The
/// conversion returns false again, `tickServer` returns false, and now
/// `iterator.remove()` succeeds (no structural modification earlier in this
/// pass) → `onEffectsRemoved` → `ServerPlayer.onEffectsRemoved` :1869-1878
/// sends RemoveMobEffect(bad_omen).
/// PATH: village fixture → `effect give @s bad_omen 30 0` → first player
///   tick inside the village (T): ADD(raid_omen, 14) → next tick (T+1):
///   UPDATE(raid_omen, 6, dur 600) then REMOVE(bad_omen).
/// EXPECT: exactly TWO raid_omen UpdateMobEffect rows — ADD
///   (amp 0, duration 600, flags 14) then UPDATE (amp 0, duration 600,
///   flags 6) — and exactly one bad_omen RemoveMobEffect; packet order
///   ADD ≤ UPDATE ≤ REMOVE.
/// WHY: 600 = the literal duration at `BadOmenMobEffect.java:27`; amplifier
///   pass-through (`amplification` argument); flags from the instance
///   constructor + the blend bit of the own-player add path; the UPDATE row
///   is the CME repair above.
/// DETECTS: a conversion that drops or alters the amplifier, a wrong
///   duration (seconds instead of ticks, or any other constant), missing
///   ambient/visible/showIcon bit handling, a missing blend-bit distinction
///   between the add and update paths, Bad Omen not ending, the remove
///   packet missing, the conversion firing outside a village (negative
///   siblings below).
/// LIMITS: the conversion tick is not pinned (the fixture's claim wait and
///   the command replies interleave with ticks; the harness batches packet
///   drains, so T and T+1 can share one stamp); the bounded wait is ≤ 60
///   ticks. The T+1 visit order (raid_omen before bad_omen) held in 3/3
///   independent reference-server runs (amps 0/2/4); a flipped order would
///   make `update()` see 600 vs 600 → changed = false → no UPDATE row (only
///   ADD + REMOVE) — the registry bootstrap is fixed, so the order is stable
///   (LIMITS note, not a parity weakening: the rows are asserted exactly).
///   Amp 2/4 preservation is asserted by the omen-level scenarios in this
///   file (clean-state servers); amps 1/3 share the same pass-through code
///   path and are not separately witnessed.
async fn sc_bad_omen_in_village_converts_to_raid_omen_preserving_amplifier(b: &Backend) {
    let c = village(b, "Omen1", Env::NIGHT_CREATIVE).await;
    let me = c.entity();
    let raid_omen = vanilla::mob_effect("raid_omen");
    let bad_omen = vanilla::mob_effect("bad_omen");
    let conv = bad_omen_converts(b, &c, 30, 0).await;
    let updates = effect_updates(&conv, me, raid_omen);
    let removals = effect_removals(&conv, me, bad_omen);
    assert_eq!(
        updates.len(),
        2,
        "PRECONDITION/assert: the conversion emits exactly two raid_omen \
         updates — ADD at tick T, CME-repair UPDATE at T+1 (module doc):\n{}",
        fmt_events(&conv)
    );
    assert_eq!(
        removals.len(),
        1,
        "PRECONDITION/assert: exactly one bad_omen removal (Bad Omen ends):\n{}",
        fmt_events(&conv)
    );
    assert_eq!(
        (updates[0].1, updates[0].2, updates[0].3),
        (0, 600, 14),
        "first raid_omen row must be the ADD (amp pass-through, duration \
         600 = BadOmenMobEffect.java:27, blend=true):\n{}",
        fmt_events(&conv)
    );
    assert_eq!(
        (updates[1].1, updates[1].2, updates[1].3),
        (0, 600, 6),
        "second raid_omen row must be the CME-repair UPDATE (duration \
         refreshed to 600 via MobEffectInstance.update :125-128, blend=false \
         per ServerPlayer.onEffectUpdated :1865):\n{}",
        fmt_events(&conv)
    );
    assert!(
        updates[0].0 <= updates[1].0 && updates[1].0 <= removals[0],
        "packet order ADD <= UPDATE <= REMOVE violated \
         (ADD {} <= UPDATE {} <= REMOVE {}):\n{}",
        updates[0].0,
        updates[1].0,
        removals[0],
        fmt_events(&conv)
    );
    c.assert_healthy();
}

/// VANILLA: same conversion path as the test above, amplifier 0 — here the
/// negative gates. `BadOmenMobEffect.applyEffectTick` requires
/// `level.isVillage(player.blockPosition())` (:23): outside the village
/// section radius the effect just persists. `ServerLevel.isVillage` =
/// `sectionsToVillage ≤ 1` (`ServerLevel.java:1600-1610`) over OCCUPIED
/// village POI sections (`PoiManager.isVillageCenter` :195-203).
/// PATH: village fixture → move the player to (100, 64, 0.5) (same loaded
///   view; 6 sections from the village section — no chunk unload) →
///   `effect give @s bad_omen 30 0` → 60-tick window → move back to HOME →
///   conversion window.
/// EXPECT: outside the village: the bad_omen ADD arrives (positive trigger
///   evidence) and NO raid_omen update and NO bad_omen removal within 60
///   ticks. After returning: the conversion runs (raid_omen update +
///   bad_omen removal).
/// WHY: the conversion gate is positional (village section distance), not
///   effect-presence; the sibling proves the channel works for this very
///   player/effect instance.
/// DETECTS: a conversion that ignores the village gate; an effect that
///   expires or is removed on its own; a fixture whose village stops being a
///   village (the return step would fail).
/// LIMITS: the 100-block displacement keeps the village chunks loaded
///   (view distance 10 chunks = 160 blocks), so the POI state never churns;
///   the 60-tick windows are bounded waits, not exact-tick assertions.
async fn sc_bad_omen_outside_village_never_converts_but_converts_on_return(b: &Backend) {
    let c = village(b, "Omen2", Env::NIGHT_CREATIVE).await;
    let me = c.entity();
    let raid_omen = vanilla::mob_effect("raid_omen");
    let bad_omen = vanilla::mob_effect("bad_omen");
    // Move away (still within the loaded view of the village). The player
    // is the fixed `OP` account (`setup` joins `OP`; the fixture's label
    // argument is unused) — a tp to any other name fails with "No entity
    // was found".
    b.move_player(&c, OP, [100.0, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    let mark = c.mark();
    cmd(
        b,
        &c,
        "effect give @s minecraft:bad_omen 30 0",
        "commands.effect.give.success.single",
    )
    .await;
    step_window(b, &c, 60).await;
    let ev = c.events_since(mark);
    let added = effect_updates(&ev, me, bad_omen);
    assert!(
        !added.is_empty(),
        "PRECONDITION: the bad_omen ADD never arrived — the negative gate \
         cannot be observed:\n{}",
        fmt_events(&ev)
    );
    assert!(
        effect_updates(&ev, me, raid_omen).is_empty(),
        "bad_omen converted OUTSIDE the village (raid_omen update):\n{}",
        fmt_events(&ev)
    );
    assert!(
        effect_removals(&ev, me, bad_omen).is_empty(),
        "bad_omen was removed outside the village without converting:\n{}",
        fmt_events(&ev)
    );
    // Positive sibling: back to the village section — the still-active
    // Bad Omen (600-tick duration, ~70 ticks elapsed) converts on the first
    // in-village tick; no re-give is needed.
    let back = c.mark();
    b.move_player(&c, OP, HOME, Some((0.0, 0.0))).await;
    step_until(
        b,
        &c,
        back,
        60,
        "PRECONDITION: Bad Omen converts after returning to the village",
        |ev| {
            !effect_updates(ev, me, raid_omen).is_empty()
                && !effect_removals(ev, me, bad_omen).is_empty()
        },
    )
    .await;
    let ev3 = c.events_since(back);
    assert!(
        !effect_updates(&ev3, me, raid_omen).is_empty()
            && !effect_removals(&ev3, me, bad_omen).is_empty(),
        "return-to-village conversion missing:\n{}",
        fmt_events(&ev3)
    );
    c.assert_healthy();
}

/// VANILLA: `BadOmenMobEffect.applyEffectTick` (:23) also requires
/// `level.getDifficulty() != Difficulty.PEACEFUL`. On PEACEFUL the effect
/// persists; after `difficulty normal` the same player/instance converts.
/// PATH: village fixture → `difficulty peaceful` → bad_omen give → 60-tick
///   window → `difficulty normal` → conversion window.
/// EXPECT: peaceful: bad_omen ADD arrives, no raid_omen update, no
///   bad_omen removal within 60 ticks. Normal: the conversion runs.
/// WHY: the peaceful clause is an explicit gate in the effect tick; the
///   sibling proves the channel for this very effect instance.
/// DETECTS: a conversion that ignores difficulty; an effect removed on
///   peaceful.
/// LIMITS: bounded windows; the difficulty change takes effect from the next
///   server tick (console command executes between steps).
async fn sc_bad_omen_on_peaceful_never_converts_but_converts_after_difficulty_reset(b: &Backend) {
    let c = village(b, "Omen3", Env::NIGHT_CREATIVE).await;
    let me = c.entity();
    let raid_omen = vanilla::mob_effect("raid_omen");
    let bad_omen = vanilla::mob_effect("bad_omen");
    set_difficulty(b, &c, "Omen3", "peaceful", 0).await;
    let mark = c.mark();
    cmd(
        b,
        &c,
        "effect give @s minecraft:bad_omen 30 0",
        "commands.effect.give.success.single",
    )
    .await;
    step_window(b, &c, 60).await;
    let ev = c.events_since(mark);
    assert!(
        !effect_updates(&ev, me, bad_omen).is_empty(),
        "PRECONDITION: the bad_omen ADD never arrived on peaceful:\n{}",
        fmt_events(&ev)
    );
    assert!(
        effect_updates(&ev, me, raid_omen).is_empty(),
        "bad_omen converted on PEACEFUL (raid_omen update):\n{}",
        fmt_events(&ev)
    );
    assert!(
        effect_removals(&ev, me, bad_omen).is_empty(),
        "bad_omen was removed on peaceful without converting:\n{}",
        fmt_events(&ev)
    );
    set_difficulty(b, &c, "Omen3", "normal", 2).await;
    step_until(
        b,
        &c,
        mark,
        60,
        "PRECONDITION: Bad Omen converts after the difficulty leaves peaceful",
        |ev| {
            !effect_updates(ev, me, raid_omen).is_empty()
                && !effect_removals(ev, me, bad_omen).is_empty()
        },
    )
    .await;
    c.assert_healthy();
}

/// VANILLA: `world/effect/RaidOmenMobEffect.java` (:15-35): the effect ticks
/// only at remaining duration 1; with NO omen position it returns true (the
/// instance simply expires — `tickDownDuration` → `hasRemainingDuration`
/// false → removal) and `createOrExtendRaid` is NEVER called. The position
/// is only ever set by the in-village Bad Omen conversion
/// (`BadOmenMobEffect.java:28`), so a fresh player given Raid Omen directly
/// has none.
/// PATH: fresh player (no village, no conversion) → `effect give @s
///   raid_omen 1 0` (1 second = 20 ticks) → 20-tick countdown → RemoveMobEffect
///   (raid_omen) at the duration-1 tick (~step tick 20) → 60-tick idle
///   window.
/// EXPECT: the raid_omen removal arrives (the expiry trigger ran — positive
///   evidence) and ZERO BossEvent packets within the following 60 ticks.
/// WHY: `raidOmenPosition == null` short-circuits the raid creation; the
///   removal packet proves the effect reached its duration-1 tick
///   (`RaidOmenMobEffect.shouldApplyEffectTickThisTick` is true only at
///   `remainingDuration == 1` — `RaidOmenMobEffect.java:15-17`; the null
///   position makes `applyEffectTick` return true → `tickDownDuration` → 0 →
///   `hasRemainingDuration` false → the `LivingEntity.tickEffects` iterator
///   removes it and sends the removal packet — `LivingEntity.java:878-884`,
///   `MobEffectInstance.tickServer` :203-220).
/// DETECTS: a raid started without an omen position; the omen effect not
///   expiring at duration 1.
/// LIMITS: the village-presence variant of this gate is not separable on
///   stock (the position is only set by in-village conversion, and clearing
///   it requires a raid to have started); the source gate is position-based
///   regardless of village (`RaidOmenMobEffect.java:23-30`). The positive
///   contrast (position set → raid starts) is witnessed by
///   `edge_raid_bossbar`/`edge_raid_waves` scenarios. On SmolMC this
///   negative is green-but-vacuous (no raid surface exists); the stock
///   witness carries the contract.
async fn sc_raid_omen_expiring_without_omen_position_starts_no_raid(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let me = c.entity();
    let raid_omen = vanilla::mob_effect("raid_omen");
    let mark = c.mark();
    cmd(
        b,
        &c,
        "effect give @s minecraft:raid_omen 1 0",
        "commands.effect.give.success.single",
    )
    .await;
    step_until(
        b,
        &c,
        mark,
        30,
        "PRECONDITION: the 1-second Raid Omen expires at its duration-1 \
         tick (removal at ~step tick 20)",
        |ev| !effect_removals(ev, me, raid_omen).is_empty(),
    )
    .await;
    let removal_tick = effect_removals(&c.events_since(mark), me, raid_omen)[0];
    step_window(b, &c, 60).await;
    let ev = c.events_since(mark);
    let bosses = boss_hits(&ev);
    assert!(
        bosses.is_empty(),
        "a raid bar packet arrived although the Raid Omen had NO omen \
         position (expired at tick {removal_tick}):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the max-level conversion gate — `BadOmenMobEffect.java:26`:
/// conversion only while `raid == null || raidOmenLevel < maxRaidOmenLevel`
/// (5, `Raid.java:251-253`). An absorbed amp-4 omen levels the raid to
/// `clamp(0 + 4 + 1, 0, 5) = 5` (`Raid.absorbRaidOmen` :263-278), so a LATER
/// Bad Omen at the same village does NOT convert (it persists).
/// PATH: village → bad_omen amp 4 → conversion (asserted: ADD amp 4,
///   duration 600, flags 14, then the CME-repair UPDATE flags 6 — module
///   doc) → `effect clear` + `effect give raid_omen 1 4`
///   → expiry → raid created (bar ADD) → `effect give @s bad_omen 30 0` →
///   60-tick window.
/// EXPECT: the first conversion preserves amp 4; after the raid exists at
///   level 5, the second bad_omen ADD arrives but NO raid_omen update and NO
///   bad_omen removal follow within 60 ticks.
/// WHY: the gate reads the raid's CURRENT omen level through
///   `level.getRaidAt(player.blockPosition())` (the player stands in the
///   village section; the raid center is the bed-POI mean, well within the
///   96-block `VALID_RAID_RADIUS_SQR`).
/// DETECTS: a conversion that ignores the max level; an omen level that is
///   not absorbed at creation; a bar that appears for a second raid.
/// LIMITS: the raid level itself is not directly observable — the gate
///   behaviour is the observable; the clamp formula is source-cited. The
///   wave-1 spawn (raid tick 300 = ADD_tick+299, the tick the cooldown hits
///   0) is never reached (window ≤ ~70 ticks).
async fn sc_bad_omen_at_max_raid_omen_level_does_not_convert(b: &Backend) {
    let c = village(b, "Omen4", Env::NIGHT_CREATIVE).await;
    let me = c.entity();
    let raid_omen = vanilla::mob_effect("raid_omen");
    let bad_omen = vanilla::mob_effect("bad_omen");
    let conv = bad_omen_converts(b, &c, 30, 4).await;
    let updates = effect_updates(&conv, me, raid_omen);
    assert_eq!(
        updates.len(),
        2,
        "PRECONDITION: the amp-4 conversion updates (ADD + CME-repair \
         UPDATE, module doc):\n{}",
        fmt_events(&conv)
    );
    assert_eq!(
        (updates[0].1, updates[0].2, updates[0].3),
        (4, 600, 14),
        "amp-4 conversion ADD fields (amp, duration, flags):\n{}",
        fmt_events(&conv)
    );
    assert_eq!(
        (updates[1].1, updates[1].2, updates[1].3),
        (4, 600, 6),
        "amp-4 CME-repair UPDATE fields (amp, duration, flags):\n{}",
        fmt_events(&conv)
    );
    // Expire the converted omen -> the raid is created at level 5.
    let mark = c.mark();
    cmd(
        b,
        &c,
        "effect clear @s minecraft:raid_omen",
        "commands.effect.clear.specific.success.single",
    )
    .await;
    cmd(
        b,
        &c,
        "effect give @s minecraft:raid_omen 1 4",
        "commands.effect.give.success.single",
    )
    .await;
    step_until(b, &c, mark, 200, "raid boss bar ADD", |ev| {
        boss_hits(ev).iter().any(|h| h.op == 0)
    })
    .await;
    // The second Bad Omen at the max-level raid.
    let m2 = c.mark();
    cmd(
        b,
        &c,
        "effect give @s minecraft:bad_omen 30 0",
        "commands.effect.give.success.single",
    )
    .await;
    step_window(b, &c, 60).await;
    let ev = c.events_since(m2);
    assert!(
        !effect_updates(&ev, me, bad_omen).is_empty(),
        "PRECONDITION: the second bad_omen ADD never arrived:\n{}",
        fmt_events(&ev)
    );
    assert!(
        effect_updates(&ev, me, raid_omen).is_empty(),
        "bad_omen converted although the raid is at max omen level 5:\n{}",
        fmt_events(&ev)
    );
    assert!(
        effect_removals(&ev, me, bad_omen).is_empty(),
        "the second bad_omen was removed without converting:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the same gate below the max — `BadOmenMobEffect.java:26`
/// converts while `raidOmenLevel < 5`. An absorbed amp-2 omen levels the
/// raid to 3, so a LATER Bad Omen DOES convert (and its expiry would absorb
/// again — `Raid.absorbRaidOmen` :263-278: level 3 + 0 + 1 = 4; the level
/// itself is not directly observable).
/// PATH: village → bad_omen amp 2 → conversion (fields asserted) → expiry
///   → raid created (level 3, bar ADD) → `effect give @s bad_omen 30 0` →
///   conversion window.
/// EXPECT: the first conversion preserves amp 2; after the raid exists at
///   level 3, the second bad_omen converts: a raid_omen update with
///   (amp 0, duration 600) — the second omen's own amplifier — and a
///   bad_omen removal.
/// WHY: the gate's `<` branch; the conversion fields follow the same
///   constructor/flags derivation as the amp-0 scenario.
/// DETECTS: a gate that only converts when no raid exists; amplifier
///   pass-through broken for non-zero amps.
/// LIMITS: the second conversion emits the two-row contract (ADD flags 14 —
/// the first Raid Omen expired, so the add is a fresh put — then the
/// CME-repair UPDATE flags 6, module doc); both are asserted. The
/// re-absorption level (3 + 0 + 1 = 4, `Raid.absorbRaidOmen`) is not
/// observable without a full victory cycle (the amp-2 level path is witnessed
/// by the victory scenario in `edge_raid_waves`).
async fn sc_bad_omen_below_max_raid_omen_level_converts_again(b: &Backend) {
    let c = village(b, "Omen5", Env::NIGHT_CREATIVE).await;
    let me = c.entity();
    let raid_omen = vanilla::mob_effect("raid_omen");
    let bad_omen = vanilla::mob_effect("bad_omen");
    let conv = bad_omen_converts(b, &c, 30, 2).await;
    let updates = effect_updates(&conv, me, raid_omen);
    assert_eq!(
        updates.len(),
        2,
        "PRECONDITION: the amp-2 conversion updates (ADD + CME-repair \
         UPDATE, module doc):\n{}",
        fmt_events(&conv)
    );
    assert_eq!(
        (updates[0].1, updates[0].2, updates[0].3),
        (2, 600, 14),
        "amp-2 conversion ADD fields (amp, duration, flags):\n{}",
        fmt_events(&conv)
    );
    assert_eq!(
        (updates[1].1, updates[1].2, updates[1].3),
        (2, 600, 6),
        "amp-2 CME-repair UPDATE fields (amp, duration, flags):\n{}",
        fmt_events(&conv)
    );
    let mark = c.mark();
    cmd(
        b,
        &c,
        "effect clear @s minecraft:raid_omen",
        "commands.effect.clear.specific.success.single",
    )
    .await;
    cmd(
        b,
        &c,
        "effect give @s minecraft:raid_omen 1 2",
        "commands.effect.give.success.single",
    )
    .await;
    step_until(b, &c, mark, 200, "raid boss bar ADD", |ev| {
        boss_hits(ev).iter().any(|h| h.op == 0)
    })
    .await;
    let m2 = c.mark();
    cmd(
        b,
        &c,
        "effect give @s minecraft:bad_omen 30 0",
        "commands.effect.give.success.single",
    )
    .await;
    step_until(
        b,
        &c,
        m2,
        60,
        "PRECONDITION: Bad Omen below max omen level converts again",
        |ev| {
            !effect_updates(ev, me, raid_omen).is_empty()
                && !effect_removals(ev, me, bad_omen).is_empty()
        },
    )
    .await;
    let ev = c.events_since(m2);
    let updates = effect_updates(&ev, me, raid_omen);
    assert_eq!(
        updates.len(),
        2,
        "exactly two raid_omen updates from the second conversion (ADD + \
         CME-repair UPDATE, module doc):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (updates[0].1, updates[0].2, updates[0].3),
        (0, 600, 14),
        "second conversion ADD fields (amp 0 pass-through, duration 600, \
         flags 14):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (updates[1].1, updates[1].2, updates[1].3),
        (0, 600, 6),
        "second conversion CME-repair UPDATE fields (amp, duration, \
         flags):\n{}",
        fmt_events(&ev)
    );
    assert!(
        !effect_removals(&ev, me, bad_omen).is_empty(),
        "the second bad_omen did not end:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    bad_omen_in_village_converts_to_raid_omen_preserving_amplifier / stock_bad_omen_in_village_converts_to_raid_omen_preserving_amplifier => sc_bad_omen_in_village_converts_to_raid_omen_preserving_amplifier();
    bad_omen_outside_village_never_converts_but_converts_on_return / stock_bad_omen_outside_village_never_converts_but_converts_on_return => sc_bad_omen_outside_village_never_converts_but_converts_on_return();
    bad_omen_on_peaceful_never_converts_but_converts_after_difficulty_reset / stock_bad_omen_on_peaceful_never_converts_but_converts_after_difficulty_reset => sc_bad_omen_on_peaceful_never_converts_but_converts_after_difficulty_reset();
    raid_omen_expiring_without_omen_position_starts_no_raid / stock_raid_omen_expiring_without_omen_position_starts_no_raid => sc_raid_omen_expiring_without_omen_position_starts_no_raid();
    bad_omen_at_max_raid_omen_level_does_not_convert / stock_bad_omen_at_max_raid_omen_level_does_not_convert => sc_bad_omen_at_max_raid_omen_level_does_not_convert();
    bad_omen_below_max_raid_omen_level_converts_again / stock_bad_omen_below_max_raid_omen_level_converts_again => sc_bad_omen_below_max_raid_omen_level_converts_again();
}
