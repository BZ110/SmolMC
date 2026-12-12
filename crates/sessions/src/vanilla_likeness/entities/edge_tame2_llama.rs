//! Llama / trader-llama taming (the same `RunAroundLikeCrazyGoal` mount
//! mechanism with `Llama.getMaxTemper() = 30`), the `Llama.handleEating`
//! feeding contract (wheat / hay block: heal, ageUp, temper, the tamed-
//! adult love branch), the `Llama.setStrength` clamp matrix and the
//! breeding-offspring legs. The breeding scenario carries the r5 B-2
//! (post-breeding re-feed rejection — the wire observable of
//! `setAge(6000)`) and B-7 (offspring MAX_HEALTH range [27.75, 30]) legs.
//! Awaiting validation.
//!
//! The full source inventory lives in `edge_tame2_support`; per-test VANILLA
//! blocks repeat the exact rules. Already covered elsewhere and NOT
//! repeated: llama NBT variant syncing (`edge_spawn_nbt::int_variant_tags`
//! index 21), the initial-health randomization range for its own sake
//! (`attributes_matrix` — re-used here only as a precondition baseline),
//! wolf/cat/ocelot/parrot taming (`edge_breed_tame`).
use super::edge_tame2_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};

const OP_L: &str = "Tame2Llama";
const OP_M: &str = "Tame2Mat2";
const OP_B: &str = "Tame2Baby";
const OP_T: &str = "Tame2Trader";
const OP_TB: &str = "Tame2TamedBaby";
const OP_TD: &str = "Tame2TD";
const OP_BR: &str = "Tame2Breeder";

/// Wild-tick settle after a summon (covers the first attribute-refresh
/// health clamp sync for the no-NBT finalize path).
const SETTLE: u64 = 4;

/// One bounded window per mount attempt: the roll check runs once per two
/// server ticks while the goal runs or is re-selected (Mob.java:784-806 +
/// GoalSelector.java:90-148), so P(no roll in 1800 ticks) =
/// (24/25)^900 < 1.2e-10. Bulk chunks of 25 keep the stock console
/// round-trips bounded.
const ROLL_WINDOW: u64 = 1800;
const ROLL_CHUNK: u64 = 25;

