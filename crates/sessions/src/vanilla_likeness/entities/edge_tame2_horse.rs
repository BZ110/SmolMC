//! Horse (equine family) mount-driven taming: the temper economy, the
//! guaranteed-first-roll contract at saturated temper, the deterministic
//! temper-0 first-roll failure and the multi-mount ramp to the temper cap,
//! the `#minecraft:horse_food` item-dispatch matrix over
//! `AbstractHorse.handleEating`, the tamed-food LOVE positive leg (r5
//! B-3) and the zombie-horse Mob-jockey gate (r5 B-5, two-phase).
//! Awaiting validation.
//!
//! The full source inventory (goal roll math, wire indices, temper fields,
//! boarding cooldown, dismount/eject plumbing) lives in `edge_tame2_support`
//! and is repeated per test in the VANILLA blocks below.
//!
//! Already covered elsewhere and NOT repeated here: wolf/cat/ocelot/parrot
//! feed taming (`edge_breed_tame`), the EntityEvent 6/7 catalog rows
//! (`edge_evt_rows` — a source inventory, no horse execution), horse/llama
//! NBT variant syncing (`edge_spawn_nbt::int_variant_tags`), initial-horse
//! health randomization range (`attributes_matrix`), boat/minecart mount +
//! dismount SetPassengers sequences (`edge_ride_*`).
use super::edge_tame2_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::Cb;

const OP_A: &str = "Tame2HorseA";
const OP_B: &str = "Tame2HorseB";
const OP_MAT: &str = "Tame2Mat";
const OP_HEAL: &str = "Tame2Heal";
const OP_GUARD: &str = "Tame2Guard";
const OP_ZH: &str = "Tame2ZH";
const OP_LOVE: &str = "Tame2Love";
const OP_JK: &str = "Tame2JK";

/// Wild-tick settle after a summon (the `edge_breed_tame` pattern).
const SETTLE: u64 = 2;

/// One bounded window per mount attempt: the roll check runs once per two
/// server ticks while the goal runs or is re-selected (Mob.java:784-806 +
/// GoalSelector.java:90-148), so P(no roll in 1800 ticks) =
/// (24/25)^900 < 1.2e-10. Bulk chunks of 25 keep the stock console
/// round-trips bounded (stock `tick step N` stamps the batch — presence
/// per chunk, exact outcome assertions on the whole window).
const ROLL_WINDOW: u64 = 1800;
const ROLL_CHUNK: u64 = 25;

/// VANILLA: `RunAroundLikeCrazyGoal.tick` (RunAroundLikeCrazyGoal.java
/// 53-79): while `!isTamed()`, each goal tick rolls
/// `nextInt(adjustedTickDelay(50)) == 0` (bound 25: Goal.java:48-54 →
/// `positiveCeilDiv(50,2)`); with a Player passenger,
/// `maxTemper > 0 && nextInt(maxTemper) < temper` → `tameWithName(player)`
/// (66-68) and RETURN — no ejection, no EntityEvent 6; `AbstractHorse.
/// getMaxTemper` = 100 (414-416). `tameWithName` (746-755) sets owner
/// (plain field, 211-213), tamed flag bit 0x02 of index 18 (122-123,
/// 215-217), the server-side TAME_ANIMAL criterion (750 — no packet for a
/// player without a matching advancement) and EntityEvent 7. Temper is
/// fed by `handleEating` (446-518): GOLDEN_APPLE/ENCHANTED_GOLDEN_APPLE
/// temper 10 with the gate `temper > 0 && (itemUsed || !isTamed()) &&
/// getTemper() < getMaxTemper()` (506) — a WILD horse gains +10 per feed
/// even at full health; at temper 100/100 the gate closes (100 < 100
/// false) and a feed consumes nothing (`fedFood` 436-444 consumes only on
/// `ateFood`). `Horse.mobInteract` (164-185) routes food-tag items to
/// `fedFood` and NON-food items on a WILD horse to `makeMad()` (738-744:
/// standing flag 0x20 for ~20 ticks + `entity.horse.angry` at volume 0.8
/// (getSoundVolume 419-421) / adult voice pitch (0.8,1.2) / NEUTRAL)
/// WITHOUT mounting or consuming.
/// PATH: stone refusal → 10 golden-apple feeds (temper 10..100) → 11th
/// refused → empty-hand interact; ONE window (mount sweep + roll) waits
/// for EntityEvent 7.
/// EXPECT: stone: not consumed, no mount, one angry sound; each of the 10
/// golden apples: consumed + one `entity.horse.eat` (NEUTRAL/1.0/(0.8,
/// 1.2)); the 11th: NOT consumed, no eat sound; the window contains the
/// mount `SetPassengers(horse, [player])` (the tracking sweep precedes the
/// roll inside the tick — ChunkMap.java:1353-1368 vs ServerLevel.java
/// 387/412) and EntityEvent 7 within 1800 ticks with ZERO EntityEvent 6
/// (temper 100 → `nextInt(100) < 100` always true), no ejection packet,
/// the tamed bit set (fresh observation) and the standing bit clear (no
/// makeMad anywhere; the stone refusal itself POSITIVELY sets 0x20 —
/// AbstractHorse.java 738-744); a further AWAITED 300 mounted ticks emit
/// no 6 and no ejection (`canUse` 25-40 requires `!isTamed()` → the goal
/// never restarts) and the tamed bit is re-read fresh after that window.
/// WHY: temper saturation makes the roll→tame branch deterministic
/// (`nextInt(100) < 100` holds for every outcome of `nextInt(100)`); the
/// only remaining randomness is WHEN the 1/25 roll lands, bounded by the
/// window. The mount packet and the roll are read from ONE window because
/// a roll can land on the very tick the mount is swept out (≈1/50) —
/// splitting the waits would race that packet past the second mark.
/// DETECTS: a temper gate that ignores `getTemper() < getMaxTemper()`
/// (11th feed consumed), a taming roll that can fail at temper 100
/// (EntityEvent 6), a missing tamed-flag sync, a makeMad refusal that
/// fails to set FLAG_STANDING 0x20, and — inside the AWAITED 300-tick
/// post-tame window (GATE-1 B1: before the `.await` fix this window was
/// zero-tick and these claims were vacuous) — an ejection after taming or
/// the crazy goal running for a tamed horse (a 6 appearing in that window).
/// LIMITS: owner is an unsynched `EntityReference` field (AbstractHorse.
/// 211-213, no `defineId`) — the owner UUID has NO wire surface here and
/// is not asserted; TAME_ANIMAL is a criterion trigger with no packet
/// without a matching advancement. The horse is unpenned: while mounted
/// it runs its crazy navigation (positions drift — no position asserts).
async fn sc_horse_guaranteed_tame_after_temper_saturation(b: &Backend) {
    let a = rig(b, OP_A, [1.5, 64.0, 0.5]).await;
    let m0 = a.mark();
    let (_, horse, _, _) = summon_wait(b, &a, "horse", [2.5, 64.0, 0.5], "{}").await;
    steps(b, SETTLE).await;

    // Precondition: a wild, unmounted horse emits no taming events and has
    // no tame bit (the goal requires `isVehicle()` — canUse 25-40).
    let pre = a.events_since(m0);
    let codes = event_codes(&pre, horse);
    assert!(
        codes
            .iter()
            .all(|c| *c != EVT_TAMING_FAILED && *c != EVT_TAMING_SUCCEEDED),
        "vanilla: an unmounted wild horse emits no taming events: {codes:?}"
    );
    assert_eq!(
        horse_flags(&a, horse).unwrap_or(0) & HORSE_FLAG_TAME,
        0,
        "vanilla: the summoned horse is untamed (flag 0x02 of index 18 clear)"
    );

    // Negative: a NON-food item on a wild horse → makeMad, no mount, no
    // consumption (Horse.mobInteract 175-178).
    inventory(b, &a, OP_A, &[(0, "stone", 4)]).await;
    let m1 = a.mark();
    let ev = feed(b, &a, m1, horse).await;
    assert_eq!(
        slot(&a, 36).count,
        4,
        "vanilla: stone is not horse food and is not consumed \
         (Horse.java:170-178, horse_food.json has no stone)"
    );
    assert!(
        set_passengers_events(&ev)
            .iter()
            .all(|(_, v, _)| *v != horse),
        "vanilla: the wild-horse non-food branch never mounts or pairs \
         passengers: {}",
        fmt_events(&ev)
    );
    assert_one_angry_sound(&ev, "entity.horse.angry", "the wild-horse stone refusal");
    // B3 POSITIVE leg: makeMad → standIfPossible (AbstractHorse.java
    // 738-744 → 731-735 → 716-720) sets FLAG_STANDING 0x20 of index 18
    // with standCounter = 20. feed() settles 4 ticks, well inside the
    // ~20-tick window (cleared by tick 615-617), so the bit must be SET.
    // (The two-window GUARD itself — a second refusal inside the window
    // plays no sound — is `sc_horse_make_mad_standing_guard`.)
    let refusal_flags = horse_flags(&a, horse).unwrap_or(0);
    assert!(
        refusal_flags & HORSE_FLAG_STANDING != 0,
        "vanilla: the stone refusal's makeMad sets FLAG_STANDING 0x20 \
         (AbstractHorse.java 738-744, 716-720); flags = {refusal_flags:#010b}"
    );

    // Temper preload: 10 golden apples, +10 temper each (temper 10..100),
    // each consumed with one eat sound.
    inventory(b, &a, OP_A, &[(0, "golden_apple", 12)]).await;
    for i in 0..10u32 {
        let m = a.mark();
        let ev = feed(b, &a, m, horse).await;
        assert_eq!(
            slot(&a, 36).count,
            12 - (i + 1) as i32,
            "vanilla: golden-apple feed #{i} consumes 1 (AbstractHorse.fedFood \
             436-444; temper gate 506 passes while wild)"
        );
        assert_one_eat_sound(&ev, "entity.horse.eat", &format!("golden-apple feed #{i}"));
        assert!(
            !event_codes(&ev, horse).contains(&EVT_IN_LOVE),
            "vanilla: the golden-apple love branch needs `isTamed()` \
             (AbstractHorse.java:487-490); feed #{i} must not emit 18"
        );
    }

    // Saturation negative: the 11th golden apple at temper 100/100 is
    // refused — the temper gate `getTemper() < getMaxTemper()` (506)
    // closes, the horse is at full health (heal skipped) and an adult
    // (ageUp skipped) → itemUsed false → nothing consumed, no eat sound.
    let m2 = a.mark();
    let ev = feed(b, &a, m2, horse).await;
    assert_eq!(
        slot(&a, 36).count,
        2,
        "vanilla: at temper 100/100 the golden apple is NOT consumed \
         (AbstractHorse.java:506 gate `getTemper() < getMaxTemper()`)"
    );
    assert!(
        sounds_named(&ev, "entity.horse.eat").is_empty(),
        "vanilla: a refused feed plays no eat sound (itemUsed false, \
         AbstractHorse.java:512-515):\n{}",
        fmt_events(&ev)
    );

    // Empty hand → ONE window for the mount sweep AND the first roll: a
    // roll on the mount tick would otherwise race past a split mark.
    inventory(b, &a, OP_A, &[]).await;
    let rider = a.entity();
    let m3 = a.mark();
    poke(b, &a, horse).await;
    await_event_bulk(
        b,
        &a,
        m3,
        ROLL_WINDOW,
        ROLL_CHUNK,
        "EntityEvent 7 (tameWithName)",
        |ev| has_event(ev, horse, EVT_TAMING_SUCCEEDED),
    )
    .await;
    // Settle so a trailing ejection/sync packet cannot hide past the scan.
    steps(b, 2).await;
    let tame_ev = a.events_since(m3);
    let ps = set_passengers_events(&tame_ev);
    assert!(
        ps.iter()
            .any(|(_, v, passengers)| *v == horse && *passengers == vec![rider]),
        "vanilla: the empty-hand interact mounted the rider before the \
         roll (Horse.java:181 → AbstractHorse.doPlayerRide 521-529):\n{}",
        fmt_events(&tame_ev)
    );
    let codes = event_codes(&tame_ev, horse);
    assert!(
        !codes.contains(&EVT_TAMING_FAILED),
        "vanilla: temper 100/100 → `nextInt(100) < 100` always holds \
         (RunAroundLikeCrazyGoal.java:66-68): no EntityEvent 6 may appear; \
         got {codes:?}\n{}",
        fmt_events(&tame_ev)
    );
    assert_eq!(
        codes.iter().filter(|c| **c == EVT_TAMING_SUCCEEDED).count(),
        1,
        "vanilla: exactly one EntityEvent 7 per taming: {codes:?}"
    );
    let flags = horse_flags(&a, horse).unwrap_or(0);
    assert!(
        flags & HORSE_FLAG_TAME != 0,
        "vanilla: `tameWithName` sets FLAG_TAME 0x02 (AbstractHorse.java \
         215-217, 746-755); flags = {flags:#010b}"
    );
    assert_eq!(
        flags & HORSE_FLAG_STANDING,
        0,
        "vanilla: taming returns BEFORE ejectPassengers/makeMad \
         (RunAroundLikeCrazyGoal.java:67): the standing bit 0x20 must be \
         clear; flags = {flags:#010b}"
    );
    // The player stays mounted: no ejection packet in the tame window.
    assert!(
        ps.iter()
            .all(|(_, v, passengers)| !(*v == horse && passengers.is_empty())),
        "vanilla: `tameWithName` returns without ejecting; the rider stays \
         on the horse:\n{}",
        fmt_events(&tame_ev)
    );

    // A tamed horse never runs the crazy goal again (canUse requires
    // `!isTamed()`): 300 more mounted ticks — no 6, no ejection, tame bit
    // still set. (GATE-1 B1: this window MUST be awaited — an un-awaited
    // `bulk_steps` future is never polled, the window covered zero ticks
    // and the three assertions below were vacuous.)
    let m5 = a.mark();
    bulk_steps(b, 300, 25).await;
    let post = a.events_since(m5);
    let post_codes = event_codes(&post, horse);
    assert!(
        !post_codes.contains(&EVT_TAMING_FAILED),
        "vanilla: the tamed horse emits no more EntityEvent 6 \
         (RunAroundLikeCrazyGoal.canUse 25-40 requires !isTamed()): {post_codes:?}"
    );
    assert!(
        set_passengers_events(&post)
            .iter()
            .all(|(_, v, passengers)| !(*v == horse && passengers.is_empty())),
        "vanilla: a tamed, ridden horse is never ejected:\n{}",
        fmt_events(&post)
    );
    // Fresh observation AFTER the awaited 300-tick window (no longer a
    // duplicate of the pre-window check above — the GATE-1 B1 fix makes
    // this window real, so this re-reads the current synced flag state
    // 300 ticks later).
    assert_tamed_bit(&a, horse, "the tamed horse after 300 mounted ticks");
    a.assert_healthy();
}

