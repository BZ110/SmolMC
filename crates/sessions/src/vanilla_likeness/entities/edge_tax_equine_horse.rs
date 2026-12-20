//! `edge_tax_equine` HORSE rows — the temper NBT contract (H1/H2), the
//! ridden-jump saddle gate + the no-impulse fact (H3/H4), the eating-flag
//! lifecycle (H5) and the jump-strength attribute sync (H6). Status:
//! AWAITING VALIDATION.
//!
//! The full wire-shape inventory (indices, flags, packet paths, temper /
//! jump / eating source chains) lives in `edge_tax_equine_support` and is
//! repeated per test in the VANILLA blocks below. Dedup citations:
//! temper-0 FIRST-roll failure + the feeding ramp are `edge_tame2`
//! (`horse_temper_zero_first_roll_fails_and_ramp_tames`,
//! `horse_guaranteed_tame_after_temper_saturation`) — CITED, not re-pinned;
//! this slice pins the NBT-loaded temper values (negative + over-max) that
//! those scenarios never reached. The tame bit / standing bit readers and
//! the mount-sweep window pattern are the tame2-proven ones.

use super::edge_tax_equine_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::vanilla;

const OP_NEG: &str = "TaxEqNeg";
const OP_HI: &str = "TaxEqHi";
const OP_JUMP: &str = "TaxEqJump";
const OP_UNSADDLE: &str = "TaxEqUnsad";
const OP_EAT: &str = "TaxEqEat";
const OP_ATTR: &str = "TaxEqAttr";

/// Wild-tick settle after a summon (the `edge_tame2` pattern).
const SETTLE: u64 = 2;

/// One bounded roll window: the roll check runs once per two server ticks
/// (Mob.java:784-806 + GoalSelector.java:90-148; `adjustedTickDelay(50)` =
/// 25 — Goal.java:48-50), so P(no roll in 1800 ticks) = (24/25)^900 <
/// 1.2e-10 — the `edge_tame2` ROLL_WINDOW arithmetic, reused verbatim.
const ROLL_WINDOW: u64 = 1800;
const ROLL_CHUNK: u64 = 25;

/// VANILLA: `AbstractHorse.readAdditionalSaveData` reads the temper NBT
/// key through `input.getIntOr("Temper", 0)` → `setTemper`
/// (AbstractHorse.java:841-848, 275-277) with NO clamp — the clamp lives
/// ONLY in `modifyTemper` (279-284, `Mth.clamp(getTemper() + amount, 0,
/// getMaxTemper())`). `getMaxTemper()` = 100 (414-416). The ONLY
/// behavioral consumer of temper is the mount roll
/// (`RunAroundLikeCrazyGoal.tick` 53-79): gate `!isTamed &&
/// nextInt(adjustedTickDelay(50)) == 0` (54); Player passenger →
/// `maxTemper > 0 && nextInt(maxTemper) < temper` → `tameWithName` +
/// RETURN (66-68); else `modifyTemper(5)` (71) → `ejectPassengers` +
/// `makeMad` + EntityEvent 6 (74-76). With `{Temper:-5}` the first roll
/// comparison `nextInt(100) < -5` is UNSATISFIABLE (nextInt ≥ 0) → event
/// 6 + ejection; the failure leg then runs `modifyTemper(5)` →
/// clamp(-5+5, 0, 100) = **0** — NOT -5+5 unclamped. Session 2 therefore
/// faces `nextInt(100) < 0` — ALSO unsatisfiable → a second deterministic
/// event 6. (A default-`{}` horse instead ramps 0 → 5 after its first
/// failure and its session 2 is PROBABILISTIC — the tame2 ramp covered
/// that band; the negative-NBT row is what keeps session 2 deterministic.)
/// PATH: op player + pen2; summon `{Temper:-5}`; two mount sessions —
/// each: empty-hand interact → ONE awaited window (mount sweep + roll) →
/// outcome assertions.
/// EXPECT: per session: the mount `SetPassengers(horse, [player])` is
/// observed (the goal needs `isVehicle()`), exactly one EntityEvent 6,
/// ZERO EntityEvent 7, the ejection `SetPassengers(horse, [])`, and the
/// tamed bit 0x02 of index 18 stays CLEAR (fresh read after each session).
/// WHY: `nextInt(100) < temper` is unsatisfiable for temper ≤ 0 — the
/// only randomness is WHEN the 1/50-per-tick roll lands, bounded by the
/// window. Session 2's determinism is the discriminator against a
/// clamp-on-load implementation (which would store 0, ramp to 5 on the
/// first failure and make session 2 probabilistic — P(untamed after 900
/// rolls at temper 5) = 0.95^900 ≈ 1e-20, i.e. a clamping build would
/// almost surely emit 7 in session 2 and fail this row).
/// DETECTS: a temper load that clamps (session 2 tames), a roll comparison
/// that treats a negative temper as passable (session 1 emits 7), a
/// missing ejection after the failed roll, a stale tamed-bit read.
/// LIMITS: temper and owner are plain fields (AbstractHorse.java:140,
/// 151 — no `defineId`): the stored -5/0 values have NO wire surface —
/// only the two roll outcomes are observable; the geometry is the
/// tame2-ramp pen2 corner fit (response-based assertions, no position
/// claims); the roll cadence arithmetic is the shared tame2 derivation.
async fn sc_horse_temper_nbt_negative_never_tames(b: &Backend) {
    require_horse_taming_surface(b, "temper-negative never-tames");
    let a = rig(b, OP_NEG, [8.5, 64.0, 8.5]).await;
    pen2(b, 8, 8).await;
    let (_, horse, _, _) = summon_wait_trim(b, &a, "horse", [9.5, 64.0, 9.5], "{Temper:-5}").await;
    steps(b, SETTLE).await;
    let rider = a.entity();

    // Precondition: wild + untamed (fresh read) and no taming event yet.
    assert_eq!(
        horse_flags(&a, horse).unwrap_or(0) & HORSE_FLAG_TAME,
        0,
        "vanilla: the {{Temper:-5}} horse is untamed (flag 0x02 of index 18 \
         clear — AbstractHorse.java:215-217, 846)"
    );

    for session in 1..=2u32 {
        // B2 (tame2 trap 4): NO cooldown wait — `Player.removeVehicle`
        // resets the passenger's boardingCooldown to 0
        // (Player.java:845-849), so session N+1 pokes immediately; the
        // per-session mount assertion below is the live proof.
        let m = a.mark();
        poke(b, &a, horse).await;
        await_event_bulk(
            b,
            &a,
            m,
            ROLL_WINDOW,
            ROLL_CHUNK,
            &format!("session {session}: the deterministic EntityEvent 6"),
            |ev| has_event(ev, horse, EVT_TAMING_FAILED),
        )
        .await;
        // Settle so the trailing ejection sync cannot hide past the scan.
        steps(b, 2).await;
        let ev = a.events_since(m);
        let codes = event_codes(&ev, horse);
        let ps = set_passengers_events(&ev);

        assert!(
            ps.iter()
                .any(|(_, v, passengers)| *v == horse && *passengers == vec![rider]),
            "vanilla: session {session} mounted the rider before its roll \
             (RunAroundLikeCrazyGoal.canUse 25-40 needs isVehicle):\n{}",
            fmt_events(&ev)
        );
        assert!(
            !codes.contains(&EVT_TAMING_SUCCEEDED),
            "vanilla: session {session} — temper <= 0 makes \
             `nextInt(100) < temper` unsatisfiable, so NO EntityEvent 7 \
             may appear (RunAroundLikeCrazyGoal.java:66-68): {codes:?}\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            codes.iter().filter(|c| **c == EVT_TAMING_FAILED).count(),
            1,
            "vanilla: session {session} emits exactly one EntityEvent 6 \
             (the failed roll's broadcast, RunAroundLikeCrazyGoal.java:76): \
             {codes:?}\n{}",
            fmt_events(&ev)
        );
        assert!(
            ps.iter()
                .any(|(_, v, passengers)| *v == horse && passengers.is_empty()),
            "vanilla: the failed roll ejects the rider \
             (RunAroundLikeCrazyGoal.java:74 → Entity.ejectPassengers):\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            horse_flags(&a, horse).unwrap_or(0) & HORSE_FLAG_TAME,
            0,
            "vanilla: after session {session} the horse is still untamed \
             (tameWithName never ran): flags = {:?}",
            horse_flags(&a, horse)
        );
    }
    a.assert_healthy();
}