/// VANILLA: `Llama.isFood` 178-180 = `#minecraft:llama_food`
/// (`unz/data/minecraft/tags/item/llama_food.json`: wheat, hay_block).
/// `Llama.handleEating` 183-230: WHEAT ageUp 10 / temper 3 / heal 2.0;
/// HAY_BLOCK ageUp 90 / temper 6 / heal 10.0 + the love branch
/// `isTamed() && getAge() == 0 && canFallInLove()` → `setInLove`
/// (197-200); heal gate `health < maxHealth` (203-206); ageUp gate
/// `isBaby() && ageUp > 0 && !isAgeLocked()` (208-214); temper gate
/// `temper > 0 && (itemUsed || !isTamed()) && getTemper() < getMaxTemper()`
/// (216-219) with `Llama.getMaxTemper()` = **30** (306-308); eating sound
/// `entity.llama.eat` (SoundEvents.java:937) at NEUTRAL/1.0/(0.8,1.2) when
/// `itemUsed && !isSilent()` (222-229). `AbstractChestedHorse.mobInteract`
/// 161-185 intercepts food BEFORE `Animal.mobInteract`'s breeding-love
/// branch — a llama enters love ONLY through the hay branch on a tamed
/// adult. Taming: `RunAroundLikeCrazyGoal` (Llama.java:119-141 registers
/// it at priority 1) with temper 30 → 10 wheat feeds (+3 each while wild,
/// gate 216) saturate temper to 30/30 → `nextInt(30) < 30` holds for every
/// roll → the first roll tames (`tameWithName`, AbstractHorse.java
/// 746-755: flag 0x02 of index 18 + EntityEvent 7). `Animal.setInLove`
/// 182-189: `inLove = 600` + EntityEvent 18; `canFallInLove` 178-180 =
/// `inLove <= 0`; `actuallyHurt` 92-95 `resetLove()` — damage CANCELS
/// love, so the scenario damages BEFORE the hay feed. Heal amounts:
/// `LivingEntity.heal` 1228-1234 + `setHealth` clamp 1241-1243; the
/// observed initial health H is the no-NBT-summon randomized max
/// (`AbstractChestedHorse.randomizeAttributes` 48-53 →
/// `AbstractHorse.generateMaxHealth` 980-982 = 15+nextInt(8)+nextInt(9)
/// ∈ [15,30], clamped down by `onAttributeUpdated` LivingEntity.java
/// 1196-1203).
/// PATH: pen2 llama → 10 wheat feeds (temper 30) → 11th refused →
/// empty-hand interact (ONE window: mount sweep + first roll) → shift
/// dismount → `/damage ... 11` (DamageCommand.java:27-48, generic source,
/// success key `commands.damage.success`) → wheat heal → hay love+heal →
/// hay refusal.
/// EXPECT: each wild wheat feed consumes 1 + one eat sound; the 11th
/// consumes nothing (temper 30/30, full health, adult); the window shows
/// the mount `SetPassengers(llama, [player])` and EntityEvent 7 within
/// 1800 ticks with no EntityEvent 6; after the shift dismount and damage
/// the health is exactly H-11; the tamed wheat feed heals exactly +2.0
/// (H-9) with no 18; the tamed hay feed emits exactly one 18 and heals to
/// min(H-9+10, H) = H (the +1.0 overshoot PROVES the clamp); the second
/// hay feed (in love, full health, temper full) consumes nothing, plays
/// no eat sound and emits no 18.
/// WHY: temper saturation makes the roll deterministic; H-9+10 = H+1 > H
/// for every H ∈ [15,30] → the clamp leg always executes; `canFallInLove`
/// closes after the first hay (inLove 600 > 0) while health is maxed and
/// temper is full → the second hay has no `itemUsed` path left. The mount
/// packet and the roll share ONE window because a roll can land on the
/// very tick the mount is swept out (≈1/50) — a split mark would race it.
/// DETECTS: wrong llama food tag, missing temper accumulation, a love
/// branch that fires for wheat or for a wild/tamed-in-love animal, an
/// unclamped heal, a missing EntityEvent 18, feeding accepted at
/// saturation, damage applied after the love feed (resetLove would erase
/// 18 — the order is source-mandated by Animal.java:91-95).
/// LIMITS: temper has no wire surface (plain field); H is read from the
/// wire (the [15,30] range is asserted as a precondition, not assumed);
/// the dismount uses the shift input bit (Input.java:24,36 →
/// Player.rideTick 436-443); `/damage` is an operator command on stock
/// (SmolMC-side the scenario is summon-masked before this point).
async fn sc_llama_tame_wheat_saturation_hay_love_and_heal(b: &Backend) {
    let a = rig(b, OP_L, [4.5, 64.0, 4.5]).await;
    pen2(b, 4, 4).await;
    // No-NBT summon → finalizeSpawn (SummonCommand.java:50-83, finalize
    // only without the NBT argument) → random strength/variant +
    // randomized max health. `summon_wait_trim` avoids the trailing-space
    // command the 26.3 dispatcher rejects (its doc block; probe evidence
    // edge_tame2_probe_run.log, 2026-12-11).
    let (_, llama, _, _) = summon_wait_trim(b, &a, "llama", [5.5, 64.0, 5.5], "").await;
    steps(b, SETTLE).await;

    // Preconditions from the wire: strength in [1,5] (setRandomStrength
    // 94-98 — the 4% high branch is RNG; the range is the invariant),
    // variant in [0,3] when synced (Llama.Variant 462-464; CREAMY 0 is
    // the default and may be omitted), health H = the randomized max.
    let strength = match paired_meta(&a.events_since(0), llama, IDX_LLAMA_STRENGTH) {
        Some(MetaValue::Int(s)) => s,
        other => panic!("vanilla: a finalized llama must sync strength (index 20); got {other:?}"),
    };
    assert!(
        (1..=5).contains(&strength),
        "vanilla: setRandomStrength yields 1+nextInt(3|5) ∈ [1,5] \
         (Llama.java:94-98); got {strength}"
    );
    if let Some(v) = paired_meta(&a.events_since(0), llama, IDX_LLAMA_VARIANT) {
        match v {
            MetaValue::Int(v) => assert!(
                (0..=3).contains(&v),
                "vanilla: the variant id is CREAMY..GRAY 0..3 (Llama.java \
                 462-464); got {v}"
            ),
            ref other => panic!("vanilla: index 21 must be an INT; got {other:?}"),
        }
    }
    let max_health = match meta_float(&a, llama, IDX_HEALTH) {
        Some(h) => h,
        None => panic!("vanilla: the summoned llama must sync its health (index 9)"),
    };
    assert!(
        (15.0..=30.0).contains(&max_health),
        "vanilla: the no-NBT summon randomized MAX_HEALTH into [15,30] \
         (AbstractChestedHorse.randomizeAttributes 48-53 → \
         AbstractHorse.generateMaxHealth 980-982); got {max_health}"
    );

    // Temper preload: 10 wheat feeds (+3 each while wild — the temper
    // gate 216 passes via `!isTamed()` even at full health), each
    // consumed with one eat sound and no love event (wheat has no love
    // branch; the love branch is hay-only, 196-201).
    inventory(b, &a, OP_L, &[(0, "wheat", 12)]).await;
    for i in 0..10u32 {
        let m = a.mark();
        let ev = feed(b, &a, m, llama).await;
        assert_eq!(
            slot(&a, 36).count,
            12 - (i + 1) as i32,
            "vanilla: wheat feed #{i} consumes 1 (Llama.handleEating \
             216-219 wild temper gate + fedFood)"
        );
        assert_one_eat_sound(&ev, "entity.llama.eat", &format!("llama wheat feed #{i}"));
        assert!(
            !event_codes(&ev, llama).contains(&EVT_IN_LOVE),
            "vanilla: wheat never triggers the llama love branch \
             (Llama.java:186-201) on feed #{i}"
        );
    }

    // Saturation negative: the 11th wheat at temper 30/30, full health
    // (heal skipped) and adult (ageUp skipped) → itemUsed false → no
    // consumption, no eat sound.
    let m2 = a.mark();
    let ev = feed(b, &a, m2, llama).await;
    assert_eq!(
        slot(&a, 36).count,
        2,
        "vanilla: at temper 30/30 the wheat is NOT consumed \
         (Llama.java:216-219 gate `getTemper() < getMaxTemper()`)"
    );
    assert!(
        sounds_named(&ev, "entity.llama.eat").is_empty(),
        "vanilla: a refused llama feed plays no eat sound:\n{}",
        fmt_events(&ev)
    );

    // Tame: empty hand → ONE window for the mount sweep AND the first
    // roll (temper 30/30 → the roll always tames).
    inventory(b, &a, OP_L, &[]).await;
    let rider = a.entity();
    let m3 = a.mark();
    poke(b, &a, llama).await;
    await_event_bulk(
        b,
        &a,
        m3,
        ROLL_WINDOW,
        ROLL_CHUNK,
        "the llama EntityEvent 7",
        |ev| has_event(ev, llama, EVT_TAMING_SUCCEEDED),
    )
    .await;
    steps(b, 2).await;
    let tame_ev = a.events_since(m3);
    let ps = set_passengers_events(&tame_ev);
    assert!(
        ps.iter()
            .any(|(_, v, passengers)| *v == llama && *passengers == vec![rider]),
        "vanilla: the empty-hand interact mounted the rider before the \
         roll (AbstractChestedHorse.java:161-185 → doPlayerRide):\n{}",
        fmt_events(&tame_ev)
    );
    assert!(
        !event_codes(&tame_ev, llama).contains(&EVT_TAMING_FAILED),
        "vanilla: temper 30/30 → `nextInt(30) < 30` always holds \
         (RunAroundLikeCrazyGoal.java:66-68): no EntityEvent 6"
    );
    assert_tamed_bit(&a, llama, "the tamed llama");

    // Shift dismount (Input shift bit 0x20 → Player.rideTick 436-443 →
    // stopRiding → LivingEntity.dismountVehicle 2473-2498). No remount
    // follows, so the 60-tick boarding cooldown (Entity.java:2769) needs
    // no wait here.
    let m5 = a.mark();
    a.send_all(vec![out::player_input(0x20), out::client_tick_end()]);
    await_passengers(b, &a, m5, llama, &[], 20, "the shift dismount").await;

    // Damage BEFORE the love feed (`actuallyHurt` → `resetLove`,
    // Animal.java:91-95, would cancel a pre-existing love).
    cmd(
        b,
        &a,
        "damage @e[type=minecraft:llama,limit=1] 11",
        "commands.damage.success",
    )
    .await;
    steps(b, 3).await;
    let hurt = meta_float(&a, llama, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (hurt - (max_health - 11.0)).abs() < 1e-4,
        "vanilla: `/damage 11` (DamageCommand.java:27-48, generic source) \
         leaves health H-11 = {}; got {hurt}",
        max_health - 11.0
    );

    // Tamed wheat feed: heal +2.0 exactly (hurt < H → the heal gate
    // 203-206 passes), consumed, eat sound, NO love event (wheat).
    inventory(b, &a, OP_L, &[(0, "wheat", 4)]).await;
    let m6 = a.mark();
    let ev = feed(b, &a, m6, llama).await;
    assert_eq!(
        slot(&a, 36).count,
        3,
        "vanilla: the tamed wheat feed consumes 1 (heal leg 203-206 → \
         itemUsed → fedFood)"
    );
    assert_one_eat_sound(&ev, "entity.llama.eat", "the tamed llama wheat feed");
    let healed = meta_float(&a, llama, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (healed - (hurt + 2.0)).abs() < 1e-4,
        "vanilla: wheat heals 2.0 (Llama.java:187-190 + heal 203-206): \
         expected {}; got {healed}",
        hurt + 2.0
    );
    assert!(
        !event_codes(&ev, llama).contains(&EVT_IN_LOVE),
        "vanilla: wheat performs no love entry (Llama.java:186-201)"
    );

    // Tamed hay-block feed: the love branch (tamed + age 0 +
    // canFallInLove) → exactly one EntityEvent 18; heal +10.0 with the
    // setHealth clamp (H-9+10 = H+1 → H, LivingEntity.java:1241-1243).
    inventory(b, &a, OP_L, &[(0, "hay_block", 4)]).await;
    let m7 = a.mark();
    let ev = feed(b, &a, m7, llama).await;
    assert_eq!(
        slot(&a, 36).count,
        3,
        "vanilla: the hay-block feed consumes 1 (itemUsed via the love \
         branch + fedFood)"
    );
    assert_one_eat_sound(&ev, "entity.llama.eat", "the tamed llama hay feed");
    let loves = event_codes(&ev, llama)
        .iter()
        .filter(|c| **c == EVT_IN_LOVE)
        .count();
    assert_eq!(
        loves, 1,
        "vanilla: exactly one EntityEvent 18 on the tamed-adult hay feed \
         (Llama.java:196-201 → Animal.setInLove 182-189): {loves}"
    );
    let full = meta_float(&a, llama, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (full - max_health).abs() < 1e-4,
        "vanilla: hay heals 10.0 and the setHealth clamp caps at the max \
         health {}: expected {}; got {full}",
        max_health,
        max_health
    );

    // Refusal negative: a second hay block while in love (inLove 600 > 0
    // → canFallInLove false), at full health (heal skipped) and with
    // temper 30/30 (temper gate closed) → itemUsed false → nothing
    // consumed, no eat sound, no new 18.
    let m8 = a.mark();
    let ev = feed(b, &a, m8, llama).await;
    assert_eq!(
        slot(&a, 36).count,
        3,
        "vanilla: the in-love, full-health, temper-full llama refuses the \
         second hay block (Llama.java:196-219 — no itemUsed path left)"
    );
    assert!(
        sounds_named(&ev, "entity.llama.eat").is_empty(),
        "vanilla: the refused hay plays no eat sound:\n{}",
        fmt_events(&ev)
    );
    assert!(
        !event_codes(&ev, llama).contains(&EVT_IN_LOVE),
        "vanilla: `canFallInLove` (inLove <= 0, Animal.java:178-180) is \
         false while in love — no second EntityEvent 18"
    );
    a.assert_healthy();
}

