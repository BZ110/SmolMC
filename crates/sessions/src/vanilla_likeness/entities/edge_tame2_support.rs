//! Shared support for the `entities::edge_tame2_*` slice: the equine/llama
//! MOUNT-DRIVEN taming family (`RunAroundLikeCrazyGoal` + `AbstractHorse.
//! tameWithName`), the temper economy that gates it, and the llama/trader
//! llama feeding contract (`Llama.handleEating`). Awaiting validation.
//!
//! Every expectation lives in the scenario modules and is derived from
//! `unz/net/minecraft/**` and `unz/data/minecraft/**` only. This module
//! drives the client, runs bounded setup, reads packets and holds the
//! metadata-index constants with their source citations.
//!
//! # The taming mechanism (source inventory)
//!
//! - `world/entity/ai/goal/RunAroundLikeCrazyGoal.java`: `canUse` 25-40
//!   (`!isMobControlled() && !isTamed() && isVehicle()` + a `DefaultRandomPos.
//!   getPos(horse, 5, 4)` target); `tick` 53-79: while `!isTamed()`, each
//!   goal tick rolls `getRandom().nextInt(adjustedTickDelay(50)) == 0`
//!   (line 54); on a roll with a `Player` passenger: `maxTemper > 0 &&
//!   getRandom().nextInt(maxTemper) < temper` → `tameWithName(player)` and
//!   RETURN (66-68); else `modifyTemper(5)` (71); then `ejectPassengers()` +
//!   `makeMad()` + `broadcastEntityEvent(this, 6)` (74-76).
//! - `world/entity/ai/goal/Goal.java:48-54`: `adjustedTickDelay` =
//!   `requiresUpdateEveryTick() ? ticks : positiveCeilDiv(ticks, 2)`; the
//!   goal does not override `requiresUpdateEveryTick` (default false,
//!   Goal.java:29-31) → the roll bound is `ceil(50/2) = 25`, i.e. 1/25 per
//!   GOAL tick. `Mob.serverAiStep` (Mob.java:784-806) runs the full
//!   `goalSelector.tick()` only on even `(tickCount + id)` ticks and
//!   `tickRunningGoals(false)` on odd ones; `GoalSelector.tick`
//!   (GoalSelector.java:90-130) stops non-continuable goals, selects/starts
//!   new ones and then `tickRunningGoals(true)`, and `tickRunningGoals`
//!   (133-148) ticks a running goal without `requiresUpdateEveryTick` only
//!   on those full ticks → one roll check per TWO server ticks while the
//!   goal runs or is re-selected (bounded-window math in the scenarios).
//! - `world/entity/animal/equine/AbstractHorse.java`: `temper` is a PLAIN
//!   field (140, default 0) with NO synched-data accessor — grep of the
//!   file shows no `defineId` for it — so temper has NO wire surface; only
//!   its consequences are observable. `getMaxTemper` 414-416 = 100;
//!   `modifyTemper` 279-283 clamps to `[0, maxTemper]`. `tameWithName`
//!   746-755: `setOwner(player)` (211-213 — an `EntityReference` PLAIN
//!   field, also NOT synched), `setTamed(true)` (215-217 → flag bit 0x02
//!   of `DATA_ID_FLAGS`), `CriteriaTriggers.TAME_ANIMAL.trigger` (750 —
//!   a `SimpleCriterionTrigger`, advancements only; no packet for a player
//!   without a matching advancement) and `broadcastEntityEvent(this, 7)`.
//! - Wire indices (declaration order; see `edge_breed_support` docs):
//!   Entity 0-7, LivingEntity 8-14 (health 9), Mob 15, AgeableMob 16-17
//!   (baby 16), `AbstractHorse.DATA_ID_FLAGS` 18 (AbstractHorse.java:122,
//!   FLAG_TAME 2 / FLAG_BRED 8 / FLAG_EATING 16 / FLAG_STANDING 32 /
//!   FLAG_OPEN_MOUTH 64, lines 123-127), `AbstractChestedHorse.
//!   DATA_ID_CHEST` 19 (AbstractChestedHorse.java:37), `Llama.
//!   DATA_STRENGTH_ID` 20 / `DATA_VARIANT_ID` 21 (Llama.java:74-75).
//!   NOTE: the horse tame bit is 0x02 here, NOT TamableAnimal's 0x04.
//! - `AbstractHorse.makeMad` 738-744 (gated `!isStanding()`):
//!   `standIfPossible()` (731-735 → `setStanding(20)`, 716-720: flag 0x20
//!   + `standCounter = 20`) + the angry sound; `tick` 615-617 clears the
//!   standing flag after ~20 ticks (transient). The angry sound is
//!   age-dependent: `Horse.getAngrySound()` (Horse.java:159-161) returns
//!   `entity.horse.angry` (SoundEvents.java:845) for adults and
//!   `entity.baby_horse.angry` (846) for babies; baby voice pitch is
//!   `(rand-rand)*0.2 + 1.5` ∈ (1.3, 1.7) vs adult `+ 1.0` ∈ (0.8, 1.2)
//!   (`LivingEntity.getVoicePitch` 2457-2459). Llama
//!   `entity.llama.angry` (Llama.java:261-263).
//! - `AbstractHorse.eating` 291-300: `openMouth()` (704-711: flag 0x40,
//!   mouthCounter 30 — transient) + `getEatingSound()` when non-null at
//!   volume 1.0, pitch `1.0 + (rand-rand)*0.2` ∈ (0.8, 1.2), source
//!   `Entity.getSoundSource()` = NEUTRAL (Entity.java:4037-4039; neither
//!   AbstractHorse, Horse nor Llama overrides it). Base
//!   `AbstractHorse.getEatingSound` 363-365 returns null; Horse overrides
//!   149-151 (`entity.horse.eat` / baby variant) and Llama 281-283
//!   (`entity.llama.eat`).
//! - `AbstractHorse.handleEating` 446-518 item table (server/common):
//!   WHEAT heal 2.0 / ageUp 20 / temper 3; SUGAR 1.0 / 30 / 3;
//!   HAY_BLOCK 20.0 / 180 / temper 0 (no temper branch value); APPLE
//!   3.0 / 60 / 3; RED_MUSHROOM 3.0 / 0 / 3; CARROT 3.0 / 60 / 3;
//!   GOLDEN_CARROT 4.0 / 60 / 5 (+ tamed adult love gate);
//!   GOLDEN_APPLE / ENCHANTED_GOLDEN_APPLE 10.0 / 240 / 10 (+ same love
//!   gate). Gates: heal only when `health < maxHealth`; ageUp only when
//!   `isBaby() && ageUp > 0 && !isAgeLocked()`; temper only when
//!   `temper > 0 && (itemUsed || !isTamed()) && getTemper() < getMaxTemper()`
//!   (506) — a WILD animal therefore gains temper from any food-tag item
//!   even at full health; `itemUsed` then triggers `eating()` +
//!   `GameEvent.EAT` (512-515 — the game event is server-side sensing
//!   only, `ServerLevel.gameEvent` → `GameEventDispatcher.post`,
//!   ServerLevel.java:1191-1193; no packet). `fedFood` 436-444 consumes
//!   1 iff `ateFood`; `ItemStack.consume` (ItemStack.java:1177-1182) is
//!   skipped for a creative owner — the scenario player is survival.
//! - `AbstractHorse.isFood` 536-538 = `#minecraft:horse_food`
//!   (`unz/data/minecraft/tags/item/horse_food.json`: wheat, sugar,
//!   hay_block, apple, carrot, golden_carrot, golden_apple,
//!   enchanted_golden_apple — NO red_mushroom; that one is
//!   `zombie_horse_food.json`). `Horse.mobInteract` 164-185: food →
//!   `fedFood`; NON-food + WILD → `makeMad()` + SUCCESS (no mount, no
//!   consumption); empty hand → `super.mobInteract` →
//!   `AbstractHorse.mobInteract` 676-702 → `doPlayerRide` (521-529 →
//!   `player.startRiding`).
//! - Mount plumbing: `Entity.startRiding` 2661-2696 requires
//!   `canRide` = `!isShiftKeyDown() && boardingCooldown <= 0`
//!   (2699-2701); `removePassenger` sets `boardingCooldown = 60`
//!   (2769), decayed once per tick in `baseTick` (565-567) — so a
//!   remount after a NON-PLAYER passenger's dismount/ejection needs
//!   > 60 ticks. A PLAYER passenger is EXEMPT (r5 B-1: the old "after
//!   ANY dismount" claim was false and contradicted the contract block
//!   below): `Player.removeVehicle` (Player.java:845-849) resets
//!   `boardingCooldown = 0` in the same call — every passenger this
//!   slice dismounts is the player, so those remounts need ZERO wait
//!   ticks. Shift dismount:
//!   `ServerboundPlayerInputPacket` shift bit 0x20 (`Input.java:24,36`) →
//!   `ServerGamePacketListenerImpl.handlePlayerInput` 435-443 →
//!   `Player.rideTick` 436-443 (server: `wantsToStopRiding()` =
//!   `isShiftKeyDown()`, Player.java:296-298) → `stopRiding` →
//!   `LivingEntity.stopRiding` 3508-3517 → `dismountVehicle` 2473-2498
//!   (teleport beside the horse via `AbstractHorse.
//!   getDismountLocationForPassenger` 1060-1071, fallback the horse's own
//!   position). An INTERACT packet also RESETS the shift state
//!   (`handleInteract` 2133: `setShiftKeyDown(packet.usingSecondaryAction())`;
//!   `ServerboundInteractPacket.java:11-13` layout entityId/hand/location/
//!   usingSecondaryAction — the harness `out::interact(.., false)` writes
//!   false), so a post-dismount interact both clears shift and (with an
//!   empty hand) re-mounts. `ejectPassengers` (Entity.java:2703-2708) =
//!   each passenger `stopRiding()` → the same dismount teleport.
//! - `SetPassengers` wire: `ClientboundSetPassengersPacket.java:33-38` =
//!   varint vehicle + varint passenger-id array; packet id
//!   `play_cb::SET_PASSENGERS` (0x6d, `generated/ids.rs:185`); decoded by
//!   `edge_ride_support::set_passengers_events`. AddEntity does NOT carry
//!   inline entity data in 26.3 (`ClientboundAddEntityPacket.java` ends
//!   with a single `data` varint) — metadata arrives as `SetEntityData`
//!   packets; `SynchedEntityData.set` dirties only on change, so default
//!   values are omitted from the initial sync (the `edge_spawn_nbt`
//!   pattern).
//!
//! # Llama feeding (source inventory)
//!
//! - `world/entity/animal/equine/Llama.java`: `isFood` 178-180 =
//!   `#minecraft:llama_food` (`llama_food.json`: wheat, hay_block).
//!   `handleEating` 183-230: WHEAT ageUp 10 / temper 3 / heal 2.0;
//!   HAY_BLOCK ageUp 90 / temper 6 / heal 10.0 + the love branch
//!   `isTamed() && getAge() == 0 && canFallInLove()` → `setInLove(player)`
//!   (197-200). Same heal/ageUp/temper gate shapes as `AbstractHorse`
//!   (203-220) but `getMaxTemper` 306-308 = **30** (not 100); the eating
//!   sound block 222-229 plays `entity.llama.eat` (volume 1.0, pitch
//!   1.0+(rand-rand)*0.2, NEUTRAL) when `itemUsed && !isSilent()`.
//!   `AbstractChestedHorse.mobInteract` 161-185 intercepts food BEFORE
//!   `Animal.mobInteract`'s breeding-love branch, so a llama only enters
//!   love through the hay branch on a TAMED adult.
//! - `Animal.setInLove` 182-189: `inLove = 600` + `broadcastEntityEvent(
//!   18)`; `canFallInLove` 178-180 = `inLove <= 0`; `aiStep` 72-90
//!   decrements `inLove` per tick and FORCES `inLove = 0` while
//!   `getAge() != 0` (a baby can never stay in love); `actuallyHurt`
//!   92-95 calls `resetLove()` — damaging an animal CANCELS love (order
//!   matters in the feeding scenario). The HEART particles use
//!   `level().addParticle`, which is empty server-side (`edge_breed_
//!   support` trap) — EntityEvent 18 is the only love observable.
//! - `AgeableMob.ageUp` 116-139: `age += seconds * 20`, values `> 0`
//!   clamp to 0, then `setAge` (145-153) flips `DATA_BABY_ID` (index 16)
//!   only when the 0 boundary is CROSSED; `getBabyStartAge` 260-262 =
//!   -24000; `isBaby` 265-267 = `age < 0`; a baby summon via NBT
//!   (`{Age:-100}`) is age -100 → one wheat (ageUp 10 → +200) crosses 0
//!   (adult, index 16 false), while `{Age:-24000}` + wheat (-23800) does
//!   not (stays baby). `AgeableMob.finalizeSpawn` 48-61: a fresh
//!   group has `groupSize == 0` → the `> 0` gate keeps a no-NBT summon
//!   ADULT.
//! - `Llama.setStrength` 90-92 clamps to `[1, 5]`
//!   (`Math.max(1, Math.min(5, strength))`); `setRandomStrength` 94-98:
//!   `nextFloat() < 0.04 ? 5 : 3` then `1 + nextInt(max)` → range [1, 5]
//!   (the 4% high branch is RNG — only the range is a per-seed
//!   invariant). `finalizeSpawn` 238-252 runs `setRandomStrength` +
//!   group/random variant; it is SKIPPED for a `/summon` WITH NBT
//!   (`SummonCommand.createEntity` 50-83 passes `finalize = false` when
//!   NBT is present; `EntityType.loadEntityRecursive` 386-393 →
//!   `create(ValueInput…)` 298-306 never calls `finalizeSpawn`), and
//!   `readAdditionalSaveData` 110-115 then does
//!   `setStrength(getIntOr("Strength", 0))` → a missing/0/out-of-range
//!   NBT Strength clamps to 1. MAX_HEALTH: constructor sets health =
//!   attribute max (LivingEntity.java:291-292); no-NBT summons run
//!   `AbstractChestedHorse.randomizeAttributes` 48-53 →
//!   `AbstractHorse.generateMaxHealth` 980-982 = `15 + nextInt(8) +
//!   nextInt(9)` ∈ [15, 30], and `onAttributeUpdated` (LivingEntity.java
//!   1196-1203) clamps the health down on the first attribute refresh —
//!   the observed initial health H is the heal baseline (the NBT-summon
//!   path skips randomization and stays at the 53.0 attribute base).
//! - `TraderLlama` (TraderLlama.java): extends Llama (no `handleEating`/
//!   temper override → same 30-max contract); `doPlayerRide` 80-84 only
//!   blocks mounting when leashed to a WanderingTrader (an unleased
//!   summoned trader llama mounts exactly like a llama); `finalizeSpawn`
//!   121-133 (EVENT → age 0; null groupData → `AgeableMobGroupData(false)`
//!   which `Llama.finalizeSpawn` replaces with a random-variant
//!   `LlamaGroupData` → adult); the 47999 DEFAULT despawn delay
//!   (`DEFAULT_DESPAWN_DELAY` 29, `maybeDespawn` 97-106, `canDespawn`
//!   108-114 — `!isTamed()` gates it) would need ~40 min of virtual
//!   time, but the BRANCH is covered (r5 R-2: the old "NOT covered"
//!   wording was stale): `readAdditionalSaveData` 59-62 reads a
//!   `DespawnDelay` NBT override that makes it bounded —
//!   `sc_trader_llama_despawn_delay_nbt` pins the override AND its
//!   `!isTamed()` taming gate; only the 47999 default itself is not
//!   waited out.
pub(super) use super::edge_breed_support::*;
pub(super) use super::edge_ride_support::set_passengers_events;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event};

