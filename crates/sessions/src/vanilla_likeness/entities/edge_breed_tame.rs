//! Taming end to end (slice `edge_breed`, wave 2): wolf collar dyeing, the
//! healing feed of a tamed wolf, love entry through the full-health feed
//! branch, the tamed-only wolf breeding gate (wild wolves in love do not
//! breed; a tamed pair breeds a tamed, owned, red-collared pup), cat
//! taming (1/3 per cod, EntityEvent 6/7, no health side effect), ocelot
//! TRUST (1/3 per cod, EntityEvent 40/41, `DATA_TRUSTING` index 18 — the
//! 26.3 replacement for ocelot taming) and parrot taming (1/10 per seed,
//! PARROT_EAT sound at NEUTRAL/1.0/pitch (0.8, 1.2)) plus the cookie
//! death (PARROT_POISONOUS_FOOD → POISON + `hurt(MAX_VALUE)`).
//!
//! Already covered elsewhere and not repeated here: per-bone taming event
//! pairing and the smoke-before-hearts order (`edge_sync_events::
//! taming_events` for the wolf), tamed-wolf flags/owner/40-health basics
//! and the sitting toggle and owner-attack coordination (`mobs_deep`),
//! shearing drops (combat/ai_deep).
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and
//! `unz/data/minecraft/`):
//! - `world/entity/animal/wolf/Wolf.java`: `mobInteract` 441-494 (tamed +
//!   WOLF_FOOD + `health < max` → `feed(player, hand, item, 2.0F, 2.0F)`;
//!   WOLF_COLLAR_DYES + owner + `color != getCollarColor()` →
//!   `setCollarColor` + consume 1; wild + BONE + `!isAngry()` → consume +
//!   `tryToTame`; anything else → `super.mobInteract`), `tryToTame`
//!   496-507 (`random.nextInt(3) == 0` → `tame` + sit + EntityEvent 7,
//!   else EntityEvent 6), `applyTamingSideEffects` 420-428 (tamed: MAX_HEALTH
//!   base 40 + health 40), `DEFAULT_COLLAR_COLOR = RED` 109, `isFood`
//!   537-539 (`#minecraft:wolf_food`), `canMate` 617-631 (tamed-only,
//!   partner not sitting, both in love), `getBreedOffspring` 585-611 (tamed
//!   pup: owner reference + `setTame(true, true)` + mixed collar color +
//!   random variant), `PERSISTENT_ANGER_TIME` 116.
//! - `world/entity/TamableAnimal.java`: `feed` 142-148
//!   (`heal(healingFactor * nutrition)`), `tame` 178-185, `setTame` 125-138
//!   (flag bit 0x04), `isInSittingPose`/`setInSittingPose` 150-163 (bit
//!   0x01), `DATA_FLAGS_ID` 18 / `DATA_OWNERUUID_ID` 19.
//! - `world/entity/animal/Animal.java`: `mobInteract` 144-174 (the
//!   full-health feed falls through to `super` → love entry at `age == 0`
//!   + `canFallInLove()`), `canMate` 211-213.
//! - `world/entity/animal/feline/Cat.java`: `mobInteract` 452-460 (wild +
//!   CAT_FOOD → `usePlayerItem` + `tryToTame` + persistence + eating
//!   sound), `tryToTame` 499-508 (`nextInt(3) == 0` → tame + sit +
//!   EntityEvent 7, else 6), `isFood` 472-474; NO `applyTamingSideEffects`
//!   override (max health stays 10).
//! - `world/entity/animal/feline/Ocelot.java`: `mobInteract` 171-191
//!   (tempt-goal/`!isTrusting`/OCELOT_FOOD/`distanceToSqr < 9` gate →
//!   consume + `nextInt(3) == 0` → `setTrusting(true)` + EntityEvent 41,
//!   else 40), `DATA_TRUSTING` 65 (index 18), `isFood` 245-247; Ocelot
//!   extends `Animal`, NOT `TamableAnimal` — there is no taming path.
//! - `world/entity/animal/parrot/Parrot.java`: `mobInteract` 256-294
//!   (wild + PARROT_FOOD → consume + PARROT_EAT sound (NEUTRAL, 1.0,
//!   `1.0F + (rand-rand)*0.2F`) + `nextInt(10) == 0` → tame + EntityEvent
//!   7, else 6; tamed + owned + `!isFlying` → sit toggle WITHOUT
//!   consuming; PARROT_POISONOUS_FOOD → consume + POISON 900 +
//!   `hurt(playerAttack, Float.MAX_VALUE)` unless creative/invulnerable),
//!   `getSoundSource` 373-375 (NEUTRAL).
//! - `world/entity/animal/parrot/ShoulderRidingEntity.java` 22-56: the
//!   shoulder mount DISCARDS the entity into player NBT (AI-driven
//!   `LandOnOwnersShoulderGoal`; not interact-reachable).
//! - `unz/data/minecraft/tags/item/`: `wolf_food.json` (`#minecraft:meat`
//!   includes porkchop), `cat_food.json`/`ocelot_food.json` (cod, salmon),
//!   `parrot_food.json` (seeds), `parrot_poisonous_food.json` (cookie),
//!   `meat.json`, `wolf_collar_dyes.json` (`#minecraft:dyes`).
//! - `world/item/DyeColor.java:33,121-125` (RED 14, BLUE 11;
//!   `getMixedColor`: recipe mix or random between the two — same-color
//!   parents always yield that color), `world/item/Foods`→
//!   `world/food/Foods.java:32` (PORKCHOP nutrition 3 → heal 2.0*3 = 6.0).
//! - `sounds/SoundEvents.java:1205` (`entity.parrot.eat`),
//!   `sounds/SoundSource.java:5` (NEUTRAL 6).
use super::edge_breed_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP: &str = "TameOp";