/// VANILLA: `Llama.setStrength` 90-92 = `Math.max(1, Math.min(5,
/// strength))` — every write clamps into [1,5]; `readAdditionalSaveData`
/// 110-115 does `setStrength(input.getIntOr("Strength", 0))` — a MISSING
/// Strength key reads 0 → clamps to 1. A `/summon` WITH NBT skips
/// `finalizeSpawn` entirely (`SummonCommand.createEntity` 50-83 passes
/// `finalize = false` when the NBT argument is present;
/// `EntityType.loadEntityRecursive` 386-393 → `create(ValueInput…)`
/// 298-306 never finalizes), so the NBT value (or the clamped default)
/// survives verbatim — and the MAX_HEALTH randomization
/// (`AbstractHorse.finalizeSpawn` 1077-1084 →
/// `AbstractChestedHorse.randomizeAttributes` 48-53) does NOT run: the
/// health stays at the 53.0 attribute base
/// (`AbstractHorse.createBaseHorseAttributes` 405-406 via the
/// `DefaultAttributes` LLAMA supplier). The no-NBT form DOES finalize →
/// `setRandomStrength` 94-98 (range [1,5], the 4% `nextFloat() < 0.04`
/// high branch is RNG) + randomized health [15,30].
/// PATH: 9 NBT rows + 2 no-NBT rows, each read from the pairing stream.
/// EXPECT: {Strength:0}/{-7}/{-2147483648}/{Age:-100}/{Age:-24000} →
/// index 20 = 1; {Strength:3} → 3; {Strength:5}/{99}/{2147483647} → 5;
/// the Age rows additionally sync the baby flag (index 16 true,
/// AgeableMob.setAge 145-153); every NBT row keeps health 53.0 (no
/// finalize) and variant CREAMY (index 21 omitted or 0 — the default
/// never dirties); both no-NBT rows sync strength ∈ [1,5], health ∈
/// [15,30] and variant ∈ [0,3] when present.
/// WHY: the clamp is total (every int maps into [1,5]); the missing-key
/// default is exactly `getIntOr("Strength", 0)`; the finalize-skip is a
/// command-path fact, observable as the untouched 53.0 health.
/// DETECTS: an unclamped or off-by-one strength write, a missing clamp on
/// the load path, NBT summon wrongly running finalizeSpawn (health
/// randomization / strength overwrite), a variant that syncs its default
/// as a non-default value.
/// LIMITS: strength/variant wire indices come from the declaration order
/// (Llama.java:74-75 after AbstractHorse 18 / AbstractChestedHorse 19 —
/// cross-checked against `edge_spawn_nbt::int_variant_tags`); the 4%
/// high-strength spawn branch is RNG and only its range bound is asserted.
async fn sc_llama_strength_clamp_matrix(b: &Backend) {
    let a = rig(b, OP_M, [0.5, 64.0, 0.5]).await;
    // (NBT argument, expected strength, expected baby flag or None)
    let rows: [(&str, i32, Option<bool>); 9] = [
        ("{Strength:0}", 1, None),
        ("{Strength:-7}", 1, None),
        ("{Strength:-2147483648}", 1, None),
        ("{Strength:3}", 3, None),
        ("{Strength:5}", 5, None),
        ("{Strength:99}", 5, None),
        ("{Strength:2147483647}", 5, None),
        ("{Age:-100}", 1, Some(true)),
        ("{Age:-24000}", 1, Some(true)),
    ];
    let pos: [[f64; 3]; 9] = [
        [2.5, 64.0, 0.5],
        [-1.5, 64.0, 0.5],
        [0.5, 64.0, 2.5],
        [0.5, 64.0, -1.5],
        [2.5, 64.0, 2.5],
        [-1.5, 64.0, -1.5],
        [2.5, 64.0, -1.5],
        [-1.5, 64.0, 2.5],
        [0.5, 64.0, 4.5],
    ];
    for (i, &(nbt, want_strength, want_baby)) in rows.iter().enumerate() {
        let ctx = format!("strength row {nbt}");
        let m = a.mark();
        let (_, l, _, _) = summon_wait(b, &a, "llama", pos[i], nbt).await;
        steps(b, SETTLE).await;
        let ev = a.events_since(m);
        match paired_meta(&ev, l, IDX_LLAMA_STRENGTH) {
            Some(MetaValue::Int(s)) => assert_eq!(
                s, want_strength,
                "vanilla: `setStrength` clamps into [1,5] and the load path \
                 reads `getIntOr(\"Strength\", 0)` (Llama.java:90-92, \
                 110-115) for {ctx}; got {s}"
            ),
            other => panic!("vanilla: index 20 of {ctx} must be a synced INT; got {other:?}"),
        }
        if let Some(baby) = want_baby {
            assert_eq!(
                meta_bool(&a, l, IDX_BABY),
                Some(baby),
                "vanilla: the NBT Age crosses/keeps the baby flag \
                 (AgeableMob.setAge 145-153) for {ctx}"
            );
        }
        // NBT summon: no finalizeSpawn → the 53.0 attribute base survives
        // and the CREAMY variant default never dirties.
        let health = meta_float(&a, l, IDX_HEALTH).unwrap_or(f32::NAN);
        assert!(
            (health - 53.0).abs() < 1e-4,
            "vanilla: the NBT summon skips finalizeSpawn → MAX_HEALTH \
             stays at the 53.0 base (AbstractHorse.java:405-406, \
             SummonCommand.java:50-83) for {ctx}; got {health}"
        );
        match paired_meta(&ev, l, IDX_LLAMA_VARIANT) {
            None => {} // CREAMY default omitted (set dirties only on change)
            Some(MetaValue::Int(v)) => assert_eq!(
                v, 0,
                "vanilla: an NBT summon without Variant keeps CREAMY (0, \
                 Llama.java:110-115 orElse DEFAULT) for {ctx}; got {v}"
            ),
            Some(ref other) => panic!("vanilla: index 21 of {ctx} must be an INT; got {other:?}"),
        }
    }

    // No-NBT form: finalizeSpawn runs → random strength in [1,5] +
    // randomized health in [15,30] + random variant in [0,3].
    for (j, p) in [[-0.5, 64.0, 4.5], [1.5, 64.0, 4.5]].iter().enumerate() {
        let m = a.mark();
        let (_, l, _, _) = summon_wait_trim(b, &a, "llama", *p, "").await;
        steps(b, SETTLE).await;
        let ev = a.events_since(m);
        let s = match paired_meta(&ev, l, IDX_LLAMA_STRENGTH) {
            Some(MetaValue::Int(s)) => s,
            other => panic!("vanilla: the finalized llama #{j} must sync strength; got {other:?}"),
        };
        assert!(
            (1..=5).contains(&s),
            "vanilla: setRandomStrength = 1 + nextInt(3|5) ∈ [1,5] \
             (Llama.java:94-98) for llama #{j}; got {s}"
        );
        let health = meta_float(&a, l, IDX_HEALTH).unwrap_or(f32::NAN);
        assert!(
            (15.0..=30.0).contains(&health),
            "vanilla: the finalized llama randomized MAX_HEALTH into \
             [15,30] (AbstractChestedHorse.randomizeAttributes 48-53 → \
             generateMaxHealth 980-982) for llama #{j}; got {health}"
        );
        if let Some(MetaValue::Int(v)) = paired_meta(&ev, l, IDX_LLAMA_VARIANT) {
            assert!(
                (0..=3).contains(&v),
                "vanilla: the spawn variant is 0..3 (Llama.java:462-464) \
                 for llama #{j}; got {v}"
            );
        }
    }
    a.assert_healthy();
}