// ---------------------------------------------------------------------------
// Wire indices and flag bits (declaration order; see the module doc)
// ---------------------------------------------------------------------------

/// `AbstractHorse.DATA_ID_FLAGS` (AbstractHorse.java:122): index 18 for
/// Horse, Llama and TraderLlama (the tame bit is 0x02 — NOT
/// TamableAnimal's 0x04). The intermediate chested-horse accessor
/// `AbstractChestedHorse.DATA_ID_CHEST` (AbstractChestedHorse.java:37)
/// occupies index 19, which is why the llama strength/variant accessors
/// (Llama.java:74-75, declared after the chested superclass) travel as
/// 20/21 — the layout `edge_spawn_nbt::int_variant_tags` already
/// established for llama variant index 21.
pub(super) const IDX_HORSE_FLAGS: u8 = 18;
/// `Llama.DATA_STRENGTH_ID` (Llama.java:74): index 20, INT, default 0.
pub(super) const IDX_LLAMA_STRENGTH: u8 = 20;
/// `Llama.DATA_VARIANT_ID` (Llama.java:75): index 21, INT, default 0
/// (CREAMY).
pub(super) const IDX_LLAMA_VARIANT: u8 = 21;

/// `AbstractHorse.FLAG_TAME` (AbstractHorse.java:123).
pub(super) const HORSE_FLAG_TAME: i8 = 0x02;
/// `AbstractHorse.FLAG_STANDING` (AbstractHorse.java:126) — set by
/// `makeMad`/`setStanding(20)` and cleared ~20 ticks later (tick 615-617).
pub(super) const HORSE_FLAG_STANDING: i8 = 0x20;
// BOARDING-COOLDOWN CONTRACT (corrected 2026-12-11, GATE-1 finding B2):
// `Entity.removePassenger` sets the DISMOUNTED passenger's
// `boardingCooldown = 60` (Entity.java:2761-2772), decayed once per tick
// in `baseTick` (Entity.java:565-567), and `canRide` requires
// `boardingCooldown <= 0` (Entity.java:2699-2701). BUT for a PLAYER
// passenger the cooldown is reset to 0 IMMEDIATELY: `Player.removeVehicle`
// (Player.java:845-849) calls `super.removeVehicle()` (→
// `Entity.removeVehicle` 2717-2730 → `removePassenger` → cooldown = 60; stopRiding 2732-2734 CALLS removeVehicle, not the reverse) and
// then `this.boardingCooldown = 0`. Every passenger in this slice is the
// player, so a post-ejection remount needs ZERO wait ticks — the ramp
// scenario remounts immediately and its per-session mount assertion is
// the proof of Player.java:845-849. The old `REMOUNT_AFTER_EJECT = 65`
// constant recorded a false contract and was removed; the 60-tick window
// only matters for NON-player passengers — the r5 jockey-gate fixture
// (edge_tame2_horse) adds a NoAI sheep passenger, but it is never
// dismounted-and-remounted (phase 2 kills it), so the window still binds
// nothing here (stated explicitly, not claimed as covered).
/// `EntityEvent.TAMING_FAILED` (EntityEvent.java:15).
pub(super) const EVT_TAMING_FAILED: i8 = 6;
/// `EntityEvent.TAMING_SUCCEEDED` (EntityEvent.java:16).
pub(super) const EVT_TAMING_SUCCEEDED: i8 = 7;
/// `EntityEvent.IN_LOVE_HEARTS` (EntityEvent.java:27).
pub(super) const EVT_IN_LOVE: i8 = 18;