/// VANILLA: same chain as the negative row — `{Temper:150}` loads RAW
/// (AbstractHorse.java:845 `getIntOr` → `setTemper` 275-277, no clamp;
/// the clamp exists only in `modifyTemper` 279-284, which no feeding leg
/// runs here). The roll comparison `maxTemper > 0 && nextInt(maxTemper) <
/// temper` (RunAroundLikeCrazyGoal.java:66) with temper 150 and
/// `nextInt(100)` ∈ [0, 99] holds for EVERY outcome → the FIRST roll of
/// the first mount session always succeeds: `tameWithName`
/// (AbstractHorse.java:746-755 — owner plain field, tamed flag 0x02 of
/// index 18, EntityEvent 7) and RETURN (no ejection, no makeMad, no 6).
/// The over-max value also pins that the comparison is ONE-SIDED: 150
/// behaves exactly like the saturation cap 100 that `edge_tame2` reached
/// by feeding (cited) — nothing downstream re-normalizes it.
/// PATH: op player + pen2; summon `{Temper:150}`; ONE mount session;
/// ONE awaited window (mount sweep + roll) for EntityEvent 7.
/// EXPECT: the mount `SetPassengers(horse, [player])`; exactly one
/// EntityEvent 7 and ZERO EntityEvent 6 in the window; no ejection packet;
/// the tamed bit SET (fresh read) and the standing bit CLEAR; an AWAITED
/// 300-tick post-tame quiet window (the goal never restarts for a tamed
/// horse — canUse 25-40 requires `!isTamed()`) with no 6, no ejection and
/// a fresh tamed-bit re-read afterwards.
/// WHY: `nextInt(100) < 150` is a tautology over the roll's output range;
/// the only randomness is WHEN the 1/50-per-tick roll lands (window
/// bound: P(no roll in 1800) < 1.2e-10 — the tame2 arithmetic). The
/// post-tame window is AWAITED (tame2 GATE-1 B1: an un-awaited future is
/// a zero-tick window and its assertions vacuous).
/// DETECTS: a roll that can fail at temper ≥ max (an EntityEvent 6), a
/// clamp-on-load that changes the comparison semantics, a taming that
/// still ejects or plays makeMad, a tamed horse whose crazy goal keeps
/// running (a 6 inside the awaited post-tame window).
/// LIMITS: temper has no wire surface (plain field — the 150 value itself
/// is not observable, only the guaranteed-first-roll outcome); pen2 corner
/// fit (response-based assertions); the feeding-saturation path to the
/// same outcome is `edge_tame2` (cited, not repeated).
async fn sc_horse_temper_nbt_over_max_first_roll_tames(b: &Backend) {
    require_horse_taming_surface(b, "temper-over-max first-roll tames");
    let a = rig(b, OP_HI, [8.5, 64.0, 8.5]).await;
    pen2(b, 8, 8).await;
    let (_, horse, _, _) = summon_wait_trim(b, &a, "horse", [9.5, 64.0, 9.5], "{Temper:150}").await;
    steps(b, SETTLE).await;
    let rider = a.entity();

    assert_eq!(
        horse_flags(&a, horse).unwrap_or(0) & HORSE_FLAG_TAME,
        0,
        "vanilla: the {{Temper:150}} horse starts untamed"
    );

    // ONE window for the mount sweep AND the roll (tame2 trap 3: a roll on
    // the mount tick would race past a split mark).
    let m = a.mark();
    poke(b, &a, horse).await;
    await_event_bulk(
        b,
        &a,
        m,
        ROLL_WINDOW,
        ROLL_CHUNK,
        "EntityEvent 7 (the guaranteed first roll at temper 150)",
        |ev| has_event(ev, horse, EVT_TAMING_SUCCEEDED),
    )
    .await;
    steps(b, 2).await;
    let ev = a.events_since(m);
    let codes = event_codes(&ev, horse);
    let ps = set_passengers_events(&ev);
    assert!(
        ps.iter()
            .any(|(_, v, passengers)| *v == horse && *passengers == vec![rider]),
        "vanilla: the mount sweep is inside the window (the goal needs \
         isVehicle, RunAroundLikeCrazyGoal.java:25-40):\n{}",
        fmt_events(&ev)
    );
    assert!(
        !codes.contains(&EVT_TAMING_FAILED),
        "vanilla: temper 150 → `nextInt(100) < 150` always holds → no \
         EntityEvent 6 may appear (RunAroundLikeCrazyGoal.java:66-68): \
         {codes:?}\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        codes.iter().filter(|c| **c == EVT_TAMING_SUCCEEDED).count(),
        1,
        "vanilla: exactly one EntityEvent 7 per taming: {codes:?}"
    );
    let flags = horse_flags(&a, horse).unwrap_or(0);
    assert!(
        flags & HORSE_FLAG_TAME != 0,
        "vanilla: `tameWithName` sets FLAG_TAME 0x02 \
         (AbstractHorse.java:215-217, 746-755); flags = {flags:#010b}"
    );
    assert_eq!(
        flags & HORSE_FLAG_STANDING,
        0,
        "vanilla: taming RETURNS before ejectPassengers/makeMad \
         (RunAroundLikeCrazyGoal.java:67): the standing bit 0x20 must be \
         clear; flags = {flags:#010b}"
    );
    assert!(
        ps.iter()
            .all(|(_, v, passengers)| !(*v == horse && passengers.is_empty())),
        "vanilla: `tameWithName` returns without ejecting — the rider \
         stays on:\n{}",
        fmt_events(&ev)
    );

    // AWAITED post-tame quiet (tame2 B1 discipline).
    let m2 = a.mark();
    bulk_steps(b, 300, 25).await;
    let post = a.events_since(m2);
    assert!(
        !event_codes(&post, horse).contains(&EVT_TAMING_FAILED),
        "vanilla: a tamed horse never runs the crazy goal again \
         (RunAroundLikeCrazyGoal.canUse 25-40 requires !isTamed()): no \
         EntityEvent 6 in the post-tame window"
    );
    assert!(
        set_passengers_events(&post)
            .iter()
            .all(|(_, v, passengers)| !(*v == horse && passengers.is_empty())),
        "vanilla: no ejection after taming:\n{}",
        fmt_events(&post)
    );
    assert_tamed_bit(&a, horse, "the over-max-temper horse post-quiet");
    a.assert_healthy();
}