/// VANILLA: `Llama.handleEating` 183-230 ageUp leg: `isBaby() && ageUp >
/// 0 && !isAgeLocked()` → `ageUp(seconds)` (208-214);
/// `AgeableMob.ageUp` 116-139: `age += seconds * 20`, `> 0` clamps to 0,
/// `setAge` 145-153 flips `DATA_BABY_ID` (index 16) ONLY when the 0
/// boundary is crossed; WHEAT ageUp 10 (+200 ticks), HAY_BLOCK ageUp 90
/// (+1800). The love branch (196-201) requires `isTamed() && getAge() ==
/// 0` — a wild baby can never satisfy it (double gate), and
/// `Animal.aiStep` 74-76 forces `inLove = 0` while `getAge() != 0`
/// anyway. NBT summon `{Age:-100}` is a baby (setAge crosses 0→-100,
/// index 16 true) without finalizeSpawn (SummonCommand.java:50-83).
/// PATH: five baby llamas: {Age:-100}+wheat, {Age:-24000}+wheat,
/// {Age:-100}+hay_block, {Age:-300}+wheat, {Age:-300}+hay_block.
/// EXPECT: row 1: consumed + eat sound + index 16 flips to false
/// (-100+200 → 0 boundary); row 2: consumed + eat sound + index 16 stays
/// true (-24000+200 = -23800, no crossing — no premature growth); row 3:
/// consumed + eat sound + index 16 false (-100+1800); rows 4-5 (GATE-1
/// B4 — the ageUp-constant discriminator): {Age:-300}+wheat STAYS baby
/// (-300+200 = -100 < 0 — wheat's ageUp is 10 s, Llama.java:189-192) while
/// {Age:-300}+hay_block GROWS (-300+1800 → 0 — hay's ageUp is 90 s,
/// 193-197): the pair separates the two constants, which the -100/-24000
/// rows cannot; no row emits EntityEvent 18 (wild).
/// WHY: +200 ticks from -100 crosses 0; from -24000 it does not; from -300
/// wheat does NOT but hay does — three distinct ageUp magnitudes observed
/// through the baby-flag boundary.
/// DETECTS: an ageUp that skips the boundary flip, a premature growth
/// (clamping at the wrong value), wheat/hay ageUp constants swapped or
/// wrong (the -300 pair fails for either), the love branch firing for a
/// wild baby.
/// LIMITS: the HAPPY_VILLAGER ageUp particles use `level().addParticle`
/// (empty server-side — `edge_breed_support` trap) and are not asserted;
/// heal amounts are not re-asserted here (full-health wild babies: the
/// heal gate 203-206 skips — the heal leg has its own exact-float coverage
/// in the llama feeding scenario and `sc_horse_food_heal_matrix`).
async fn sc_llama_baby_wheat_ageup_boundary(b: &Backend) {
    let a = rig(b, OP_B, [0.5, 64.0, 0.5]).await;
    // (nbt, item, expected baby flag after the feed)
    let rows: [(&str, &str, bool); 5] = [
        ("{Age:-100}", "wheat", false),     // -100 + 200 → 0: crosses
        ("{Age:-24000}", "wheat", true),    // -23800: no crossing
        ("{Age:-100}", "hay_block", false), // -100 + 1800 → 0: crosses
        ("{Age:-300}", "wheat", true),      // -300 + 200 = -100: stays baby
        ("{Age:-300}", "hay_block", false), // -300 + 1800 → 0: crosses
    ];
    let pos: [[f64; 3]; 5] = [
        [2.0, 64.0, 0.5],
        [-1.0, 64.0, 0.5],
        [0.5, 64.0, 2.0],
        [2.0, 64.0, 2.0],
        [-1.0, 64.0, 2.0],
    ];
    for (i, &(nbt, item, expect_baby)) in rows.iter().enumerate() {
        let ctx = format!("baby row {nbt}+{item}");
        let (_, l, _, _) = summon_wait(b, &a, "llama", pos[i], nbt).await;
        steps(b, SETTLE).await;
        assert_eq!(
            meta_bool(&a, l, IDX_BABY),
            Some(true),
            "vanilla: the {nbt} summon is a baby (index 16) for {ctx}"
        );
        inventory(b, &a, OP_B, &[(0, item, 4)]).await;
        let mf = a.mark();
        let ev = feed(b, &a, mf, l).await;
        assert_eq!(
            slot(&a, 36).count,
            3,
            "vanilla: {item} (llama_food.json) consumes 1 on the wild baby \
             (temper gate 216 `!isTamed()`) for {ctx}"
        );
        assert_one_eat_sound(&ev, "entity.llama.eat", &ctx);
        assert_eq!(
            meta_bool(&a, l, IDX_BABY),
            Some(expect_baby),
            "vanilla: ageUp({item}) must leave the baby flag at \
             {expect_baby} (AgeableMob.ageUp 116-139 + setAge 145-153) \
             for {ctx}"
        );
        assert!(
            !event_codes(&ev, l).contains(&EVT_IN_LOVE),
            "vanilla: the love branch requires `isTamed()` (Llama.java \
             196-201) — a wild baby never enters love for {ctx}"
        );
    }
    a.assert_healthy();
}