// ---------------------------------------------------------------------------
// Drivers
// ---------------------------------------------------------------------------

/// Operator player + freeze (the `edge_breed_tame` rig pattern).
pub(super) async fn rig(b: &Backend, op: &str, pos: [f64; 3]) -> Client {
    let a = op_player(b, op, pos).await;
    b.freeze().await;
    a
}

/// One feed attempt: interact with the held item, then settle 4 ticks
/// (the `edge_breed_tame` poke+steps pattern). Returns the events since
/// `mark` (taken by the caller BEFORE the poke).
pub(super) async fn feed(b: &Backend, c: &Client, mark: usize, id: i32) -> Vec<Event> {
    poke(b, c, id).await;
    steps(b, 4).await;
    c.events_since(mark)
}

/// Waits for `SetPassengers(id, expect)` within `max` ticks (1-tick steps,
/// exact per-tick stamps).
pub(super) async fn await_passengers(
    b: &Backend,
    c: &Client,
    mark: usize,
    id: i32,
    expect: &[i32],
    max: u64,
    what: &str,
) -> Vec<Event> {
    let want: Vec<i32> = expect.to_vec();
    await_event(b, c, mark, max, what, move |ev| {
        set_passengers_events(ev)
            .iter()
            .any(|(_, v, ps)| *v == id && *ps == want)
    })
    .await
}