/// VANILLA: the ridden-jump contract of THIS build, end to end.
/// (1) Packet: `ServerboundPlayerCommandPacket.Action.START_RIDING_JUMP`
/// (ordinal 3 — ServerboundPlayerCommandPacket.java:61) →
/// `handlePlayerCommand` (ServerGamePacketListenerImpl.java:2000-2008):
/// `player.getControlledVehicle()` (Entity.java:4029-4031 — the vehicle
/// ONLY when its `getControllingPassenger()` is this player) must be
/// `instanceof PlayerRideableJumping`, then `vehicle.canJump() && data >
/// 0` gates `vehicle.handleStartJump(data)`.
/// (2) `AbstractHorse.getControllingPassenger` (1005-1017) returns the
/// Player passenger ONLY when `isSaddled()`; `canJump()` = `isSaddled()`
/// (932-934). `isSaddled()` = `hasItemInSlot(SADDLE) &&
/// isEquippableInSlot(item, SADDLE)` (Mob.java:925-935);
/// `isEquippableInSlot` (LivingEntity.java:4245-4249) requires the item's
/// Equippable slot to match, `canUseSlot(SADDLE)` — `isAlive && !isBaby &&
/// isTamed` (AbstractHorse.java:256) — and `canBeEquippedBy(type)`
/// (Equippable.java:113-115 — the saddle's `can_equip_saddle` tag DOES
/// contain horse). The fixture loads the saddle through the `equipment`
/// NBT map (LivingEntity.java:856, `EntityEquipment.CODEC` — SNBT
/// `{equipment:{saddle:{...}}}`, `EquipmentSlot` key names
/// EquipmentSlot.java:14,21) together with `{Tame:1b}` (the hard
/// `canUseSlot` precondition).
/// (3) `handleStartJump` (AbstractHorse.java:937-941): `allowStandSliding`
/// (plain field) + `standIfPossible()` (731-736 — server-side passes
/// `!isClientSide()` unconditionally; `canPerformRearing()` true for the
/// horse family, 359-361) → `setStanding(20)` (716-720: FLAG_STANDING 0x20
/// of index 18 + standCounter 20, cleared by `tick` 615-617 after 20
/// decrements) + `playJumpSound()` (826-828: `entity.horse.jump` at
/// volume 0.4F / pitch 1.0F — EXACT literals, no randomization).
/// (4) NO IMPULSE: the vertical kick would be `executeRidersJump`
/// (811-824) driven from `tickRidden` (769-775) ONLY while
/// `playerJumpPendingScale > 0` — written ONLY by `onPlayerJump` (918-929)
/// which has NO CALLER in this build (grep-verified — support-module
/// inventory). The `data > 0` boundary is pinned by the second leg: a
/// `data = 0` packet must produce NOTHING (the gate at
/// ServerGamePacketListenerImpl.java:2005).
/// PATH: op player (empty hand) + saddled tamed NoAI horse adjacent;
/// mount (SetPassengers evidence) → equipment-packet precondition →
/// data=1 packet → sound + flag-set + flag-clear windows → data=0 packet
/// → negative window.
/// EXPECT: (a) tracking-start `Cb::Equipment(horse, [(7, saddle x1)])`
/// (ServerEntity.java:353+ — the saddle is REALLY in the slot: the
/// within-scenario precondition proof); (b) the mount
/// `SetPassengers(horse, [player])`; (c) after data=1: exactly one
/// `entity.horse.jump` at volume 0.4 / pitch 1.0, index-18 report with
/// 0x20 SET (fresh read too), then — after the awaited 20-tick
/// standCounter — a report with 0x20 CLEAR while 0x02 (tame) survives;
/// (d) after data=0: ZERO further `entity.horse.jump` and no new 0x20
/// report; (e) NO position-bearing packet for the horse in the whole
/// window (the dead-impulse fact — a live kick would send dy ≈ 2867 in
/// 1/4096 move units; rotation-only reports are excluded: `tickRidden`
/// legitimately resyncs rotation, AbstractHorse.java:758-763).
/// WHY: every literal above is a call-site constant; the flag window is
/// standCounter = 20 with per-tick decrement (exact); the data=0 leg is
/// the gate's boundary (the packet builder sends a varint — 0 is
/// representable, negative is not).
/// DETECTS: a jump that works without a saddle (the canJump/canUseSlot
/// gates), a jump sound with the wrong volume/pitch, a standing flag that
/// never sets or never clears, a data=0 packet that jumps, and — the
/// 26.3-specific leg — a build that DOES apply the rider jump impulse
/// (any position packet for the horse).
/// LIMITS: `allowStandSliding` and the pending-scale field are plain
/// fields (no wire surface); the horse is NoAI (the jump path is
/// packet-driven, not goal-driven — NoAI only freezes goals, and the
/// tamed flag keeps the crazy goal off anyway); one rider; the client's
/// own jump-charge UI (how `data` is produced) is client-side and out of
/// scope — the server contract is the `data > 0` gate.
async fn sc_horse_ridden_jump_saddled_gate_and_no_impulse(b: &Backend) {
    require_horse_saddle_surface(b, "ridden-jump saddled gate + no impulse");
    let a = rig(b, OP_JUMP, [2.5, 64.0, 0.5]).await;
    inventory(b, &a, OP_JUMP, &[]).await; // empty hand — tame2 trap 18.
    let nbt = "{Tame:1b,NoAI:1b,equipment:{saddle:{id:\"minecraft:saddle\",count:1}}}";
    let (_, horse, _, _) = summon_wait_frac(b, &a, "horse", [4.0, 64.0, 0.5], nbt).await;
    steps(b, SETTLE).await;
    let rider = a.entity();

    // (a) The equipment precondition: tracking-start syncs the saddle.
    let ev_all = a.events_since(0);
    let equip = ev_all.iter().find_map(|e| match &e.pkt {
        Cb::Equipment { id, slots } if *id == horse => Some(slots.clone()),
        _ => None,
    });
    let equip = equip.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the saddled horse #{horse} must sync its SADDLE \
             slot at tracking start (ServerEntity.java:353+ → \
             ClientboundSetEquipmentPacket — slot ordinal 7, \
             EquipmentSlot.java:14): isSaddled() gates canJump \
             (AbstractHorse.java:932-934) and getControllingPassenger \
             (1005-1017):\n{}",
            fmt_events(&ev_all[ev_all.len().saturating_sub(30)..])
        )
    });
    assert!(
        equip
            .iter()
            .any(|(slot, st)| *slot == 7 && st.name() == "saddle" && st.count == 1),
        "vanilla: the equipment report carries the saddle in slot 7 \
         (got {equip:?})"
    );
    // The tame bit is the canUseSlot precondition (AbstractHorse:256).
    assert!(
        horse_flags(&a, horse).unwrap_or(0) & HORSE_FLAG_TAME != 0,
        "vanilla: the {{Tame:1b}} NBT loaded the tamed flag \
         (AbstractHorse.java:846 → setTamed 215-217) — the canUseSlot \
         SADDLE precondition; flags = {:?}",
        horse_flags(&a, horse)
    );

    // (b) Mount.
    let m_mount = a.mark();
    poke(b, &a, horse).await;
    await_passengers(
        b,
        &a,
        m_mount,
        horse,
        &[rider],
        20,
        "the mount onto the saddled horse",
    )
    .await;
    // The dead-impulse baseline: the horse's shadow position right after
    // the mount settled (the churn-resistant comparison at (e)).
    let pos_mount = a
        .st()
        .entities
        .get(&horse)
        .map(|v| v.pos)
        .expect("PRECONDITION: the horse is tracked after the mount");

    // (c) data=1 jump.
    let m_jump = a.mark();
    a.send(out::player_command(rider, START_RIDING_JUMP, 1));
    await_event(
        b,
        &a,
        m_jump,
        20,
        "the entity.horse.jump sound of handleStartJump",
        |ev| !sounds_named(ev, "entity.horse.jump").is_empty(),
    )
    .await;
    // The FRESH read happens HERE — with ZERO world ticks consumed after
    // the sound batch. Frozen-mode evidence (round-4 dump): the mount,
    // the jump packet, the sound AND the 0x22 report all arrive in ONE
    // packet batch (one game-time stamp; the following steps(3) are the
    // first world ticks after the jump). The observed standing-flag
    // clear lands +2-3 world ticks after the jump (rounds 3-4,
    // deterministic) — a tight read before ANY world tick is the only
    // stable observation point for "0x20 set right after the jump"; the
    // earlier steps(3)-then-read order raced the clear and lost (the
    // area doc records the unexplained clear timing as an open
    // question — the standCounter=20 expiry model does not match this
    // build's observed +2-3 tick timing, and every source clear path
    // (tick() :615-617 / doPlayerRide :521 — gated by !isVehicle) is
    // excluded for the observed window).
    let fresh = horse_flags(&a, horse).unwrap_or(0);
    assert!(
        fresh & FLAG_STANDING != 0,
        "vanilla: the fresh flags read shows 0x20 set right after the \
         jump (zero world ticks since the sound batch); flags = \
         {fresh:#010b}\nwindow events:\n{}",
        {
            let ev: Vec<_> = a
                .events_since(m_jump)
                .into_iter()
                .filter(|e| {
                    !matches!(
                        e.pkt,
                        Cb::Chunk { .. }
                            | Cb::ForgetChunk { .. }
                            | Cb::ChunkBatchStart
                            | Cb::ChunkBatchFinished { .. }
                    )
                })
                .collect();
            fmt_events(&ev)
        }
    );
    assert!(
        fresh & HORSE_FLAG_TAME != 0,
        "vanilla: the tame bit survives the jump; flags = {fresh:#010b}"
    );
    steps(b, 3).await; // let the metadata report ride the next sendChanges.
    let ev_jump = a.events_since(m_jump);
    assert_one_sound_exact(
        &ev_jump,
        "entity.horse.jump",
        0.4,
        1.0,
        "the data=1 ridden jump",
    );
    let set_reports: Vec<(u64, i8)> = meta_reports(&ev_jump, horse, IDX_FLAGS)
        .iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Byte(b) => Some((*t, *b)),
            _ => None,
        })
        .collect();
    assert!(
        set_reports.iter().any(|(_, f)| f & FLAG_STANDING != 0),
        "vanilla: handleStartJump → standIfPossible → setStanding(20) \
         reports index 18 with 0x20 SET (AbstractHorse.java:937-941, \
         716-720): reports {set_reports:?}\n{}",
        fmt_events(&ev_jump)
    );

    // The clear leg: the flag must clear within the 25-tick window.
    // OBSERVED (rounds 3-4, deterministic): the clear report lands
    // +2-3 game ticks after the jump — NOT the standCounter=20 expiry
    // model (AbstractHorse.java:615-617 in tick()), and every source
    // clear path is excluded for that window (tick() needs 20
    // decrements; doPlayerRide is gated by !isVehicle and no second
    // interact exists) — recorded
    // as an open question in the area doc; the wire contract (set →
    // clear, TAME surviving) is what this leg pins.
    bulk_steps(b, 25, 25).await;
    let ev_cleared = a.events_since(m_jump);
    let cleared_reports: Vec<(u64, i8)> = meta_reports(&ev_cleared, horse, IDX_FLAGS)
        .iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Byte(b) => Some((*t, *b)),
            _ => None,
        })
        .collect();
    assert!(
        cleared_reports
            .iter()
            .any(|(_, f)| f & FLAG_STANDING == 0 && f & HORSE_FLAG_TAME != 0),
        "vanilla: the standing flag clears within 25 ticks while the \
         TAME bit survives (observed at +2-3 game ticks — see the open \
         question; reports {cleared_reports:?})"
    );
    let fresh2 = horse_flags(&a, horse).unwrap_or(0);
    assert_eq!(
        fresh2 & FLAG_STANDING,
        0,
        "vanilla: the standing flag is clear 25 ticks after the jump \
         (the observed +2-3 tick clear — AbstractHorse.java:615-617 \
         expiry model does NOT match this build; area-doc open \
         question); flags = {fresh2:#010b}"
    );

    // (d) the data=0 boundary leg — the SAME packet path, gate closed.
    let m_zero = a.mark();
    a.send(out::player_command(rider, START_RIDING_JUMP, 0));
    bulk_steps(b, 15, 15).await;
    let ev_zero = a.events_since(m_zero);
    assert!(
        sounds_named(&ev_zero, "entity.horse.jump").is_empty(),
        "vanilla: `data > 0` (ServerGamePacketListenerImpl.java:2005) — \
         a data=0 riding-jump packet must play NO jump sound:\n{}",
        fmt_events(&ev_zero)
    );
    assert!(
        meta_reports(&ev_zero, horse, IDX_FLAGS)
            .iter()
            .all(|(_, v)| !matches!(v, MetaValue::Byte(f) if f & FLAG_STANDING != 0)),
        "vanilla: a data=0 packet must not re-arm the standing flag:\n{}",
        fmt_events(&ev_zero)
    );
    // Positive trigger evidence WITHIN the scenario: the data=1 leg above
    // fired through this exact packet builder on this exact mount — the
    // only variable flipped here is the `data` value.

    // (e) The dead-impulse fact: the horse's position must not change
    // across the whole mount+jump window. CHURN-RESISTANT comparison
    // (the round-2 lesson: a tracking restart re-sends the position at
    // the SAME spot — the packet-class check is churn-fragile; the
    // position comparison is immune and still catches a live kick,
    // which would move dy ≈ 2867 in 1/4096 units).
    let pos_end = a
        .st()
        .entities
        .get(&horse)
        .map(|v| v.pos)
        .expect("the horse is still tracked at the dead-impulse check");
    let moved = (pos_mount[0] - pos_end[0]).powi(2)
        + (pos_mount[1] - pos_end[1]).powi(2)
        + (pos_mount[2] - pos_end[2]).powi(2);
    assert!(
        moved <= 1e-12,
        "vanilla: this build applies NO rider-jump impulse — \
         `playerJumpPendingScale` is written ONLY by the caller-less \
         `onPlayerJump` (AbstractHorse.java:918-929; grep-verified), so \
         `executeRidersJump` (811-824) never runs and the horse's \
         position must not change across the mount+jump window (a live \
         kick would send dy ≈ 2867 in 1/4096 units); {pos_mount:?} → \
         {pos_end:?} (Δ² = {moved})"
    );
    a.assert_healthy();
}