/// VANILLA: `TraderLlama extends Llama` (TraderLlama.java:24) with no
/// `handleEating`/`getMaxTemper`/`isFood` override → the identical
/// llama_food/temper-30 contract (Llama.java:178-180, 306-308). Its
/// `finalizeSpawn` 121-133 (COMMAND reason, null groupData →
/// `AgeableMobGroupData(false)`, which `Llama.finalizeSpawn` 238-252 then
/// replaces with a random-variant `LlamaGroupData` because it is not a
/// `LlamaGroupData`) leaves the trader llama an ADULT with random
/// strength/variant; `doPlayerRide` 80-84 only refuses mounting when the
/// leash holder is a `WanderingTrader` — an unleased summoned trader
/// llama mounts exactly like a llama. Taming is the shared
/// `RunAroundLikeCrazyGoal` (Llama.java:119-141 registers it) → temper 30
/// via 10 wheat feeds → the first roll tames.
/// PATH: pen2 trader llama → 10 wheat feeds → 11th refused → empty-hand
/// interact (ONE window: mount sweep + first roll) → 200 mounted ticks of
/// quiet.
/// EXPECT: strength ∈ [1,5] + health ∈ [15,30] + adult preconditions;
/// each feed consumed + `entity.llama.eat`; the 11th refused; the window
/// shows the mount + EntityEvent 7 with flag 0x02 and no EntityEvent 6;
/// 200 mounted ticks with no further taming event and no ejection.
/// WHY: inheritance without overrides is the whole contract — the
/// trader-llama-specific legs (the 47999-tick despawn delay,
/// `DEFAULT_DESPAWN_DELAY` 29 + `maybeDespawn` 97-106 + `canDespawn`
/// 108-114 whose `!isTamed()` gate taming blocks) need ~40 minutes of
/// virtual time and are explicitly NOT covered here.
/// DETECTS: a trader-llama food/temper divergence from llama, a broken
/// inherited taming path, a mount refusal for an unleased trader llama,
/// the crazy goal emitting for a tamed trader llama.
/// LIMITS: the WanderingTrader-leash mount refusal (doPlayerRide 80-84)
/// is uncovered (out of bounded reach — the leash fixture needs a
/// WanderingTrader; area doc); the DespawnDelay branch itself IS covered
/// by `sc_trader_llama_despawn_delay_nbt` below (the NBT override makes
/// it bounded; only the 47999 default is not waited out — r5 R-2); the
/// tame is pre-saturated (temper 30/30 before the mount), so the FIRST
/// roll tames — no session-count RNG here.
async fn sc_trader_llama_tame_inherited(b: &Backend) {
    let a = rig(b, OP_T, [12.5, 64.0, 12.5]).await;
    pen2(b, 12, 12).await;
    let (_, trader, _, _) = summon_wait_trim(b, &a, "trader_llama", [13.5, 64.0, 13.5], "").await;
    steps(b, SETTLE).await;

    // Preconditions: finalized (random strength/health) + adult (the
    // default baby flag never syncs).
    let s = match paired_meta(&a.events_since(0), trader, IDX_LLAMA_STRENGTH) {
        Some(MetaValue::Int(s)) => s,
        other => panic!("vanilla: the trader llama must sync strength; got {other:?}"),
    };
    assert!(
        (1..=5).contains(&s),
        "vanilla: the trader-llama strength ∈ [1,5] (Llama.setRandomStrength \
         via TraderLlama.finalizeSpawn); got {s}"
    );
    let health = meta_float(&a, trader, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (15.0..=30.0).contains(&health),
        "vanilla: the trader-llama max health randomized into [15,30] \
         (AbstractChestedHorse.randomizeAttributes); got {health}"
    );
    assert_eq!(
        meta_bool(&a, trader, IDX_BABY),
        None,
        "vanilla: the no-NBT trader-llama summon is an adult \
         (AgeableMob.finalizeSpawn 48-61 groupSize 0 gate); the default \
         baby flag never syncs"
    );

    // Temper preload: 10 wheat feeds (+3 each while wild), then refusal.
    inventory(b, &a, OP_T, &[(0, "wheat", 12)]).await;
    for i in 0..10u32 {
        let m = a.mark();
        let ev = feed(b, &a, m, trader).await;
        assert_eq!(
            slot(&a, 36).count,
            12 - (i + 1) as i32,
            "vanilla: trader-llama wheat feed #{i} consumes 1 \
             (inherited Llama.handleEating 216-219)"
        );
        assert_one_eat_sound(&ev, "entity.llama.eat", &format!("trader wheat feed #{i}"));
    }
    let m2 = a.mark();
    let ev = feed(b, &a, m2, trader).await;
    assert_eq!(
        slot(&a, 36).count,
        2,
        "vanilla: at temper 30/30 (Llama.getMaxTemper inherited) the 11th \
         wheat is refused"
    );
    assert!(
        sounds_named(&ev, "entity.llama.eat").is_empty(),
        "vanilla: the refused trader-llama feed plays no eat sound:\n{}",
        fmt_events(&ev)
    );

    // Mount + guaranteed first-roll tame (temper 30/30) — ONE window.
    inventory(b, &a, OP_T, &[]).await;
    let rider = a.entity();
    let m3 = a.mark();
    poke(b, &a, trader).await;
    await_event_bulk(
        b,
        &a,
        m3,
        ROLL_WINDOW,
        ROLL_CHUNK,
        "the trader-llama EntityEvent 7",
        |ev| has_event(ev, trader, EVT_TAMING_SUCCEEDED),
    )
    .await;
    steps(b, 2).await;
    let tame_ev = a.events_since(m3);
    let ps = set_passengers_events(&tame_ev);
    assert!(
        ps.iter()
            .any(|(_, v, passengers)| *v == trader && *passengers == vec![rider]),
        "vanilla: the unleased trader llama mounts like a llama \
         (TraderLlama.doPlayerRide 80-84):\n{}",
        fmt_events(&tame_ev)
    );
    assert!(
        !event_codes(&tame_ev, trader).contains(&EVT_TAMING_FAILED),
        "vanilla: temper 30/30 → the first roll tames (no EntityEvent 6)"
    );
    assert_tamed_bit(&a, trader, "the tamed trader llama");

    // Post-tame quiet: the tamed animal is never ejected and emits no
    // more taming events (canUse requires !isTamed()). GATE-1 B1: this
    // window MUST be awaited — an un-awaited `bulk_steps` future is never
    // polled and the window covered zero ticks (vacuous assertions).
    let m5 = a.mark();
    bulk_steps(b, 200, 25).await;
    let post = a.events_since(m5);
    let post_codes = event_codes(&post, trader);
    assert!(
        !post_codes.contains(&EVT_TAMING_FAILED) && !post_codes.contains(&EVT_TAMING_SUCCEEDED),
        "vanilla: the tamed trader llama emits no further taming events: \
         {post_codes:?}"
    );
    let post_ps = set_passengers_events(&post);
    assert!(
        ps.iter()
            .chain(post_ps.iter())
            .all(|(_, v, passengers)| !(*v == trader && passengers.is_empty())),
        "vanilla: the tamed, ridden trader llama is never ejected:\n{}",
        fmt_events(&post)
    );
    a.assert_healthy();
}