/// VANILLA: `RunAroundLikeCrazyGoal.tick` 53-79 at temper 0:
/// `nextInt(maxTemper=100) < temper=0` is FALSE for every roll outcome →
/// the else branch `modifyTemper(5)` (71, clamped 0..100 by
/// AbstractHorse.modifyTemper 279-283) then `ejectPassengers()` +
/// `makeMad()` + `broadcastEntityEvent(6)` (74-76) — so the FIRST roll of
/// a temper-0 mount ALWAYS fails with EntityEvent 6 + ejection. Each
/// failed roll raises temper by 5; at temper 100 (after 20 failed rolls)
/// `nextInt(100) < 100` holds universally → taming is GUARANTEED by
/// session ≤ 21 (one roll per session: a roll ends the session either by
/// ejecting or by taming). Ejection = `ejectPassengers` →
/// `Entity.stopRiding` → `LivingEntity.stopRiding` 3508-3517 →
/// `dismountVehicle` 2473-2498 (teleport beside the horse via
/// `AbstractHorse.getDismountLocationForPassenger` 1060-1071). REMOUNT
/// CONTRACT (B2-corrected): `removePassenger` sets the passenger's
/// `boardingCooldown = 60` (Entity.java:2761-2772), but for a PLAYER
/// passenger `Player.removeVehicle` (Player.java:845-849) resets it to 0
/// in the same call — so the next session pokes with ZERO wait ticks and
/// `canRide` 2699-2701 passes immediately. (The 60-tick window would only
/// bind NON-player passengers — no such fixture exists here; not claimed.)
/// PATH: pen2-contained wild horse; up to 25 mount sessions, each ONE
/// window (mount sweep + the session's single roll outcome) of up to 1800
/// ticks (bulk 25).
/// EXPECT: every session shows the mount `SetPassengers(horse, [player])`
/// (the goal requires `isVehicle()`) plus exactly one of EntityEvent 6 /
/// 7; a failed session additionally shows the ejection
/// `SetPassengers(horse, [])` and never a 7; the loop tames within 25
/// sessions; after taming: flag 0x02, and 200 mounted ticks with no
/// further 6 and no ejection.
/// WHY: temper 0 → `nextInt(100) < 0` is unsatisfiable — the first-roll
/// failure is deterministic; the ramp to the cap is the only guaranteed
/// invariant (temper reaches 100 after 20 failed rolls → the next roll
/// tames with probability 1). The per-session no-roll window failure is
/// (24/25)^900 < 1.2e-10 each.
/// DETECTS: a taming roll that succeeds at temper 0, a missing
/// modifyTemper(5) accumulation (would never reach the cap), a missing
/// ejection or EntityEvent 6 on failure, a remount BLOCKED after ejection
/// (session 2+ would time out unmounted — that is the live proof of the
/// Player.java:845-849 cooldown reset), and an ejection of a tamed horse
/// (inside the AWAITED 200-tick post-tame window; GATE-1 B1: before the
/// `.await` fix that window was zero-tick and the ejection/6 claims were
/// vacuous).
/// LIMITS: the number of sessions is RNG (temper grows 5 per failed roll —
/// the exact count is NOT asserted); the horse is pen2-contained so the
/// post-ejection remount geometry is bounded (corner-to-corner ≤ 2.83 <
/// the 3.0 interact range, ServerGamePacketListenerImpl.java:2137);
/// temper itself has no wire surface (plain field, AbstractHorse.java:140).
async fn sc_horse_temper_zero_first_roll_fails_and_ramp_tames(b: &Backend) {
    let a = rig(b, OP_B, [8.5, 64.0, 8.5]).await;
    pen2(b, 8, 8).await;
    let (_, horse, _, _) = summon_wait(b, &a, "horse", [9.5, 64.0, 9.5], "{}").await;
    steps(b, SETTLE).await;
    let rider = a.entity();

    let mut sessions = 0u32;
    let mut failed_rolls = 0u32;
    loop {
        assert!(
            sessions < 25,
            "the horse was not tamed within 25 mount sessions \
             ({failed_rolls} failed rolls; vanilla guarantees taming by \
             session 21 at temper 100 — RunAroundLikeCrazyGoal.java \
             66-71 + AbstractHorse.modifyTemper 279-283)"
        );
        sessions += 1;
        // B2 (GATE-1): NO cooldown wait between ejection and remount. A
        // player passenger's `boardingCooldown` is reset to 0 by
        // `Player.removeVehicle` (Player.java:845-849) during the ejection
        // itself, so session N+1 pokes immediately after session N's
        // ejection; the per-session mount assertion below then PROVES the
        // remount succeeded with zero wait ticks (if the reset were
        // missing, `canRide` 2699-2701 would block it and this session's
        // roll window would expire unmounted).

        let m = a.mark();
        poke(b, &a, horse).await;
        await_event_bulk(
            b,
            &a,
            m,
            ROLL_WINDOW,
            ROLL_CHUNK,
            "the session roll outcome (EntityEvent 6 or 7)",
            |ev| {
                has_event(ev, horse, EVT_TAMING_FAILED)
                    || has_event(ev, horse, EVT_TAMING_SUCCEEDED)
            },
        )
        .await;
        // Settle so the trailing ejection SetPassengers cannot hide.
        steps(b, 2).await;
        let ev = a.events_since(m);
        let codes = event_codes(&ev, horse);
        let ps = set_passengers_events(&ev);

        // Mount evidence: the crazy goal requires `isVehicle()` — the
        // mount sweep (ChunkMap.java:1353-1368, before the entity tick of
        // ServerLevel.java:412) must be inside the window.
        assert!(
            ps.iter()
                .any(|(_, v, passengers)| *v == horse && *passengers == vec![rider]),
            "vanilla: session {sessions} mounted the rider before its roll \
             (the goal cannot run unmounted, RunAroundLikeCrazyGoal.java \
             25-40):\n{}",
            fmt_events(&ev)
        );

        if has_event(&ev, horse, EVT_TAMING_SUCCEEDED) {
            assert!(
                !codes.contains(&EVT_TAMING_FAILED),
                "vanilla: the taming session emits 7, not 6: {codes:?}"
            );
            assert_tamed_bit(&a, horse, "the ramp-tamed horse");
            // A tamed horse is never ejected again. (GATE-1 B1: AWAITED —
            // an un-awaited future made this window zero-tick and the two
            // assertions below vacuous.)
            let m2 = a.mark();
            bulk_steps(b, 200, 25).await;
            let post = a.events_since(m2);
            assert!(
                !event_codes(&post, horse).contains(&EVT_TAMING_FAILED),
                "vanilla: the tamed horse emits no EntityEvent 6 post-tame"
            );
            assert!(
                set_passengers_events(&post)
                    .iter()
                    .all(|(_, v, passengers)| !(*v == horse && passengers.is_empty())),
                "vanilla: the tamed, ridden horse is never ejected:\n{}",
                fmt_events(&post)
            );
            break;
        }

        // A failed roll: temper 0 → deterministic first failure; every
        // later session either tames (temper > 0) or fails again.
        failed_rolls += 1;
        assert!(
            !codes.contains(&EVT_TAMING_SUCCEEDED),
            "vanilla: a failing roll emits 6, not 7: {codes:?}"
        );
        assert_eq!(
            codes.iter().filter(|c| **c == EVT_TAMING_FAILED).count(),
            1,
            "vanilla: exactly one EntityEvent 6 per failed roll: {codes:?}"
        );
        // The ejection itself: SetPassengers(horse, []) in the window.
        assert!(
            ps.iter()
                .any(|(_, v, passengers)| *v == horse && passengers.is_empty()),
            "vanilla: the failed roll ejects the rider \
             (RunAroundLikeCrazyGoal.java:74 → Entity.ejectPassengers \
             2703-2708):\n{}",
            fmt_events(&ev)
        );
        // B2 (GATE-1): the ejection ran Player.removeVehicle
        // (Player.java:845-849) → boardingCooldown = 0; the next loop
        // iteration pokes with ZERO wait ticks and the per-session mount
        // assertion proves the immediate remount.
    }
    a.assert_healthy();
}