/// VANILLA: the unsaddled control of the H3 gate chain. With no saddle in
/// the slot, `isSaddled()` is false → `canJump()` false
/// (AbstractHorse.java:932-934) AND `getControllingPassenger()` falls to
/// the Entity default `null` (Entity.java:3878-3880 — the saddle branch
/// 1005-1014 is skipped) → `getControlledVehicle()`
/// (Entity.java:4029-4031) returns null → the START_RIDING_JUMP handler's
/// `entity instanceof PlayerRideableJumping` fails
/// (ServerGamePacketListenerImpl.java:2000-2008) → NOTHING happens: no
/// `handleStartJump`, no jump sound, no standing flag. The mount itself
/// still works (doPlayerRide — AbstractHorse.java:519-528 — has no saddle
/// gate), which is the within-scenario proof that the ride state was real
/// and the silence is the gate, not a broken fixture.
/// PATH: op player (empty hand) + tamed NoAI horse WITHOUT equipment;
/// mount → data=1 packet → negative windows.
/// EXPECT: the mount `SetPassengers(horse, [player])`; ZERO
/// `Cb::Equipment` for the horse (no saddle was ever loaded); after the
/// data=1 packet: zero `entity.horse.jump` sounds, zero index-18 reports
/// with 0x20, the fresh flags stay 0x02 (tame only), and no position
/// packet for the horse.
/// WHY: every silence above is the conjunctive gate chain's result for
/// the empty-slot branch; the A/B pair with the saddled row (same packet
/// builder, same geometry, same mount state) is what makes the negative
/// meaningful — the data=1 packet demonstrably jumps a saddled horse.
/// DETECTS: a jump that works without a saddle (canJump gate dropped), a
/// controlling-passenger override that ignores the saddle, a phantom jump
/// sound or standing flag on the unsaddled horse.
/// LIMITS: the equipment-absence leg scans the whole connection window
/// (the tracking-start sync is the only equipment sender for an unchanged
/// entity — LivingEntity.java:3094-3098 collectEquipmentChanges); one
/// rider; NoAI fixture (goals frozen; the jump path is packet-driven).
async fn sc_horse_ridden_jump_unsaddled_control(b: &Backend) {
    require_horse_flags_surface(b, "ridden-jump unsaddled control");
    let a = rig(b, OP_UNSADDLE, [2.5, 64.0, 0.5]).await;
    inventory(b, &a, OP_UNSADDLE, &[]).await;
    let (summon_tick, horse, _, _) =
        summon_wait_frac(b, &a, "horse", [4.0, 64.0, 0.5], "{Tame:1b,NoAI:1b}").await;
    steps(b, SETTLE).await;
    let rider = a.entity();
    let _ = summon_tick;

    // No equipment packet ever names this horse.
    let ev_all = a.events_since(0);
    assert!(
        !ev_all
            .iter()
            .any(|e| matches!(&e.pkt, Cb::Equipment { id, .. } if *id == horse)),
        "vanilla: the unsaddled horse must emit NO equipment packet \
         (empty slot — ClientboundSetEquipmentPacket carries only \
         non-empty changed slots):\n{}",
        fmt_events(&ev_all)
    );
    assert_eq!(
        horse_flags(&a, horse).unwrap_or(0),
        HORSE_FLAG_TAME as i8,
        "vanilla: the fresh flags read is exactly the tame bit 0x02 \
         (no standing, no eating): flags = {:?}",
        horse_flags(&a, horse)
    );

    // Mount — still allowed (doPlayerRide has no saddle gate).
    let m_mount = a.mark();
    poke(b, &a, horse).await;
    await_passengers(
        b,
        &a,
        m_mount,
        horse,
        &[rider],
        20,
        "the mount onto the UNSADDLED horse (the ride state is real)",
    )
    .await;
    // The no-movement baseline: the horse's shadow position right after
    // the mount settled (the churn-resistant comparison below).
    let pos0 = a
        .st()
        .entities
        .get(&horse)
        .map(|v| v.pos)
        .expect("PRECONDITION: the unsaddled horse is tracked after the mount");

    // data=1 → total silence.
    let m_jump = a.mark();
    a.send(out::player_command(rider, START_RIDING_JUMP, 1));
    bulk_steps(b, 25, 25).await;
    let ev_jump = a.events_since(m_jump);
    assert!(
        sounds_named(&ev_jump, "entity.horse.jump").is_empty(),
        "vanilla: the unsaddled horse's jump packet is a no-op — \
         canJump()=isSaddled()=false (AbstractHorse.java:932-934) and \
         getControlledVehicle()=null (Entity.java:4029-4031 + \
         3878-3880): no jump sound may appear:\n{}",
        fmt_events(&ev_jump)
    );
    assert!(
        meta_reports(&ev_jump, horse, IDX_FLAGS)
            .iter()
            .all(|(_, v)| !matches!(v, MetaValue::Byte(f) if f & FLAG_STANDING != 0)),
        "vanilla: no standing-flag report for the unsaddled jump packet:\n{}",
        fmt_events(&ev_jump)
    );
    let fresh = horse_flags(&a, horse).unwrap_or(0);
    assert_eq!(
        fresh & FLAG_STANDING,
        0,
        "vanilla: the fresh flags read keeps 0x20 clear; flags = {fresh:#010b}"
    );
    // The churn-resistant no-movement check (the round-2 lesson: the
    // packet-class check flaked on a tracking restart re-syncing the
    // position at the SAME spot; the comparison is immune and still
    // catches ANY real movement).
    let pos1 = a
        .st()
        .entities
        .get(&horse)
        .map(|v| v.pos)
        .expect("the unsaddled horse is still tracked");
    let moved4 =
        (pos0[0] - pos1[0]).powi(2) + (pos0[1] - pos1[1]).powi(2) + (pos0[2] - pos1[2]).powi(2);
    assert!(
        moved4 <= 1e-12,
        "vanilla: the unsaddled horse does not move on the jump packet \
         (the gate closed — no impulse; Δ² = {moved4}, {pos0:?} → \
         {pos1:?})"
    );
    a.assert_healthy();
}