/// VANILLA: the `Llama.handleEating` 193-201 love branch (the hay_block
/// case: `isTamed() && getAge() == 0 && canFallInLove()` →
/// `setInLove`) is reached through FEEDING — `AbstractChestedHorse
/// .mobInteract` → `fedFood` → `handleEating` — NOT through mounting.
/// GATE-1 omission 4: the old "unreachable" justification cited the MOUNT
/// gate (AbstractHorse.mobInteract:677) — a non-sequitur: the love clause
/// has nothing to do with mounts. A tamed baby is trivially reachable:
/// `/summon minecraft:llama <pos> {Tame:1b, Age:-100}`
/// (`AbstractHorse.readAdditionalSaveData` reads Tame at :846). Hay #1:
/// the love check sees `getAge() = -100 ≠ 0` → NO event 18; then the
/// ageUp leg (208-215) grows the llama (ageUp 90 → -100+1800 → clamped to
/// 0, AgeableMob.ageUp). Hay #2: `age == 0` + tamed + `canFallInLove`
/// (`inLove <= 0`, Animal.java:178-180) → `setInLove` (182-189:
/// `inLove = 600` + EntityEvent 18 broadcast).
/// PATH: pen2 → summon `{Tame:1b, Age:-100}` → preconditions (tame bit +
/// baby flag) → hay #1 → hay #2.
/// EXPECT: preconditions: index 18 bit 0x02 SET (Tame:1b) + index 16 true;
/// hay #1 window: consumed 1 + one `entity.llama.eat` + ZERO EntityEvent
/// 18 + index 16 false (grown); hay #2 window: consumed 1 + one
/// `entity.llama.eat` + exactly one EntityEvent 18.
/// WHY: the two feeds isolate the `getAge() == 0` clause from the
/// `isTamed()` clause — feed #1 proves tamed-alone is insufficient (the
/// baby clause fails), feed #2 proves the pair sufficient.
/// DETECTS: a love branch missing the `getAge() == 0` clause (hay #1 would
/// emit 18), an ageUp that fails to grow a tamed baby, a `setInLove` that
/// skips the 18 broadcast.
/// LIMITS: the 600-tick inLove countdown (Animal.java:183) has no wire
/// surface (only the broadcast is observable); the llama is undamaged (the
/// heal gate 203-205 skips at full health — the heal leg is covered by the
/// feeding scenario's exact-float asserts).
async fn sc_llama_tamed_baby_love_isolation(b: &Backend) {
    let a = rig(b, OP_TB, [4.5, 64.0, 4.5]).await;
    pen2(b, 4, 4).await;
    let (_, llama, _, _) =
        summon_wait_trim(b, &a, "llama", [5.5, 64.0, 5.5], "{Tame:1b, Age:-100}").await;
    steps(b, SETTLE).await;

    // Preconditions: the NBT Tame flag + the baby flag, both fresh reads.
    assert_tamed_bit(&a, llama, "the {Tame:1b} NBT summon");
    assert_eq!(
        meta_bool(&a, llama, IDX_BABY),
        Some(true),
        "vanilla: the {{Age:-100}} NBT summon is a baby (index 16)"
    );

    inventory(b, &a, OP_TB, &[(0, "hay_block", 4)]).await;

    // Hay #1: tamed BABBY — the love clause fails on getAge() != 0; the
    // ageUp leg grows it.
    let m1 = a.mark();
    let ev1 = feed(b, &a, m1, llama).await;
    assert_eq!(
        slot(&a, 36).count,
        3,
        "vanilla: hay #1 is consumed 1 (the ageUp leg sets itemUsed, \
         Llama.java:208-215)"
    );
    assert_one_eat_sound(&ev1, "entity.llama.eat", "hay #1 (tamed baby)");
    assert!(
        !event_codes(&ev1, llama).contains(&EVT_IN_LOVE),
        "vanilla: hay #1 on a TAMED BABY emits no EntityEvent 18 — the \
         love clause requires `getAge() == 0` (Llama.java:197):\n{}",
        fmt_events(&ev1)
    );
    assert_eq!(
        meta_bool(&a, llama, IDX_BABY),
        Some(false),
        "vanilla: hay #1's ageUp(90) grows the tamed baby (-100+1800 → 0 \
         clamp, AgeableMob.ageUp)"
    );

    // Hay #2: tamed ADULT — the clause pair holds → exactly one 18.
    let m2 = a.mark();
    let ev2 = feed(b, &a, m2, llama).await;
    assert_eq!(
        slot(&a, 36).count,
        2,
        "vanilla: hay #2 is consumed 1 (the love branch sets itemUsed)"
    );
    assert_one_eat_sound(&ev2, "entity.llama.eat", "hay #2 (tamed adult)");
    let codes2 = event_codes(&ev2, llama);
    assert_eq!(
        codes2.iter().filter(|c| **c == EVT_IN_LOVE).count(),
        1,
        "vanilla: hay #2 on a tamed ADULT llama emits exactly one EntityEvent \
         18 (`setInLove` broadcasts, Animal.java:182-189): {codes2:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `TraderLlama.maybeDespawn` 96-105 (called from `aiStep`
/// 88-94, server-side only): every server tick, IF `canDespawn()`
/// (108-109: `!isTamed() && !isLeashedToSomethingOtherThanTheWanderingTrader
/// () && !hasExactlyOnePlayerPassenger() && !isAgeLocked() &&
/// !isPersistenceRequired()`), `despawnDelay` decrements; `<= 0` →
/// `removeLeash()` + `discard()` → RemoveEntities. The field defaults to
/// 47999 (:30), BUT `readAdditionalSaveData` 59-62 reads `DespawnDelay`
/// from NBT — so `/summon minecraft:trader_llama <pos> {DespawnDelay:5}`
/// (NBT form → finalize=false, SummonCommand.java:45-46) discards after
/// ~5 ticks. GATE-1 omission 1: this IS a taming branch — `canDespawn`'s
/// `!isTamed()` gate means taming (this slice's subject) suppresses the
/// despawn; the old "47999 ticks out of bounded reach" claim ignored the
/// NBT override.
/// PATH: (A) wild `{DespawnDelay:5}` trader llama → RemoveEntities within
/// a bounded window; (B) tamed `{DespawnDelay:5, Tame:1b}` → NO removal
/// carrying its id within the same 20-tick window.
/// EXPECT: (A) the AddEntity is followed by a RemoveEntities containing
/// the id within ~20 ticks (5 decrements at 1/tick + margin); (B) the tame
/// bit 0x02 is set (AbstractHorse.java:846) and no RemoveEntities carries
/// its id within the window.
/// WHY: the two rows pin the delay override AND its taming gate — the
/// causal pair (NBT value → discard; tamed → kept).
/// DETECTS: a DespawnDelay NBT that is not read (row A survives), a
/// canDespawn missing the !isTamed() gate (row B despawns), a despawn that
/// skips RemoveEntities.
/// LIMITS: the 47999 default itself is not waited out (the NBT override
/// makes the branch bounded instead); the leash gates
/// (`isLeashedToWanderingTrader` / `hasExactlyOnePlayerPassenger`) need a
/// WanderingTrader / mount fixture — deferred with the leash scope (area
/// doc).
async fn sc_trader_llama_despawn_delay_nbt(b: &Backend) {
    let a = rig(b, OP_TD, [0.5, 64.0, 0.5]).await;
    pen2(b, 2, 2).await;

    // Row A: wild + DespawnDelay:5 → discard within ~5 ticks.
    let (_, wild, _, _) =
        summon_wait_trim(b, &a, "trader_llama", [2.5, 64.0, 2.5], "{DespawnDelay:5}").await;
    let m_wild = a.mark();
    await_event(
        b,
        &a,
        m_wild,
        20,
        &format!("the RemoveEntities of the wild DespawnDelay:5 trader llama {wild}"),
        |ev| {
            ev.iter()
                .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&wild)))
        },
    )
    .await;

    // Row B: tamed + DespawnDelay:5 → the !isTamed() gate holds it.
    let (_, tamed, _, _) = summon_wait_trim(
        b,
        &a,
        "trader_llama",
        [3.5, 64.0, 2.5],
        "{DespawnDelay:5, Tame:1b}",
    )
    .await;
    assert_tamed_bit(&a, tamed, "the {Tame:1b} NBT trader llama");
    let m_tamed = a.mark();
    bulk_steps(b, 20, 20).await;
    let post = a.events_since(m_tamed);
    let removed: Vec<i32> = post
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } => Some(ids.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(
        !removed.contains(&tamed),
        "vanilla: a TAMED trader llama never despawns — canDespawn's \
         !isTamed() gate (TraderLlama.java:108-109) outranks the \
         DespawnDelay NBT; RemoveEntities carried {removed:?}"
    );
    a.assert_healthy();
}

