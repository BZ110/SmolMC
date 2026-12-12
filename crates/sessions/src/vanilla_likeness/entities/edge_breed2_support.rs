//! Shared support for the `entities::edge_breed2_*` slice: EQUINE BREEDING
//! (horse / donkey / mule) — the named unowned gap G22 of the entities
//! coverage ledger. Awaiting validation.
//!
//! Every expectation lives in the scenario modules and is derived from
//! `unz/net/minecraft/**` and `unz/data/minecraft/**` only. This module
//! drives nothing; it holds the wire-index constants with their source
//! citations plus the slice-local assertion helpers, and re-exports the
//! shared drivers from `edge_breed_support` / `edge_tame2_support`.
//!
//! # The breeding mechanism (source inventory, all re-verified in `unz/`)
//!
//! - `world/entity/animal/Animal.java`: `PARENT_AGE_AFTER_BREEDING = 6000`
//!   (47); `inLove` is a PLAIN field (49, no `defineId` → NO wire surface);
//!   `readAdditionalSaveData` 110-114 reads `InLove` (the NBT love rig of
//!   this slice); `aiStep` 71-89: `getAge() != 0 → inLove = 0` (74-76) +
//!   per-tick decrement (78-79) + HEART particles via the EMPTY
//!   server-side `level().addParticle` (85 — not wire-visible);
//!   `customServerAiStep` 62-69 (same age gate); `actuallyHurt` 91-95
//!   (`resetLove()` — damage CANCELS love); `canFallInLove` 178-180
//!   (`inLove <= 0`); `setInLove` 182-189 (`inLove = 600` +
//!   `broadcastEntityEvent(this, 18)` at 188); `isInLove` 203-205;
//!   `resetLove` 207-209; `canMate` 211-213 (class-equality gate —
//!   OVERRIDDEN by the whole horse family, see below);
//!   `spawnChildFromBreeding` 215-224 (`getBreedOffspring` →
//!   `setBaby(true)` 219 → `snapTo(this position)` 220 → finalize →
//!   `addFreshEntityWithPassengers` 222 — the foal lands at the BREEDER's
//!   position); `finalizeSpawnChildFromBreeding` 226-242 (loveCause stat +
//!   BRED_ANIMALS trigger 227-232; BOTH parents `setAge(6000)` 233-234;
//!   both `resetLove` 235-236; the breeding broadcast 18 at 237;
//!   `ExperienceOrb` at `nextInt(7) + 1` under the MOB_DROPS gamerule —
//!   default TRUE (`GameRules.java:54`) — 238-240).
//! - `world/entity/ai/goal/BreedGoal.java`: registered for EVERY
//!   AbstractHorse subclass at priority 2 with partnerClass
//!   `AbstractHorse.class` (`AbstractHorse.registerGoals` 159-171, line
//!   161). `canUse` 34-42 (`isInLove` + a free partner);
//!   `canContinueToUse` 44-47 (partner alive + in love + `loveTime < 60`
//!   + `!isPanicking()`); `tick` 55-64 (`++loveTime`; breeds at
//!   `loveTime >= adjustedTickDelay(60)` && `distanceToSqr < 9.0`);
//!   `getFreePartner` 66-82 (nearby `AbstractHorse` instances within the
//!   bbox inflated 8.0, filtered by `canMate` + `!isPanicking()` +
//!   nearest). `PARTNER_TARGETING` 14 = `forNonCombat().range(8.0)
//!   .ignoreLineOfSight()` — `TargetingConditions.test` bounds the partner
//!   at `distanceToSqr <= 64` (the range branch) and requires
//!   `canBeSeenByAnyone`. Partner discovery is INSTANCEOF-based:
//!   `ServerEntityGetter.getNearbyEntities` 115-131 →
//!   `EntityGetter.getEntitiesOfClass` 26-28 → `EntityTypeTest.forClass`
//!   (`world/level/entity/EntityTypeTest.java:7-19`, `cls.isInstance` at
//!   10-12) — so a horse's goal FINDS donkeys/mules/zombie/skeleton
//!   horses; the `canMate` gate decides.
//! - Timing: `Goal.adjustedTickDelay` 48-50 → `reducedTickDelay(60) = 30`
//!   (the goal keeps `requiresUpdateEveryTick` false — Goal.java 29-31);
//!   `Mob.serverAiStep` 784-806 runs the full `goalSelector.tick()` only
//!   on even `(tickCount + id)` ticks → the counter steps once per TWO
//!   real ticks → breeding lands ~58-61 real ticks after goal start (the
//!   established parity-AI trap; the scenarios use bounded windows with
//!   slack).
//! - The `canMate`/`canParent` matrix (the slice's core subject):
//!   `AbstractHorse.canMate` 850-853 returns **false** — the BASE override
//!   inherited by Mule (sterility), ZombieHorse and SkeletonHorse (neither
//!   overrides it). `Horse.canMate` 187-190: `partner != this` &&
//!   (`partner instanceof Donkey || partner instanceof Horse`) &&
//!   `this.canParent() && ((AbstractHorse) partner).canParent()` — a Mule
//!   is NEITHER (`Mule extends AbstractChestedHorse`, Mule.java:14) →
//!   horse×mule blocked. `Donkey.canMate` 46-49: the same shape.
//!   `canParent` (AbstractHorse 855-857) is the SIX-clause gate:
//!   `!isVehicle() && !isPassenger() && isTamed() && !isBaby() &&
//!   health >= maxHealth && isInLove()`.
//! - Offspring: `Horse.getBreedOffspring` 192-235 — `partner instanceof
//!   Donkey` → MULE (194-201, no variant/markings); else a HORSE foal with
//!   variant inheritance `nextInt(9)`: `< 4` self / `< 8` partner / else
//!   `Util.getRandom(Variant.values())` (207-216) and markings
//!   `nextInt(5)`: `< 2` self / `< 4` partner / else random (218-227);
//!   `setVariantAndMarkings` 92-94 packs `variant & 255 | markings << 8
//!   & 0xFF00` into `DATA_ID_TYPE_VARIANT` (44, declared 69).
//!   `Donkey.getBreedOffspring` 56-66: `partner instanceof Horse ? MULE :
//!   DONKEY` + `setOffspringAttributes`. `Mule.getBreedOffspring` 55-58
//!   (MULE — DEAD CODE: `canMate` false). `ZombieHorse.getBreedOffspring`
//!   118-120 (ZOMBIE_HORSE — dead) + `canFallInLove` 122-125 FALSE +
//!   `isFood` 186-189 = ZOMBIE_HORSE_FOOD (red mushroom only —
//!   `unz/data/minecraft/tags/item/zombie_horse_food.json`).
//!   `SkeletonHorse.getBreedOffspring` 170-173 (SKELETON_HORSE — dead) +
//!   `addBehaviourGoals` 63-64 empty (BreedGoal still registered via the
//!   base `registerGoals`) + `mobInteract` 175-177 PASS while untamed (an
//!   NBT `{Tame:1b}` summon bypasses it).
//! - `setOffspringAttributes` (AbstractHorse 868-872) → MAX_HEALTH /
//!   JUMP_STRENGTH / MOVEMENT_SPEED via `createOffspringAttribute`
//!   880-903: clamp both parents into [MIN, MAX], margin `0.15 × span`,
//!   range `|a − b| + 2 × margin`, average, `babyQuality =
//!   (nextDouble × 3)/3 − 0.5 ∈ [−0.5, 0.5)`, reflection fold 893-900.
//!   MIN/MAX_HEALTH = 15.0/30.0 (100-105 + `generateMaxHealth` 980-982 =
//!   `15 + nextInt(8) + nextInt(9)`). Attribute bases: HORSE/DONKEY/MULE
//!   MAX_HEALTH 53.0 (`createBaseHorseAttributes` 405-407;
//!   `createBaseChestedHorseAttributes` 61-63 keeps it); ZombieHorse 25.0
//!   (ZombieHorse.java:53-55); SkeletonHorse 15.0 (SkeletonHorse.java:
//!   47-49). Two 53.0-base parents → clamp 30/30 → margin 2.25 → range
//!   4.5 → average 30 → newValue ∈ [27.75, 32.25) → the fold → **[27.75,
//!   30]**; the constructor health (53.0) is clamped down at the first
//!   attribute refresh (`onAttributeUpdated`, LivingEntity.java
//!   1196-1203 via `refreshDirtyAttributes` ~3027) → the settled index-9
//!   health IS the foal's new MAX_HEALTH base.
//! - `FLAG_BRED` (bit 0x08 of index 18, AbstractHorse.java:124):
//!   `setBred(true)` has NO caller anywhere in `unz/` (grep-verified —
//!   only the NBT read at 844 sets it) → breeding sets BRED on NEITHER
//!   foal nor parents; the parent-follow chain (`followMommy` 592-600 +
//!   `PARENT_HORSE_SELECTOR` 108-120) is NBT-only reachable. The foal
//!   assertions check the bit CLEARS (the breeding-never-sets-BRED fact).
//! - Variants/Markings enums: `equine/Variant.java` — 7 values
//!   WHITE(0)..DARK_BROWN(6), `byId` WRAPS out-of-range (ByIdMap
//!   `OutOfBoundsStrategy.WRAP`); `equine/Markings.java` — 5 values
//!   NONE(0)..BLACK_DOTS(4), same wrap. `Util.getRandom` (Util.java
//!   899-901) = `array[nextInt(length)]` — uniform.
//! - Love entry for the horse family (covered by `edge_tame2` B-3 — NOT
//!   re-pinned here): `AbstractHorse.handleEating` 446-517 — the
//!   GOLDEN_CARROT (475-482) and GOLDEN_APPLE/ENCHANTED_GOLDEN_APPLE
//!   (483-491) love branches (`isTamed && getAge() == 0 && !isInLove` →
//!   `itemUsed` + `setInLove`); `isFood` 536-538 = `#minecraft:horse_food`
//!   (wheat, sugar, hay_block, apple, carrot, golden_carrot, golden_apple,
//!   enchanted_golden_apple — `unz/data/minecraft/tags/item/
//!   horse_food.json`). This slice uses the NBT `InLove` rig
//!   (`Animal.readAdditionalSaveData` 112) as its love PRECONDITION and
//!   reserves feeds for the clause-isolation scenarios only.
//! - Panic: `/damage` uses the GENERIC damage source
//!   (`DamageCommand.java:28` — `damageSources().generic()`);
//!   `minecraft:generic` is NOT in the `panic_causes` tag
//!   (`unz/data/minecraft/tags/damage_type/panic_causes.json`) → a
//!   damaged horse does not panic → `BreedGoal.canContinueToUse`'s
//!   `!isPanicking()` clause is not disturbed by the scenario damage.
//! - Burn: `zombie_horse` IS in `unz/data/minecraft/tags/entity_type/
//!   burn_in_daylight.json`; `skeleton_horse` is NOT → only the zombie
//!   horses need the fire-resistance fixture (the `edge_tame2` trap-17
//!   pattern: inline summon + immediate `effect give`, frozen server →
//!   the effect lands before the first tick; `hurtServer` nullifies every
//!   on_fire tick).
//! - Wire indices (declaration order; the `edge_breed_support` module doc
//!   derivation): Entity 0-7, LivingEntity 8-14 (health 9), Mob 15,
//!   AgeableMob 16-17 (baby 16), `AbstractHorse.DATA_ID_FLAGS` 18
//!   (FLAG_TAME 0x02 / FLAG_BRED 0x08 / FLAG_EATING 0x10 / FLAG_STANDING
//!   0x20 / FLAG_OPEN_MOUTH 0x40, 122-127), then — HORSE ONLY —
//!   `Horse.DATA_ID_TYPE_VARIANT` **19** (44; `edge_spawn_nbt::
//!   int_variant_tags` already pinned the raw NBT pass-through at 19);
//!   for DONKEY/MULE index 19 is `AbstractChestedHorse.DATA_ID_CHEST`
//!   (AbstractChestedHorse.java:37, default false → omitted from the
//!   initial sync). `ExperienceOrb.DATA_VALUE` is index 8
//!   (ExperienceOrb.java:33, defined 98 — non-default values sync).
//! - `SynchedEntityData.set` dirties ONLY on change → a value equal to its
//!   default is omitted from the initial sync (the `edge_spawn_nbt`
//!   pattern: `Variant:0` → index 19 ABSENT). A foal whose packed
//!   variant|markings is 0 therefore syncs NOTHING at index 19 — the
//!   scenarios accept both the ranged value and the documented omission.
pub(super) use super::edge_breed_support::*;
pub(super) use super::edge_tame2_support::{
    EVT_IN_LOVE, HORSE_FLAG_TAME, assert_one_eat_sound, assert_tamed_bit, await_passengers, feed,
    frac_coord, horse_flags, paired_meta, pen3, rig, summon_wait_frac,
};
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event};