/// Asserts exactly one `name` sound in `ev` with the 26.3 eating wire
/// shape: NEUTRAL source (Entity.java:4037-4039), volume 1.0 and pitch
/// `1.0 + (rand-rand)*0.2` strictly inside (0.8, 1.2) — the literal shape
/// of `AbstractHorse.eating` (291-300) and the `Llama.handleEating` sound
/// block (222-229).
pub(super) fn assert_one_eat_sound(ev: &[Event], name: &str, ctx: &str) {
    let sounds = sounds_named(ev, name);
    assert_eq!(
        sounds.len(),
        1,
        "vanilla: exactly one `{name}` for {ctx}:\n{}",
        crate::vanilla_likeness::harness::fmt_events(ev)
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
                "`{name}` source is NEUTRAL (6) for {ctx}"
            );
            assert_eq!(volume, 1.0, "`{name}` volume is 1.0 for {ctx}");
            assert!(
                (0.8..1.2).contains(&pitch),
                "vanilla: `{name}` pitch = 1.0 + (rand-rand)*0.2 must be inside \
                 (0.8, 1.2) for {ctx}; got {pitch}"
            );
        }
        _ => unreachable!("sounds_named only returns Sound/SoundEntity"),
    }
}

/// Asserts exactly one `name` sound in `ev` with the 26.3 `makeSound`
/// wire shape of an ADULT horse-family angry broadcast
/// (`makeMad` → `LivingEntity.makeSound` 1561-1565 → volume
/// `AbstractHorse.getSoundVolume()` = 0.8 (419-421), pitch
/// `LivingEntity.getVoicePitch()` 2457-2459 adult `1.0 + (rand-rand)*0.2`
/// ∈ (0.8, 1.2), NEUTRAL source).
pub(super) fn assert_one_angry_sound(ev: &[Event], name: &str, ctx: &str) {
    let sounds = sounds_named(ev, name);
    assert_eq!(
        sounds.len(),
        1,
        "vanilla: exactly one `{name}` for {ctx}:\n{}",
        crate::vanilla_likeness::harness::fmt_events(ev)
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
                "`{name}` source is NEUTRAL (6) for {ctx}"
            );
            assert_eq!(
                volume, 0.8,
                "`{name}` volume is AbstractHorse.getSoundVolume() = 0.8 for {ctx}"
            );
            assert!(
                (0.8..1.2).contains(&pitch),
                "vanilla: adult `{name}` pitch = getVoicePitch() = 1.0 + \
                 (rand-rand)*0.2 must be inside (0.8, 1.2) for {ctx}; got {pitch}"
            );
        }
        _ => unreachable!("sounds_named only returns Sound/SoundEntity"),
    }
}