/// The `#minecraft:horse_food` dispatch matrix over
/// `AbstractHorse.handleEating` 446-518, observed through the ageUp
/// boundary: a `{Age:-100}` baby crosses to adult (index 16 false) when
/// `ageUp(seconds)` adds ≥ 100 ticks — every food-tag item except
/// RED_MUSHROOM (not in the tag → the `makeMad` branch) carries
/// `ageUp >= 20` seconds (wheat 20, sugar 30, apple/carrot/golden_carrot
/// 60, golden/enchanted golden apple 240, hay_block 180) → +400..+4800
/// ticks → adult; RED_MUSHROOM's handleEating branch (temper 3, ageUp 0)
/// is UNREACHABLE for horses (the tag lacks it — only
/// `zombie_horse_food.json` carries red_mushroom) and instead hits
/// `Horse.mobInteract` 175-178 (wild + non-food → makeMad).
/// PATH: 9 fresh `{Age:-100}` baby horses, one item feed each.
/// EXPECT: the 8 tag items: consumed + one `entity.horse.eat` + index 16
/// flips true→false (the +400..+4800-tick ageUp crosses 0 from -100,
/// AgeableMob.ageUp 116-139 + setAge 145-153) + no EntityEvent 18 (the
/// golden-apple love branch needs `isTamed()`, AbstractHorse.java
/// 479-482, 487-490); red_mushroom: NOT consumed, no eat sound, one
/// `entity.baby_horse.angry` (the BABY angry variant — the refusal never
/// ageUps, so `getAngrySound()` 159-161 still sees a baby), index 16 stays
/// true, no mount.
/// WHY: each row exercises a distinct `else if` branch of handleEating
/// plus the tag dispatch; the -100 age makes the boundary crossing
/// observable (a full -24000 baby would need ≥ 1200 ageUp seconds).
/// DETECTS: wrong food tag membership, a handleEating branch that forgets
/// ageUp, an ageUp that fails to cross the baby boundary, red_mushroom
/// treated as horse food, the love branch firing for a wild horse.
/// LIMITS: temper/heal amounts have no direct wire surface here (the
/// babies are at full health: the heal gate 500 skips); position/drift is
/// not asserted; the 9 horses coexist in an unpenned flat area (no
/// interaction between rows — rows 1-8's grown adults may emit ambient
/// sounds into later windows; the assertions match exact registry ids,
/// not sound counts per se). The eat sound is the ADULT variant
/// (`entity.horse.eat`) because `ageUp` runs before `eating()`
/// (handleEating 500-515 order), while the refused row's angry sound is
/// the BABY variant (`entity.baby_horse.angry`, Horse.java:159-161)
/// because the refusal path never ageUps.
async fn sc_horse_food_tag_item_matrix(b: &Backend) {
    let a = rig(b, OP_MAT, [0.5, 64.0, 0.5]).await;
    // (item, in horse_food.json → consumed + grown)
    let rows: [(&str, bool); 9] = [
        ("wheat", true),
        ("sugar", true),
        ("hay_block", true),
        ("apple", true),
        ("carrot", true),
        ("golden_carrot", true),
        ("golden_apple", true),
        ("enchanted_golden_apple", true),
        ("red_mushroom", false), // NOT in horse_food.json → makeMad branch
    ];
    let pos: [[f64; 3]; 9] = [
        [2.0, 64.0, 0.5],
        [-1.0, 64.0, 0.5],
        [0.5, 64.0, 2.0],
        [0.5, 64.0, -1.0],
        [2.0, 64.0, 2.0],
        [-1.0, 64.0, -1.0],
        [2.0, 64.0, -1.0],
        [-1.0, 64.0, 2.0],
        [0.5, 64.0, 3.0],
    ];
    let horse_kind = crate::vanilla_likeness::vanilla::entity_type("horse");
    for (i, &(item, tag_food)) in rows.iter().enumerate() {
        let ctx = format!("matrix row {item}");
        let (_, h, _, _) = summon_wait(b, &a, "horse", pos[i], "{Age:-100}").await;
        steps(b, SETTLE).await;
        // Precondition: the NBT baby flag is synced (AgeableMob.setAge
        // crosses 0→-100 → DATA_BABY_ID true, AgeableMob.java:145-153).
        assert_eq!(
            meta_bool(&a, h, IDX_BABY),
            Some(true),
            "vanilla: the {{Age:-100}} summon is a baby (index 16) for {ctx}"
        );

        inventory(b, &a, OP_MAT, &[(0, item, 2)]).await;
        let m = a.mark();
        let ev = feed(b, &a, m, h).await;
        if tag_food {
            assert_eq!(
                slot(&a, 36).count,
                1,
                "vanilla: {item} is in horse_food.json and consumes 1 \
                 (AbstractHorse.fedFood 436-444; temper gate 506 passes \
                 while wild) for {ctx}"
            );
            assert_one_eat_sound(&ev, "entity.horse.eat", &ctx);
            assert_eq!(
                meta_bool(&a, h, IDX_BABY),
                Some(false),
                "vanilla: {item} ageUp crosses the -100→0 baby boundary \
                 (handleEating 446-518 + AgeableMob.ageUp 116-139) for \
                 {ctx}"
            );
        } else {
            assert_eq!(
                slot(&a, 36).count,
                2,
                "vanilla: red_mushroom is NOT in horse_food.json \
                 (zombie_horse_food.json only) → the wild non-food branch \
                 consumes nothing (Horse.java:170-178) for {ctx}"
            );
            assert!(
                sounds_named(&ev, "entity.horse.eat").is_empty(),
                "vanilla: the refused item plays no eat sound for {ctx}:\n{}",
                fmt_events(&ev)
            );
            assert_one_angry_sound_baby(&ev, "entity.baby_horse.angry", &ctx);
            assert_eq!(
                meta_bool(&a, h, IDX_BABY),
                Some(true),
                "vanilla: the refused item performs no ageUp — the baby \
                 stays a baby for {ctx}"
            );
        }
        // Neither branch may enter love: every love gate requires
        // `isTamed()` (AbstractHorse.java:487-490, 492-497).
        assert!(
            !event_codes(&ev, h).contains(&EVT_IN_LOVE),
            "vanilla: a wild horse never enters love on feeding \
             (AbstractHorse.java:479-482, 487-490) for {ctx}"
        );
        // Sanity: the AddEntity stream accumulated one horse per row.
        let adds = added(&a.events_since(0), horse_kind);
        assert!(
            adds.len() >= i + 1,
            "row {item}: the AddEntity stream lost a horse ({})",
            adds.len()
        );
    }
    a.assert_healthy();
}