// ---------------------------------------------------------------------------
// Slice-local constants (citations in the module doc)
// ---------------------------------------------------------------------------

/// `Horse.DATA_ID_TYPE_VARIANT` (Horse.java:44): index 19 for HORSE only
/// (packed `variant & 255 | markings << 8 & 0xFF00`, 92-94). For
/// donkey/mule index 19 is `AbstractChestedHorse.DATA_ID_CHEST`.
pub(super) const IDX_HORSE_VARIANT: u8 = 19;

/// `AbstractHorse.FLAG_BRED` (AbstractHorse.java:124) — bit 0x08 of the
/// index-18 flags byte. NO code path ever sets it true (grep-verified);
/// only the NBT `Bred` key (844) can.
pub(super) const HORSE_FLAG_BRED: i8 = 0x08;

/// `Variant.values().length` (equine/Variant.java — WHITE..DARK_BROWN).
pub(super) const VARIANT_COUNT: i32 = 7;
/// `Markings.values().length` (equine/Markings.java — NONE..BLACK_DOTS).
pub(super) const MARKINGS_COUNT: i32 = 5;

/// The foal MAX_HEALTH window for two 53.0-base parents: clamp 30/30 →
/// margin 2.25 → range 4.5 → average 30 → `babyQuality ∈ [-0.5, 0.5)` →
/// [27.75, 32.25) → the createOffspringAttribute 893-900 reflection fold
/// → [27.75, 30] (derivation in the module doc; the same chain the
/// `edge_tame2` B-7 llama witness validated).
pub(super) const OFFSPRING_HEALTH_MIN: f32 = 27.75;
pub(super) const OFFSPRING_HEALTH_MAX: f32 = 30.0;