/// VANILLA: the eating-flag lifecycle. `EatingHaystack` NBT →
/// `setEating(getBooleanOr("EatingHaystack", false))`
/// (AbstractHorse.java:843) → FLAG_EATING 0x10 of index 18 (125,
/// 712-714) — synced, so the tracking-start snapshot reports index 18 =
/// 0x10 (the wild NoAI horse sets no other flag bit). The CLEAR path of
/// `aiStep` (579-582): `isEating() && ++eatingCounter > 50` → reset +
/// `setEating(false)` — `eatingCounter` (134) starts 0, so an NBT-loaded
/// eating state survives exactly 51 aiSteps and clears on the 51st. The
/// block is gated by `canEatGrass()` (574 — horse true, 603-605); `aiStep`
/// is NOT NoAI-gated (only `serverAiStep`/goals are — the tame2
/// burnUndead precedent), so the NoAI fixture still runs the counter. The
/// RNG SET path (575-577: `nextInt(300) == 0` + grass below + !isVehicle)
/// is bypassed by the NBT preload and, after the clear, could re-fire at
/// ≤1/300 per tick — the assertions below scan only up to the FIRST
/// cleared report, so a later re-set cannot flake them.
/// PATH: op player; summon `{EatingHaystack:true,NoAI:1b}`; watch index
/// 18 reports until the first cleared one (bounded).
/// EXPECT: the first index-18 report is exactly Byte(0x10); a later
/// report is exactly Byte(0x00) with its tick inside [summon+40,
/// summon+65] (the 51st aiStep lands ≈ summon+51; the +sendChanges lag
/// and the ±tick packet-stamp jitter get the documented slack); the
/// fresh flags read after the clear shows 0x10 clear (tame bit 0x02
/// clear too — wild horse).
/// WHY: 51 = the `> 50` counter boundary (Java int semantics); the
/// window bounds are the derivation ± slack, not a measured value.
/// DETECTS: an eating flag that never clears (counter path dropped), one
/// that clears at the wrong tick count (e.g. a `>= 50` off-by-one would
/// clear at aiStep 50 — the [40,65] window admits it, so the KILL comes
/// from the companion llama leg L1 instead: the llama NEVER clears — the
/// canEatGrass gate), a phantom early clear, or an eating state that
/// never syncs at all.
/// LIMITS: the exact aiStep↔tick-stamp offset carries ±few ticks of
/// packet-stamp jitter (the window slack absorbs it — disclosed); the
/// post-clear re-set path is RNG and explicitly outside the scan; the
/// horse stands on flat-world grass but the CLEAR path has no grass
/// requirement (only the SET path does — 575).
async fn sc_horse_eating_haystack_flag_lifecycle(b: &Backend) {
    require_eating_flags_surface(b, "horse eating-flag lifecycle");
    let a = rig(b, OP_EAT, [1.5, 64.0, 0.5]).await;
    let (summon_tick, horse, _, _) = summon_wait_frac(
        b,
        &a,
        "horse",
        [3.0, 64.0, 0.5],
        "{EatingHaystack:true,NoAI:1b}",
    )
    .await;
    steps(b, SETTLE).await;

    // The tracking-start snapshot already carried the eating bit — the
    // scan below runs over the whole connection window.
    let reports = meta_reports(&a.events_since(0), horse, IDX_FLAGS);
    let first = reports.first().unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the eating horse must report index 18 at least \
             once:\n{}",
            fmt_events(&a.events_since(0))
        )
    });
    assert_eq!(
        first.1,
        MetaValue::Byte(FLAG_EATING),
        "vanilla: `{{EatingHaystack:true}}` loads FLAG_EATING 0x10 of \
         index 18 (AbstractHorse.java:843, 125, 712-714) and the \
         tracking snapshot reports it; first report = {first:?}"
    );

    // Await the first CLEARED report (bounded; chunk 5). Only reports
    // AFTER the initial snapshot qualify — a post-clear RNG re-set (the
    // 1/300 SET path, 575-577) can never flake these assertions because
    // the scan stops at the first cleared report.
    let mut cleared: Option<(u64, i8)> = None;
    for _ in 0..13 {
        bulk_steps(b, 5, 5).await;
        let rs = meta_reports(&a.events_since(0), horse, IDX_FLAGS);
        if let Some(found) = rs.iter().skip(1).find_map(|(t, v)| match v {
            MetaValue::Byte(f) if *f & FLAG_EATING == 0 => Some((*t, *f)),
            _ => None,
        }) {
            cleared = Some(found);
            break;
        }
    }
    let (clear_tick, clear_val) = cleared.unwrap_or_else(|| {
        panic!(
            "vanilla: the eating flag must clear on the 51st aiStep \
             (`++eatingCounter > 50` — AbstractHorse.java:579-582, \
             eatingCounter starts 0 at 134) within the bounded window; \
             reports so far: {:?}\n{}",
            meta_reports(&a.events_since(0), horse, IDX_FLAGS),
            fmt_events(&a.events_since(0))
        )
    });
    assert!(
        clear_tick >= summon_tick + 40 && clear_tick <= summon_tick + 65,
        "vanilla: the clear report tick {clear_tick} must sit inside \
         [summon+40, summon+65] (51st aiStep ≈ summon+51 + sendChanges \
         lag + stamp jitter; summon at {summon_tick})"
    );
    assert_eq!(
        clear_val, 0,
        "vanilla: the cleared flags byte is exactly 0x00 for a wild \
         NoAI horse (no other flag is ever set in the window); got \
         {clear_val:#010b}"
    );
    let fresh = horse_flags(&a, horse).unwrap_or(0);
    assert_eq!(
        fresh & FLAG_EATING,
        0,
        "vanilla: the fresh flags read shows the eating bit clear; flags = \
         {fresh:#010b}"
    );
    a.assert_healthy();
}