async fn rig(b: &Backend, pos: [f64; 3]) -> Client {
    let a = op_player(b, OP, pos).await;
    b.freeze().await;
    a
}

/// Feeds `item` until the tamed bit (index 18, 0x04) sets for a Cat with
/// the same 1/3-per-attempt invariant as the wolf (`Cat.tryToTame`,
/// Cat.java:499-508). Returns (bones/foods used, event sequence 6/7).
async fn tame_with_food(b: &Backend, c: &Client, mob: i32, item: &str, max: u32) -> (u32, Vec<i8>) {
    // Clone first: see `tame_wolf` — a held ClientState guard across the
    // await self-deadlocks in `cmd` -> `until`.
    let name = c.st().name.clone();
    inventory(b, c, &name, &[(0, item, 64)]).await;
    let mut seq = Vec::new();
    for used in 1..=max {
        let m = c.mark();
        poke(b, c, mob).await;
        b.tick(2).await;
        let codes: Vec<i8> = event_codes(&c.events_since(m), mob)
            .into_iter()
            .filter(|e| *e == 6 || *e == 7)
            .collect();
        assert_eq!(
            codes.len(),
            1,
            "vanilla: exactly one taming EntityEvent per feed ({item}): {codes:?}\n{}",
            fmt_events(&c.events_since(m))
        );
        seq.push(codes[0]);
        let flags = meta_byte(c, mob, IDX_TAMED_FLAGS).unwrap_or(0);
        if flags & 0x04 != 0 {
            return (used, seq);
        }
    }
    panic!(
        "#{mob} was not tamed within {max} {item} (vanilla 1/3 per attempt; \
         failure probability (2/3)^{max} < 1e-7); sequence {seq:?}"
    );
}

// ---------------------------------------------------------------------------