/// Wild-tick settle after a summon (the `edge_tame2` pattern).
pub(super) const SETTLE: u64 = 2;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Asserts a packed `typeVariant` (index 19) self-consistently decomposes
/// into a valid Variant id (`& 255`, `< 7`) and Markings id
/// (`>> 8 & 255`, `< 5`) — `Horse.setVariantAndMarkings` 92-94 + the
/// enum sizes. The INHERITED value itself is RNG (the `nextInt(9)`/
/// `nextInt(5)` random branches, Horse.java 207-227) — only the packing
/// and the ranges are per-seed invariants.
pub(super) fn assert_packed_variant_in_range(raw: i32, ctx: &str) {
    let variant = raw & 255;
    let markings = (raw >> 8) & 255;
    assert!(
        (0..VARIANT_COUNT).contains(&variant),
        "vanilla: the foal's packed typeVariant low byte is a Variant id \
         (Variant.java — 7 values, byId wraps): {ctx}; raw = {raw:#x} → \
         variant {variant} not in [0, {VARIANT_COUNT})"
    );
    assert!(
        (0..MARKINGS_COUNT).contains(&markings),
        "vanilla: the foal's packed typeVariant high byte is a Markings \
         id (Markings.java — 5 values, byId wraps): {ctx}; raw = {raw:#x} → \
         markings {markings} not in [0, {MARKINGS_COUNT})"
    );
}