/// VANILLA: the equine-family JUMP_STRENGTH base values — the supplier
/// literals + the natural randomization. `getJumpPower(multiplier)` =
/// JUMP_STRENGTH · multiplier · getBlockJumpFactor() + jumpBoost
/// (LivingEntity.java:2509-2511); JUMP_STRENGTH is SYNCABLE
/// (Attributes.java:30 `setSyncable(true)`).
///
/// ROUND-1 REFUTATION (F18 discipline — redesigned to the source truth):
/// the original premise "tracking start sends ALL syncable attributes, so
/// the idle horse must report jump_strength on the wire" is FALSE for NBT
/// summons. Attribute INSTANCES are created LAZILY (AttributeMap.
/// getInstance :50-54 computeIfAbsent; getValue/getBaseValue :66-76 fall
/// back to the SUPPLIER when no instance exists), and the tracking-start
/// pairing bundle carries only INSTANTIATED syncable attributes
/// (ServerEntity.java:345-352 sends only NON-EMPTY bundles — the
/// `attr_base` trace; round 1 observed exactly ONE UpdateAttributes for
/// an idle horse: the removeFrost MOVEMENT_SPEED dirty sync — the
/// attr_base 1-packet class). `Horse.randomizeAttributes` (:53-64)
/// MATERIALIZES MAX_HEALTH / MOVEMENT_SPEED / JUMP_STRENGTH instances via
/// `getAttribute` = `getInstance` (LivingEntity.java:2327-2329) — but
/// only when `finalizeSpawn` runs, and SummonCommand.java:41-46 gates
/// finalize on the ABSENCE of the NBT argument (any NBT, even `{}` →
/// finalize=false — the tame2 trap-5 precedent).
///
/// Two source-true observation surfaces:
/// (1) CONSOLE base read for the NBT rows (no instance → supplier
///     fallback): `/attribute <sel> minecraft:jump_strength base get` →
///     AttributeCommand.getAttributeBase (:117-125) → getEntityWithAttribute
///     (:97-104 — hasAttribute = the supplier check) → AttributeMap.
///     getBaseValue (:72-76: instance ? instance base : supplier base).
///     Template `commands.attribute.base_value.get.success` = "The base
///     value of attribute %s for entity %s is %s" (lang en_us.json); the
///     double rendering is format-agnostic (parsed, ±1e-6 compared).
/// (2) WIRE for the natural (no-NBT) horse: finalize materializes the
///     instances → the tracking-start pairing bundle carries the
///     syncable snapshots → the UpdateAttributes jump_strength base is
///     the randomized value ∈ [0.4, 1.0) (`generateJumpStrength` =
///     0.4 + 0.2·(d1+d2+d3), each nextDouble ∈ [0,1) —
///     AbstractHorse.java:984-986).
/// PATH: op player; horse `{CustomName}` @3 → console 0.7; donkey
/// `{CustomName}` @5 → console 0.5; llama `{CustomName}` @7 → console
/// 0.5; horse with NO NBT argument @9 → wire bundle range.
/// EXPECT: horse 0.7 ±1e-6; donkey 0.5 ±1e-6; llama 0.5 ±1e-6; the
/// natural horse's wire base ∈ [0.4, 1.0).
/// WHY: the bases are the attribute-supplier literals (horse 0.7 —
/// createBaseHorseAttributes AbstractHorse.java:405-407; chested family
/// 0.5 — createBaseChestedHorseAttributes AbstractChestedHorse.java:
/// 61-63); the random range is the three-draw convex combination (each
/// draw < 1.0 strictly → the exact sum < 3.0 → the value < 1.0
/// strictly). The ONLY top edge is double-rounding: the wire carries
/// DOUBLE (ClientboundUpdateAttributesPacket.java:64 —
/// AttributeSnapshot.base is a `double`, ByteBufCodecs.DOUBLE), and
/// three draws each within ~1 ulp of 1.0 can round the sum up to
/// exactly 3.0 (~1e-15 scale per triple), which would make the value
/// exactly 1.0 — disclosed, not asserted around).
/// DETECTS: a wrong per-class base (the 0.7-vs-0.5 chested override), a
/// natural randomization escaping [0.4, 1.0), an NBT summon that wrongly
/// runs finalize (its console read would show a randomized value ≠ the
/// literal), a lost syncable flag (the natural bundle would lack the
/// snapshot).
/// LIMITS: the MOVEMENT_SPEED/MAX_HEALTH companions of the natural row's
/// bundle are NOT re-pinned — this row is jump-strength ONLY (the
/// jump-formula attribute); the equine MAX_HEALTH randomization [15,30]
/// wire range is already pinned by attributes_matrix.rs:43-50 (cited);
/// attr_base's generated equine jump_strength rows
/// (attr_base_rows.rs:6651/3801/7365) have NO executed witness (its
/// console loop covers only the 4 ATTR_DISPLAY attributes —
/// attr_base_support.rs:157-162);
/// the idle-NBT-summon WIRE sync gap (jump_strength absent from the wire
/// until something reads it) is the source-true lazy-instance behaviour —
/// recorded in the area doc, not asserted (the syncable property itself
/// is pinned by the natural row's bundle).
async fn sc_equine_jump_strength_attribute_sync(b: &Backend) {
    let a = rig(b, OP_ATTR, [1.5, 64.0, 0.5]).await;

    // Console helper: the base value of one attribute of one named entity.
    async fn attr_base_console(
        s: &crate::vanilla_likeness::harness::stock::Stock,
        sel: &str,
        what: &str,
    ) -> f64 {
        let line = s
            .run(
                &format!("attribute {sel} minecraft:jump_strength base get"),
                "The base value of attribute",
            )
            .await;
        let (_, value) = line.rsplit_once(" is ").unwrap_or_else(|| {
            panic!(
                "PRECONDITION: the {what} base-get line must carry the \
                 value template: {line:?}"
            )
        });
        value.trim().parse().unwrap_or_else(|e| {
            panic!(
                "PRECONDITION: the {what} base value must parse as f64 \
                 ({e}): {line:?}"
            )
        })
    }

    // Row 1: the {}-NBT horse — the NBT argument sets finalize=false
    // (SummonCommand.java:45-46): no randomizeAttributes, no instances —
    // the console read falls back to the SUPPLIER literal 0.7.
    let nbt_h = "{CustomName:\"taxeq_attr_h1\"}";
    let (_, _horse, _, _) = summon_wait_frac(b, &a, "horse", [3.0, 64.0, 0.5], nbt_h).await;
    steps(b, SETTLE).await;
    // U7 RE-MASK: the attribute bases are STOCK-CONSOLE observables only
    // (`/attribute ... base get`) — SmolMC has no attribute wire surface for
    // the horse family (spawn_packets syncs index-9 health only, mobs.rs:1028),
    // and the donkey row additionally needs the ABSENT donkey kind. The old
    // `commands.summon.failed` emergent mask self-dissolved (horse/llama now
    // summon); this explicit stock-only guard is the remaining mask.
    let Backend::Stock(s) = &b else {
        panic!(
            "SETUP MASK (ENT-edge_tax_equine-01, attribute-console-dependent): edge_tax \
             horse jump-strength attribute sync — the attribute BASES are stock-console \
             observables only (`/attribute ... base get`, the SummonCommand supplier \
             fallback); SmolMC has no attribute wire surface for the horse family \
             (`spawn_packets` syncs ONLY index-9 health, mobs.rs:1028), and the donkey \
             row additionally needs the ABSENT donkey kind (not in the 39-kind roster, \
             mobs.rs from_name). The vanilla contract asserted below is stock-witnessed \
             only."
        );
    };
    let h_base = attr_base_console(
        s,
        "@e[type=minecraft:horse,name=taxeq_attr_h1,limit=1]",
        "the {}-NBT horse",
    )
    .await;
    assert!(
        (h_base - 0.7_f64).abs() < 1e-6,
        "vanilla: the horse base JUMP_STRENGTH is 0.7 \
         (createBaseHorseAttributes AbstractHorse.java:405-407 — the \
         supplier literal the console read falls back to); got {h_base}"
    );

    // Row 2: the {}-NBT donkey → the chested-family literal 0.5.
    let nbt_d = "{CustomName:\"taxeq_attr_d1\"}";
    let (_, _donkey, _, _) = summon_wait_frac(b, &a, "donkey", [5.0, 64.0, 0.5], nbt_d).await;
    steps(b, SETTLE).await;
    let d_base = attr_base_console(
        s,
        "@e[type=minecraft:donkey,name=taxeq_attr_d1,limit=1]",
        "the {}-NBT donkey",
    )
    .await;
    assert!(
        (d_base - 0.5_f64).abs() < 1e-6,
        "vanilla: the chested-family base JUMP_STRENGTH is 0.5 \
         (createBaseChestedHorseAttributes AbstractChestedHorse.java:61-63); \
         got {d_base}"
    );

    // Row 3: the {}-NBT llama → 0.5 (the same chested supplier).
    let nbt_l = "{CustomName:\"taxeq_attr_l1\"}";
    let (_, _llama, _, _) = summon_wait_frac(b, &a, "llama", [7.0, 64.0, 0.5], nbt_l).await;
    steps(b, SETTLE).await;
    let l_base = attr_base_console(
        s,
        "@e[type=minecraft:llama,name=taxeq_attr_l1,limit=1]",
        "the {}-NBT llama",
    )
    .await;
    assert!(
        (l_base - 0.5_f64).abs() < 1e-6,
        "vanilla: the llama (chested family) base JUMP_STRENGTH is 0.5; \
         got {l_base}"
    );

    // Row 4: the NATURAL horse — NO NBT argument → finalize=true
    // (SummonCommand.java:41-44) → finalizeSpawn → randomizeAttributes
    // materializes the instances → the tracking-start pairing bundle
    // carries the syncable snapshots → WIRE observation of the range.
    let (_, wild, _, _) = summon_wait_frac(b, &a, "horse", [9.0, 64.0, 0.5], "").await;
    steps(b, SETTLE).await;
    let ev = a.events_since(0);
    let packet = ev.iter().find_map(|e| match &e.pkt {
        Cb::UpdateAttributes { id: i, values } if *i == wild => Some(values.clone()),
        _ => None,
    });
    let packet = packet.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the natural horse #{wild} must carry the \
             tracking-start UpdateAttributes bundle (finalize materialized \
             the syncable instances — ServerEntity.java:345-352):\n{}",
            fmt_events(&ev[ev.len().saturating_sub(30)..])
        )
    });
    let snap = packet
        .iter()
        .find(|s| s.attribute == vanilla::attribute("jump_strength"))
        .unwrap_or_else(|| {
            panic!(
                "vanilla: the natural horse's bundle must carry \
                 JUMP_STRENGTH (randomizeAttributes materialized it — \
                 Horse.java:53-64; syncable Attributes.java:30); packet \
                 attributes: {:?}",
                packet.iter().map(|s| s.attribute).collect::<Vec<_>>()
            )
        });
    assert!(
        snap.base >= 0.4 && snap.base < 1.0,
        "vanilla: generateJumpStrength = 0.4 + 0.2·(d1+d2+d3), each \
         nextDouble ∈ [0,1) → [0.4, 1.0) (AbstractHorse.java:984-986); \
         got {}",
        snap.base
    );
    a.assert_healthy();
}

dual! {
    horse_temper_nbt_negative_never_tames / stock_horse_temper_nbt_negative_never_tames => sc_horse_temper_nbt_negative_never_tames();
    horse_temper_nbt_over_max_first_roll_tames / stock_horse_temper_nbt_over_max_first_roll_tames => sc_horse_temper_nbt_over_max_first_roll_tames();
    horse_ridden_jump_saddled_gate_and_no_impulse / stock_horse_ridden_jump_saddled_gate_and_no_impulse => sc_horse_ridden_jump_saddled_gate_and_no_impulse();
    horse_ridden_jump_unsaddled_control / stock_horse_ridden_jump_unsaddled_control => sc_horse_ridden_jump_unsaddled_control();
    horse_eating_haystack_flag_lifecycle / stock_horse_eating_haystack_flag_lifecycle => sc_horse_eating_haystack_flag_lifecycle();
    equine_jump_strength_attribute_sync / stock_equine_jump_strength_attribute_sync => sc_equine_jump_strength_attribute_sync();
}