/// VANILLA: `AbstractHorse.handleEating` 446-518 heal leg + `fedFood`
/// consumption: every `#minecraft:horse_food` item carries a distinct
/// `heal` constant (wheat 2, sugar 1, hay_block 20, apple/carrot 3,
/// golden_carrot 4, golden_apple/enchanted_golden_apple 10 — the if/else
/// chain 452-497), applied by `if (getHealth() < getMaxHealth() && heal >
/// 0.0F) { heal(heal); itemUsed = true; }` (493-496). Health IS a synched
/// float (LivingEntity DATA_HEALTH_ID, index 9) — GATE-1 B4: the old
/// matrix LIMITS claimed "no direct wire surface" for heal amounts; that
/// was false (this slice's llama tests already assert exact heals off
/// index 9; the justification described a fixture choice, not an
/// impossibility).
/// PATH: one pen3-contained `{}`-NBT horse at [4.0, 64.0, 4.0] summoned
/// through `summon_wait_frac` (NBT form → finalize=false → base 53.0
/// MAX_HEALTH, AbstractHorse.createBaseHorseAttributes 405-406 — no
/// randomization), damaged via `/damage` (generic source, no retaliation,
/// DamageCommand.java:27-48) so the heal gate 499 passes, then fed; an
/// awaited 14-tick settle precedes each `/damage` (the damageCooldownTime
/// contract — see WHY). Eight sequential feeds on ONE horse; health after
/// each feed: wheat 53−20+2=35, sugar 35−10+1=26, hay_block 26−15+20=31,
/// apple 31−10+3=24, carrot 24−10+3=17, golden_carrot 17−10+4=11,
/// golden_apple 11−5+10=16, enchanted_golden_apple 16−5+10=21.
/// EXPECT: per feed — consumed 1 (slot count 2→1), exactly one
/// `entity.horse.eat` (NEUTRAL/1.0/(0.8,1.2)), index 9 == the exact
/// expected float (±1e-4); no EntityEvent 18 anywhere (the golden-apple
/// love branch needs `isTamed()`, 487-490 — this horse is wild).
/// WHY: damage-then-feed isolates the heal leg from the ageUp/temper legs;
/// the NBT summon pins max health at 53.0 so every expected value is an
/// exact float, not a range. Temper accumulates 3+3+0+3+3+5+10+10 = 37 <
/// 100, so no feed is refused mid-scenario (the temper amounts stay
/// pinned by the sibling saturation arithmetic, per the GATE-1 credit).
/// The 14-tick settle before each `/damage` respects the 20-tick
/// `damageCooldownTime`: `LivingEntity.hurtServer` 1293-1300 returns
/// FALSE (→ `commands.damage.invulnerable`) when a new hit lands with
/// `damageCooldownTime > 10` and `damage <= lastHurt` — the r2 first run
/// hit exactly that on the sugar row.
/// FIXTURE GEOMETRY (r3 root-cause, probe5 evidence): the summon MUST go
/// through `summon_wait_frac` — vanilla centre-corrects absolute x/z
/// literals without a `.` by +0.5 (WorldCoordinate.java:22-40
/// `!number.contains(".") && !relative && center → value += 0.5`;
/// Vec3Argument.vec3() = centerCorrect true, Vec3Argument.java:31-33;
/// SummonCommand.java:43), and Rust prints `3.0f64` as `"3"`. The r3 first
/// run summoned `[3.0, 64.0, 3.0]` in pen2 and the horse actually landed
/// at [3.5, 64.0, 3.5] (EntityPositionSync evidence), where its eye box
/// (width×0.8 = 1.117 at eyeHeight 1.52, Entity.java:2450-2462) touches
/// the x=4/z=4 wall ring → `isInWall` → 1.0/tick inWall damage
/// (LivingEntity.baseTick 422-424), observed on the wire as
/// `minecraft:in_wall` DamageEvents every 10 ticks (the 20-tick
/// damageCooldownTime filtered to one hit per 10 by the > 10 rejection).
/// pen3 (3x3 interior) + the fractional summon keep BOTH bounding boxes
/// wall-clear: horse bbox [3.302, 4.698]² and eye box [3.441, 4.559]²
/// inside the open [2, 5]² interior; player bbox [2.2, 2.8]² clear of the
/// x=1/z=1 ring; the two bboxes are disjoint (0.502 margin → no cramming
/// push, LivingEntity.java:3354/3427-3463), and every strollable position
/// stays within the interact reach of the player corner (worst case 1.562
/// vs the 3.0 attribute + 3.0 buffer gate — pen3 doc). No uncontrolled
/// damage source remains, so the h0 == 53.0 precondition and every chain
/// value are exact.
/// DETECTS: a wrong per-item heal constant, a heal leg that skips the
/// `health < max` gate, a heal that is not synched to index 9, an
/// over-max heal (the clamp), a consumption that forgets the heal leg,
/// and — via the exact chain — any uncontrolled damage source (an
/// inWall-class hit shifts every subsequent index-9 value).
/// LIMITS: heal amounts have no other wire surface; the ageUp leg is
/// covered by the tag matrix (this horse is an adult: no Age NBT → no
/// growth to observe). The horse keeps its AI (stroll goal) — containment
/// is geometric (pen3), not a NoAI fixture, so the scenario stays valid
/// on any backend that honours block collision.
async fn sc_horse_food_heal_matrix(b: &Backend) {
    let a = rig(b, OP_HEAL, [2.5, 64.0, 2.5]).await;
    pen3(b, 2, 2).await;
    // `summon_wait_frac`: the "4.0" literal must keep its decimal point or
    // vanilla centre-corrects x/z to [4.5, 4.5] → eye box touches the x=5/z=5
    // wall ring → inWall damage (see the FIXTURE GEOMETRY block above).
    let (_, horse, _, _) = summon_wait_frac(b, &a, "horse", [4.0, 64.0, 4.0], "{}").await;
    steps(b, SETTLE).await;
    let h0 = meta_float(&a, horse, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (h0 - 53.0).abs() < 1e-4,
        "vanilla: the {{}}-NBT summon keeps the 53.0 base MAX_HEALTH \
         (AbstractHorse.java:405-406, SummonCommand.java:46 finalize=false); \
         got {h0}"
    );
    // (item, damage before the feed, heal constant)
    let rows: [(&str, f32, f32); 8] = [
        ("wheat", 20.0, 2.0),
        ("sugar", 10.0, 1.0),
        ("hay_block", 15.0, 20.0),
        ("apple", 10.0, 3.0),
        ("carrot", 10.0, 3.0),
        ("golden_carrot", 10.0, 4.0),
        ("golden_apple", 5.0, 10.0),
        ("enchanted_golden_apple", 5.0, 10.0),
    ];
    let mut health = 53.0f32;
    for (item, dmg, heal) in rows {
        let ctx = format!("heal row {item}");
        // 14 ticks > the 10-tick threshold of the damageCooldownTime
        // branch (LivingEntity.hurtServer 1293-1300): the previous hit's
        // cooldown (20) has decayed to ≤ 6, so this hit takes the full-
        // damage else-branch and the reply is `commands.damage.success`.
        steps(b, 14).await;
        cmd(
            b,
            &a,
            &format!("damage @e[type=minecraft:horse,limit=1] {dmg}"),
            "commands.damage.success",
        )
        .await;
        steps(b, 3).await;
        health -= dmg;
        let hs = meta_float(&a, horse, IDX_HEALTH).unwrap_or(f32::NAN);
        assert!(
            (hs - health).abs() < 1e-4,
            "vanilla: /damage {dmg} lands before the feed for {ctx} \
             (index 9); expected {health}, got {hs}"
        );
        inventory(b, &a, OP_HEAL, &[(0, item, 2)]).await;
        let m = a.mark();
        let ev = feed(b, &a, m, horse).await;
        assert_eq!(
            slot(&a, 36).count,
            1,
            "vanilla: {item} is consumed 1 (AbstractHorse.fedFood \
             436-444 — the heal leg sets itemUsed) for {ctx}"
        );
        assert_one_eat_sound(&ev, "entity.horse.eat", &ctx);
        health += heal;
        let hf = meta_float(&a, horse, IDX_HEALTH).unwrap_or(f32::NAN);
        assert!(
            (hf - health).abs() < 1e-4,
            "vanilla: {item} heals exactly {heal} (handleEating 452-497 \
             table → heal(heal) 493-496 → index 9) for {ctx}; expected \
             {health}, got {hf}"
        );
        assert!(
            !event_codes(&ev, horse).contains(&EVT_IN_LOVE),
            "vanilla: the golden-apple love branch needs isTamed() \
             (AbstractHorse.java:487-490) — no EntityEvent 18 for a wild \
             horse for {ctx}"
        );
    }
    a.assert_healthy();
}

/// VANILLA: `AbstractHorse.makeMad` 738-744 is guarded by `!isStanding()`:
/// a refusal while the horse stands (FLAG_STANDING 0x20, set by the FIRST
/// refusal's `standIfPossible` 731-735 → `setStanding(20)` 716-720 with
/// standCounter = 20, cleared ~20 ticks later by tick 615-617) plays NO
/// angry sound. GATE-1 B3: this guard was testable but unasserted — the
/// slice only asserted the negative (standing bit clear post-taming).
/// PATH: one wild adult `{}`-NBT horse; stone refusals 4-5 ticks apart
/// (window 1, window 2 — both inside the ~20-tick standing window) and
/// one after a 22-tick gap (window 3 — the window has cleared).
/// EXPECT: window 1 — exactly one `entity.horse.angry` (adult variant,
/// volume 0.8, pitch (0.8,1.2)) + FLAG_STANDING 0x20 SET (fresh read);
/// window 2 — ZERO `entity.horse.angry` (the guard) + 0x20 still set;
/// window 3 — exactly one `entity.horse.angry` again (re-set 0x20); the
/// stone is never consumed in any window (Horse.mobInteract 170-178:
/// wild + non-food → makeMad, no fedFood).
/// WHY: the guard is the only observable consequence of the standing flag
/// on the refusal path; the 20-tick standCounter makes all three windows
/// deterministic (the 4-5-tick gaps sit strictly inside 20, the 22+4-tick
/// gap strictly outside).
/// DETECTS: makeMad without the !isStanding() guard (window 2 would play
/// a second angry sound), makeMad without standIfPossible (0x20 never
/// set), a standing window that never clears (window 3 silent) or clears
/// immediately (window 2's flag read fails).
/// LIMITS: the exact standCounter decay cadence is internal (tick
/// 615-617) — only the two sides of the 20-tick window are asserted; the
/// horse is unpenned (short scenario — drift bounded, pokes proven over
/// longer windows by the matrix).
async fn sc_horse_make_mad_standing_guard(b: &Backend) {
    let a = rig(b, OP_GUARD, [0.5, 64.0, 0.5]).await;
    let (_, horse, _, _) = summon_wait(b, &a, "horse", [2.5, 64.0, 0.5], "{}").await;
    steps(b, SETTLE).await;
    inventory(b, &a, OP_GUARD, &[(0, "stone", 6)]).await;

    // Window 1: first refusal — sound + standing bit SET.
    let m1 = a.mark();
    let ev1 = feed(b, &a, m1, horse).await;
    assert_eq!(
        slot(&a, 36).count,
        6,
        "vanilla: refusal 1 consumes nothing (stone is not horse food, \
         Horse.java:170-178)"
    );
    assert_one_angry_sound(&ev1, "entity.horse.angry", "refusal 1 (guard open)");
    let f1 = horse_flags(&a, horse).unwrap_or(0);
    assert!(
        f1 & HORSE_FLAG_STANDING != 0,
        "vanilla: refusal 1's makeMad sets FLAG_STANDING 0x20 \
         (AbstractHorse.java:738-744 → 731-735 → 716-720); flags = \
         {f1:#010b}"
    );

    // Window 2: +4 ticks — inside the ~20-tick standing window: NO sound.
    let m2 = a.mark();
    let ev2 = feed(b, &a, m2, horse).await;
    assert_eq!(
        slot(&a, 36).count,
        6,
        "vanilla: refusal 2 consumes nothing (the guard branch never \
         reaches fedFood)"
    );
    let angry2 = sounds_named(&ev2, "entity.horse.angry");
    assert!(
        angry2.is_empty(),
        "vanilla: a second refusal inside the standing window plays NO \
         angry sound (makeMad !isStanding() guard, AbstractHorse.java \
         738-744):\n{}",
        fmt_events(&ev2)
    );
    let f2 = horse_flags(&a, horse).unwrap_or(0);
    assert!(
        f2 & HORSE_FLAG_STANDING != 0,
        "vanilla: the standing bit is still set mid-window for refusal 2; \
         flags = {f2:#010b}"
    );

    // Window 3: past the ~20-tick clear (tick 615-617): sound again.
    steps(b, 22).await;
    let m3 = a.mark();
    let ev3 = feed(b, &a, m3, horse).await;
    assert_eq!(slot(&a, 36).count, 6, "vanilla: refusal 3 consumes nothing");
    assert_one_angry_sound(
        &ev3,
        "entity.horse.angry",
        "refusal 3 (standing window cleared)",
    );
    let f3 = horse_flags(&a, horse).unwrap_or(0);
    assert!(
        f3 & HORSE_FLAG_STANDING != 0,
        "vanilla: refusal 3 re-sets FLAG_STANDING 0x20; flags = {f3:#010b}"
    );
    a.assert_healthy();
}