/// The shared foal metadata contract: baby flag TRUE (index 16 —
/// `Animal.spawnChildFromBreeding` 219 `setBaby(true)` →
/// `AgeableMob.setBaby` 269-275 → `setAge(-24000)` → the 0-boundary flip
/// at 145-154) + WILD (index-18 bit 0x02 CLEAR — `getBreedOffspring`
/// never tames) + UNBRED (bit 0x08 CLEAR — no `setBred(true)` caller
/// exists). Fresh observation: read AFTER the AddEntity settled.
pub(super) fn assert_foal_wild_baby_unbred(c: &Client, foal: i32, ctx: &str) {
    assert_eq!(
        meta_bool(c, foal, IDX_BABY),
        Some(true),
        "vanilla: the breeding foal is a baby (`setBaby(true)`, \
         Animal.java:219 → AgeableMob.java:269-275, index 16): {ctx}"
    );
    let flags = horse_flags(c, foal).unwrap_or(0);
    assert!(
        flags & HORSE_FLAG_TAME == 0,
        "vanilla: the foal is WILD — breeding never sets the tame flag \
         (AbstractHorse.java:215-217 is only reached via tameWithName \
         746-755 / the Tame NBT 846): {ctx}; flags = {flags:#010b}"
    );
    assert!(
        flags & HORSE_FLAG_BRED == 0,
        "vanilla: the foal's BRED bit (0x08) is CLEAR — no code path \
         calls setBred(true) (grep of unz/; only the NBT read \
         AbstractHorse.java:844): {ctx}; flags = {flags:#010b}"
    );
}