/// The current view of one metadata value (re-exported readers: `meta`,
/// `meta_byte`, `meta_bool`, `meta_float`, `meta_int` from
/// `edge_breed_support`). Convenience wrapper for the flags byte of a
/// horse-family entity: `None` means the default 0 was never synced
/// (`SynchedEntityData.set` dirties only on change).
pub(super) fn horse_flags(c: &Client, id: i32) -> Option<i8> {
    meta_byte(c, id, IDX_HORSE_FLAGS)
}

/// Asserts the tame bit (0x02 of index 18) is set — a fresh observation
/// AFTER the taming action happened.
pub(super) fn assert_tamed_bit(c: &Client, id: i32, ctx: &str) {
    let flags = horse_flags(c, id).unwrap_or(0);
    assert!(
        flags & HORSE_FLAG_TAME != 0,
        "vanilla: `tameWithName` sets FLAG_TAME (0x02 of index 18, \
         AbstractHorse.java:215-217,746-755) for {ctx}; flags = {flags:#010b}"
    );
}

/// Pairing-style metadata scan over events since a mark (the
/// `edge_spawn_support::pairing_value` pattern, re-implemented locally to
/// keep this slice self-contained on the events window the caller owns).
pub(super) fn paired_meta(ev: &[Event], id: i32, index: u8) -> Option<MetaValue> {
    ev.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values
            .iter()
            .find(|(k, _)| *k == index)
            .map(|(_, v)| v.clone()),
        _ => None,
    })
}