/// VANILLA: `ZombieHorse extends AbstractHorse` (ZombieHorse.java:40) →
/// inherits `RunAroundLikeCrazyGoal` (registered AbstractHorse.java:160)
/// + `tameWithName` + the FLAG_TAME 0x02 bit → it IS tameable. GATE-1
/// omission 5(a): the old "not tameable mounts" claim was FALSE — the
/// jockey zombie spawns ONLY for NATURAL spawns (finalizeSpawn 136-149,
/// `EntitySpawnReason.JOCKEY`, iron spear at 143) and `isMobControlled()`
/// 68-71 is true only with a Mob passenger; a /summon (COMMAND reason,
/// and the NBT form skips finalizeSpawn entirely) has neither. 5(b): the `handleEating`
/// RED_MUSHROOM branch (AbstractHorse.java:467-470: heal 3, ageUp 0,
/// temper 3) is LIVE for this mob via its `isFood` override
/// (`ItemTags.ZOMBIE_HORSE_FOOD` — zombie_horse_food.json carries
/// red_mushroom); it is dead for horses (the tag matrix's refusal row).
/// The eating/angry sounds are the zombie variants (108-115 — no baby
/// variant). Base MAX_HEALTH **25.0** — `ZombieHorse.createAttributes`
/// overrides it over `createBaseHorseAttributes`' 53.0 (registered via
/// DefaultAttributes:100); `randomizeAttributes` 74-83 touches only
/// jump/speed, and the NBT form skips finalizeSpawn entirely.
/// PATH: pen2-contained `{}`-NBT zombie horse: (1) first mount roll at
/// temper 0 → deterministic EntityEvent 6 + ejection; (2) `/damage 20` +
/// red_mushroom feed → heal leg; (3) the mount-session ramp to temper 100
/// → guaranteed EntityEvent 7 (immediate remounts — Player.java:845-849).
/// Base MAX_HEALTH is **25.0** — `ZombieHorse.createAttributes` overrides
/// it (`createBaseHorseAttributes().add(MAX_HEALTH, 25.0D)`, registered
/// via DefaultAttributes:100) — NOT the horse-family 53.0. Geometry: the
/// zombie horse's 1.396-wide bbox at [9.0, 64.0, 9.0] (summoned via
/// `summon_wait_frac` — Rust prints `9.0f64` as "9" and vanilla
/// centre-corrects `.`-less absolute x/z by +0.5, WorldCoordinate.java:
/// 22-40; probe5 evidence) stays clear of the pen walls — bbox
/// [8.302, 9.698]², eye box [8.441, 9.559]², wall rings at 8 and 10; at
/// [9.5, …] BOTH overlap/touch the x=10 wall → `isInWall()` → 1.0/tick
/// inWall damage (LivingEntity.baseTick 422-424) — the r3 first run's
/// "got 24" was exactly 25 − 1 first-tick inWall hit.
/// EXPECT: (1) mount SetPassengers + exactly one 6 + no 7 + ejection;
/// (2) consumed 1 + one `entity.zombie_horse.eat` (NEUTRAL/1.0/(0.8,1.2))
/// + index 9 == 8.0 exactly (25 − 20 + 3); (3) taming within ≤ 25
/// sessions (temper 5+3 = 8 after legs 1-2; +5 per failed roll reaches
/// 100 by session ~20), then flag 0x02 + AWAITED 200 mounted ticks with no
/// 6 and no ejection.
/// WHY: legs 1 and 3 reuse the proven horse-ramp driver (pen2 bounds the
/// remount geometry); leg 2 is the only new wire surface (the zombie eat
/// sound id 1883 in the generated table + the exact heal float).
/// SUN BURN (r3b/r3c root-cause, probe6): the zombie horse is in the
/// `burn_in_daylight` entity-type tag, so in daylight `Mob.burnUndead`
/// ignites it (~4%/tick at br=1.0; first on_fire damage 1 tick after
/// ignition, then every 20 — Entity.java:582-592) and the leg-2 health
/// chain corrupts (the r3b run observed `/damage 20` → 0: fire ticks had
/// already taken ≥5). FIXTURE: the summon is issued inline and IMMEDIATELY
/// followed by `effect give ... minecraft:fire_resistance` — on the frozen
/// server no game tick runs between the two chat commands, so the effect
/// lands before the zombie's first tick; `LivingEntity.hurtServer` 1259
/// then nullifies every on_fire tick (return false — no damage/sound/
/// event), making h0 == 25.0 and the whole chain exact with zero RNG
/// exposure. Daylight is kept on purpose: surface light 15 makes natural
/// spawns impossible (the r3c midnight experiment passed legs 1-2 but
/// admitted dozens of wandering mobs — probe dump). LEG-3 EMPTY HAND:
/// `ZombieHorse.mobInteract` 159-161 feeds held food instead of mounting
/// (isFood → fedFood; the same shape as `Horse.mobInteract` 170-173), and
/// leg 2 leaves one red mushroom — the ramp clears the inventory first
/// (the saturation scenario's proven pattern; the r3c run timed out on
/// session 1 exactly this way).
/// DETECTS: a zombie horse whose crazy goal does not run (no 6/7), a
/// temper-0 roll that tames, a red_mushroom that is not ZOMBIE_HORSE_FOOD
/// (no heal/sound/consumption), a wrong heal constant, an angry/eat sound
/// mix-up with the horse variants, a tamed zombie horse that is ejected.
/// LIMITS: the session count is RNG (same as the horse ramp); temper has
/// no wire surface; the SkeletonHorse half of the old claim is corrected
/// in the area doc (it inherits horse_food — no red_mushroom — and the
/// base getAngrySound/getEatingSound are null, AbstractHorse.java:363-369
/// → no sounds; nothing to assert there).
async fn sc_zombie_horse_tame_and_red_mushroom(b: &Backend) {
    let a = rig(b, OP_ZH, [8.5, 64.0, 8.5]).await;
    pen2(b, 8, 8).await;
    // INLINE summon + fire resistance — the zombie horse SUN-BURNS in 26.3
    // (probe6: `edge_tame2_probe6_run.log`, 2026-12-11 — 2× on_fire ticks
    // during the leg-1 roll window drove the r3b `/damage 20` read to 0):
    // it carries the BURN_IN_DAYLIGHT tag (burn_in_daylight.json lists
    // minecraft:zombie_horse), Mob.aiStep 507-510 runs burnUndead
    // (540-553) -> isSunBurnTick (556-568): at full daylight the ignition
    // roll `nextFloat()*30 < (br-0.4)*2` passes ~4%/tick and
    // igniteForSeconds(8) starts on_fire damage 1 tick later
    // (Entity.java:582-592, % 20 == 0); ZombieHorse's sunProtectionSlot()
    // is BODY (191-193) — nothing protects it. The fix: the summon command
    // adds the entity SYNCHRONOUSLY (SummonCommand.tryAddFreshEntityWithPassengers,
    // SummonCommand.java:76) and the server is FROZEN since `rig` — no game
    // tick runs between the two chat commands below, so the fire-resistance
    // effect lands BEFORE the zombie's first tick. It does not prevent
    // ignition (burnUndead still rolls) but nullifies every on_fire tick
    // (LivingEntity.hurtServer 1259: IS_FIRE + FIRE_RESISTANCE → return
    // false — no damage, no hurt sound, no DamageEvent), so the h0 == 25.0
    // precondition and the whole health chain stay exact with ZERO RNG
    // exposure. Daylight is kept deliberately: at surface light 15 natural
    // spawns are impossible, while the r3c midnight run admitted dozens of
    // wandering mobs (probe dump) for no gain. SmolMC: the summon replies
    // `commands.summon.failed` → the cmd helper panics with the
    // ENT-edge_tame2-01 mask BEFORE the effect line runs (uniform mask).
    // Geometry: [9.0, 64.0, 9.0] via frac_coord — the 1.396-wide bbox
    // [8.302, 9.698]² and eye box [8.441, 9.559]² stay clear of the pen
    // walls (rings end at 8 / start at 10); Rust prints `9.0f64` as "9"
    // and vanilla centre-corrects `.`-less absolute x/z by +0.5
    // (WorldCoordinate.java:22-40; Vec3Argument.java:31-33;
    // SummonCommand.java:43) — at [9.5, …] both boxes touch the x=10 wall
    // → 1.0/tick inWall (LivingEntity.baseTick 422-424), the r3 "got 24".
    // The player bbox [8.2, 8.8]² overlaps the zombie bbox at spawn: the
    // cramming push (LivingEntity.java:3354 → Entity.push 2013-2045) is
    // damage-free and every assertion is reach/health/event based (the
    // same 2x2 driver geometry passed r2 in the horse-ramp scenario).
    let want_zh = crate::vanilla_likeness::vanilla::entity_type("zombie_horse");
    let m0 = a.mark();
    cmd(
        b,
        &a,
        &format!(
            "summon minecraft:zombie_horse {} {} {} {{}}",
            frac_coord(9.0),
            frac_coord(64.0),
            frac_coord(9.0)
        ),
        "commands.summon.success",
    )
    .await;
    cmd(
        b,
        &a,
        "effect give @e[type=minecraft:zombie_horse,limit=1] minecraft:fire_resistance 10000 0 true",
        "commands.effect.give.success.single",
    )
    .await;
    let ev0 = await_event(
        b,
        &a,
        m0,
        10,
        "the AddEntity of the summoned zombie_horse",
        |ev| !added(ev, want_zh).is_empty(),
    )
    .await;
    let (_, zh, _, _) = added(&ev0, want_zh)
        .into_iter()
        .next()
        .expect("the await_event predicate just saw the AddEntity");
    steps(b, SETTLE).await;
    let rider = a.entity();

    let h0 = meta_float(&a, zh, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (h0 - 25.0).abs() < 1e-4,
        "vanilla: the {{}}-NBT zombie-horse summon keeps the 25.0 base \
         MAX_HEALTH (ZombieHorse.createAttributes overrides it over \
         createBaseHorseAttributes' 53.0, DefaultAttributes:100; the NBT \
         form skips finalizeSpawn → randomizeAttributes); got {h0}"
    );
    assert_eq!(
        horse_flags(&a, zh).unwrap_or(0) & HORSE_FLAG_TAME,
        0,
        "vanilla: the summoned zombie horse is untamed (flag 0x02 clear)"
    );

    // Leg 1: temper 0 → the first roll is a deterministic failure + ejection.
    let m1 = a.mark();
    poke(b, &a, zh).await;
    await_event_bulk(
        b,
        &a,
        m1,
        ROLL_WINDOW,
        ROLL_CHUNK,
        "the first zombie-horse roll (EntityEvent 6)",
        |ev| has_event(ev, zh, EVT_TAMING_FAILED),
    )
    .await;
    steps(b, 2).await;
    let ev1 = a.events_since(m1);
    let codes1 = event_codes(&ev1, zh);
    assert!(
        set_passengers_events(&ev1)
            .iter()
            .any(|(_, v, ps)| *v == zh && *ps == vec![rider]),
        "vanilla: session 1 mounted the rider (the goal requires \
         isVehicle(), RunAroundLikeCrazyGoal.java:25-40):\n{}",
        fmt_events(&ev1)
    );
    assert_eq!(
        codes1.iter().filter(|c| **c == EVT_TAMING_FAILED).count(),
        1,
        "vanilla: temper 0 → `nextInt(100) < 0` unsatisfiable → exactly \
         one EntityEvent 6: {codes1:?}"
    );
    assert!(
        !codes1.contains(&EVT_TAMING_SUCCEEDED),
        "vanilla: no EntityEvent 7 at temper 0: {codes1:?}"
    );
    assert!(
        set_passengers_events(&ev1)
            .iter()
            .any(|(_, v, ps)| *v == zh && ps.is_empty()),
        "vanilla: the failed roll ejects the rider \
         (RunAroundLikeCrazyGoal.java:74):\n{}",
        fmt_events(&ev1)
    );

    // Leg 2: the LIVE red_mushroom branch — heal + zombie eat sound.
    cmd(
        b,
        &a,
        "damage @e[type=minecraft:zombie_horse,limit=1] 20",
        "commands.damage.success",
    )
    .await;
    steps(b, 3).await;
    let hd = meta_float(&a, zh, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (hd - 5.0).abs() < 1e-4,
        "vanilla: /damage 20 → 25.0 − 20 = 5.0 before the red-mushroom \
         feed; got {hd}"
    );
    inventory(b, &a, OP_ZH, &[(0, "red_mushroom", 2)]).await;
    let m2 = a.mark();
    let ev2 = feed(b, &a, m2, zh).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: red_mushroom is consumed 1 (ZOMBIE_HORSE_FOOD tag → \
         fedFood → handleEating 467-470; the heal leg sets itemUsed)"
    );
    assert_one_eat_sound(
        &ev2,
        "entity.zombie_horse.eat",
        "the live red-mushroom branch",
    );
    let hf = meta_float(&a, zh, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (hf - 8.0).abs() < 1e-4,
        "vanilla: red_mushroom heals 3.0 (AbstractHorse.java:467-470) → \
         5.0 + 3.0 = 8.0 exactly on index 9; got {hf}"
    );

    // Leg 3: ramp to tame (immediate remounts — Player.java:845-849).
    // EMPTY HAND first: `ZombieHorse.mobInteract` 159-161 feeds held food
    // (`fedFood`) INSTEAD of mounting — and leg 2 left ONE red mushroom
    // in slot 36, so the first ramp poke would eat it and never mount
    // (the r3c 1800-tick timeout on session 1). The saturation scenario
    // clears its inventory before its mount sweep for exactly this reason.
    inventory(b, &a, OP_ZH, &[]).await;
    let mut sessions = 0u32;
    loop {
        assert!(
            sessions < 25,
            "the zombie horse was not tamed within 25 mount sessions \
             (temper 8 → 100 by +5 per failed roll — \
             RunAroundLikeCrazyGoal.java:66-71 + AbstractHorse.modifyTemper \
             279-283)"
        );
        sessions += 1;
        let m = a.mark();
        poke(b, &a, zh).await;
        await_event_bulk(
            b,
            &a,
            m,
            ROLL_WINDOW,
            ROLL_CHUNK,
            "the session roll outcome (EntityEvent 6 or 7)",
            |ev| has_event(ev, zh, EVT_TAMING_FAILED) || has_event(ev, zh, EVT_TAMING_SUCCEEDED),
        )
        .await;
        steps(b, 2).await;
        let ev = a.events_since(m);
        let codes = event_codes(&ev, zh);
        let ps = set_passengers_events(&ev);
        assert!(
            ps.iter()
                .any(|(_, v, passengers)| *v == zh && *passengers == vec![rider]),
            "vanilla: session {sessions} mounted immediately after the \
             previous outcome (Player.java:845-849 cooldown reset):\n{}",
            fmt_events(&ev)
        );
        if has_event(&ev, zh, EVT_TAMING_SUCCEEDED) {
            assert!(
                !codes.contains(&EVT_TAMING_FAILED),
                "vanilla: the taming session emits 7, not 6: {codes:?}"
            );
            assert_tamed_bit(&a, zh, "the ramp-tamed zombie horse");
            // GATE-1 B1: AWAITED — a zero-tick window would be vacuous.
            let m3 = a.mark();
            bulk_steps(b, 200, 25).await;
            let post = a.events_since(m3);
            assert!(
                !event_codes(&post, zh).contains(&EVT_TAMING_FAILED),
                "vanilla: the tamed zombie horse emits no EntityEvent 6 post-tame"
            );
            assert!(
                set_passengers_events(&post)
                    .iter()
                    .all(|(_, v, passengers)| !(*v == zh && passengers.is_empty())),
                "vanilla: the tamed, ridden zombie horse is never ejected:\n{}",
                fmt_events(&post)
            );
            break;
        }
        assert!(
            !codes.contains(&EVT_TAMING_SUCCEEDED),
            "vanilla: a failing roll emits 6, not 7: {codes:?}"
        );
        assert_eq!(
            codes.iter().filter(|c| **c == EVT_TAMING_FAILED).count(),
            1,
            "vanilla: exactly one EntityEvent 6 per failed roll: {codes:?}"
        );
        assert!(
            ps.iter()
                .any(|(_, v, passengers)| *v == zh && passengers.is_empty()),
            "vanilla: the failed roll ejects the rider:\n{}",
            fmt_events(&ev)
        );
    }
    a.assert_healthy();
}