/// VANILLA: breeding = `BreedGoal` (BreedGoal.java:35-42 canUse requires
/// `isInLove()` + a free partner within 8 blocks; tick 56-66: `moveTo`
/// partner, `++loveTime`, and `loveTime >= adjustedTickDelay(60) &&
/// distanceToSqr < 9` → `spawnChildFromBreeding`) →
/// `Animal.spawnChildFromBreeding` 215-224: offspring =
/// `getBreedOffspring`, `setBaby(true)` (219), `snapTo` parent (220),
/// `finalizeSpawnChildFromBreeding` 226-242 (`setAge(6000)` on BOTH
/// parents 233-234 + `resetLove` 235-236, breeding broadcast 18 at 237,
/// ExperienceOrb 238-239), then `addFreshEntityWithPassengers` (222).
/// `Llama.getBreedOffspring` 326-341: `makeNewLlama` +
/// `setOffspringAttributes` (AbstractHorse 868-872 →
/// `createOffspringAttribute` 880-903) + `babyStrength =
/// nextInt(max(strong1, strong2)) + 1` (+1 at 3%) → `setStrength` clamps
/// to [1,5] (90-92) + `setVariant` inherited from a random parent.
/// GATE-1 omission 3: bounded taming-adjacent invariants ARE authorable
/// here — love needs this slice's taming contract (`{Tame:1b}` NBT + the
/// hay love branch), and every offspring invariant is a clamped range.
/// r5 B-2/B-7: the two former LIMITS claims below are REPLACED by
/// assertions. B-7 derivation (createOffspringAttribute 880-903, called
/// via setOffspringAttributes 868-872 with MIN/MAX_HEALTH = 15.0/30.0 —
/// the generateMaxHealth 980-982 static fields 15+0+0 / 15+(8−1)+(9−1)):
/// two 53.0 parents clamp to 30 (884-885), margin = 0.15×15 = 2.25
/// (886), range = |30−30| + 2×2.25 = 4.5 (887), average = 30 (888),
/// babyQuality = (nextDouble×3)/3 − 0.5 ∈ [−0.5, 0.5) (889) → newValue
/// = 30 + 4.5q ∈ [27.75, 32.25) (890) → the reflection (893-900) folds
/// (30, 32.25) onto (27.75, 30] → the constructor health 53
/// (LivingEntity.java:292) is clamped down to newValue at the first
/// attribute refresh (refreshDirtyAttributes 3027 → onAttributeUpdated
/// 1196-1203 MAX_HEALTH branch) → the settled index-9 health lands in
/// [27.75, 30]. B-2: the parents' `setAge(6000)` (233-234) has no DIRECT
/// wire surface (age is not synched — only the baby flag is) but IS
/// wire-observable through the re-feed rejection: `resetLove` (235-236)
/// makes `canFallInLove()` TRUE again, so the love clause's `getAge() ==
/// 0` (Llama.java:197) is the SOLE blocker — a pre-breeding feed emits
/// 18 + consumes, the post-breeding re-feed of the SAME item rejects
/// completely.
/// PATH: pen2 (2×2) → two ADJACENT `{Tame:1b}` adult llamas (distance
/// √2 < 3 — mating needs no approach) → hay #1 (18 #1) → hay #2 (18 #2)
/// → awaited ≤ 300-tick window for the offspring AddEntity (BreedGoal
/// mates at loveTime ≥ 30-60 while both are in love; `inLove = 600`,
/// Animal.java:183).
/// EXPECT: exactly three EntityEvent 18 across the whole window — one
/// per hay feed PLUS the breeding broadcast itself
/// (`finalizeSpawnChildFromBreeding` re-broadcasts 18 — Animal.java:237;
/// which parent emits the third is RNG) — and an ExperienceOrb AddEntity
/// (MOB_DROPS default true, Animal.java:238-240); the offspring: a llama
/// AddEntity, index 16 baby TRUE (`setBaby`), index 20 strength ∈ [1,5]
/// (the setStrength clamp), index 21 variant omitted or ∈ [0,3]
/// (CREAMY-inheriting parents → default 0 may be omitted — `set` dirties
/// only on change).
/// WHY: the adjacent summon + small pen removes the approach RNG; the
/// invariants are the clamped ranges the source guarantees for ANY parent
/// pair (strength clamp 90-92; variant enum 462-464).
/// DETECTS: breeding that never fires (love without a working BreedGoal),
/// an offspring strength outside [1,5] (a missing clamp), a variant
/// outside [0,3], a non-baby offspring (a missing setBaby), a missing
/// breeding broadcast or XP orb.
/// LIMITS: the offspring's EXACT newValue is RNG (babyQuality 889 — only
/// the [27.75, 30] range is the per-seed invariant; r5 B-7 asserts the
/// settled index-9 health). The parents' `setAge(6000)` has no DIRECT
/// wire surface; r5 B-2 asserts it THROUGH the re-feed rejection. The
/// offspring's snapTo position is not asserted (parents may drift within
/// the pen). The XP orb VALUE (nextInt(7)+1) is RNG — presence only.
async fn sc_llama_breeding_offspring_invariants(b: &Backend) {
    let a = rig(b, OP_BR, [5.5, 64.0, 4.5]).await;
    pen2(b, 4, 4).await;
    let (_, llama_a, _, _) = summon_wait_trim(b, &a, "llama", [4.5, 64.0, 4.5], "{Tame:1b}").await;
    let (_, llama_b, _, _) = summon_wait_trim(b, &a, "llama", [5.5, 64.0, 5.5], "{Tame:1b}").await;
    steps(b, SETTLE).await;
    assert_tamed_bit(&a, llama_a, "breeding parent A");
    assert_tamed_bit(&a, llama_b, "breeding parent B");

    inventory(b, &a, OP_BR, &[(0, "hay_block", 4)]).await;
    let m1 = a.mark();
    let ev1 = feed(b, &a, m1, llama_a).await;
    assert_eq!(
        slot(&a, 36).count,
        3,
        "vanilla: hay #1 is consumed 1 (parent A's love branch sets itemUsed)"
    );
    assert_eq!(
        event_codes(&ev1, llama_a)
            .iter()
            .filter(|c| **c == EVT_IN_LOVE)
            .count(),
        1,
        "vanilla: hay #1 puts parent A in love (exactly one EntityEvent 18)"
    );
    let m2 = a.mark();
    let ev2 = feed(b, &a, m2, llama_b).await;
    assert_eq!(
        slot(&a, 36).count,
        2,
        "vanilla: hay #2 is consumed 1 (parent B's love branch sets itemUsed)"
    );
    assert_eq!(
        event_codes(&ev2, llama_b)
            .iter()
            .filter(|c| **c == EVT_IN_LOVE)
            .count(),
        1,
        "vanilla: hay #2 puts parent B in love (exactly one EntityEvent 18)"
    );

    // Breeding window: the offspring AddEntity (both parents in love,
    // adjacent, pen-contained).
    let llama_kind = crate::vanilla_likeness::vanilla::entity_type("llama");
    await_event_bulk(
        b,
        &a,
        m2,
        300,
        25,
        "the breeding offspring AddEntity",
        |ev| !added(ev, llama_kind).is_empty(),
    )
    .await;
    steps(b, 2).await;
    let all = a.events_since(m2);
    let adds = added(&all, llama_kind);
    assert!(
        !adds.is_empty(),
        "vanilla: the two adjacent, tamed, in-love llamas bred — a third \
         llama AddEntity must appear within 300 ticks (BreedGoal.java \
         56-66 + Animal.java:211-222)"
    );
    let offspring = adds[0].1;
    assert_eq!(
        meta_bool(&a, offspring, IDX_BABY),
        Some(true),
        "vanilla: the offspring is a baby (`setBaby(true)`, Animal.java \
         219-220)"
    );
    let s = match paired_meta(&all, offspring, IDX_LLAMA_STRENGTH) {
        Some(MetaValue::Int(s)) => s,
        other => panic!("vanilla: the offspring must sync strength (index 20); got {other:?}"),
    };
    assert!(
        (1..=5).contains(&s),
        "vanilla: offspring strength = setStrength(nextInt(max)+1 [+3%]) \
         clamped to [1,5] (Llama.java:332-338, 90-92); got {s}"
    );
    if let Some(MetaValue::Int(v)) = paired_meta(&all, offspring, IDX_LLAMA_VARIANT) {
        assert!(
            (0..=3).contains(&v),
            "vanilla: the offspring variant inherits a CREAMY parent (0) or \
             is omitted (set dirties only on change); got {v}"
        );
    }
    // B-7 (r5): the offspring MAX_HEALTH range IS assertable — the old
    // LIMITS called it "internal sync timing" and skipped it. Full
    // derivation in the VANILLA block above; the short form: two 53.0
    // parents clamp to 30, margin 2.25, range 4.5, babyQuality ∈
    // [-0.5, 0.5) → newValue ∈ [27.75, 32.25) → the 893-900 reflection
    // folds it to [27.75, 30] → the constructor health 53 (LivingEntity
    // .java:292) is clamped down at the first attribute refresh
    // (refreshDirtyAttributes 3027 → onAttributeUpdated 1196-1203) →
    // the settled index-9 health (undamaged: == the new MAX_HEALTH)
    // lands in [27.75, 30].
    steps(b, 4).await;
    let oh = meta_float(&a, offspring, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (27.75 - 1e-4..=30.0 + 1e-4).contains(&oh),
        "vanilla: the offspring health (== its undamaged MAX_HEALTH base) \
         lands in [27.75, 30]: two 53.0 parents clamp to 30, margin 2.25, \
         range 4.5, babyQuality ∈ [-0.5,0.5) → [27.75,32.25) → the \
         893-900 reflection folds it to [27.75,30] \
         (createOffspringAttribute 880-903 + onAttributeUpdated \
         LivingEntity.java:1196-1203); got {oh}"
    );
    // ExperienceOrb: breeding spawns one (MOB_DROPS default true,
    // Animal.finalizeSpawnChildFromBreeding 238-240; value nextInt(7)+1
    // is RNG — presence only).
    let orb_kind = crate::vanilla_likeness::vanilla::entity_type("experience_orb");
    assert!(
        !added(&all, orb_kind).is_empty(),
        "vanilla: breeding spawns an ExperienceOrb (MOB_DROPS gamerule, \
         Animal.java:238-240)"
    );
    // Exactly THREE love events total: one per hay feed + the breeding
    // broadcast itself (`finalizeSpawnChildFromBreeding` re-broadcasts 18
    // — Animal.java:237; the r2 first run observed left: 3 when this test
    // expected 2). Which parent emits the third is RNG (whichever
    // BreedGoal breeds first) — the total is the invariant.
    let since_m1 = a.events_since(m1);
    let love_total = event_codes(&since_m1, llama_a)
        .iter()
        .filter(|c| **c == EVT_IN_LOVE)
        .count()
        + event_codes(&since_m1, llama_b)
            .iter()
            .filter(|c| **c == EVT_IN_LOVE)
            .count();
    assert_eq!(
        love_total, 3,
        "vanilla: exactly three EntityEvent 18 — two feed loves + the \
         breeding broadcast (Animal.java:237)"
    );
    // B-2 (r5): the post-breeding re-feed rejection — the wire-observable
    // consequence of finalizeSpawnChildFromBreeding's setAge(6000)
    // (Animal.java:233-234). Both parents now fail the love clause's
    // `getAge() == 0` (Llama.java:197); NOTE `canFallInLove()` is TRUE
    // again (resetLove 235-236) — the AGE clause is the SOLE blocker, so
    // a mutant dropping it would emit a second 18 HERE. Full health →
    // the heal gate skips (203-206); adult → the ageUp gate skips
    // (208-214); temper 0 + tamed + !itemUsed → the temper gate skips
    // (216-219) → itemUsed false → NOTHING consumed, no eat sound
    // (221-227), no 18 — vs the pre-breeding feeds above (each consumed
    // 1 + exactly one 18). The hand still holds the 2 unconsumed hay
    // blocks (4 given, 2 consumed by feeds #1/#2).
    let m3 = a.mark();
    let ev3 = feed(b, &a, m3, llama_a).await;
    assert_eq!(
        slot(&a, 36).count,
        2,
        "vanilla: the post-breeding re-feed consumes NOTHING (the parents' \
         new age 6000 ≠ 0 blocks the love clause — Animal.java:233-234 + \
         Llama.java:196-201; the heal/ageUp/temper gates all skip)"
    );
    assert!(
        sounds_named(&ev3, "entity.llama.eat").is_empty(),
        "vanilla: the refused post-breeding hay plays no eat sound \
         (itemUsed false — Llama.java:221-227):\n{}",
        fmt_events(&ev3)
    );
    let loves3 = event_codes(&ev3, llama_a)
        .iter()
        .filter(|c| **c == EVT_IN_LOVE)
        .count();
    assert_eq!(
        loves3, 0,
        "vanilla: the post-breeding re-feed emits NO EntityEvent 18 — \
         canFallInLove() is true again (resetLove 235-236) but \
         getAge()==6000 ≠ 0 blocks the clause (Llama.java:197): {loves3}"
    );
    a.assert_healthy();
}

dual! {
    llama_tame_wheat_saturation_hay_love_and_heal / stock_llama_tame_wheat_saturation_hay_love_and_heal => sc_llama_tame_wheat_saturation_hay_love_and_heal();
    llama_strength_clamp_matrix_and_finalize_spawn_ranges / stock_llama_strength_clamp_matrix_and_finalize_spawn_ranges => sc_llama_strength_clamp_matrix();
    llama_baby_wheat_ageup_boundary / stock_llama_baby_wheat_ageup_boundary => sc_llama_baby_wheat_ageup_boundary();
    trader_llama_tame_inherited / stock_trader_llama_tame_inherited => sc_trader_llama_tame_inherited();
    llama_tamed_baby_love_isolation / stock_llama_tamed_baby_love_isolation => sc_llama_tamed_baby_love_isolation();
    trader_llama_despawn_delay_nbt / stock_trader_llama_despawn_delay_nbt => sc_trader_llama_despawn_delay_nbt();
    llama_breeding_offspring_invariants / stock_llama_breeding_offspring_invariants => sc_llama_breeding_offspring_invariants();
}
