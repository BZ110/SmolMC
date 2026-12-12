# Entities edge slice `edge_breed2` — EQUINE BREEDING (horse/donkey/mule) — gap G22

Slice: **edge_breed2** (entities E-family; the NAMED UNOWNED GAP G22 of the
entities coverage ledger, assigned 2026-12-11 by the tame2 r5 delta-audit
B-4 ruling — "must not persist unowned"). Mode: EXPAND/AUDIT (tests only;
no production, no shared-harness, no existing-test edits). Built in an
isolated copy created with `scripts/vanilla_likeness/isolated_copy.sh`
from the main HEAD at slice start (five integrated slices since the last
cycle: goals2/proj3/tame2/attr/loot2); `unz/` is the symlinked read-only
source of truth. All tests are **gate-1 validated — ACCEPT_WITH_RESIDUALS →
fix round → INTEGRATE-READY (automated review, 2026-12-12)**; see STATUS below.

Files (all new; registered by appending to the COPY's `entities/mod.rs`):

- `crates/sessions/src/vanilla_likeness/entities/edge_breed2_support.rs`
  (helpers: wire indices, foal/orb/packing/pen-position assertions,
  damage-event reader, no tests)
- `crates/sessions/src/vanilla_likeness/entities/edge_breed2_breeding.rs`
  (3 dual scenarios — full breeding lifecycle off the NBT love rig, the
  `canParent` HEALTH-clause isolation with its heal repair, the
  `isInLove` BOTH-SIDES ordering)
- `crates/sessions/src/vanilla_likeness/entities/edge_breed2_cross.rs`
  (2 dual scenarios — horse×donkey → mule both directions + donkey×
  donkey → donkey; the mule/hybrid sterility matrix with a horse
  control)
- `crates/sessions/src/vanilla_likeness/entities/edge_breed2_gates.rs`
  (3 dual scenarios — `canParent` TAME-clause isolation, the VEHICLE
  clause via a live mount, the undead-horse breeding impossibility
  (zombie + skeleton pairs vs a horse control))

`mod.rs` lines appended (exact):

```rust
mod edge_breed2_support;
mod edge_breed2_breeding;
mod edge_breed2_cross;
mod edge_breed2_gates;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 8 scenarios →
8 SmolMC tests + 8 stock witnesses = 16 registered tests.

## Scope and dedup (verified by reading the covering files)

The slice covers the EQUINE BREEDING decision + birth pipeline:
`BreedGoal` partner discovery over the `AbstractHorse.class` partner
class, the `canMate` species matrix (horse/donkey accept each other;
mule/zombie/skeleton inherit the false base), the six-clause
`canParent` gate (clause isolation with observable preconditions), the
offspring type/attribute/variant contracts (mule cross, donkey
inheritance, variant+markings packing ranges), the birth pipeline
(breeder-position snap, baby flag, wild foal, breeding EntityEvent 18,
ExperienceOrb) and the post-breeding `setAge(6000)` cooldown leg.

Already covered and NOT repeated here:

- The horse FEED love entry (golden carrot/apple → consume + eat + one
  18; the `!isInLove()` clause form): `edge_tame2` r5 B-3 — this slice
  uses the NBT `InLove` rig (`Animal.readAdditionalSaveData` 110-114)
  as its love PRECONDITION and reserves feeds for clause isolation only.
- Llama breeding offspring (strength/variant/breeding-18/orb/re-feed
  rejection): `edge_tame2` (`llama_breeding_offspring_invariants` +
  B-2/B-7 legs).
- Cow/pig/sheep breeding + the generic Animal/BreedGoal lifecycle
  (love 600, damage-cancels-love, cooldown 6000, calf growth, the
  parity-AI windows): `edge_breed` (gate-1 validated) + `mobs_deep`.
- Horse raw Variant NBT pass-through (index 19 raw values incl.
  out-of-range): `edge_spawn_nbt::int_variant_tags` — this slice asserts
  the INHERITED foal packing, a different contract.
- Initial-horse health randomization range [15,30]: `attributes_matrix`
  — re-used here only as the NBT-summon 53.0 precondition contrast.
- Horse mount/dismount SetPassengers plumbing + boarding cooldown:
  `edge_tame2` (ramp) / `edge_ride_*` — the vehicle-clause scenario
  uses the mount as a PRECONDITION only.
- Zombie-horse taming/red mushroom/jockey gate + the sun-burn trap:
  `edge_tame2` — the undead scenario re-uses the fire-resistance FIXTURE
  pattern only.
- EntityEvent 18 catalog row: `edge_evt_rows` (source inventory; horse
  execution deferred to a sibling — discharged here for breeding).

## The mechanism (source inventory — the full version with citations is
the `edge_breed2_support` module doc; all re-verified in `unz/` for this
slice)

- Love state: `Animal.java` — `inLove` PLAIN field 49 (NO wire
  surface); NBT load 110-114 (`InLove`); `setInLove` 182-189 (600 +
  broadcast 18); `canFallInLove` 178-180; `aiStep` 71-89 (age≠0 →
  inLove=0 + decrement; HEART particles server-side EMPTY);
  `actuallyHurt` 91-95 (damage cancels love).
- The rig: `/summon` NBT `{Tame:1b,InLove:600}` — `AbstractHorse`
  846 (`Tame`) + `Animal` 112 (`InLove`) load paths; NBT summons skip
  `finalizeSpawn` (`SummonCommand.createEntity` 50-83) → the 53.0
  attribute base survives (`AbstractHorse.createBaseHorseAttributes`
  405-407; chested keeps it — `AbstractChestedHorse` 61-63; ZombieHorse
  25.0 — 53-55; SkeletonHorse 15.0 — 47-49) → `canParent`'s
  `health >= maxHealth` holds at summon (53 ≥ 53).
- `BreedGoal.java`: registered for EVERY AbstractHorse subclass at
  priority 2 with partnerClass `AbstractHorse.class`
  (`AbstractHorse.registerGoals` 159-171 line 161); `canUse` 34-42;
  `canContinueToUse` 44-47; `tick` 55-64 (breed at `loveTime >=
  adjustedTickDelay(60)` = 30 goal ticks && `distanceToSqr < 9`);
  `getFreePartner` 66-82 (instanceof-based discovery —
  `EntityTypeTest.forClass` 7-19 `cls.isInstance`;
  `ServerEntityGetter.getNearbyEntities` 115-131; range 8.0 +
  `ignoreLineOfSight` — `TargetingConditions.test` range branch).
- Parity timing: `Goal.adjustedTickDelay` 48-54 → 30;
  `Mob.serverAiStep` 784-806 full-selection every 2 id-ticks →
  breeding ~58-61 real ticks after goal start (the established
  parity-AI trap; windows carry slack).
- `canMate` matrix: `AbstractHorse.canMate` 850-853 FALSE (base —
  inherited by Mule → sterility, ZombieHorse, SkeletonHorse);
  `Horse.canMate` 187-190 (Donkey|Horse partners, both `canParent`);
  `Donkey.canMate` 46-49 (same shape). `canParent`
  (`AbstractHorse` 855-857): `!isVehicle && !isPassenger && isTamed &&
  !isBaby && health >= max && isInLove`.
- Offspring: `Horse.getBreedOffspring` 192-235 (Donkey partner → MULE
  194-201, no variant/markings; else HORSE foal + variant `nextInt(9)`
  <4 self / <8 partner / else random 207-216 + markings `nextInt(5)`
  <2 self / <4 partner / else random 218-227 + `setVariantAndMarkings`
  92-94 packing `variant & 255 | markings << 8 & 0xFF00`);
  `Donkey.getBreedOffspring` 56-66 (`instanceof Horse ? MULE :
  DONKEY`); `Mule` 55-58 / `ZombieHorse` 118-120 / `SkeletonHorse`
  170-173 getBreedOffspring — ALL DEAD CODE behind the false base
  `canMate`.
- `setOffspringAttributes` 868-872 → `createOffspringAttribute`
  880-903 (clamp [MIN,MAX], margin 0.15×span, range |a−b|+2×margin,
  average, `babyQuality ∈ [−0.5,0.5)`, reflection fold); MIN/MAX_HEALTH
  15.0/30.0 (100-105 + 980-982); two 53.0-base parents → foal health
  **[27.75, 30]** (the tame2 B-7 chain; `onAttributeUpdated`
  LivingEntity 1196-1203 clamps the constructor health at the first
  refresh).
- Birth pipeline: `Animal.spawnChildFromBreeding` 215-224 (`setBaby`
  219 → `snapTo(breeder)` 220 → add 222);
  `finalizeSpawnChildFromBreeding` 226-242 (both parents `setAge(6000)`
  233-234 + `resetLove` 235-236 + breeding broadcast 18 at 237 +
  `ExperienceOrb` `nextInt(7)+1` under MOB_DROPS default true —
  `GameRules.java:54` — 238-240).
- `FLAG_BRED` (0x08 of index 18, `AbstractHorse` 124): `setBred(true)`
  has NO caller in `unz/` (grep-verified; only the NBT read 844) →
  breeding sets BRED on neither foal nor parents; the parent-follow
  chain (`followMommy` 592-600 + `PARENT_HORSE_SELECTOR` 108-120) is
  NBT-only reachable. The foal assertions check the bit CLEARS.
- Enums: `Variant` 7 values WHITE(0)..DARK_BROWN(6); `Markings` 5
  values NONE(0)..BLACK_DOTS(4); both `byId` WRAP out-of-range.
- Wire indices: Entity 0-7, Living 8-14 (health 9), Mob 15, AgeableMob
  16-17 (baby 16), `AbstractHorse.FLAGS` 18, then HORSE-ONLY
  `Horse.DATA_ID_TYPE_VARIANT` **19** (44/69 — the `edge_spawn_nbt`
  layout); DONKEY/MULE index 19 = `AbstractChestedHorse.DATA_ID_CHEST`
  (37, default false → omitted). `ExperienceOrb.DATA_VALUE` index 8
  (33/98). `SynchedEntityData.set` dirties ONLY on change → a packed 0
  is OMITTED from the initial sync (the `edge_spawn_nbt` pattern).
- Undead locks: `ZombieHorse.canFallInLove` 122-125 FALSE + `isFood`
  186-189 = `zombie_horse_food` (red mushroom only — the love items
  are not food for it); the NBT rig BYPASSES `canFallInLove` (the field
  is read verbatim) so the exercised lock is the `canMate` base false.
  `SkeletonHorse`: `canMate` base false; `mobInteract` 175-177
  PASS-while-untamed (NBT `Tame` bypasses); `addBehaviourGoals` 63-64
  empty (BreedGoal still registered via the base `registerGoals`).
- Burn: `zombie_horse` IS in the `burn_in_daylight` tag;
  `skeleton_horse` is NOT → only the zombie pair needs the
  fire-resistance fixture (the inline-summon + immediate-effect pattern;
  `hurtServer` nullifies every on_fire tick).
- Panic: `/damage` uses the GENERIC source (`DamageCommand.java:28`);
  `minecraft:generic` is NOT in `panic_causes` → no panic disturbs
  `BreedGoal.canContinueToUse`'s `!isPanicking()` clause.
- Data: `horse_food.json` (8 items — wheat/sugar/hay_block/apple/
  carrot/golden_carrot/golden_apple/enchanted_golden_apple);
  `zombie_horse_food.json` (red mushroom).

## Coverage

| Mechanic | Vanilla source | Test (`entities::edge_breed2_*`) | Boundaries / paths covered |
| --- | --- | --- | --- |
| Full breeding lifecycle (NBT love rig) | BreedGoal 34-42/55-64/66-82 + Horse.canMate 187-190 + canParent 855-857 + Animal 215-242 + Horse.getBreedOffspring 202-234 | `horse_breeding_full_lifecycle` (+stock twin) | exactly one foal (baby/wild/UNBRED-bit-clear), settled health [27.75,30], breeder-position snap (y 64.0 + pen footprint), variant packing range or documented omission (parents 257/516 — distinct variants+markings), exactly ONE 18 total (NBT love emits none at start; the 18 IS the breeding broadcast — Animal.java:237), one ExperienceOrb value [1,7] (index 8), post-breeding re-feed rejection (nothing consumed + no eat + no 18 — `setAge(6000)` the SOLE blocker), 150-tick quiet window (no second foal/18) |
| `canParent` HEALTH clause + repair | AbstractHorse 856 (clause 5) + handleEating 475-482/493-496 + DamageCommand 28 + passive-regen roll 570-572 | `horse_breeding_health_clause_and_repair` (+stock twin) | /damage 8 → DamageEvent + health ∈ [45.0, 53.0) (damage BEFORE love feed — actuallyHurt cancels love, ordered so the blocked window has the love clause SATISFIED); feed #1 → 18 + health ∈ [49.0, 53.0) (heal gate); 140-tick blocked window (in love + below max → no foal while B fully qualified + ~440 love left; h3 still ∈ [49.0, 53.0) — the regen roll is bounded, not pinned: trap 11); feed #2 → 53.0 CLAMP-EXACT + NO 18 (`!isInLove()` closed); breeding → one foal |
| `isInLove` BOTH-SIDES clause | Horse.canMate 188-190 (both canParent) + BreedGoal 36/75 + canParent 856 | `horse_breeding_love_clause_both_sides` (+stock twin) | W1 (130 t, neither in love): no foal; feed A → 18; W2 (130 t, A in love + B not): STILL no foal (the both-sides proof) + B emits no 18; feed B → 18; breeding → one foal; fresh tamed+53.0 reads prove everything-except-love qualified |
| Cross breeding: horse×donkey → MULE (both directions) + donkey×donkey → DONKEY | Horse.getBreedOffspring 194-201 + Donkey.getBreedOffspring 56-66 + instanceof discovery (EntityTypeTest 7-19) | `equine_cross_breeding_mule_and_donkey` (+stock twin) | three pens 12 apart: exactly TWO mule AddEntities (pen-attributed — arrival order RNG), exactly ONE donkey AddEntity (the `instanceof Horse` ternary), ZERO horse AddEntities; per-foal baby/wild/health-range; three 18s (one per breeding); three orbs [1,7] |
| Mule/hybrid sterility matrix | Mule.java (no canMate override → AbstractHorse 850-853 false) + Horse/Donkey.canMate instanceof gates (mule is neither — Mule.java:14) | `mule_and_hybrid_breeding_impossible` (+stock twin) | mule+mule, horse+mule, donkey+mule pairs (identical NBT rig) ALL silent over 300+40 ticks; the horse×horse CONTROL pair breeds exactly one foal (the required positive trigger evidence); zero mule/donkey AddEntities; one 18 + one orb |
| `canParent` TAME clause | AbstractHorse 856 (clause 3) + tame bit observability (index 18 0x02 — dirty-only sync: untamed → ABSENT) | `canparent_tame_clause_and_control` (+stock twin) | U1 `{InLove:600}` UNTAMED (fresh read: 0x02 clear — the observable precondition) + U2 qualified → no foal; U1 fails EXACTLY ONE clause (rest holds by construction); control pair breeds one foal (rig-alive proof) |
| `canParent` VEHICLE clause (live mount) | AbstractHorse 856 (clause 1 `!isVehicle()`; clause 2 `!isPassenger()` NOT exercised — deferred, see Not covered) enforced at GOAL START (BreedGoal 34-42/66-82 `canMate` filter; `canContinueToUse` 44-47 does NOT re-validate — trap 10) + Horse.mobInteract 164-185 → doPlayerRide 519-528 → startRiding | `canparent_vehicle_clause_mount_blocks` (+stock twin) | feed W1 (love #1 — W1's own goal still can't start: canMate needs BOTH canParent, W2 fails isInLove until its feed) → clear hand → mount W1 (SetPassengers OBSERVED — the action evidence) → feed W2 (love #2 — both sides love now, but W1 is a vehicle: no goal ever starts) → window: exactly ONE foal (the control's, pen-attributed), ZERO for the W pair, ZERO 18 from the W pair in-window, control breeding 18, one orb [1,7]; W1 tame bit survives the mount |
| Undead-horse breeding impossibility | ZombieHorse canFallInLove 122-125 FALSE + isFood 186-189 (red mushroom only) + canMate base false; SkeletonHorse canMate base false + mobInteract 175-177 (NBT bypass) + dead getBreedOffspring 118-120/170-173 | `undead_horse_breeding_impossible` (+stock twin) | zombie pair + skeleton pair (NBT rig — deliberately BYPASSING canFallInLove so the exercised lock is canMate) silent over 200+40; fire-resistance fixture (25.0×2 fresh — zero burn damage) + skeleton 15.0×2; tamed-bit reads ×4 (NBT Tame loaded); control breeds one foal; zero undead AddEntities; one 18 + one orb |

Support anchors: none added beyond the slice-local `edge_breed2_support`
(no shared-harness edits; the shared `summon_wait` trailing-space defect
is routed around with `edge_tame2_support::summon_wait_frac` as before).

## Defects

Repro: `scripts/vanilla_likeness/test.sh
vanilla_likeness::entities::edge_breed2 -- --test-threads=4`.

| ID | Class | Tests | Vanilla expectation (source) | Observed on SmolMC |
| --- | --- | --- | --- | --- |
| ENT-edge_breed2-01 | MISSING (setup mask — the ENT-edge_tame2-01 class) | all 8 SmolMC tests | `/summon minecraft:horse\|donkey\|mule\|zombie_horse\|skeleton_horse` succeeds (`SummonCommand.createEntity`) + the whole breeding contract above | The `MobKind` roster is 6 kinds (cow/pig/sheep/zombie/skeleton/creeper — `crates/sessions/src/replication/mobs.rs`); every summon replies `commands.summon.failed` → the cmd helper panics with the vanilla key (MISSING FUNCTIONALITY) at the FIRST equine summon (6× horse, 1× mule, 1× zombie_horse — `edge_breed2_smol2.log`). The STOCK witnesses carry the contract. |

SmolMC run (`--test-threads=4`, `edge_breed2_smol2.log`; PROVENANCE
DISCLOSURE, gate-1 fix R-2: smol2 ran on the PRE-S7-redesign bytes —
its S7 rig was the old `{Tame:1b,InLove:600}` mount-after-love form,
while the staged bytes summon `{Tame:1b}` (mount-before-love). The
mask CLASS is rig-independent regardless: it is structural — the
`MobKind` roster rejects every equine summon with
`commands.summon.failed` before any NBT is parsed — and 7 of the 8
scenario bodies are byte-identical between smol2 and the staged bytes.
The fresh final-bytes shard is `edge_breed2_fix_smol.log` (fix round),
cited in STATUS below; smol2 is preserved un-overwritten as evidence):
**16 registered — 8 failed / 8 ignored / 0 passed** (4.21 s, EXIT=101).
Every failure is the uniform ENT-edge_breed2-01 mask at
`edge_drops_support.rs:193` (the cmd-helper panic) — 8×
`commands.summon.failed`, ZERO `edit_terrain` failures after the finite
flat-template re-layout (trap 1). The earlier run `edge_breed2_smol1.log`
is superseded: it recorded 5× the summon mask + 3×
`edit_terrain: InvalidPosition` — the pre-re-layout multi-pen scenarios
(hit trap 1 before reaching the summon step).

## Traps found while tracing

1. **The SmolMC flat template is FINITE — x/z ∈ [−32, 31]**
   (`crates/world/src/generator.rs` 182-186: the Flat preset fills
   `[-32, 60, -32]..[31, 63, 31]`; the edit path validates
   `terrain.bounds.contains(pos)` — `crates/world/src/instance.rs` 474
   → `WorldError::InvalidPosition`). The first multi-pen layout (pens at
   cx = 2/22/42/62) died at `edit_terrain: InvalidPosition` for every
   pen past cx ≥ 32 BEFORE reaching the summon mask
   (`edge_breed2_smol1.log` — 3 scenarios). The re-layout packs the pens
   at 12-block spacing inside the bounds (cx = −26..10). The 12 spacing
   keeps the worst between-pair parent distance at 10.6 > 8.0 (the
   partner-discovery range — `BreedGoal.PARTNER_TARGETING` 14) while
   staying inside the finite template. STOCK (real vanilla) has no such
   bound — the re-layout is for the SmolMC-side mask uniformity, not a
   vanilla constraint.
2. **Mule sterility is the BASE `canMate` false** — `Mule` has NO
   `canMate` override (full-file read); it inherits
   `AbstractHorse.canMate` 850-853 `return false`. The sterility is NOT
   the `Animal.canMate` class-equality gate (211-213) — that gate would
   actually ALLOW mule×mule (same class)! The base override is the lock.
   `Mule.getBreedOffspring` 55-58 (returning a MULE) is dead code behind
   it. A mutant restoring `Animal.canMate` semantics for mules would
   make mule×mule breed — the sterility scenario is the detector.
3. **The NBT `InLove` rig BYPASSES `canFallInLove`** —
   `Animal.readAdditionalSaveData` 112 reads the field verbatim; the
   `canFallInLove` override (ZombieHorse 122-125) gates only the ITEM
   paths (`Animal.mobInteract` 153 + the handleEating love branches).
   The undead scenario therefore exercises the SECOND lock (the base
   `canMate` false) — the only lock that holds against an NBT-loaded
   love state. The item-path lock is documented, not executed (the
   golden-apple-on-zombie-horse leg routes to `doPlayerRide` — the
   mount path — and the zombie food tag belongs to the `edge_tame2`
   feeding coverage).
4. **`setBred(true)` has NO caller** — grep of `unz/`: FLAG_BRED (0x08)
   is settable only via the NBT `Bred` key (AbstractHorse 844). The
   parent-follow chain (foal follows a `isBred` parent — `followMommy`
   592-600 + `PARENT_HORSE_SELECTOR` 108-120) is unreachable through
   breeding itself. The foal assertions check the BRED bit CLEARS
   (breeding-never-sets-BRED), not a follow behavior.
5. **The foal's packed typeVariant can be OMITTED** — `setVariantAndMarkings`
   to 0 (variant 0 + markings 0) equals the synched default →
   `SynchedEntityData.set` dirties only on change → index 19 ABSENT
   (the `edge_spawn_nbt` `Variant:0` pattern). With distinct-variant
   parents (257/516) the omission needs BOTH random branches landing on
   0 (P = 1/1575); the scenario accepts the ranged value AND the
   documented omission (both source-justified outcomes).
6. **Position attribution must be pen-based, not parent-based** — the
   stroll goal moves the breeders inside their pen during the window
   (and the breed goal's `moveTo` closes distance), so "foal within 2.0
   of a PARENT" read later is drift-prone; the foal inherits the
   BREEDER's position (`snapTo` — Animal.java:220) and the pen walls
   contain everything → the assertions check y == 64.0 + the pen
   footprint `[cx+0.5, cx+2.5]²` (the breeder's wall-clear box is
   `[cx+0.698, cx+2.302]²` — horse bbox half-width 0.698,
   EntityTypes.java:238). Multi-foal scenarios attribute by pen
   footprint, NOT by AddEntity arrival order (RNG — which pair breeds
   first).
7. **`/damage` cancels love — the health-clause scenario orders around
   it** — `Animal.actuallyHurt` 91-95 (`resetLove`). The health-clause
   isolation damages BEFORE the love feed so the blocked window has the
   love clause SATISFIED (the 18 observed) and the health clause as the
   SOLE blocker. The generic damage source is also NOT a panic cause
   (`minecraft:generic` absent from `panic_causes`) →
   `BreedGoal.canContinueToUse`'s `!isPanicking()` is undisturbed.
8. **Baby love is self-erasing** — `Animal.aiStep` 74-76 forces
   `inLove = 0` while `getAge() != 0`: a baby can NEVER hold love past
   its first tick, so the `!isBaby` canParent clause is never the SOLE
   failing condition — it is defensive (see "Not covered").
9. **The fire-resistance fixture must precede the first tick** — the
   inline-summon + immediate-effect pattern (frozen server → both chat
   commands execute before any game tick; `edge_tame2` trap 17): the
   `@e[type=minecraft:zombie_horse]` selector (no limit) matches BOTH
   zombie horses → `commands.effect.give.success.multiple`
   (`EffectCommands.java:35`). Zombie horses survive at 25.0 exactly
   (ignition before the effect would still deal no damage —
   `hurtServer` nullifies every on_fire tick).
10. **`canParent` gates GOAL START, not continuation — the stock1-run
    finding that redesigned the vehicle-clause scenario.** The first
    S7 rig gave the W pair the NBT love at summon: both BreedGoals
    started immediately (canUse → getFreePartner → canMate — all
    satisfied), and the mount ~10 ticks later did NOT stop them:
    `BreedGoal.canContinueToUse` 44-47 checks ONLY
    `partner.isAlive() && partner.isInLove() && loveTime < 60 &&
    !partner.isPanicking()` — it never re-validates `canMate`/`canParent`
    — and the pair bred anyway (the stock1 dump shows the W-pen foal +
    breeding orb landing AFTER the observed SetPassengers mount; the run
    then failed the "exactly one foal" assertion with 2 — the mid-goal
    W foal + the control foal). The `!isVehicle`/`!isPassenger` clauses
    are enforced at `canUse`→`getFreePartner` (the partner filter) — a
    state change mid-goal does not retroactively block an already-running
    goal. The shipped scenario therefore mounts BEFORE either side can
    love (feed W1 → clear → mount → feed W2): W1's goal can never start
    (canMate fails at every start evaluation while W1 is mounted AND —
    before the mount — W2's love clause is unmet), which is the
    deterministic enforcement point. The continuation asymmetry itself
    is source-derived (44-47) + empirically observed (stock1) but NOT
    asserted: a deterministic witness would need a guaranteed
    goal-start-before-mount ordering that the parity/sweep latencies do
    not give (recorded per AUTHORING "don't guess", not weakened).
    Stock1 calibration retained: control breeding ≈ m0+41..60; the
    scan slack (await + 80) covers a clause-free build's foal
    (≈ m0+55..100) inside the same window.
11. **Passive regen makes mid-scenario health floats NON-guaranteed
    (gate-1 fix R-1)** — `AbstractHorse.aiStep` 570-572:
    `if (this.random.nextInt(900) == 0 && this.deathTime == 0)
    this.heal(1.0F);` runs EVERY server tick, and `heal` is
    wire-visible while below max (the `setHealth` clamp only bites at
    max). An horse at 49.0/53.0 inside any multi-tick window can drift
    UP: P(≥1 fire) ≈ 0.3% over a short read window, ≈ 14.4% over the
    140-tick blocked window (1−(899/900)^140). The original S2 asserted
    exact 45.0/49.0 post-hit/post-feed/post-window — the post-window
    leg was a ~15%-per-run FALSE-RED risk on a CORRECT build (the old
    "no heal source ran" message was wrong: vanilla passive regen IS a
    heal source). Fix: the mid-scenario health assertions BOUND
    ([45.0, 53.0) / [49.0, 53.0) / [49.0, 53.0) — lower edges are the
    damage/heal-magnitude proofs, the upper edge keeps "below max"
    live); the post-feed-#2 53.0 stays EXACT because the heal-gate
    clamp makes it RNG-proof (heal 4.0 from any h ∈ [49, 53) → clamp
    53.0). Reaching 53.0 inside the 140-tick window needs ≥4 heals
    (≈ 2e-5) — and the no-foal assertion would fail first if the
    precondition ever collapsed. Lesson: any exact-float health pin on
    a live entity in a multi-tick window must be checked against
    passive-regen-style per-tick rolls in `aiStep`.

## Open questions

- OQ-1: none blocking. The RNG surfaces (which parent breeds first;
  the foal's inherited variant/markings values; the passive-regen roll
  of trap 11) are asserted only via totals, pen footprints, packing
  ranges and BOUNDS — never exact RNG outcomes.

## Not covered (with reasons)

- **The `!isBaby` canParent clause (AbstractHorse 856)** — defensive
  only: `Animal.aiStep` 74-76 erases love while `getAge() != 0`, so a
  baby can never satisfy `isInLove()` past its first tick — the clause
  is never the sole blocker (trap 8). A "baby + NBT love" compound test
  would exist but could not attribute the silence to `!isBaby`;
  recorded, not asserted.
- **The zombie-horse ITEM-path love lock** (`canFallInLove` 122-125 +
  `isFood` 186-189 = red-mushroom-only tag) — the NBT rig deliberately
  bypasses it (trap 3); the item-path refusal leg (golden apple on a
  zombie horse) routes to `doPlayerRide` (the mount path —
  `AbstractHorse.mobInteract` 696) and the zombie-horse food tag is
  `edge_tame2` feeding territory. Documented, not asserted.
- **`FLAG_BRED` / parent-following** — NBT-only reachable (trap 4);
  the follow behavior is position-based (out of the slice's
  response/event-based scope). The BRED-bit-clear assertion carries the
  breeding-never-sets-BRED fact.
- **The exact foal variant/markings VALUES** — RNG (the `nextInt(9)`/
  `nextInt(5)` random branches, Horse.java 207-227); only the packing
  ranges are per-seed invariants (AUTHORING randomness rule — a
  distribution test would need a justified design and many samples).
- **The `loveTime < 60` goal-stop/restart cycle + the partner-panic
  gate (`BreedGoal.canContinueToUse` 46)** — the panic leg needs a
  panic-causing damage source mid-goal (the `/damage` generic source is
  not one — trap 7); a player-attack source would entangle the
  combat slice. Not asserted.
- **The 600-tick love expiry mid-window** — the rig's love never
  expires inside the bounded windows (all windows ≤ ~300 + slack);
  expiry itself is the `edge_breed` cow coverage (love_mode_lasts_600).
- **Mule/horse-variant data on donkey/mule foals** — index 19 is the
  CHEST flag for the chested subclasses (default false → omitted);
  the AddEntity type id carries the species proof. Chest equipping
  belongs to the container slice.
- **The `!isPassenger` leg of `canParent` (clause 2 — horse-as-passenger;
  gate-1 fix R-4)** — the vehicle-clause scenario exercises the
  `!isVehicle()` leg (clause 1) only: a player riding a HORSE makes the
  horse the vehicle, not a passenger. The passenger leg would need a
  horse mounted as a passenger (exotic for horses — no vanilla rig puts
  a horse on a player's head); deferred, not asserted. The earlier
  "clauses 1-2" framing overclaimed; corrected here and in the S7
  docblock.
- **The `canContinueToUse` continuation asymmetry (trap 10)** — a
  BreedGoal already running when the mount lands is NOT retroactively
  blocked (`canContinueToUse` 44-47 never re-validates `canMate`;
  stock1-observed: the mid-goal mounted pair bred anyway). The shipped
  vehicle-clause witness therefore enforces the GOAL-START gate
  (mount before either side can love — deterministic); a deterministic
  witness for the continuation leg would need a guaranteed
  goal-start-before-mount ordering that the parity/sweep latencies do
  not give. Source-derived + empirically observed, recorded, not
  asserted.
- **Natural jockey spawns, skeleton-horse trap goal** — out of the
  breeding slice (spawn/AI territory).

## Negative / mutation validation evidence

Design (established tame2 precedent): SmolMC-side tests are setup-masked
red (ENT-edge_breed2-01) and the stock code cannot be edited, so each
mutant is a WRONG EXPECTATION VALUE — a plausible-wrong belief about the
vanilla outcome — applied to the slice's expectation in a THROWAWAY copy
(`isolated_copy.sh` from the same base), then the EXACT stock witness is
run (`--ignored --test-threads=1`). A kill requires a mutant-specific
assertion failure carrying the real observed value — never a compile
error, setup panic or timeout. Every mutant restores from the authoring
bytes afterwards + `cmp` verify.

Two rounds ran (2026-12-12):

- **Round 1 INVALID (archived: `edge_breed2_mut_r1_filterbug/`)** — the
  driver's witness filter omitted the module segment
  (`vanilla_likeness::entities::stock_...` instead of
  `vanilla_likeness::entities::<module>::stock_...`); libtest's substring
  match found ZERO tests and exited 0 vacuously → 16 false "SURVIVED".
  All restores were CMP-OK; the mut copy was re-synced (CMP ×5). Fixed
  (full-path filters + a NO-TEST-MATCH guard in the driver) before round
  2; the dry-run anchor check was also hardened to never write the file.
- **Round 2: 16/16 KILLED** (10 by the driver's auto-verdict + 6
  manual-verified — the driver's `assertion .* failed` grep only matches
  assert_eq!'s form, and one expect-pattern used BRE `\+` which never
  matches a literal `+`; both defects were in the DRIVER's verdict
  strings, not the tests — each of the 6 was verified panicked AT THE
  FLIPPED ASSERTION with the real observed value; full record appended
  to `edge_breed2_mutations.log`). 16/16 RESTORED-CMP-OK; final
  independent `cmp` of the mut copy vs the authoring bytes: clean ×5.

| # | Scenario / family | Flip (wrong belief) | Kill evidence (observed) |
| --- | --- | --- | --- |
| M1 | S1 breeding-broadcast count | 18-count 1 → 2 | killed on the 18-count assert |
| M2 | S1 orb count | 1 → 2 | killed on the ExperienceOrb assert |
| M3 | S1 re-feed consumption | consumed 0 → 1 | killed on the re-feed assert |
| M4 | foal baby flag (shared helper) | `Some(true)` → `Some(false)` | killed on the baby assert |
| M5 | foal health range (shared helper) | [27.75,30] → exactly 30.0±1e-4 | support.rs:248 — "got 29.932129" (a real in-range value, not the ceiling) |
| M6 | S2 health-clause block | no-foal → foal required | breeding.rs:431 — window dump shows NO foal AddEntity |
| M7 | S2 heal-gate value | 49.0 → 50.0 | breeding.rs:417 — "got 49" (the GOLDEN_CARROT 4.0 heal) |
| M8 | S2 feed-#2 love close | no-18 → 18 required | breeding.rs:467 — "[]": codes2 EMPTY (`!isInLove()` closed) |
| M9 | S3 both-sides clause | no-foal → foal required | breeding.rs:605 — window dump shows NO foal |
| M10 | S4 mule count | 2 → 1 | killed on the cross-pair assert |
| M11 | S4 donkey count | 1 → 0 | killed on the donkey×donkey assert |
| M12 | S5 sterility | mule foals 0 → 1 | killed on the NO-mule-foal assert |
| M13 | S6 tame clause | control foals 1 → 2 | gates.rs:111 — "left: 1, right: 2" |
| M14 | S7 vehicle clause | window foals 1 → 2 | killed on the ridden-W1 assert |
| M15 | S8 undead impossibility | zombie foals 0 → 1 | killed on the NO-zombie-foal assert |
| M16 | S1 variant inheritance | range assert → raw == 0 | killed on the packed-variant assert |

Assertion-family coverage: breeding broadcast (M1), orb (M2), item
consumption (M3), age/baby (M4), offspring health (M5), health clause
(M6), heal constant (M7), love-close (M8), both-sides clause (M9),
cross-species offspring type (M10, M11), sterility matrix (M12), tame
clause (M13), vehicle clause (M14), undead lock (M15), variant packing
(M16). The shared-helper mutants (M4/M5) run through the S1 witness and
therefore also guard every other scenario that uses the same helpers.

**Fix-round re-check (gate-1 R-1, `edge_breed2_fix_mutations.log` +
`edge_breed2_fix_mutM7p.log` + `edge_breed2_fix_anchorcheck.log`):**
the R-1 fix replaced the h2 exact-49.0 assertion with the bound
`(49.0..53.0).contains(&h2)` — M7's flipped expectation ("the heal gate
lifts to 50.0") would still SATISFY the new bound, so the r2 M7 kill is
INVALID as expressed (its anchor no longer exists: a DRY re-check of all
16 r2 anchors against the fixed bytes found 15/16 unique, M7 the sole
casualty). Successor **M7'** flips the bound's LOWER edge instead
(`(50.0..53.0)` — the wrong belief "A is at least 50.0 after the heal
gate", the original heal-constant belief expressed as a bound edge):
**KILLED** — panicked at the flipped h2 assert with the real observed
value ("got 49"; the stock heal gate lifts 45.0 + 4.0 = 49.0, and P(a
regen lift before the read) ≈ 0.4% makes the kill deterministic),
RESTORED-CMP-OK. No mutant ever targeted h3's exact assertion (the
health-clause STATE after the window is carried by M6's no-foal flip,
untouched by the fix); the h3 bound is doubly guarded by its neighbours
(a broken heal gate fails h2/M7p first; A reaching max in-window fails
the no-foal/M6 assertion first). Two driver-hygiene bugs found and
fixed during the fix round (both in the fix-round runner only, the r2
`edge_breed2_mutate.sh` left untouched as the round record): a doubled
`entities/` path segment (the first M7p attempt never ran — no verdict
taken) and a `basename()`-based NO-TEST-MATCH guard (basename returns
the full string for a slash-free witness path → false alarm; replaced
with `${WIT##*::}` and verified against the M7p log).

## Stock witness results

Final stock round (2026-12-12, `edge_breed2_stock2.log`; earlier rounds
`edge_breed2_stock1.log` / `edge_breed2_stock_s7fix1.log` preserved):

- **Stock witnesses: 8/8 PASS** against vanilla 26.3 (EXIT=0,
  **210.94 s**, `--ignored --test-threads=2`) — the delivery bar for the
  slice. All eight witnesses green on the final bytes; the redesigned
  vehicle-clause witness (`stock_canparent_vehicle_clause_mount_blocks`)
  passed its individual single-thread re-run first
  (`edge_breed2_stock_s7fix1.log`, 87.73 s, EXIT=0) per the REFERENCE.md
  one-thread discipline for the long exact-tick witness, then the full
  8-witness round.
- **stock1 (7/8) → the S7 redesign**: the first full stock round failed
  only `stock_canparent_vehicle_clause_mount_blocks` ("exactly one foal
  in the blocked window ... got 2"). The failure dump showed a W-pen foal
  + breeding orb landing AFTER the observed mount — i.e. the mounted
  pair DID breed. Source trace (not a weakened assertion): the
  `!isVehicle()`/`!isPassenger()` clauses of `canParent` are enforced
  at GOAL START (`BreedGoal.canUse` 34-42 → `getFreePartner` 66-82
  filters through `canMate`), while `canContinueToUse` 44-47 re-checks
  ONLY `partner.isAlive() && partner.isInLove() && loveTime < 60 &&
  !partner.isPanicking()` — an already-running goal is NOT retroactively
  blocked by a later mount. The stock1 rig gave both W parents NBT love
  at summon, so both BreedGoals had already started when the mount
  landed. The shipped scenario mounts BEFORE either side can love
  (feed W1 → clear hand → mount W1 → feed W2), making the goal-start
  gate the deterministic enforcement point; the continuation asymmetry
  is recorded as trap 10 (source-derived + stock1-observed, NOT asserted
  — a deterministic witness would need a goal-start-before-mount
  ordering the parity/sweep latencies do not give).
- **SmolMC shard** (`edge_breed2_smol2.log`, EXIT=101): 8 failed /
  8 ignored / 0 passed (4.21 s) — ALL 8 are the uniform setup mask
  ENT-edge_breed2-01 (`commands.summon.failed` at the harness summon
  helper, the 6-kind `MobKind` roster excludes horses/donkeys/mules/
  zombie horses/skeleton horses; 6× horse, 1× mule, 1× zombie_horse
  first summon). Zero `edit_terrain` failures after the finite-template
  re-layout (trap 1). The stock witnesses carry the full contract; the
  SmolMC reds are the expected designed-red class, not defects of the
  test logic.

## STATUS

Slice `edge_breed2`: **8 scenarios, dual pattern** (one `#[tokio::test]`
SmolMC test + one ignored stock witness each, same body — 16 tests
registered, verified via the test binary `--list`). **gate-1 validated —
ACCEPT_WITH_RESIDUALS (automated review, 2026-12-12; fresh non-author
validator, independent source reconstruction) → fix round (R-1/R-2/R-3/R-4)
→ targeted re-audit INTEGRATE-READY. Integrated in `a8378c6`; all 8
scenarios promoted to Approved contract (S2's promotion gate discharged by
the R-1 fix + re-audit). Four-gate record: gate-1 source ACCEPT (two
rounds); gate-2 integrated-tree slice 0/8/8 rc=101 == fix_smol shard
exactly + entities 144/565/428 == loot2-era + breed2 exactly (0 regressions);
gate-3 stock 8/8 (210.94s) + fix-round S2 witness re-run 35.82s; gate-4
mutations 16/16 KILLED + RESTORED-CMP-OK (round 1 INVALID — filter bug,
archived; round 2 full-path filters + NO-TEST-MATCH guard) + M7' successor
kill (got 49). INFO residuals (no action): I-1 archived false-alarm line
(disclosed artifact), I-2 h1 bound looser than necessary (by design,
contract-preserving). Trap 11: passive-regen-style per-tick aiStep rolls
make exact-float health pins in multi-tick windows non-guaranteed. Tests +
area doc + the additive `mod` registration block were delivered to STAGING
ONLY by the parent's coordination — no production edits, no existing-test-
contract edits, no shared-harness edits.**

Final round (2026-12-12; every run on fresh log names, no log ever
overwritten):

- **Stock witnesses: 8/8 PASS** against vanilla 26.3 (EXIT=0,
  **210.94 s**, `--ignored --test-threads=2` — `edge_breed2_stock2.log`).
  The redesigned vehicle-clause witness passed its individual
  single-thread re-run first (`edge_breed2_stock_s7fix1.log`, 87.73 s)
  per the REFERENCE.md one-thread discipline. stock1 (7/8,
  `edge_breed2_stock1.log`) recorded the mid-goal-mount finding that
  drove the S7 redesign (trap 10) — the failure was fixed FROM SOURCE
  (the goal-start enforcement point), never by weakening an assertion.
- **SmolMC shard: 8 failed / 8 ignored / 0 passed** (4.21 s, EXIT=101 —
  `edge_breed2_smol2.log`; provenance: smol2 predates the S7 redesign —
  gate-1 fix R-2 disclosure, see the Defects section; the mask class is
  rig-independent/structural and the fresh final-bytes shard is
  `edge_breed2_fix_smol.log`): ALL 8 are the uniform ENT-edge_breed2-01
  setup mask (the 6-kind `MobKind` roster excludes every equine;
  `commands.summon.failed` at the cmd helper — 6× horse, 1× mule, 1×
  zombie_horse). Zero `edit_terrain` failures after the finite-template
  re-layout (trap 1). MISSING FUNCTIONALITY is a valid red result — the
  stock witnesses carry the full contract; nothing was skipped or
  weakened.
- **Mutations: 16/16 KILLED** (throwaway copy; 10 driver-auto + 6
  manual-verified driver-verdict-string fixes; 16/16 RESTORED-CMP-OK +
  final independent CMP ×5 — see the mutation-evidence section). Round
  1 was INVALID (a driver filter bug — vacuous 0-test exits) and is
  archived, not counted.
- **Build/lint: EXIT=0, ZERO warnings** (`edge_breed2_build2.log`;
  16 tests registered), `rustfmt --edition 2024 --check` clean on all
  four slice files. Sanitization verified: no personal paths, local
  revs or session ids in the slice files or the doc.

Fix round (gate-1 residuals, 2026-12-12; fresh log names, nothing
overwritten — `edge_breed2_fix_stock_s2.log` /
`edge_breed2_fix_smol.log` / `edge_breed2_fix_mutations.log`):

- **R-1 (the substantive fix)**: the S2 health floats h1/h2/h3 are now
  BOUNDED ([45.0, 53.0) / [49.0, 53.0) / [49.0, 53.0)) instead of pinned
  exact — `AbstractHorse.aiStep` 570-572's passive-regen roll
  (`nextInt(900) == 0` → `heal(1.0)`, every server tick) makes the old
  exact-49.0 post-window assertion a ~14.4%-per-run false-red risk on a
  CORRECT build (trap 11; the old "no heal source ran" rationale was
  wrong — passive regen IS a heal source). The bounds keep the contract:
  the lower edges are the damage/heal-magnitude proofs, the upper edge
  keeps "below max" live; h4's exact 53.0 stays exact (heal-gate clamp
  makes it RNG-proof). Disclosed in the S2 docblock (CAVEAT/EXPECT/WHY/
  LIMITS) + trap 11 + the coverage row. CONDITION CHANGED BY DESIGN
  (validator-sanctioned): the invariant replaces the exact match.
- **Fix-round runs**: stock S2 witness re-run **PASS**
  (`edge_breed2_fix_stock_s2.log`, EXIT=0, 35.82 s, `--ignored
  --test-threads=1`, 0 warnings); fresh final-bytes SmolMC shard
  **8 failed / 8 ignored / 0 passed** (`edge_breed2_fix_smol.log`,
  EXIT=101, 4.19 s — the SAME uniform ENT-edge_breed2-01 mask surface as
  smol2: 8× `commands.summon.failed` (6× horse, 1× mule, 1×
  zombie_horse), 0 `edit_terrain` — R-2's rig-independence claim
  confirmed on the redesigned bytes). rustfmt `--edition 2024 --check`
  clean on all touched files.
- **R-2 (provenance)**: smol2 disclosed as PRE-S7-redesign (Defects +
  STATUS sections); the mask class is structural/rig-independent; the
  fix-round shard is the fresh final-bytes evidence cited alongside.
- **R-3**: `DamageCommand.java:29` → `:28` (the generic source is line
  28; :29 is the damageType overload — re-verified against unz/) at ALL
  FOUR sites (breeding.rs docblock, support.rs header, doc panic bullet,
  doc S2 coverage row — the validator's list had three; the fourth was
  found by grep and fixed too).
- **R-4**: the "clauses 1-2" framing corrected to clause 1
  (`!isVehicle()`) only at both sites (gates.rs S7 docblock + doc
  coverage row), PLUS a one-line deferral added to Not-covered for the
  unexercised `!isPassenger()` leg (both the tightening AND the
  deferral — disclosed per the validator's choice).
- **Mutation re-check**: M7 invalidated as expressed (its flipped belief
  satisfies the new bound) → re-derived as M7' (bound lower-edge flip)
  → KILLED with the real observed value; 15/16 r2 anchors verified
  unique against the fixed bytes (see the mutation-evidence section).

Memory protocol: the build lock was held for the heavy phases; the
strict swap gate was NOT met (> 2000 MB), so the documented fallback
applied (mem < 61500 + swap static/decreasing verified over 30 s:
5737.44 → 5737.44 → 5721.44). Stock runs: max two threads, one for the
long exact-tick witness; SmolMC shard `--test-threads=4`.

Review labels: all verification here is AUTOMATED REVIEW (stock 26.3
differential + mutation testing) — never "independent human review".