/// `summon_wait` without the trailing-space defect of the shared helper.
///
/// VANILLA: the shared `edge_breed_support::summon_wait` formats
/// `summon minecraft:{kind} {x} {y} {z} {nbt}` unconditionally, so an
/// empty `nbt` leaves a TRAILING SPACE. The 26.3 dispatcher rejects that
/// whitespace token with `command.unknown.argument`
/// (`Commands.getParseException` → `BUILT_IN_EXCEPTIONS
/// .dispatcherUnknownArgument()`, Commands.java:510-512; the error
/// component's red-underlined token is the literal `" "` — probe evidence
/// `edge_tame2_probe_run.log` ROW1/ROW5/ROW6/ROW7 vs ROW3, 2026-12-11:
/// the same bare summon WITHOUT the trailing space succeeds and pairs an
/// AddEntity). `SummonCommand.register` itself accepts the two-argument
/// form (SummonCommand.java:41-44); only the trailing whitespace kills it.
///
/// Everything else (bounded AddEntity wait, returned tuple) is identical
/// to `summon_wait`. The shared helper stays untouched (no shared edits);
/// a minimal shared patch is proposed in the area doc instead.
pub(super) async fn summon_wait_trim(
    b: &Backend,
    c: &Client,
    kind: &str,
    pos: [f64; 3],
    nbt: &str,
) -> (u64, i32, [f64; 3], [f64; 3]) {
    let want = crate::vanilla_likeness::vanilla::entity_type(kind);
    let mark = c.mark();
    let command = if nbt.is_empty() {
        format!("summon minecraft:{kind} {} {} {}", pos[0], pos[1], pos[2])
    } else {
        format!(
            "summon minecraft:{kind} {} {} {} {nbt}",
            pos[0], pos[1], pos[2]
        )
    };
    cmd(b, c, &command, "commands.summon.success").await;
    let ev = await_event(
        b,
        c,
        mark,
        10,
        &format!("the AddEntity of the summoned {kind}"),
        |ev| !added(ev, want).is_empty(),
    )
    .await;
    added(&ev, want)
        .into_iter()
        .next()
        .expect("the summon_wait_trim predicate just saw it")
}