/// VANILLA: `Wolf.java:450-486` (collar dye on a tamed, owned wolf:
///   `WOLF_COLLAR_DYES` + `DYE` component != current color →
///   `setCollarColor` + consume 1; same color → fall through, no
///   consumption), `Wolf.java:109` (default collar RED = 14),
///   `TamableAnimal.java:142-148` + `Foods.java:32` (feeding a hurt tamed
///   wolf heals `2.0 * 3 = 6.0` and consumes 1), `Wolf.java:444-448` (the
///   heal branch needs `health < max`), `Animal.java:153-157` (a full-health
///   feed falls through to `super` → love entry).
/// PATH: wild wolf + blue dye (refused) → tame → blue/red dyeing →
///   8 spaced punches → two porkchop heals → a third porkchop at full
///   health.
/// EXPECT: the wild-wolf dye is refused (no consumption, collar not set);
///   after taming, blue dye sets collar index 21 to 11 and consumes 1, a
///   second blue is refused, red sets 14 and consumes 1; after 8 punches
///   (15-tick spacing, full charge) health is 32.0; porkchop #1 heals to
///   38.0, #2 to 40.0 (clamped), and #3 (full health) emits EntityEvent 18
///   and consumes 1 — each feed consuming exactly 1.
/// WHY: `heal(2.0F * nutrition)` with PORKCHOP nutrition 3 is +6.0 per
///   feed; the 32→38→40 samples prove the exact heal amount (a clamp-only
///   implementation could not show 38.0).
/// DETECTS: missing collar dyeing, dye consumed on the same color, missing
///   healing feed, wrong heal amount, love entry blocked at full health.
/// LIMITS: the wolf is penned (knockback containment); punches use 15-tick
///   spacing so every hit lands at full charge (loot_xp_matrix trap).
async fn sc_wolf_collar_dye_healing_feed_and_full_health_love(b: &Backend) {
    let a = rig(b, [0.5, 64.0, 0.5]).await;
    pen1(b, 2, 0).await;
    let (_, wolf, _, _) = summon_wait(b, &a, "wolf", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;

    // Wild wolf + dye: refused (the tamed branch gates everything).
    inventory(b, &a, OP, &[(0, "blue_dye", 8)]).await;
    let m0 = a.mark();
    poke(b, &a, wolf).await;
    steps(b, 4).await;
    assert_eq!(
        slot(&a, 36).count,
        8,
        "vanilla: dye on a wild wolf is not consumed (Wolf.java:444/487)"
    );
    assert_ne!(
        meta_int(&a, wolf, IDX_WOLF_COLLAR),
        Some(DYE_BLUE),
        "vanilla: a wild wolf has no collar change path"
    );
    let _ = m0;

    // Tame (1/3 per bone; ≤40 bones, failure < 1e-7).
    let _used = tame_wolf(b, &a, wolf, 40).await;
    assert!(
        meta_byte(&a, wolf, IDX_TAMED_FLAGS).unwrap_or(0) & 0x04 != 0,
        "the wolf must be tamed"
    );

    // Collar dyeing on the tamed wolf.
    inventory(b, &a, OP, &[(0, "blue_dye", 8)]).await;
    poke(b, &a, wolf).await;
    steps(b, 4).await;
    assert_eq!(
        slot(&a, 36).count,
        7,
        "vanilla: dyeing a tamed wolf's collar consumes 1 (Wolf.java:484)"
    );
    assert_eq!(
        meta_int(&a, wolf, IDX_WOLF_COLLAR),
        Some(DYE_BLUE),
        "vanilla: `DATA_COLLAR_COLOR` (index 21) carries the DyeColor id (Wolf.java:571-577)"
    );
    poke(b, &a, wolf).await; // same color again: refused
    steps(b, 4).await;
    assert_eq!(
        slot(&a, 36).count,
        7,
        "vanilla: the same collar color is not consumed (Wolf.java:482)"
    );
    assert_eq!(meta_int(&a, wolf, IDX_WOLF_COLLAR), Some(DYE_BLUE));
    inventory(b, &a, OP, &[(0, "red_dye", 4)]).await;
    poke(b, &a, wolf).await;
    steps(b, 4).await;
    assert_eq!(slot(&a, 36).count, 3, "vanilla: red dye consumed");
    assert_eq!(
        meta_int(&a, wolf, IDX_WOLF_COLLAR),
        Some(DYE_RED),
        "collar back to RED (14)"
    );

    // Damage: 8 full-damage bare-hand hits (15-tick spacing).
    for _ in 0..8 {
        a.send(out::attack(wolf));
        steps(b, 15).await;
    }
    steps(b, 2).await;
    assert_eq!(
        meta_float(&a, wolf, IDX_HEALTH),
        Some(32.0),
        "vanilla: 8 x 1.0 bare-hand damage on the 40-health tamed wolf (Wolf.java:422-423)"
    );

    // Healing feeds: +6.0 each (2.0 * PORKCHOP nutrition 3).
    inventory(b, &a, OP, &[(0, "porkchop", 8)]).await;
    poke(b, &a, wolf).await;
    steps(b, 4).await;
    assert_eq!(
        slot(&a, 36).count,
        7,
        "vanilla: `usePlayerItem` consumes the porkchop (TamableAnimal.java:145)"
    );
    assert_eq!(
        meta_float(&a, wolf, IDX_HEALTH),
        Some(38.0),
        "vanilla: `feed(..., 2.0F, 2.0F)` heals 2.0*3 = 6.0 → 38.0 (TamableAnimal.java:146, Foods.java:32)"
    );
    poke(b, &a, wolf).await;
    steps(b, 4).await;
    assert_eq!(slot(&a, 36).count, 6);
    assert_eq!(
        meta_float(&a, wolf, IDX_HEALTH),
        Some(40.0),
        "vanilla: 38 + 6 clamps at the 40 max health"
    );

    // Full-health feed: the heal branch is skipped → love entry.
    let m1 = a.mark();
    poke(b, &a, wolf).await;
    await_event(
        b,
        &a,
        m1,
        10,
        "EntityEvent 18 on the full-health feed",
        |ev| has_event(ev, wolf, 18),
    )
    .await;
    assert_eq!(
        slot(&a, 36).count,
        5,
        "vanilla: the love-entry feed consumes 1 (Animal.java:154-155)"
    );
    a.assert_healthy();
}

/// VANILLA: `Wolf.java:617-631` (`canMate`: tamed-only, partner not
///   sitting, both in love) + `Animal.java:211-213`;
///   `Wolf.java:585-611` (`getBreedOffspring`: tamed pup inherits the owner
///   reference, `setTame(true, true)`, mixed collar color);
///   `Animal.java:144-174` (meat on a WILD wolf falls through to `super` →
///   love entry, so wild wolves DO emit EntityEvent 18 but never breed);
///   `DyeColor.java:121-125` (same-color parents → that color);
///   `Wolf.java:109` + `:222` (collar default RED; `SynchedEntityData.set`
///   dirties only on change, so a RED-inherited collar never syncs);
///   `Mob.java:784-806` + `GoalSelector.java:133-148` (parity AI: goals
///   without `requiresUpdateEveryTick` advance on alternate real ticks —
///   a BreedGoal cycle spans ~120 real ticks).
/// PATH: two wild wolves in a 2x1 pen fed porkchop (both in love, no
///   breeding) → both tamed → both stood up → both collars dyed BLUE →
///   BreedGoal → baby wolf.
/// EXPECT: no baby wolf within 100 ticks of the wild love pair; after both
///   are tamed, stood up (pose bit 0x01 clear) and collar-dyed blue,
///   exactly one baby wolf appears within [mark, mark+122] ticks of the
///   stand-up mark, with DATA_BABY_ID (16) true, tamed bit 0x04, owner
///   UUID = the player, collar 11 (BLUE — inherited via `getMixedColor`
///   and wire-observable precisely because it differs from the RED
///   default) and health 40.0.
/// WHY: `canMate` rejects untamed wolves, so the wild love pair cannot
///   breed; the pup's tamed/owned/collar state is set in
///   `getBreedOffspring` before it spawns (hence visible in its pairing).
///   The parents are dyed blue because a RED pup collar would equal the
///   entity-data default and never sync (set dirties only on change).
/// DETECTS: cross-state breeding (wild pair), untamed offspring, missing
///   owner/collar inheritance, missing baby flag, collar-inheritance loss.
/// LIMITS: the standing-up window races the pup's own sit pose (a running
///   BreedGoal keeps ticking regardless — `canContinueToUse` does not
///   re-check sitting), and the pre-mark love start leaves the goal at an
///   arbitrary phase, hence the [mark, mark+122] window (one parity-driven
///   goal cycle).
async fn sc_tamed_wolves_breed_wild_wolves_do_not(b: &Backend) {
    let a = rig(b, [0.5, 64.0, 1.5]).await;
    for y in [64, 65] {
        for p in [
            [0, y, 2],
            [1, y, 2],
            [0, y, 4],
            [1, y, 4],
            [-1, y, 3],
            [2, y, 3],
        ] {
            b.set_block(p, "stone", &[]).await;
        }
    }
    let (_, w1, _, _) = summon_wait(b, &a, "wolf", [0.5, 64.0, 3.5], "{}").await;
    let (_, w2, _, _) = summon_wait(b, &a, "wolf", [1.5, 64.0, 3.5], "{}").await;
    b.tick(2).await;

    // Phase A: wild wolves + meat → love, but no breeding.
    inventory(b, &a, OP, &[(0, "porkchop", 8)]).await;
    let m1 = a.mark();
    poke(b, &a, w1).await;
    await_event(b, &a, m1, 10, "EntityEvent 18 for wild wolf 1", |ev| {
        has_event(ev, w1, 18)
    })
    .await;
    let m2 = a.mark();
    poke(b, &a, w2).await;
    await_event(b, &a, m2, 10, "EntityEvent 18 for wild wolf 2", |ev| {
        has_event(ev, w2, 18)
    })
    .await;
    let wolf_kind = vanilla::entity_type("wolf");
    let m3 = a.mark();
    steps(b, 100).await;
    let wild_babies = added(&a.events_since(m3), wolf_kind)
        .into_iter()
        .filter(|(_, id, _, _)| *id != w1 && *id != w2)
        .count();
    assert_eq!(
        wild_babies, 0,
        "vanilla: `Wolf.canMate` rejects untamed wolves (Wolf.java:621-623); \
         two wild wolves in love produce no pup"
    );

    // Phase B: tame both, then stand both up.
    let _ = tame_wolf(b, &a, w1, 40).await;
    let _ = tame_wolf(b, &a, w2, 40).await;
    inventory(b, &a, OP, &[]).await; // bare hand
    poke(b, &a, w1).await;
    poke(b, &a, w2).await;
    steps(b, 5).await;
    for w in [w1, w2] {
        let flags = meta_byte(&a, w, IDX_TAMED_FLAGS).unwrap_or(0);
        assert!(
            flags & 0x04 != 0,
            "wolf #{w} must still be tamed after standing up"
        );
        assert_eq!(
            flags & 0x01,
            0,
            "vanilla: the bare-hand interaction clears `orderedToSit` and the \
             pose bit follows (Wolf.java:469-475, TamableAnimal.java:150-163)"
        );
    }

    // Phase C: dye both collars BLUE so the inherited color is
    // wire-observable, then breed the tamed, stood-up, still-in-love pair.
    // `setCollarColor` writes `SynchedEntityData` (Wolf.java:575-577),
    // which dirties ONLY on change, and the wolf collar default IS RED
    // (`DEFAULT_COLLAR_COLOR`, Wolf.java:109, defined at :222) — a pup
    // inheriting RED would never sync index 21 at all (stock2 proved it:
    // the RED pup's collar read `None`). Blue differs from the default,
    // so `getMixedColor(BLUE, BLUE)` = BLUE (no mix recipe; the coin flip
    // is between BLUE and BLUE — DyeColor.java:121-125) syncs.
    inventory(b, &a, OP, &[(0, "blue_dye", 8)]).await;
    for w in [w1, w2] {
        poke(b, &a, w).await;
        steps(b, 4).await;
        assert_eq!(
            meta_int(&a, w, IDX_WOLF_COLLAR),
            Some(DYE_BLUE),
            "vanilla: dyeing a tamed, owned wolf syncs the collar (index 21) \
             (Wolf.java:483-484): wolf #{w}"
        );
    }
    assert_eq!(
        slot(&a, 36).count,
        6,
        "vanilla: the two dye applications consume one each (Wolf.java:484)"
    );
    inventory(b, &a, OP, &[]).await; // bare hand again

    let m4 = a.mark();
    // 130 = one parity-driven goal cycle plus margin. The counter steps
    // once per TWO real ticks (Mob.serverAiStep 784-806 alternates
    // `(tickCount + id) % 2`; BreedGoal does not override
    // `requiresUpdateEveryTick`, so GoalSelector.tickRunningGoals(false)
    // skips it on odd id-based ticks — GoalSelector.java:142-144), a full
    // counter-0..60 cycle spans ~120 real ticks, and the love was set
    // before the mark, so the goal sits at an arbitrary phase: the pup
    // lands anywhere in [mark, mark+122].
    let ev = await_event(b, &a, m4, 130, "the baby wolf AddEntity", |ev| {
        added(ev, wolf_kind)
            .iter()
            .any(|(_, id, _, _)| *id != w1 && *id != w2)
    })
    .await;
    let babies = added(&ev, wolf_kind)
        .into_iter()
        .filter(|(_, id, _, _)| *id != w1 && *id != w2)
        .collect::<Vec<_>>();
    assert_eq!(
        babies.len(),
        1,
        "exactly one baby wolf:\n{}",
        fmt_events(&ev)
    );
    let (t_baby, baby, _, _) = babies[0];
    assert!(
        (0..=122).contains(&(t_baby as i64 - m4_tick(&a, m4) as i64)),
        "vanilla: BreedGoal breeds at counter >= adjustedTickDelay(60) = 30 \
         while the pair is within 3 blocks (BreedGoal.java:57-66); the \
         counter steps once per TWO real ticks (parity AI — Mob.serverAiStep \
         784-806 + GoalSelector.java:142-144), so a goal cycle spans ~120 \
         real ticks and the pre-mark love start leaves an arbitrary phase: \
         the pup lands in [mark, mark+122]; baby at {t_baby}, mark at {}",
        m4_tick(&a, m4)
    );
    steps(b, 3).await;
    assert_eq!(
        meta_bool(&a, baby, IDX_BABY),
        Some(true),
        "vanilla: `spawnChildFromBreeding` sets the pup baby (Animal.java:219)"
    );
    assert!(
        meta_byte(&a, baby, IDX_TAMED_FLAGS).unwrap_or(0) & 0x04 != 0,
        "vanilla: `getBreedOffspring` tames the pup of tamed parents (Wolf.java:595-600)"
    );
    assert_eq!(
        meta(&a, baby, IDX_OWNER),
        Some(MetaValue::OptUuid(Some(a.uuid()))),
        "vanilla: the pup inherits the owner reference (Wolf.java:596)"
    );
    assert_eq!(
        meta_int(&a, baby, IDX_WOLF_COLLAR),
        Some(DYE_BLUE),
        "vanilla: `getBreedOffspring` copies the mixed parent collar \
         (Wolf.java:598-601): both parents BLUE -> `getMixedColor(BLUE, \
         BLUE)` finds no mix recipe and flips between BLUE and BLUE \
         (DyeColor.java:121-125) -> BLUE (11); it differs from the RED \
         default (Wolf.java:109) so index 21 syncs"
    );
    assert_eq!(
        meta_float(&a, baby, IDX_HEALTH),
        Some(40.0),
        "vanilla: `setTame(true, true)` runs `applyTamingSideEffects` (40 max + 40 health, Wolf.java:420-428, 597)"
    );
    a.assert_healthy();
}

/// Tick of the first event at/after `mark` (anchor for offset windows).
fn m4_tick(a: &Client, mark: usize) -> u64 {
    a.events_since(mark).first().map(|e| e.tick).unwrap_or(0)
}

/// VANILLA: `Cat.java:452-460` (wild cat + CAT_FOOD → consume +
///   `tryToTame` + persistence + eating sound), `Cat.java:499-508`
///   (`nextInt(3) == 0` → tame + sit + EntityEvent 7, else 6),
///   `Cat.java:472-474` (`isFood` = `#minecraft:cat_food` = cod/salmon),
///   no `applyTamingSideEffects` override (max health stays 10).
/// PATH: wheat on a wild cat (refused) → cod feeds until hearts.
/// EXPECT: wheat consumes nothing and emits no 6/7; each cod feed consumes
///   exactly 1 and emits exactly one EntityEvent (6 smoke until the single
///   7 heart); after taming: flag 0x04, owner UUID, health still 10.0.
/// WHY: the per-attempt chance is 1/3 (Cat.java:500); ≤40 feeds fail with
///   probability (2/3)^40 < 1e-7 — a guaranteed invariant.
/// DETECTS: missing cat taming, wrong food tag, both/zero events per feed,
///   a health side effect that vanilla does not have for cats.
/// LIMITS: the cat is penned (wild cats avoid players; containment keeps
///   the 3-block interact/feed range).
async fn sc_cat_taming_food_and_events(b: &Backend) {
    let a = rig(b, [0.5, 64.0, 0.5]).await;
    pen1(b, 2, 0).await;
    let (_, cat, _, _) = summon_wait(b, &a, "cat", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;

    // Wheat is not CAT_FOOD: refused outright.
    inventory(b, &a, OP, &[(0, "wheat", 8)]).await;
    let m0 = a.mark();
    poke(b, &a, cat).await;
    steps(b, 4).await;
    assert_eq!(
        slot(&a, 36).count,
        8,
        "vanilla: wheat is not in `cat_food.json`; nothing is consumed (Cat.java:452)"
    );
    assert!(
        event_codes(&a.events_since(m0), cat)
            .iter()
            .all(|e| *e != 6 && *e != 7),
        "vanilla: no taming events for a non-food item"
    );

    let (used, seq) = tame_with_food(b, &a, cat, "cod", 40).await;
    assert_eq!(*seq.last().unwrap(), 7, "the last event must be the heart");
    assert!(
        seq[..seq.len() - 1].iter().all(|e| *e == 6),
        "smoke before hearts: {seq:?}"
    );
    assert_eq!(
        slot(&a, 36).count,
        64 - used as i32,
        "vanilla: every cod feed consumes exactly 1 (Cat.java:454)"
    );
    assert!(
        meta_byte(&a, cat, IDX_TAMED_FLAGS).unwrap_or(0) & 0x04 != 0,
        "the cat must be tamed"
    );
    assert_eq!(
        meta(&a, cat, IDX_OWNER),
        Some(MetaValue::OptUuid(Some(a.uuid()))),
        "vanilla: `tame` sets the owner (TamableAnimal.java:178-185)"
    );
    assert_eq!(
        meta_float(&a, cat, IDX_HEALTH),
        Some(10.0),
        "vanilla: Cat has no `applyTamingSideEffects` override — max health stays 10 (TamableAnimal.java:140)"
    );
    a.assert_healthy();
}

/// VANILLA: `Ocelot.java:171-191` (feed gate: tempt goal running/absent +
///   `!isTrusting` + OCELOT_FOOD + `distanceToSqr < 9` → consume +
///   `nextInt(3) == 0` → `setTrusting(true)` + EntityEvent 41, else 40),
///   `Ocelot.java:65,76-81` (`DATA_TRUSTING` index 18, synced),
///   `Ocelot.java:245-247` (OCELOT_FOOD = cod/salmon). Ocelot extends
///   `Animal`, not `TamableAnimal`: 26.3 has NO ocelot taming path.
/// PATH: cod feeds to an ocelot in a pen until trust.
/// EXPECT: each feed consumes 1 cod and emits exactly one EntityEvent
///   (40 until the single 41); after trust: index 18 true and a further
///   feed emits no 40/41 (the `!isTrusting` gate).
/// WHY: 1/3 per attempt (Ocelot.java:177); ≤40 feeds fail with probability
///   (2/3)^40 < 1e-7.
/// DETECTS: missing trust mechanic, wrong event codes, trust flag not
///   synced, feeds accepted after trust.
/// LIMITS: the pen keeps the fleeing wild ocelot inside the 3-block feed
///   range; the shoulder/owner side is absent by class hierarchy (no
///   TamableAnimal accessors exist on an ocelot).
async fn sc_ocelot_trust_not_tame(b: &Backend) {
    let a = rig(b, [0.5, 64.0, 0.5]).await;
    pen1(b, 2, 0).await;
    let (_, ocelot, _, _) = summon_wait(b, &a, "ocelot", [2.5, 64.0, 0.5], "{}").await;
    inventory(b, &a, OP, &[(0, "cod", 64)]).await;
    b.tick(2).await; // let the tempt goal start (player holds cod)

    let mut seq: Vec<i8> = Vec::new();
    let mut trusted = false;
    for _used in 1..=40u32 {
        let m = a.mark();
        poke(b, &a, ocelot).await;
        steps(b, 2).await;
        let codes: Vec<i8> = event_codes(&a.events_since(m), ocelot)
            .into_iter()
            .filter(|e| *e == 40 || *e == 41)
            .collect();
        assert_eq!(
            codes.len(),
            1,
            "vanilla: exactly one trust EntityEvent per cod (Ocelot.java:180/183): {codes:?}\n{}",
            fmt_events(&a.events_since(m))
        );
        seq.push(codes[0]);
        if codes[0] == 41 {
            trusted = true;
            break;
        }
    }
    assert!(
        trusted,
        "ocelot not trusted within 40 cod ((2/3)^40 < 1e-7); {seq:?}"
    );
    assert!(
        seq[..seq.len() - 1].iter().all(|e| *e == 40),
        "40 (smoke) before 41: {seq:?}"
    );
    assert_eq!(
        meta_bool(&a, ocelot, IDX_OCELOT_TRUSTING),
        Some(true),
        "vanilla: `setTrusting(true)` syncs DATA_TRUSTING (index 18, Ocelot.java:80-81)"
    );
    assert_eq!(
        slot(&a, 36).count,
        64 - seq.len() as i32,
        "each feed consumed 1 cod"
    );

    // After trust: the gate refuses the trust interaction entirely.
    let m2 = a.mark();
    poke(b, &a, ocelot).await;
    steps(b, 4).await;
    let after: Vec<i8> = event_codes(&a.events_since(m2), ocelot)
        .into_iter()
        .filter(|e| *e == 40 || *e == 41)
        .collect();
    assert!(
        after.is_empty(),
        "vanilla: `!isTrusting()` gates the branch (Ocelot.java:174); no trust events after trust: {after:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `Parrot.java:256-274` (wild parrot + PARROT_FOOD → consume +
///   PARROT_EAT sound (NEUTRAL, 1.0, pitch `1.0 + (rand-rand)*0.2`) +
///   `nextInt(10) == 0` → tame + EntityEvent 7, else 6),
///   `Parrot.java:275-284` (tamed + owned + `!isFlying` → sit toggle
///   WITHOUT consuming), `Parrot.java:373-375` (NEUTRAL),
///   `sounds/SoundEvents.java:1205` (`entity.parrot.eat`).
/// PATH: seed feeds to a wild parrot until hearts; one more feed after
///   taming.
/// EXPECT: each wild feed consumes 1 seed, emits exactly one EntityEvent
///   (6 until the single 7) and plays PARROT_EAT at source 6, volume 1.0,
///   pitch strictly inside (0.8, 1.2); ≤200 feeds fail with probability
///   0.9^200 < 1e-9; after the heart: flag 0x04 + owner UUID; the next
///   seed feed consumes nothing and emits no 6/7 and no eat sound (the
///   sit-toggle branch).
/// WHY: the parrot chance is 1/10 (Parrot.java:266), unlike the wolf's
///   1/3 — the loop bound follows from it.
/// DETECTS: missing parrot taming, wrong chance bound, missing/wrong eat
///   sound, seeds consumed by the toggle branch.
/// LIMITS: the post-tame check runs immediately — the AI-driven shoulder
///   mount (LandOnOwnersShoulderGoal) can discard the parrot into player
///   NBT at any time; if it beats the check the parrot is simply gone and
///   the negative assertions still hold for a removed entity.
async fn sc_parrot_taming_one_in_ten_and_eat_sound(b: &Backend) {
    let a = rig(b, [0.5, 64.0, 0.5]).await;
    pen1(b, 2, 0).await;
    let (_, parrot, _, _) = summon_wait(b, &a, "parrot", [2.5, 64.0, 0.5], "{}").await;
    inventory(b, &a, OP, &[(0, "wheat_seeds", 64)]).await;
    b.tick(2).await;

    let mut seq: Vec<i8> = Vec::new();
    let mut tamed_at = 0u32;
    for used in 1..=200u32 {
        if slot(&a, 36).count == 0 {
            inventory(b, &a, OP, &[(0, "wheat_seeds", 64)]).await;
        }
        let m = a.mark();
        poke(b, &a, parrot).await;
        steps(b, 2).await;
        let ev = a.events_since(m);
        let codes: Vec<i8> = event_codes(&ev, parrot)
            .into_iter()
            .filter(|e| *e == 6 || *e == 7)
            .collect();
        assert_eq!(
            codes.len(),
            1,
            "vanilla: exactly one taming EntityEvent per seed (Parrot.java:268/270): {codes:?}\n{}",
            fmt_events(&ev)
        );
        let sounds = sounds_named(&ev, "entity.parrot.eat");
        assert_eq!(
            sounds.len(),
            1,
            "vanilla: exactly one PARROT_EAT sound per seed (Parrot.java:262):\n{}",
            fmt_events(&ev)
        );
        match sounds[0].1 {
            Cb::Sound {
                source,
                volume,
                pitch,
                ..
            } => {
                assert_eq!(
                    source, SRC_NEUTRAL,
                    "the eat sound is NEUTRAL (6) (Parrot.java:373-375)"
                );
                assert_eq!(volume, 1.0, "volume 1.0 (Parrot.java:262)");
                assert!(
                    (0.8..1.2).contains(&pitch),
                    "vanilla: pitch = 1.0 + (rand-rand)*0.2 in (0.8, 1.2); got {pitch} (Parrot.java:262)"
                );
            }
            _ => unreachable!(),
        }
        seq.push(codes[0]);
        if codes[0] == 7 {
            tamed_at = used;
            break;
        }
    }
    assert!(
        tamed_at > 0,
        "parrot not tamed within 200 seeds (0.9^200 < 1e-9); {seq:?}"
    );
    assert!(
        seq[..seq.len() - 1].iter().all(|e| *e == 6),
        "6 (smoke) before 7: {seq:?}"
    );
    assert!(
        meta_byte(&a, parrot, IDX_TAMED_FLAGS).unwrap_or(0) & 0x04 != 0,
        "the parrot must be tamed"
    );
    assert_eq!(
        meta(&a, parrot, IDX_OWNER),
        Some(MetaValue::OptUuid(Some(a.uuid()))),
        "vanilla: `tame` sets the owner (TamableAnimal.java:178-185)"
    );

    // Post-tame seed feed: the sit-toggle branch consumes nothing.
    let before = slot(&a, 36).count;
    let m2 = a.mark();
    poke(b, &a, parrot).await;
    steps(b, 4).await;
    let ev2 = a.events_since(m2);
    assert_eq!(
        slot(&a, 36).count,
        before,
        "vanilla: the tamed-parrot branch does not consume (Parrot.java:276-281)"
    );
    assert!(
        event_codes(&ev2, parrot).iter().all(|e| *e != 6 && *e != 7),
        "vanilla: no taming events for a tamed parrot:\n{}",
        fmt_events(&ev2)
    );
    assert!(
        sounds_named(&ev2, "entity.parrot.eat").is_empty(),
        "vanilla: no PARROT_EAT sound outside the wild-feed branch"
    );
    a.assert_healthy();
}

/// VANILLA: `Parrot.java:285-293` (PARROT_POISONOUS_FOOD = cookie →
///   `usePlayerItem` + POISON 900 + `hurt(playerAttack, Float.MAX_VALUE)`
///   unless the player is creative or the parrot invulnerable),
///   `unz/data/minecraft/tags/item/parrot_poisonous_food.json` (cookie).
/// PATH: a cookie fed to a wild parrot.
/// EXPECT: the cookie is consumed and the parrot dies in the same window:
///   EntityEvent 3 within 10 ticks and RemoveEntities within 35 (the
///   vanilla death sequence poofs at +20).
/// WHY: `Float.MAX_VALUE` damage is unconditional for a non-invulnerable
///   parrot — deterministic, no RNG.
/// DETECTS: cookie parrot survival, missing consumption, missing death
///   events.
/// LIMITS: the poison effect packet itself is not asserted (the entity may
///   die before its effect sync lands).
async fn sc_parrot_cookie_kills(b: &Backend) {
    let a = rig(b, [0.5, 64.0, 0.5]).await;
    pen1(b, 2, 0).await;
    let (_, parrot, _, _) = summon_wait(b, &a, "parrot", [2.5, 64.0, 0.5], "{}").await;
    inventory(b, &a, OP, &[(0, "cookie", 8)]).await;
    b.tick(2).await;

    let m1 = a.mark();
    poke(b, &a, parrot).await;
    steps(b, 4).await;
    assert_eq!(
        slot(&a, 36).count,
        7,
        "vanilla: `usePlayerItem` consumes the cookie (Parrot.java:286)"
    );
    await_event(
        b,
        &a,
        m1,
        10,
        "EntityEvent 3 (death) for the poisoned parrot",
        |ev| has_event(ev, parrot, 3),
    )
    .await;
    await_event(b, &a, m1, 35, "RemoveEntities for the dead parrot", |ev| {
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&parrot)))
    })
    .await;
    a.assert_healthy();
}

dual! {
    wolf_collar_dye_healing_feed_and_full_health_love / stock_wolf_collar_dye_healing_feed_and_full_health_love => sc_wolf_collar_dye_healing_feed_and_full_health_love();
    tamed_wolves_breed_wild_wolves_do_not / stock_tamed_wolves_breed_wild_wolves_do_not => sc_tamed_wolves_breed_wild_wolves_do_not();
    cat_taming_food_and_events / stock_cat_taming_food_and_events => sc_cat_taming_food_and_events();
    ocelot_trust_not_tame / stock_ocelot_trust_not_tame => sc_ocelot_trust_not_tame();
    parrot_taming_one_in_ten_and_eat_sound / stock_parrot_taming_one_in_ten_and_eat_sound => sc_parrot_taming_one_in_ten_and_eat_sound();
    parrot_cookie_kills / stock_parrot_cookie_kills => sc_parrot_cookie_kills();
}