/// The settled foal MAX_HEALTH contract: index 9 within [27.75, 30] for
/// two 53.0-base parents (the createOffspringAttribute chain — module doc).
pub(super) fn assert_offspring_health(c: &Client, foal: i32, ctx: &str) {
    let h = meta_float(c, foal, IDX_HEALTH).unwrap_or(f32::NAN);
    assert!(
        (OFFSPRING_HEALTH_MIN - 1e-4..=OFFSPRING_HEALTH_MAX + 1e-4).contains(&h),
        "vanilla: the foal health (== its undamaged MAX_HEALTH base) \
         lands in [27.75, 30]: two 53.0 parents clamp to 30, margin 2.25, \
         range 4.5, babyQuality ∈ [-0.5, 0.5) → [27.75, 32.25) → the \
         893-900 reflection fold; the constructor health 53.0 is clamped \
         down at the first attribute refresh (LivingEntity.java \
         1196-1203): {ctx}; got {h}"
    );
}

/// Is an AddEntity position inside a pair's pen3 interior footprint
/// `[cx + 0.5, cx + 2.5] × [cz + 0.5, cz + 2.5]` (the breeder's
/// wall-clear box inherited by the spawn — see [`assert_pos_in_pen`])?
pub(super) fn pos_in_pen(pos: [f64; 3], cx: f64, cz: f64) -> bool {
    pos[0] >= cx + 0.5 && pos[0] <= cx + 2.5 && pos[2] >= cz + 0.5 && pos[2] <= cz + 2.5
}

/// The POSITION contract for anything spawned at the breeder (the foal —
/// `snapTo(breeder position)`, Animal.java 220 — and the ExperienceOrb —
/// Animal.java 239): y exactly 64.0 (flat-world ground; tolerance only
/// for the full-precision `readDouble` AddEntity position,
/// ClientboundAddEntityPacket.java 62-64) and x/z inside the pair's pen3
/// interior footprint `[cx + 0.5, cx + 2.5]²` — the breeder stands
/// wall-clear at `[cx + 0.698, cx + 2.302]²` (horse bbox half-width
/// 0.698, EntityTypes.java:238), so the spawn inherits that box; the pen
/// walls contain any goal-driven drift during the window (position-based
/// parent matching is NOT drift-proof — the stroll goal moves the
/// breeders inside their pen).
pub(super) fn assert_pos_in_pen(pos: [f64; 3], cx: f64, cz: f64, ctx: &str) {
    assert!(
        (pos[1] - 64.0).abs() < 1e-3,
        "vanilla: the spawned entity lands at the BREEDER's position \
         (`snapTo(this.getX/Y/Z)` — Animal.java:220 for the foal, \
         Animal.java:239 for the orb) — y is the flat-world ground 64.0 \
         (the AddEntity position is a full-precision readDouble — \
         ClientboundAddEntityPacket.java:62-64): {ctx}; got {pos:?}"
    );
    assert!(
        pos_in_pen(pos, cx, cz),
        "vanilla: the centre inherits the breeder's wall-clear box \
         `[cx + 0.698, cx + 2.302]²` (the pen3 interior is [cx, cx + 3]² \
         and the horse bbox half-width is 0.698 — EntityTypes.java:238); \
         the pen walls contain any goal-driven drift during the window: \
         {ctx}; got {pos:?}"
    );
}

/// `Cb::DamageEvent` packets for one entity id (positive evidence a
/// `/damage` landed — the packet carries the entity id; the exact health
/// float is the separate arithmetic assertion).
pub(super) fn damage_events_for(ev: &[Event], id: i32) -> Vec<Event> {
    ev.iter()
        .filter(|e| matches!(&e.pkt, Cb::DamageEvent { id: i, .. } if *i == id))
        .cloned()
        .collect()
}

/// The ExperienceOrb value window: `nextInt(7) + 1` ∈ [1, 7]
/// (Animal.java:239; `ExperienceOrb.DATA_VALUE` index 8 —
/// ExperienceOrb.java:33/98; the non-default value syncs in the initial
/// metadata batch).
pub(super) fn assert_orb_value(ev: &[Event], orb: i32, ctx: &str) {
    match paired_meta(ev, orb, DATA_8) {
        Some(crate::vanilla_likeness::harness::packets::MetaValue::Int(v)) => {
            assert!(
                (1..=7).contains(&v),
                "vanilla: the breeding ExperienceOrb value is \
                 nextInt(7) + 1 ∈ [1, 7] (Animal.java:239, index 8): {ctx}; \
                 got {v}"
            );
        }
        other => panic!(
            "vanilla: the breeding ExperienceOrb must sync its value at \
             index 8 (ExperienceOrb.java:33/98 — non-default → synced): \
             {ctx}; got {other:?}"
        ),
    }
}