/// A coordinate literal vanilla CANNOT centre-correct.
///
/// VANILLA: `WorldCoordinate.parseDouble` (WorldCoordinate.java:22-40)
/// adds +0.5 to every ABSOLUTE coordinate whose literal text has no `.`:
/// `if (!number.contains(".") && !relative && center) { value += 0.5D; }`
/// — and `Vec3Argument.vec3()` is built with `centerCorrect = true`
/// (Vec3Argument.java:31-33), which is exactly what SummonCommand's `pos`
/// argument is (SummonCommand.java:43). `WorldCoordinates.parseDouble`
/// passes `centerCorrect` for x/z but `false` for y, so only x/z shift.
///
/// WHY this bites here: Rust's `Display` for `3.0f64` prints `"3"` — a
/// command string built from an f64 position silently loses the decimal
/// point and the entity spawns HALF A BLOCK off. Probe evidence
/// (`edge_tame2_probe5_run.log`, 2026-12-11): `summon minecraft:horse
/// 3 64 3 {}` → EntityPositionSync `[3.5, 64.0, 3.5]` one tick later and
/// `minecraft:in_wall` `Cb::DamageEvent`s every 10 ticks (the shifted
/// entity's eye box — width×0.8 at eyeHeight 1.52, Entity.java:2450-2462
/// — touched a pen wall; LivingEntity.baseTick 422-424 deals 1.0/tick,
/// filtered to one hit per 10 ticks by the damageCooldownTime > 10
/// rejection in hurtServer 1293-1300).
///
/// This helper appends `.0` to any coordinate literal lacking a `.`,
/// preserving full precision otherwise, so the summoned entity lands
/// EXACTLY at the requested position.
pub(super) fn frac_coord(v: f64) -> String {
    let s = format!("{v}");
    if s.contains('.') { s } else { format!("{s}.0") }
}

/// `summon_wait_trim` + [`frac_coord`] on every coordinate. Use for any
/// summon whose exact landing position matters (geometry-sensitive
/// scenarios): the shared `summon_wait` and `summon_wait_trim` both print
/// bare f64s, so an integer-valued x/z is centre-corrected +0.5 by vanilla
/// (see [`frac_coord`]). Everything else (bounded AddEntity wait, returned
/// tuple) is identical to `summon_wait`.
pub(super) async fn summon_wait_frac(
    b: &Backend,
    c: &Client,
    kind: &str,
    pos: [f64; 3],
    nbt: &str,
) -> (u64, i32, [f64; 3], [f64; 3]) {
    let want = crate::vanilla_likeness::vanilla::entity_type(kind);
    let mark = c.mark();
    let command = if nbt.is_empty() {
        format!(
            "summon minecraft:{kind} {} {} {}",
            frac_coord(pos[0]),
            frac_coord(pos[1]),
            frac_coord(pos[2])
        )
    } else {
        format!(
            "summon minecraft:{kind} {} {} {} {nbt}",
            frac_coord(pos[0]),
            frac_coord(pos[1]),
            frac_coord(pos[2])
        )
    };
    cmd(b, c, &command, "commands.summon.success").await;
    let ev = await_event(
        b,
        c,
        mark,
        10,
        &format!("the AddEntity of the summoned {kind}"),
        |ev| !added(ev, want).is_empty(),
    )
    .await;
    added(&ev, want)
        .into_iter()
        .next()
        .expect("the summon_wait_frac predicate just saw it")
}