/// VANILLA: `AbstractHorse.handleEating` 446-518 carries the horse-family
/// LOVE branches at 479-482 (GOLDEN_CARROT) and 487-490 (GOLDEN_APPLE /
/// ENCHANTED_GOLDEN_APPLE): `!isClientSide && isTamed() && getAge() == 0
/// && !isInLove()` → `itemUsed = true` + `setInLove(player)` (Animal.java
/// 182-189: inLove = 600 at 183 + broadcastEntityEvent 18 at 188). r5
/// B-3: the slice asserted the NEGATIVE leg three times (a wild horse
/// never loves — the saturation feed loop, the tag matrix, the heal
/// matrix) while the POSITIVE leg existed only for llamas (hay branch).
/// The horse branch is reachable WITHOUT an owner: the clause checks the
/// TAMED FLAG only — a `{Tame:1b}` NBT summon (readAdditionalSaveData
/// 846 → setTamed 215-217 → flag bit 0x02 of index 18) satisfies it
/// (the owner is an unsynched `EntityReference` plain field, 211-213 —
/// no NBT key needed).
/// GATE ARITHMETIC (why feed #2 is a FULL rejection): golden_carrot =
/// heal 4.0 / ageUp 60 / temper 5 (475-478). Feed #1: the love branch
/// fires (itemUsed); the heal gate 493-496 skips (53.0 == max — the NBT
/// form skips finalizeSpawn randomization, createBaseHorseAttributes
/// 405-406, constructor health = max LivingEntity.java:292); the ageUp
/// gate 498-504 skips (adult: no Age NBT → age 0); the temper gate
/// 506-509 PASSES (temper 5 > 0, itemUsed true, 0 < 100) →
/// modifyTemper(5) → temper 5. Feed #2 (~5 ticks later, inLove ≈ 595 >
/// 0): the love clause fails on `!isInLove()`; heal skips (full); ageUp
/// skips (adult); the temper gate fails on `(itemUsed || !isTamed())` —
/// itemUsed is false AND the horse is tamed → nothing consumed (fedFood
/// 436-444), no eat sound (511-514), no 18.
/// PATH: pen3 + `summon_wait_frac` horse `{Tame:1b}` at [4.0, 64.0, 4.0]
/// (the heal-matrix fixture — proven zero-hidden-damage geometry: bbox
/// [3.302,4.698]² + eye box wall-clear inside the 3×3 interior, player
/// corner disjoint, worst reach 1.562 vs the 6.0 interact gate);
/// preconditions h0 == 53.0 + the tame bit; golden_carrot ×2; feed #1;
/// feed #2.
/// EXPECT: feed #1: consumed 1 (slot 2→1) + exactly one `entity.horse.eat`
/// (NEUTRAL/1.0/(0.8,1.2)) + exactly one EntityEvent 18; feed #2: slot
/// stays 1, ZERO eat sounds, ZERO 18; no EntityEvent 6/7 anywhere (no
/// mount leg); the tame bit re-read fresh after feed #2.
/// WHY: the two feeds isolate the love clause from the temper/heal/ageUp
/// legs — feed #1 proves a tamed-flag-only fixture (no owner) reaches the
/// branch, feed #2 proves `!isInLove()` closes it and the temper gate
/// closes with it (tamed + !itemUsed).
/// DETECTS: a love branch that requires an owner (feed #1 would emit no
/// 18), a missing 18 broadcast (Animal.java:188), a love clause that
/// ignores `!isInLove()` (feed #2 would emit a second 18), a temper gate
/// that feeds a tamed animal without itemUsed (feed #2 would consume).
/// LIMITS: temper has no wire surface (plain field 140 — the +5 from
/// feed #1 is only observable via this rejection shape); the 600-tick
/// inLove countdown has no wire surface; the horse keeps its AI (stroll
/// + TemptGoal — the player holds golden_carrot, a HORSE_TEMPT_ITEMS
/// entry: a TemptGoal follow would only REDUCE the reach distance; no
/// position is asserted). The GOLDEN_APPLE love branch (487-490) is the
/// same clause shape — not duplicated here (the item table's heal
/// constants are covered by the heal matrix).
async fn sc_horse_tamed_food_love_positive(b: &Backend) {
    let a = rig(b, OP_LOVE, [2.5, 64.0, 2.5]).await;
    pen3(b, 2, 2).await;
    let (_, horse, _, _) = summon_wait_frac(b, &a, "horse", [4.0, 64.0, 4.0], "{Tame:1b}").await;
    steps(b, SETTLE).await;

    // Preconditions: the NBT form keeps the 53.0 base (no finalizeSpawn
    // randomization) and the Tame flag synced (bit 0x02 of index 18).
    let h0 = meta_float(&a, horse, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (h0 - 53.0).abs() < 1e-4,
        "vanilla: the {{Tame:1b}} NBT summon keeps the 53.0 base MAX_HEALTH \
         (AbstractHorse.createBaseHorseAttributes 405-406; the NBT form \
         skips finalizeSpawn, SummonCommand.java:50-83); got {h0}"
    );
    assert_tamed_bit(&a, horse, "the {Tame:1b} NBT horse (love-branch fixture)");

    inventory(b, &a, OP_LOVE, &[(0, "golden_carrot", 2)]).await;

    // Feed #1: the love branch fires — the tamed flag is the only
    // requirement (no owner needed).
    let m1 = a.mark();
    let ev1 = feed(b, &a, m1, horse).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: golden_carrot #1 is consumed 1 (the love branch sets \
         itemUsed, AbstractHorse.java:479-482 → fedFood 436-444)"
    );
    assert_one_eat_sound(
        &ev1,
        "entity.horse.eat",
        "the tamed-horse golden-carrot love feed",
    );
    let codes1 = event_codes(&ev1, horse);
    assert_eq!(
        codes1.iter().filter(|c| **c == EVT_IN_LOVE).count(),
        1,
        "vanilla: the tamed adult enters love on golden_carrot #1 — \
         exactly one EntityEvent 18 (AbstractHorse.java:479-482 → \
         Animal.setInLove 182-189, broadcast at 188): {codes1:?}"
    );

    // Feed #2 (~5 ticks later, inLove ≈ 595 > 0): FULL rejection — the
    // love clause fails on `!isInLove()`, heal on full health, ageUp on
    // adult, temper on `(itemUsed || !isTamed())`.
    let m2 = a.mark();
    let ev2 = feed(b, &a, m2, horse).await;
    let codes2 = event_codes(&ev2, horse);
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: golden_carrot #2 is NOT consumed — every handleEating \
         gate fails (AbstractHorse.java:479-482 !isInLove, 493-496 full \
         health, 498-504 adult, 506-509 tamed && !itemUsed)"
    );
    assert!(
        sounds_named(&ev2, "entity.horse.eat").is_empty(),
        "vanilla: the refused feed plays no eat sound (itemUsed false, \
         AbstractHorse.java:511-514):\n{}",
        fmt_events(&ev2)
    );
    assert!(
        !codes2.contains(&EVT_IN_LOVE),
        "vanilla: `!isInLove()` closes the love clause — a second \
         EntityEvent 18 requires inLove <= 0 (Animal.java:183 sets 600): \
         {codes2:?}"
    );
    // No taming events anywhere (no mount leg in this scenario).
    let all_codes = event_codes(&a.events_since(m1), horse);
    assert!(
        !all_codes.contains(&EVT_TAMING_FAILED) && !all_codes.contains(&EVT_TAMING_SUCCEEDED),
        "vanilla: the feeding-only scenario never mounts: no EntityEvent \
         6/7; got {all_codes:?}"
    );
    // Fresh observation AFTER feed #2: the tame bit survived both feeds.
    assert_tamed_bit(&a, horse, "the love-fed horse after both feeds");
    a.assert_healthy();
}