/// A 3x3 stone room with interior blocks (cx..cx+2, cz..cz+2); floor y 63
/// (flat-world grass), walls on the ring cx-1..cx+3 / cz-1..cz+3 at y 64-65.
///
/// WHY not [`pen2`]: a 2x2 interior cannot host a player AND a horse-family
/// mob without their bounding boxes overlapping. The horse bbox is 1.396
/// wide (EntityTypes.java:238) and the player's 0.6 (0.6 = the player hitbox
/// width): the only disjoint placement in a 2x2 room is the razor-thin
/// corner-to-corner fit (player at cx+0.5, mob at cx+1.5 — 0.002 margin,
/// the proven ramp geometry), which leaves the mob's bbox touching the wall
/// ring. Overlapping bboxes trigger the cramming push (`pushEntities`,
/// LivingEntity.java:3354 → 3427-3463 → `Entity.push` 2013-2045, ±0.05
/// velocity per tick while overlapping), which drifts a contained mob
/// toward the walls and eventually into `isInWall` territory. The 3x3
/// interior gives a comfortable split: player in one corner (bbox clear of
/// the wall ring), mob opposite (bbox and eye-box both clear of the walls,
/// ≥ 0.5 from the player), and every strollable position still within the
/// interact reach of the corner: `handleInteract` gates on
/// `isWithinEntityInteractionRange(targetBounds, 3.0)`
/// (ServerGamePacketListenerImpl.java:2137) = eye→bbox distance <
/// ENTITY_INTERACTION_RANGE (default 3.0, Attributes.java:24) + 3.0
/// buffer (Player.java:1983-1988) — the worst corner-to-corner bbox
/// distance here is sqrt(1.104² + 1.104²) = 1.562, inside even the bare
/// 3.0 attribute.
pub(super) async fn pen3(b: &Backend, cx: i32, cz: i32) {
    for y in 64..=65 {
        for d in -1..=3 {
            b.set_block([cx + d, y, cz - 1], "stone", &[]).await;
            b.set_block([cx + d, y, cz + 3], "stone", &[]).await;
            b.set_block([cx - 1, y, cz + d], "stone", &[]).await;
            b.set_block([cx + 3, y, cz + d], "stone", &[]).await;
        }
    }
}

/// Asserts exactly one `name` sound in `ev` with the 26.3 BABY angry wire
/// shape: NEUTRAL source, volume `AbstractHorse.getSoundVolume()` = 0.8
/// (419-421) and baby voice pitch
/// `LivingEntity.getVoicePitch()` 2457-2459 baby branch
/// `(rand-rand)*0.2 + 1.5` strictly inside (1.3, 1.7).
///
/// WHY the variant matters: `Horse.getAngrySound()` (Horse.java:159-161)
/// returns `HORSE_ANGRY_BABY` for a baby — registry name
/// `entity.baby_horse.angry` (SoundEvents.java:846), NOT the adult
/// `entity.horse.angry` (845). The food matrix summons `{Age:-100}`
/// babies, so its refused-item row must expect the baby variant; the
/// 2026-12-11 stock run observed exactly that (wire id 856 =
/// `entity.baby_horse.angry`, volume 0.8, pitch 1.4434721 ∈ (1.3, 1.7)).
pub(super) fn assert_one_angry_sound_baby(ev: &[Event], name: &str, ctx: &str) {
    let sounds = sounds_named(ev, name);
    assert_eq!(
        sounds.len(),
        1,
        "vanilla: exactly one `{name}` for {ctx}:\n{}",
        crate::vanilla_likeness::harness::fmt_events(ev)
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
                "`{name}` source is NEUTRAL (6) for {ctx}"
            );
            assert_eq!(
                volume, 0.8,
                "`{name}` volume is AbstractHorse.getSoundVolume() = 0.8 for {ctx}"
            );
            assert!(
                (1.3..1.7).contains(&pitch),
                "vanilla: baby `{name}` pitch = getVoicePitch() baby branch \
                 = (rand-rand)*0.2 + 1.5 must be inside (1.3, 1.7) for \
                 {ctx}; got {pitch}"
            );
        }
        _ => unreachable!("sounds_named only returns Sound/SoundEntity"),
    }
}