/// VANILLA: `ZombieHorse.isMobControlled` 68-71 = `getFirstPassenger()
/// instanceof Mob` — the ONLY isMobControlled override in the family (the
/// `AbstractHorse` base 859-861 returns false for horses/llamas) — and
/// `RunAroundLikeCrazyGoal.canUse` 25-40 requires
/// `!isMobControlled() && !isTamed() && isVehicle()`. r5 B-5: with a Mob
/// passenger the gate is CLOSED — canUse returns false at its first
/// clause, the goal never starts, `tick`'s roll (53-79) never runs: a
/// fixture in the SAME vehicle state as the temper-0 ramp (untamed +
/// ridden) emits NO EntityEvent 6/7.
/// FIXTURE CHOICE (documented deviation from the validator's
/// `{Passengers:[{id:"minecraft:zombie"}]}` hint): a zombie jockey is
/// NOT fixture-safe here — passengers ARE fully ticked
/// (`ServerLevel.tickPassenger` 879-901 → `Entity.rideTick` 2612-2618 →
/// `tick()` → `aiStep`), `Mob.aiStep` 506-510 runs `burnUndead` UNGATED
/// by NoAI (the `isEffectiveAi` gate at LivingEntity.java:3261-3263 stops
/// only `serverAiStep`/goals), so a daylight zombie jockey sun-burns
/// (trap-17 mechanics — death mid-window would fake an ejection via
/// `setRemoved` 4364-4375), and a live-AI zombie also targets players
/// (`canBeSeenAsEnemy` 993-995 exempts only INVULNERABLE players; the
/// consumption fixtures need a survival player). The gate clause is a
/// TYPE test (`instanceof Mob`) — a `NoAI:1b` SHEEP passenger is inert
/// (serverAiStep gated at 3261; sheep are not undead) and exercises the
/// identical clause.
/// PHASE 2 opens the gate by REMOVING the Mob passenger: kill →
/// `setRemoved` 4364-4375 (`shouldDestroy` → `stopRiding` →
/// `oldVehicle.removePassenger` 2722) → `ServerEntity.sendChanges`
/// 102-107 syncs `SetPassengers(zh, [])`. The player can then mount —
/// interact is BLOCKED while any passenger rides (the `!isVehicle()`
/// gates: ZombieHorse.mobInteract:155 / AbstractHorse.mobInteract:676) —
/// and the first passenger becomes the player (addPassenger inserts a
/// player at index 0 when the current first passenger is not one,
/// Entity.java:2736-2752) → isMobControlled false → the temper-0 roll
/// fires deterministically (`nextInt(100) < 0` unsatisfiable → EntityEvent
/// 6 + ejection + makeMad).
/// PATH: pen2 + inline frac summon zombie_horse
/// `{Passengers:[{id:"minecraft:sheep",NoAI:1b}]}` at [9.0, 64.0, 9.0]
/// (the r4 zombie geometry — bbox/eye-box wall-clear) + IMMEDIATE
/// fire-resistance (trap 17 — the zombie horse itself sun-burns; frozen
/// server → the effect lands before the first tick) → await BOTH
/// AddEntities (passengers are level entities: ServerLevelAccessor
/// `addFreshEntityWithPassengers` = getSelfAndPassengers().forEach
/// (addFreshEntity)) → preconditions (h0 == 25.0 — the NBT form skips
/// randomizeAttributes, createAttributes 53-55 overrides the 53.0 base;
/// untamed; `SetPassengers(zh, [sheep])` — ServerEntity.lastPassengers
/// starts EMPTY (79) so the initial sync must arrive) → PHASE 1: AWAITED
/// 300 ticks → PHASE 2: `damage @e[type=sheep,limit=1] 100` →
/// RemoveEntities + SetPassengers(zh,[]) → clear hand (trap 18 hygiene)
/// → mount → ONE window (mount sweep + the session's single roll, trap 3)
/// → settle → scan.
/// EXPECT: phase 1: zero EntityEvent 6/7 for zh, every SetPassengers for
/// zh still [sheep] (no ejection, no new passenger), fresh health 25.0
/// (zero burn exposure). Phase 2: mount SetPassengers(zh,[rider]) +
/// exactly one 6 + no 7 + ejection SetPassengers(zh,[]).
/// WHY: phase 1's silence is STRUCTURAL (canUse false at EVERY selection
/// — not a sampled window); phase 2's 6 is the deterministic temper-0
/// first roll (the ramp's proven driver). The pair isolates the
/// `instanceof Mob` clause: same entity, same untamed state, only the
/// first passenger's type differs.
/// DETECTS: a jockey-controlled zombie horse whose crazy goal runs anyway
/// (a 6 in phase 1), an isMobControlled that ignores the passenger type,
/// a passenger that is not synced at spawn (the phase-1 precondition), a
/// mount succeeding while a passenger rides, a temper-0 roll that tames
/// (a 7), a failed roll without ejection.
/// LIMITS: ONE roll per phase (no ramp — the gate, not temper, is the
/// subject); the dual-passenger ordering ([player, sheep]) is NOT
/// exercisable — mounting is blocked while the Mob passenger rides —
/// recorded in the area doc; the natural jockey spawn (finalizeSpawn
/// 136-149, NATURAL reason + IRON_SPEAR 143) is out of bounded reach
/// (recorded). checkDespawn (Mob.java:754-768) cannot discard the
/// fixture: it requires a player BEYOND the category despawn distance
/// and this one is inside the pen. The sheep's own AI is irrelevant
/// (NoAI:1b). The failed roll's `makeMad` ANGRY SOUND is deliberately
/// NOT asserted: makeMad is guarded by `!isStanding()` (738-744) and
/// `RandomStandGoal` (registered AbstractHorse:166-168 — canPerformRearing
/// base TRUE 359-361, ZombieHorse inherits) sets the standing flag
/// independently: canUse 37-44 re-arms via `nextStand =
/// -getAmbientStandInterval()` (47-49 → 1090-1092 → getAmbientSoundInterval
/// = 400 via the AbstractHorse override 423-426 — NOT the Mob base 80, Mob.java:313-315), runs every tick (requiresUpdateEveryTick
/// 51-53) and fires at `nextInt(1000) < nextStand` × a 1/10 gate →
/// `start()` → standIfPossible → setStanding(20) (731-735). The sound is
/// therefore a CONDITIONAL vanilla outcome — asserting it unconditionally
/// would be a wrong expectation (the r5a run passed by luck; the standing
/// window recurs every few hundred ticks). The deterministic core
/// (mount packet + exactly one 6 + no 7 + ejection — EntityEvent 6 at
/// goal tick 76 is unconditional on the failing branch) carries the
/// subject.
async fn sc_zombie_horse_jockey_gate_two_phase(b: &Backend) {
    let a = rig(b, OP_JK, [8.5, 64.0, 8.5]).await;
    pen2(b, 8, 8).await;
    // INLINE summon + IMMEDIATE fire resistance (trap 17 — the zombie
    // horse sun-burns in daylight; the frozen server means the effect
    // lands before its first tick; hurtServer 1259 nullifies any on_fire
    // tick). The NBT carries the Mob jockey.
    let want_zh = crate::vanilla_likeness::vanilla::entity_type("zombie_horse");
    let want_sheep = crate::vanilla_likeness::vanilla::entity_type("sheep");
    let m0 = a.mark();
    cmd(
        b,
        &a,
        &format!(
            "summon minecraft:zombie_horse {} {} {} {{Passengers:[{{id:\"minecraft:sheep\",NoAI:1b}}]}}",
            frac_coord(9.0),
            frac_coord(64.0),
            frac_coord(9.0)
        ),
        "commands.summon.success",
    )
    .await;
    cmd(
        b,
        &a,
        "effect give @e[type=minecraft:zombie_horse,limit=1] minecraft:fire_resistance 10000 0 true",
        "commands.effect.give.success.single",
    )
    .await;
    let ev0 = await_event(
        b,
        &a,
        m0,
        10,
        "the AddEntity of the summoned jockey zombie_horse",
        |ev| !added(ev, want_zh).is_empty(),
    )
    .await;
    let (_, zh, _, _) = added(&ev0, want_zh)
        .into_iter()
        .next()
        .expect("the await_event predicate just saw the AddEntity");
    // The passenger is its own level entity (addFreshEntityWithPassengers).
    let ev_sheep = await_event(
        b,
        &a,
        m0,
        10,
        "the AddEntity of the summoned sheep jockey",
        |ev| !added(ev, want_sheep).is_empty(),
    )
    .await;
    let (_, sheep, _, _) = added(&ev_sheep, want_sheep)
        .into_iter()
        .next()
        .expect("the await_event predicate just saw the sheep AddEntity");
    steps(b, SETTLE).await;

    // Preconditions: exact base health (NBT form → no randomizeAttributes;
    // fire resistance nullifies any on_fire tick), untamed, and the jockey
    // synced as the vehicle's passenger (lastPassengers starts empty).
    let h0 = meta_float(&a, zh, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (h0 - 25.0).abs() < 1e-4,
        "vanilla: the {{Passengers:...}}-NBT zombie-horse summon keeps the \
         25.0 base MAX_HEALTH (ZombieHorse.createAttributes 53-55 \
         overrides createBaseHorseAttributes' 53.0; the NBT form skips \
         finalizeSpawn/randomizeAttributes); got {h0}"
    );
    assert_eq!(
        horse_flags(&a, zh).unwrap_or(0) & HORSE_FLAG_TAME,
        0,
        "vanilla: the summoned zombie horse is untamed (flag 0x02 clear)"
    );
    await_passengers(b, &a, m0, zh, &[sheep], 20, "the jockey passenger sync").await;

    // PHASE 1 — the gate is CLOSED: AWAITED 300 ticks (150 goal
    // selections; canUse 25-40 returns false at `!isMobControlled()`
    // every time — structural silence, not a sampled window).
    let m1 = a.mark();
    bulk_steps(b, 300, 25).await;
    let ev1 = a.events_since(m1);
    let codes1 = event_codes(&ev1, zh);
    assert!(
        !codes1.contains(&EVT_TAMING_FAILED) && !codes1.contains(&EVT_TAMING_SUCCEEDED),
        "vanilla: a Mob (NoAI sheep) first passenger closes the crazy \
         goal's gate — `isMobControlled` (ZombieHorse.java:68-71) makes \
         `canUse` (RunAroundLikeCrazyGoal.java:26) false, so NO temper-0 \
         roll outcome may appear in 300 ticks; got {codes1:?}"
    );
    assert!(
        set_passengers_events(&ev1)
            .iter()
            .all(|(_, v, ps)| *v != zh || *ps == vec![sheep]),
        "vanilla: the jockey zombie horse never ejects or gains passengers \
         while the gate is closed:\n{}",
        fmt_events(&ev1)
    );
    let h1 = meta_float(&a, zh, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (h1 - 25.0).abs() < 1e-4,
        "vanilla: the fire-resistance fixture keeps the jockey horse at \
         exactly 25.0 through phase 1 (zero burn exposure — trap 17); \
         got {h1}"
    );

    // PHASE 2 — remove the Mob passenger, then mount: the gate OPENS.
    // Kill the sheep (the selector reaches passengers: they are level
    // entities); death → setRemoved 4364-4375 stopRiding → removePassenger
    // 2722 → the next sweep syncs SetPassengers(zh, []).
    cmd(
        b,
        &a,
        "damage @e[type=minecraft:sheep,limit=1] 100",
        "commands.damage.success",
    )
    .await;
    let m_kill = a.mark();
    await_event(
        b,
        &a,
        m_kill,
        20,
        &format!("the RemoveEntities of the slain sheep jockey {sheep}"),
        |ev| {
            ev.iter()
                .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&sheep)))
        },
    )
    .await;
    await_passengers(
        b,
        &a,
        m_kill,
        zh,
        &[],
        20,
        "the post-kill passenger removal",
    )
    .await;

    // The hand is empty by construction (no feed leg ran) — clear it
    // anyway (trap 18 hygiene) before the mount-driven window.
    inventory(b, &a, OP_JK, &[]).await;
    let rider = a.entity();
    let m2 = a.mark();
    poke(b, &a, zh).await;
    await_event_bulk(
        b,
        &a,
        m2,
        ROLL_WINDOW,
        ROLL_CHUNK,
        "the gate-open roll outcome (EntityEvent 6)",
        |ev| has_event(ev, zh, EVT_TAMING_FAILED),
    )
    .await;
    // Settle so a trailing ejection/sync packet cannot hide past the scan.
    steps(b, 2).await;
    let ev2 = a.events_since(m2);
    let codes2 = event_codes(&ev2, zh);
    assert!(
        set_passengers_events(&ev2)
            .iter()
            .any(|(_, v, ps)| *v == zh && *ps == vec![rider]),
        "vanilla: with the Mob passenger gone the player mounts (the \
         `!isVehicle()` gates — ZombieHorse.mobInteract:155 / \
         AbstractHorse.mobInteract:676 — now pass; doPlayerRide \
         521-529 → startRiding):\n{}",
        fmt_events(&ev2)
    );
    assert_eq!(
        codes2.iter().filter(|c| **c == EVT_TAMING_FAILED).count(),
        1,
        "vanilla: the gate is OPEN once the first passenger is a Player — \
         temper 0 → `nextInt(100) < 0` unsatisfiable → exactly one \
         EntityEvent 6 (RunAroundLikeCrazyGoal.java:26, 66-71, 76): \
         {codes2:?}"
    );
    assert!(
        !codes2.contains(&EVT_TAMING_SUCCEEDED),
        "vanilla: no EntityEvent 7 at temper 0: {codes2:?}"
    );
    assert!(
        set_passengers_events(&ev2)
            .iter()
            .any(|(_, v, ps)| *v == zh && ps.is_empty()),
        "vanilla: the failed roll ejects the rider (RunAroundLikeCrazy \
         Goal.java:74 → ejectPassengers 2703-2708):\n{}",
        fmt_events(&ev2)
    );
    // NO angry-sound assertion here: makeMad is guarded by !isStanding()
    // (AbstractHorse.java:738-744) and RandomStandGoal (registered
    // AbstractHorse:166-168; canUse 37-44 re-arms at -getAmbientSoundInterval
    // = 400 ticks via the AbstractHorse override 423-426 — NOT the Mob base 80, Mob.java:313-315; start → standIfPossible →
    // setStanding(20)) can set the standing flag independently — the sound
    // is a CONDITIONAL vanilla outcome (full chain in the LIMITS block).
    // The deterministic core (mount packet + one 6 + no 7 + ejection)
    // carries the subject.
    a.assert_healthy();
}

dual! {
    horse_guaranteed_tame_after_temper_saturation / stock_horse_guaranteed_tame_after_temper_saturation => sc_horse_guaranteed_tame_after_temper_saturation();
    horse_temper_zero_first_roll_fails_and_ramp_tames / stock_horse_temper_zero_first_roll_fails_and_ramp_tames => sc_horse_temper_zero_first_roll_fails_and_ramp_tames();
    horse_food_tag_item_matrix_nine_branches / stock_horse_food_tag_item_matrix_nine_branches => sc_horse_food_tag_item_matrix();
    horse_food_heal_matrix / stock_horse_food_heal_matrix => sc_horse_food_heal_matrix();
    horse_make_mad_standing_guard / stock_horse_make_mad_standing_guard => sc_horse_make_mad_standing_guard();
    zombie_horse_tame_and_red_mushroom / stock_zombie_horse_tame_and_red_mushroom => sc_zombie_horse_tame_and_red_mushroom();
    horse_tamed_food_love_positive / stock_horse_tamed_food_love_positive => sc_horse_tamed_food_love_positive();
    zombie_horse_jockey_gate_two_phase / stock_zombie_horse_jockey_gate_two_phase => sc_zombie_horse_jockey_gate_two_phase();
}
