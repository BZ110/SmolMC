# Entities edge slice `edge_tame2` — horse/llama mount-driven taming + llama feeding

Slice: **edge_tame2** (entities E-family; coordinator task 2026-12-11:
HORSE/LLAMA TAMING + LLAMA FEEDING). Mode: EXPAND/AUDIT (tests only; no
production, no shared-harness, no existing-test edits). Copy:
`${VL_WORK_DIR:-/tmp/vl-work}/ent-tame2` (created from the main checkout via
`scripts/vanilla_likeness/isolated_copy.sh ent-tame2`; per the slice brief
no git was run against the main checkout, so the snapshot identity is the
copy + its logs). All tests are **gate-1 validated — ACCEPT (automated
review, 2026-12-11)**; integrated in `8477841` with the four-gate record
in the STATUS section below.

Files (all new; registered by appending to the COPY's `entities/mod.rs`):

- `crates/sessions/src/vanilla_likeness/entities/edge_tame2_support.rs`
  (helpers: feed/mount/passengers drivers, eat/angry sound shapes, wire
  indices, no tests)
- `crates/sessions/src/vanilla_likeness/entities/edge_tame2_horse.rs`
  (8 dual scenarios — r5 R-1 count fix: the old "3" header was stale
  since r2: temper-saturation guaranteed tame, temper-0 first-roll
  failure + multi-mount ramp, horse_food item matrix, heal matrix,
  makeMad standing guard, zombie-horse tame + red mushroom, tamed-food
  LOVE positive + full rejection (r5 B-3), zombie-horse Mob-jockey gate
  two-phase (r5 B-5))
- `crates/sessions/src/vanilla_likeness/entities/edge_tame2_llama.rs`
  (7 dual scenarios — r5 R-1 count fix: the old "4" header was stale
  since r2: llama tame + wheat/hay feeding contract, strength clamp
  matrix, baby ageUp boundary, trader-llama inheritance, tamed-baby
  love-clause isolation, trader-llama DespawnDelay NBT, breeding
  offspring invariants incl. the r5 B-2 re-feed rejection + B-7
  offspring MAX_HEALTH range legs)

`mod.rs` lines appended (exact):

```rust
mod edge_tame2_support;
mod edge_tame2_horse;
mod edge_tame2_llama;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 15 scenarios →
15 SmolMC tests + 15 stock witnesses = 30 registered tests (r5 R-1: the
old "7 scenarios / 14 registered" header was stale since r2).

## Scope and dedup (verified by reading the covering files)

The slice covers the equine/llama **mount-driven taming family**
(`RunAroundLikeCrazyGoal` + `AbstractHorse.tameWithName`) and the
`Llama.handleEating` feeding contract. Already covered and NOT repeated:

- Wolf/cat/ocelot/parrot FEED taming (EntityEvent 6/7 + 40/41,
  TamableAnimal flag 0x04): `entities/edge_breed_tame.rs` — a different
  mechanism class (feed-chance, not mount-roll) and a different flag byte
  (TamableAnimal index 18 bit 0x04 vs AbstractHorse index 18 bit 0x02).
- EntityEvent 6/7 catalog rows: `entities/edge_evt_rows.rs` is a source
  INVENTORY (its `coverage` cells explicitly defer horse execution to
  "sibling edge_breed (not primary here)" — but edge_breed never executes
  a horse); this slice is the first to EXECUTE `AbstractHorse.java:753`
  (`broadcastEntityEvent(this, 7)`) and `RunAroundLikeCrazyGoal.java:76`
  (`(byte) 6`).
- Llama NBT variant sync (index 21 clamp): `edge_spawn_nbt::
  int_variant_tags` — this slice re-uses the index layout as a
  cross-check and adds the STRENGTH index 20 (never asserted anywhere).
- Initial-horse/llama health randomization range [15,30]:
  `attributes_matrix` — re-used here only as a precondition baseline for
  the heal-clamp contract.
- Boat/minecart mount/dismount/remount SetPassengers sequences:
  `edge_ride_boats.rs` / `edge_ride_minecarts.rs` — the equine
  boarding-cooldown (60 ticks, `Entity.removePassenger` 2769; PLAYER
  passengers exempt — Player.java:845-849, trap 4) and crazy-goal
  ejection legs are new.
- hay_block as a fall-damage fixture: `survival/fall.rs` — not feeding.

## The mechanism (source inventory, all verified in `unz/`)

- `world/entity/ai/goal/RunAroundLikeCrazyGoal.java`: `canUse` 25-40
  (`!isMobControlled() && !isTamed() && isVehicle()` +
  `DefaultRandomPos.getPos(horse, 5, 4)`); `tick` 53-79: per goal tick
  `nextInt(adjustedTickDelay(50)) == 0` (54); Player passenger →
  `maxTemper > 0 && nextInt(maxTemper) < temper` → `tameWithName` (66-68,
  RETURN — no eject) else `modifyTemper(5)` (71); then
  `ejectPassengers()` + `makeMad()` + `broadcastEntityEvent(6)` (74-76).
- Roll cadence: `Goal.adjustedTickDelay` 48-50 → `reducedTickDelay(50)` =
  25 (the goal keeps `requiresUpdateEveryTick` false, Goal.java 26-28);
  `Mob.serverAiStep` 784-806 full-selects every 2 id-ticks;
  `GoalSelector.tick` 90-130 stops/selects/starts then
  `tickRunningGoals(true)` 133-148 → one roll check per TWO server ticks
  → P(no roll in 1800 ticks) = (24/25)^900 < 1.2e-10.
- `AbstractHorse.java`: temper PLAIN field (140, no `defineId` → NO wire
  surface); `getMaxTemper` 414-416 = 100; `modifyTemper` 279-283 clamps
  [0, max]; `handleEating` 446-518 item table + gates (heal only when
  hurt 500-503; ageUp only baby+unlocked 505-511; temper only when
  `temper > 0 && (itemUsed || !isTamed()) && getTemper() < getMaxTemper()`
  506-509 — wild animals gain temper from ANY food-tag item); `fedFood`
  436-444 consumes on `ateFood`; `tameWithName` 746-755 (owner plain
  field 211-213 — also NOT synched; tamed flag bit 0x02 215-217;
  TAME_ANIMAL criterion 750 — `SimpleCriterionTrigger`, no packet for a
  player without a matching advancement; EntityEvent 7 753); `makeMad`
  738-744 (standing flag 0x20 ~20 ticks + angry sound volume 0.8
  (419-421) / adult voice pitch (0.8,1.2) / NEUTRAL); eating sound
  291-300 (volume 1.0, pitch (0.8,1.2)); `isFood` 536-538 =
  `#minecraft:horse_food`; `isMobControlled` 859-861 = false;
  `generateMaxHealth` 980-982 = 15+nextInt(8)+nextInt(9);
  `randomizeAttributes` 1074 empty (Horse 53-64 / AbstractChestedHorse
  48-53 override); `finalizeSpawn` 1077-1084;
  `getDismountLocationForPassenger` 1060-1071.
- `Horse.mobInteract` 164-185: food → `fedFood`; NON-food + WILD →
  `makeMad()` (no mount, no consume); empty hand → mount.
  `AbstractChestedHorse.mobInteract` 161-185: same shape + tamed chest
  equip; food intercepted BEFORE `Animal.mobInteract`'s breeding-love
  branch.
- Wire indices (declaration order): Entity 0-7, LivingEntity 8-14
  (health 9), Mob 15, AgeableMob 16-17 (baby 16),
  `AbstractHorse.DATA_ID_FLAGS` 18 (122; FLAG_TAME 2 / FLAG_STANDING 32,
  123-127), `AbstractChestedHorse.DATA_ID_CHEST` 19 (37),
  `Llama.DATA_STRENGTH_ID` 20 / `DATA_VARIANT_ID` 21 (74-75) — matching
  `edge_spawn_nbt`'s established llama layout.
- Mount plumbing: `Entity.startRiding` 2661-2696 gates on `canRide`
  2699-2701 (`!isShiftKeyDown() && boardingCooldown <= 0`);
  `removePassenger` sets `boardingCooldown = 60` (2769), decayed in
  `baseTick` 565-567; `ejectPassengers` 2703-2708 = passenger
  `stopRiding()`; shift dismount: `Input` shift bit 0x20 (Input.java
  24,36) → `handlePlayerInput` 435-443 → `Player.rideTick` 436-443 →
  `LivingEntity.stopRiding` 3508-3517 → `dismountVehicle` 2473-2498;
  INTERACT resets shift (`handleInteract` 2133;
  `ServerboundInteractPacket` 11-13). SetPassengers wire:
  `ClientboundSetPassengersPacket` 33-38 (varint vehicle + varint array),
  id 0x6d (`generated/ids.rs:185`), sent by `ServerEntity.sendChanges`
  100-106 from the ChunkMap sweep 1353-1368 which runs BEFORE the entity
  tick phase (`ServerLevel.tick` 387 vs 412) — the mount packet therefore
  precedes any same-tick roll packet (scenarios use ONE window per mount
  to avoid racing it past a split mark).
- `Llama.java`: `isFood` 178-180 = `#minecraft:llama_food` (wheat,
  hay_block); `handleEating` 183-230: WHEAT ageUp 10 / temper 3 / heal
  2.0; HAY_BLOCK ageUp 90 / temper 6 / heal 10.0 + love branch
  `isTamed() && getAge() == 0 && canFallInLove()` → `setInLove`
  196-201; gates 203-220 (temper gate with `Llama.getMaxTemper()` = 30,
  306-308); eat sound `entity.llama.eat` 222-229; `setStrength` 90-92
  clamp [1,5]; `setRandomStrength` 94-98 (4% `nextFloat() < 0.04` → max 5
  else 3; `1 + nextInt(max)`); `finalizeSpawn` 238-252 (random strength +
  group/random variant); `readAdditionalSaveData` 110-115
  (`setStrength(getIntOr("Strength", 0))` → missing key clamps to 1);
  Variant enum 462-464 (CREAMY 0..GRAY 3, CLAMP); `canPerformRearing`
  false 256-258.
- `Animal.java`: `setInLove` 182-189 (`inLove = 600` + EntityEvent 18);
  `canFallInLove` 178-179 (`inLove <= 0`); `aiStep` 72-90 (decrement +
  `getAge() != 0 → inLove = 0` + HEART particles via the empty
  `level().addParticle` — NOT wire-visible); `actuallyHurt` 92-95
  (`resetLove()` — damage CANCELS love: order matters).
- `AgeableMob.java`: `ageUp` 116-139 (`age += seconds*20`, >0 clamps 0);
  `setAge` 145-153 (DATA_BABY_ID flips ONLY on boundary crossing);
  `getBabyStartAge` 260-262 (-24000); `isBaby` 265-267; `finalizeSpawn`
  48-61 (fresh group size 0 → no-NBT summons are ADULT).
- `/summon` path: `SummonCommand.createEntity` 50-83 — NBT argument
  present → `finalize = false` (46) → `EntityType.loadEntityRecursive`
  386-393 → `create(ValueInput…)` 298-306 (create + load, NO
  finalizeSpawn); no-NBT form → finalize=true (42-44) →
  `finalizeSpawn(..., COMMAND, null)` (70-73). Consequence: NBT summons
  keep the 53.0 attribute-base health (no randomization) and the NBT
  Strength/age verbatim (clamped); no-NBT summons randomize strength/
  variant/health.
- `/damage`: `DamageCommand` 27-48 — generic source, no attacker (no
  llama retaliation via `LlamaHurtByTargetGoal`), success key
  `commands.damage.success` (43).
- `TraderLlama.java`: extends Llama with no handleEating/temper/food
  override; `doPlayerRide` 80-84 (only WanderingTrader-leashed traders
  refuse mounting); `finalizeSpawn` 121-133; despawn delay 47999
  DEFAULT (29, 97-114) — the NBT-override leg IS covered
  (`trader_llama_despawn_delay_nbt`, r5 R-2 wording fix); only the
  default itself is not waited out.
- Data: `unz/data/minecraft/tags/item/horse_food.json` (wheat, sugar,
  hay_block, apple, carrot, golden_carrot, golden_apple,
  enchanted_golden_apple — NO red_mushroom), `horse_tempt_items.json`
  (golden carrot/apple/enchanted), `llama_food.json` (wheat, hay_block),
  `llama_tempt_items.json` (hay_block), `zombie_horse_food.json`
  (red_mushroom — the only home of the `handleEating` RED_MUSHROOM
  branch for the horse family; horses route it to `makeMad` instead).
- `LivingEntity.java`: constructor 284-299 (health = max at creation);
  `onAttributeUpdated` 1196-1203 (MAX_HEALTH drop clamps health down on
  the first attribute refresh); `heal` 1228-1234 + `setHealth` clamp
  1241-1243; `refreshDirtyAttributes` 1183-1194 called from `tick`
  (~3027).
- `EntityEvent.java`: TAMING_FAILED 6 (15), TAMING_SUCCEEDED 7 (16),
  IN_LOVE_HEARTS 18 (27). Sounds: `entity.horse.angry`
  (SoundEvents.java:845), `entity.horse.eat` (853), `entity.llama.eat`
  (937), `entity.llama.angry` (Llama.java:261-263) — all present in the
  datagen `generated/ids.rs` sound table.
- r2 additions (GATE-1 re-delivery, all verified in `unz/` this round):
  `BreedGoal.java` 35-42 (canUse: isInLove + free partner ≤ 8 blocks) /
  44-49 (canContinueToUse: loveTime < 60) / 56-66 (tick: moveTo +
  ++loveTime + `loveTime >= adjustedTickDelay(60) && distSqr < 9` →
  breed); `Animal.java` 182-189 (`setInLove`: inLove = 600 + broadcast
  18), 211-222 (`spawnChildFromBreeding`: getBreedOffspring +
  setBaby(true) + snapTo + finalize + addFreshEntity), 224-235+
  (`finalizeSpawnChildFromBreeding`: parents `setAge(6000)` +
  `resetLove` 233-236, **breeding broadcast 18 at 237**, ExperienceOrb
  238-240 when MOB_DROPS); `Llama.getBreedOffspring` 326-341 (strength
  `nextInt(max)+1` +3% → `setStrength` clamp 90-92; variant inheritance)
  + `AbstractHorse.setOffspringAttributes` 868-872 /
  `createOffspringAttribute` 880-899 (parents clamped into
  [MIN_HEALTH, MAX_HEALTH]); `TraderLlama.java` 30 (default 47999),
  59-62 (`DespawnDelay` NBT read), 88-105 (`aiStep` → `maybeDespawn`:
  canDespawn → decrement → `removeLeash` + `discard`), 108-109
  (`canDespawn`: `!isTamed() && !leashed-other && !one-player-passenger
  && !ageLocked && !persistenceRequired`); `ZombieHorse.java` 40 (extends
  AbstractHorse), 69-71 (`isMobControlled` = Mob passenger only),
  108-115 (ZOMBIE_HORSE_ANGRY/EAT — no baby variants), 136-148 (jockey
  ONLY for NATURAL), isFood override (ZOMBIE_HORSE_FOOD);
  `AbstractHorse.java` 160 (RunAroundLikeCrazyGoal priority 1 — inherited
  by ZombieHorse), 363-369 (base getEatingSound/getAngrySound = null —
  SkeletonHorse inherits them), 467-470 (RED_MUSHROOM branch: heal 3,
  ageUp 0, temper 3), 846 (Tame NBT read); `Player.java` 845-849
  (`removeVehicle` resets `boardingCooldown = 0` — B2);
  `ClientboundSoundPacket.java` 15/25-27 (×8 position quantization);
  `AgeableMob.java` 291-293 (`isAgeLocked` = AGE_LOCKED data flag, NOT
  the -24000 age) + ageUp clamp-to-0.
- r5 additions (B-2/B-3/B-5/B-7 + R-4/R-6, all verified in `unz/` this
  round): `Animal.java` 178-180 (`canFallInLove` = `inLove <= 0`),
  182-189 (`setInLove`: inLove = 600 at 183 + broadcast 18 at 188),
  215-224 (`spawnChildFromBreeding`: getBreedOffspring + setBaby(true)
  219 + snapTo 220 + finalize + addFreshEntityWithPassengers),
  226-242 (`finalizeSpawnChildFromBreeding`: award stats, setAge(6000)
  BOTH parents 233-234, resetLove 235-236, breeding broadcast 18 at
  237, ExperienceOrb 238-239 under MOB_DROPS); `AbstractHorse.java`
  479-482 / 487-490 (the GOLDEN_CARROT / GOLDEN_APPLE love branches:
  `isTamed() && getAge() == 0 && !isInLove()` → itemUsed + setInLove —
  note: NO owner check, and the `!isInLove()` form differs from the
  llama's `canFallInLove()` clause), 493-496 (heal gate), 498-504
  (ageUp gate), 506-509 (temper gate `(itemUsed || !isTamed())`),
  511-514 (eating + GameEvent), 846 (Tame NBT read → setTamed
  215-217), 855-857 (`canParent` = !isVehicle && !isPassenger &&
  isTamed && !isBaby && health >= max && isInLove), 859-861 (base
  `isMobControlled` = false — horses/llamas NEVER gate the crazy goal
  on passenger type), 868-872 + 874-878 + 880-903
  (`setOffspringAttributes` → `setOffspringAttribute` →
  `createOffspringAttribute`: clamp both parents into [MIN,MAX]
  884-885, margin 0.15×span 886, range \|a−b\|+2×margin 887, average
  888, babyQuality = (nextDouble×3)/3 − 0.5 ∈ [−0.5,0.5) 889, newValue
  890, reflection fold 893-900); MIN/MAX_HEALTH = 15.0/30.0
  (generateMaxHealth 980-982 static fields: 15+0+0 / 15+(8−1)+(9−1));
  `LivingEntity.java` 292 (constructor health = max), 1196-1203
  (onAttributeUpdated MAX_HEALTH clamp), 3027
  (refreshDirtyAttributes from tick), 989-999 (`canAttack` /
  `canBeSeenAsEnemy` = !isInvulnerable && !isSpectator && isAlive — the
  mob-targeting exemption is INVULNERABILITY, not game mode per se);
  `ZombieHorse.java` 53-55 (createAttributes: MAX_HEALTH 25.0),
  57-61 (interact → setPersistenceRequired), 63-66 (removeWhenFarAway =
  true — identical to the Mob base 745-747), 68-71 (isMobControlled =
  FIRST passenger instanceof Mob — the only override in the family),
  107-115 (ZOMBIE_HORSE_ANGRY/EAT sounds), 122-125 (canFallInLove =
  FALSE — zombie horses never breed), 127-133 (addBehaviourGoals:
  Float + TemptGoal on ZOMBIE_HORSE_FOOD), 135-149 (finalizeSpawn:
  jockey zombie ONLY for NATURAL reason + IRON_SPEAR 143), 151-173
  (mobInteract: `!isVehicle()` gate 155 + isFood→fedFood 159-161 +
  wild-non-food→makeMad 163-166), 175-178 (canUseSlot), 180-183
  (canBeLeashed = isTamed \|\| !isMobControlled — the second gate
  consumer), 186-189 (isFood = ZOMBIE_HORSE_FOOD), 210-213 (canAgeUp =
  FALSE); `Entity.java` 2736-2752 (`addPassenger`: a PLAYER joins at
  index 0 when the current first passenger is not a player — 2746),
  2757-2772 (`removePassenger`: boardingCooldown = 60 at 2769),
  4364-4375 (`setRemoved`: shouldDestroy → stopRiding → the dying
  passenger leaves its vehicle; the dying vehicle's own passengers are
  ejected), 2612-2618 (`rideTick` = zero velocity + FULL `tick()`);
  `ServerLevel.java` 859-877 (`tickNonPassenger`: vehicle full tick +
  per-passenger dispatch), 879-901 (`tickPassenger`: passengers tick
  iff Player OR in entityTickList — via rideTick → tick → aiStep),
  1073-1084 (`tryAddFreshEntityWithPassengers`); `ServerLevelAccessor`
  14-16 (`addFreshEntityWithPassengers` = getSelfAndPassengers()
  .forEach(addFreshEntity) — passengers ARE level entities: AddEntity +
  tick + selector-visible); `ServerEntity.java` 79 (lastPassengers
  starts EMPTY → the initial passenger sync always sends) + 102-107
  (`sendChanges` sends on ANY list change);
  `ClientboundSetPassengersPacket.java` 16-22 (ctor serializes
  `vehicle.getPassengers()` IN ORDER — the wire array order IS the
  server list order); `Mob.java` 506-536 (aiStep: burnUndead 508-510
  UNGATED by NoAI), 754-768 (`checkDespawn`: discards only a
  NON-persistent mob whose nearest player is beyond the category
  despawn distance AND removeWhenFarAway), 1418-1420 (isEffectiveAi =
  … && !isNoAi); `LivingEntity.java` 3261-3263 (the isEffectiveAi gate
  stops only serverAiStep/goals — NOT aiStep's burn leg); `TemptGoal`
  .java 34-51 (ctor: items predicate + stopDistance 2.5) + 56-64
  (canUse: nearest player within TEMPT_RANGE) + 67 (shouldFollow:
  main/offhand holds an attract item); `AgeableMob.java` 225-227
  (canAgeUp base = isBaby && !isAgeLocked); `AgeableMob.java` 80 +
  `EntityTypeTags.java` 55 + datagen `EntityTypeTagsProvider.java` 65
  (the CANNOT_BE_AGE_LOCKED tag = zombie_horse, skeleton_horse,
  villager — the golden-dandelion age-lock interaction is tag-gated);
  `Horse.java` 188-190 (canMate: canParent both sides) + 192-232
  (getBreedOffspring: mule cross with a Donkey 194-201 — offspring
  MULE, no variant/markings; variant nextInt(9): <4 self / <8 partner /
  else random; markings nextInt(5): <2 self / <4 partner / else random;
  setVariantAndMarkings 92-94 packs variant \| markings<<8 into
  typeVariant); `SkeletonHorse.java` 176-177 (mobInteract returns PASS
  while UNTAMED → no mount/feed path → the crazy goal is unreachable
  via interaction).
- **Fixture-geometry mechanics (r3 root-cause, trap 16)**:
  `WorldCoordinate.java` 22-40 (`parseDouble`: `!number.contains(".") &&
  !relative && center → value += 0.5` — centre-correction of `.`-less
  absolute x/z); `Vec3Argument.java` 31-33 (`vec3()` = centerCorrect true)
  + 47-49 (parse dispatch); `WorldCoordinates.java` (x/z get
  centerCorrect, y gets false); `SummonCommand.java` 43 (the `pos`
  argument) + 62-65 (`snapTo` places exactly); `Entity.java` 2450-2462
  (`isInWall`: eye box width×0.8 at eyeHeight, suffocating-block
  collision-shape intersection); `LivingEntity.java` 422-424 (inWall
  1.0/tick), 1293-1300 (damageCooldownTime > 10 rejection → the 10-tick
  hit period), 3354 + 3427-3463 (`pushEntities` cramming push),
  `Entity.java` 2013-2045 (`push(Entity)` ±0.05 velocity);
  `EntityTypes.java` 238 (horse sized 1.3964844×1.6, eyeHeight 1.52);
  `ClientboundDamageEventPacket.java` 17 (sourceType = synced
  damage_type registry index — the probe's identification channel);
  `ClientboundEntityPositionSyncPacket.java` (the movement evidence).
  Slice-local helpers: `summon_wait_frac` + `frac_coord` (edge_tame2_
  support — append `.0` to `.`-less literals so the entity lands exactly
  where requested) and `pen3` (3×3 interior stone room — the smallest
  pen that hosts player + horse-family with disjoint bboxes: the 2×2
  pen2 forces either wall overlap or the 0.002-margin corner fit).

## Coverage

| Mechanic | Vanilla source | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| Horse temper saturation + guaranteed first-roll tame | AbstractHorse.handleEating 446-518, 506 gate; RunAroundLikeCrazyGoal 66-68; tameWithName 746-755; makeMad 738-744 | `horse_guaranteed_tame_after_temper_saturation` (+stock twin) | 10 golden-apple feeds (+10 temper each, consume + eat sound + no 18), 11th refused at 100/100, mount sweep + EntityEvent 7 in one window, no EntityEvent 6, tamed bit 0x02, standing bit clear, stone refusal POSITIVELY sets 0x20 (B3), no ejection, AWAITED 300-tick post-tame quiet (B1: was a zero-tick window) + fresh tamed-bit re-read after it |
| Wild-horse non-food refusal | Horse.mobInteract 175-178; makeMad 738-744 | same test (stone leg) | not consumed, no mount, `entity.horse.angry` volume 0.8/pitch (0.8,1.2)/NEUTRAL, FLAG_STANDING 0x20 SET (positive leg, B3) |
| makeMad standing-guard window | AbstractHorse.makeMad 738-744 (!isStanding() guard), standIfPossible 731-735 → setStanding(20) 716-720, tick 615-617 clear | `horse_make_mad_standing_guard` (+stock twin) | refusal 1: one angry sound + 0x20 set; refusal 2 four ticks later (inside the ~20-tick window): ZERO angry sounds + 0x20 still set; refusal 3 after a 22-tick gap: angry sound again + 0x20 re-set; stone never consumed |
| Temper-0 first-roll determinism + ramp | RunAroundLikeCrazyGoal 66-71 (nextInt(100) < 0 unsatisfiable), modifyTemper 279-283; Player.removeVehicle 845-849 (B2) | `horse_temper_zero_first_roll_fails_and_ramp_tames` (+stock twin) | per-session mount evidence + exactly one of 6/7, ejection SetPassengers [], ZERO-tick remount after ejection (the session-2 mount assert IS the Player.java:845-849 cooldown-reset proof — B2), ≤25 sessions (guarantee at ≤21), AWAITED 200-tick post-tame quiet (B1) |
| horse_food tag dispatch (9 branches) | AbstractHorse.handleEating 446-518; horse_food.json; Horse.mobInteract 170-178 | `horse_food_tag_item_matrix_nine_branches` (+stock twin) | wheat/sugar/hay_block/apple/carrot/golden_carrot/golden_apple/enchanted_golden_apple each consumed + eat + ageUp boundary crossing (-100→adult); red_mushroom REFUSED (makeMad, no ageUp, no consume) — the tag-level dead branch for horses |
| Per-item heal constants (B4) | AbstractHorse.handleEating 452-497 (heal table) + 499-502 (heal gate); LivingEntity DATA_HEALTH_ID index 9; hurtServer 1293-1300 (damageCooldownTime); WorldCoordinate.java:22-40 (centre-correction); Entity.java:2450-2462 (isInWall eye box) | `horse_food_heal_matrix` (+stock twin) | one **pen3**-contained {}-NBT horse at **[4.0,64,4.0] via `summon_wait_frac`** (base 53.0, no randomization; frac summon defeats the vanilla +0.5 centre-correction of `.`-less x/z literals — trap 16); 8 damage-then-feed cycles with an awaited 14-tick settle before each /damage (the 20-tick damageCooldownTime branch returns `commands.damage.invulnerable` otherwise — the r2 first run hit it on the sugar row): wheat 53−20+2=35, sugar 35−10+1=26, hay 26−15+20=31, apple 31−10+3=24, carrot 24−10+3=17, golden_carrot 17−10+4=11, golden_apple 11−5+10=16, enchanted 16−5+10=21 — each index 9 exact (±1e-4), consumed, one eat sound, no 18 (wild). Fixture geometry: horse bbox [3.302,4.698]² + eye box [3.441,4.559]² wall-clear inside the 3×3 interior; player bbox disjoint (0.502 margin → no cramming push); worst strollable reach 1.562 vs the interact gate (3.0 attribute + 3.0 buffer — pen3 doc) |
| Zombie-horse taming + live red_mushroom (omission 5) | ZombieHorse 40/69-71/108-115/136-148 + createAttributes (MAX_HEALTH **25.0**, DefaultAttributes:100) + sunProtectionSlot BODY 191-193; AbstractHorse 160 (goal), 467-470 (RED_MUSHROOM branch), 536-537 vs isFood override; zombie_horse_food.json; burn_in_daylight.json + Mob.burnUndead 540-553 + hurtServer 1259 (fire resistance); Horse.mobInteract 171-173 (held food blocks mounting); LivingEntity.baseTick 422-424 (inWall); WorldCoordinate.java:22-40 (centre-correction) | `zombie_horse_tame_and_red_mushroom` (+stock twin) | {}-NBT zombie horse at [9.0,64,9.0] via INLINE frac summon (base **25.0**; bbox/eye-box wall-clear — trap 16) + IMMEDIATE fire-resistance effect before the first tick (the zombie sun-burns in daylight — trap 17; hurtServer 1259 nullifies every on_fire tick — zero RNG exposure; daylight kept → no natural spawns): temper-0 first roll = deterministic event 6 + ejection; /damage 20 → 5.0; red_mushroom consumed + `entity.zombie_horse.eat` + index 9 == 8.0 exactly (25−20+3); **inventory cleared** then mount-session ramp (trap 18) to event 7 + tamed bit + AWAITED 200-tick quiet. The player bbox overlaps the zombie bbox at spawn — the cramming push is damage-free and every assertion is reach/health/event based (2×2 pen bounds all positions within reach; same driver geometry passed r2 in the ramp) |
| Llama tame + feeding contract | Llama.handleEating 183-230; getMaxTemper 306-308; Animal.setInLove 182-189 | `llama_tame_wheat_saturation_hay_love_and_heal` (+stock twin) | 10 wheat feeds (+3 temper, consume, eat sound, no 18), 11th refused at 30/30, guaranteed tame, shift dismount, /damage 11, tamed wheat heal +2.0 exact (no 18), tamed hay love (exactly one 18) + heal clamp (H-9+10 → H), second hay pure refusal (in love + full health + temper full) |
| Llama strength clamp matrix | Llama.setStrength 90-92; readAdditionalSaveData 110-115; SummonCommand 50-83 | `llama_strength_clamp_matrix_and_finalize_spawn_ranges` (+stock twin) | Strength 0/-7/i32::MIN/3/5/99/i32::MAX → 1/1/1/3/5/5/5; missing key (Age-only rows) → 1; NBT rows keep 53.0 health (no finalize) + CREAMY variant; no-NBT rows: strength ∈ [1,5], health ∈ [15,30], variant ∈ [0,3] |
| Baby ageUp boundary | Llama.handleEating 208-214; AgeableMob.ageUp 116-139 + setAge 145-153 | `llama_baby_wheat_ageup_boundary` (+stock twin) | {Age:-100}+wheat crosses to adult; {Age:-24000}+wheat stays baby (-23800); {Age:-100}+hay crosses (+1800); {Age:-300}+wheat STAYS baby (-300+200=-100) vs {Age:-300}+hay CROSSES (-300+1800→0) — the B4 discriminator between the wheat-10 s and hay-90 s ageUp constants; no 18 for wild babies |
| Trader-llama inheritance | TraderLlama 24, 80-84, 121-133; Llama 178-180, 306-308 | `trader_llama_tame_inherited` (+stock twin) | finalized adult trader llama (strength/health ranges), 10 wheat feeds + refusal, unleased mount, guaranteed tame, AWAITED 200-tick post-tame quiet (B1) |
| Tamed-baby love-clause isolation (omission 4) | Llama.handleEating 193-201 (love in the HAY case, BEFORE ageUp 208-215); AbstractHorse.readAdditionalSaveData 846 (Tame); Animal.canFallInLove 178-180 + setInLove 182-189 | `llama_tamed_baby_love_isolation` (+stock twin) | {Tame:1b, Age:-100} summon: tame bit + baby flag preconditions; hay #1: consumed + eat + ZERO event 18 (getAge()=-100≠0) + grows to adult; hay #2: consumed + eat + exactly one event 18 (age==0 + tamed + canFallInLove) |
| Trader-llama DespawnDelay NBT (omission 1) | TraderLlama 30 (default 47999), 59-62 (NBT read), 88-105 (aiStep → maybeDespawn), 108-109 (canDespawn !isTamed gate) | `trader_llama_despawn_delay_nbt` (+stock twin) | wild {DespawnDelay:5}: RemoveEntities within ~20 ticks; tamed {DespawnDelay:5, Tame:1b}: tame bit set + NO RemoveEntities carrying it in the same window (the taming gate outranks the delay) |
| Llama breeding offspring (omission 3 — AUTHORING CHOICE: covered here; r5 B-2/B-7 legs) | BreedGoal 35-42/56-66; Animal.spawnChildFromBreeding 215-224 + finalizeSpawnChildFromBreeding 226-242 (setAge(6000) parents 233-234 + resetLove 235-236, **breeding broadcast 18 at 237**, ExperienceOrb 238-239); Llama.getBreedOffspring 326-341; setStrength clamp 90-92; createOffspringAttribute 880-903 | `llama_breeding_offspring_invariants` (+stock twin) | two adjacent {Tame:1b} llamas in pen2 (distance √2 < 3); hay #1/#2 → one 18 each + the breeding broadcast (total **3** — Animal.java:237; the r2 first run observed left: 3 when the test expected 2) + ExperienceOrb presence; offspring ≤300 ticks: llama AddEntity + baby flag TRUE + strength ∈ [1,5] (setStrength clamp) + variant omitted or ∈ [0,3] + **r5 B-7**: settled index-9 health ∈ [27.75, 30] (two 53.0 parents clamp to 30, margin 2.25, range 4.5, babyQuality ∈ [-0.5,0.5) → [27.75,32.25) → the 893-900 reflection folds it) + **r5 B-2**: post-breeding re-feed of parent A — NOTHING consumed, no eat sound, NO 18 (the love clause's `getAge()==0` fails on the parents' new age 6000 — Animal.java:233-234; `canFallInLove()` is TRUE again after resetLove, so the age clause is the SOLE blocker) |
| Tamed-food LOVE positive + full rejection (r5 B-3) | AbstractHorse.handleEating 479-482 (GOLDEN_CARROT love: `isTamed && getAge()==0 && !isInLove` → itemUsed + setInLove — NO owner check, and the `!isInLove()` form differs from the llama's `canFallInLove()` clause); Animal.setInLove 182-189; temper gate 506-509 `(itemUsed \|\| !isTamed())` | `horse_tamed_food_love_positive` (+stock twin) | pen3 + frac-summon `{Tame:1b}` horse at [4.0,64,4.0] (53.0 base — the love clause checks the TAMED FLAG only: readAdditionalSaveData 846 → setTamed 215-217, no owner needed); golden_carrot #1: consumed 1 + one `entity.horse.eat` (NEUTRAL/1.0/(0.8,1.2)) + exactly one EntityEvent 18; #2 (~5 ticks later, inLove ≈ 595): FULL rejection — NOT consumed, no eat sound, no 18 (love fails `!isInLove()`, heal full-health 493-496, ageUp adult 498-504, temper tamed+!itemUsed 506-509); no 6/7 anywhere; tame bit re-read fresh after #2 |
| Zombie-horse Mob-jockey gate two-phase (r5 B-5) | ZombieHorse.isMobControlled 68-71 (FIRST passenger instanceof Mob — the family's only override; AbstractHorse base 859-861 = false); RunAroundLikeCrazyGoal.canUse 25-40; mount gates ZombieHorse.mobInteract:155 / AbstractHorse.mobInteract:676 (`!isVehicle()`); death cleanup Entity.setRemoved 4364-4375 → removePassenger 2722; ServerEntity 79/102-107 (initial + change passenger sync); ServerLevelAccessor 14-16 (passengers are level entities); addPassenger 2736-2752 (a player joins at index 0) | `zombie_horse_jockey_gate_two_phase` (+stock twin) | pen2 + inline frac-summon zombie_horse `{Passengers:[{id:"minecraft:sheep",NoAI:1b}]}` at [9.0,64,9.0] + IMMEDIATE fire-resistance (trap 17 — the horse sun-burns; the sheep needs none, not undead; the living-zombie variant is recorded in "Not yet covered"): BOTH AddEntities + h0 == 25.0 + untamed + `SetPassengers(zh,[sheep])` initial sync (lastPassengers starts empty, ServerEntity:79); PHASE 1 (gate CLOSED — canUse false at `!isMobControlled()` at EVERY selection — structural silence): AWAITED 300 ticks — zero 6/7, no SetPassengers deviating from [sheep], fresh health 25.0; PHASE 2 (gate OPEN): `damage @e[type=sheep,limit=1] 100` → RemoveEntities + SetPassengers(zh,[]) → mount → ONE window (trap 3): SetPassengers(zh,[rider]) + exactly one 6 + no 7 + ejection [] |

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| ENT-edge_tame2-01 | MISSING (setup mask) | all 15 SmolMC tests | horse/llama/trader_llama/sheep-jockey summonable + taming/feeding behavioral parity (cited above) | SmolMC `MobKind` roster is 6 kinds (cow/pig/sheep/zombie/skeleton/creeper, `crates/sessions/src/replication/mobs.rs:43-63`); `/summon minecraft:horse\|llama\|trader_llama\|zombie_horse` replies `commands.summon.failed` (`commands/handlers.rs:889-913`) → the scenarios panic at the summon step with the vanilla key (the `cmd` helper labels it MISSING FUNCTIONALITY). The STOCK witnesses carry the contract. | `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tame2 -- --test-threads=4` |

## Run results (2026-12-11, multi-round history — newest last)

Rounds r2-r4 re-ran the FULL 13-case slice of their time (13 dual
`sc_*` cases + 13 ignored `stock_*` witnesses = 26 registered tests);
r1 ran the then-current 7-case slice (14 registered); **r5 runs 15
dual + 15 stock = 30 registered**. Every round ran on fresh log names;
no round ever overwrote a previous log. All expectations come from
`unz/` only; every failure was root-caused to source and fixed at the
expectation/fixture level — no assertion was weakened, skipped, or
`#[ignore]`d to obtain a pass.

### r1 (11:35-12:20, `edge_tame2_session.log` / `edge_tame2_stock1.log` / `edge_tame2_smol1.log`)

First fixed-baseline round (7 dual cases at the time): stock 3 passed /
4 failed, then 7/7 after the two slice-bug fixes:

1. **Bare `/summon` trailing space** (llama tame, strength no-NBT rows,
   trader_llama): the shared `summon_wait`/`summon` format leaves a
   trailing space for an empty `nbt`; both backends reject it with
   `command.unknown.argument` (trap 14). Isolated by the probe test
   (`edge_tame2_probe_run.log`, kept at
   local log/artifact (`edge_tame2_probe.rs.bak`)): ROW1/5/6/7 (trailing
   space) fail, ROW3 (identical, no trailing space) succeeds, ROW2/4
   (`{}` / 1-arg) succeed. Fixed with the local `summon_wait_trim`
   wrapper (shared helpers untouched; patch proposed under "Harness
   issues and requests").
2. **Food-matrix red_mushroom angry variant**: the expectation used the
   adult `entity.horse.angry`, but the refused `{Age:-100}` baby plays
   `entity.baby_horse.angry` (trap 12). Fixed with
   `assert_one_angry_sound_baby` (volume 0.8, NEUTRAL, baby pitch
   (1.3, 1.7) from `getVoicePitch` 2457-2459). The first run's dump had
   already observed the real behavior (wire id 856, pitch 1.4434721,
   volume 0.8, standing flag 0x20 set).

SmolMC shard: 7/7 red at the summon step — the ENT-edge_tame2-01 setup
mask (MobKind roster), uniform after the trap-14 fix.

### GATE-1 rejection + r2 (14:17-14:25, `edge_tame2_r2_session.log`)

The coordinator rejected the r1 delivery at GATE-1 (findings B1-B4,
omissions 1/3/4/5, N5). All were fixed in code (B1: 4× un-awaited
`bulk_steps` = vacuous quiet windows — trap 15; B2: the false
`REMOUNT_AFTER_EJECT = 65` contract — Player.java:845-849 resets
`boardingCooldown = 0`, so the ramp remounts with ZERO wait ticks and its
session-2 mount assert IS the proof; B3: positive FLAG_STANDING assert +
new `sc_horse_make_mad_standing_guard` scenario; B4: new
`sc_horse_food_heal_matrix` + `{Age:-300}` discriminator rows; omission
3 authored here as `sc_llama_breeding_offspring_invariants`; omission 2
deferred with a named owner — see "Not yet covered"; omission 5 authored
as `sc_zombie_horse_tame_and_red_mushroom`; N5: the ramp mutants M7/M8).
The slice grew 7 → 13 dual cases.

r2 full run: build0 EXIT=0 (26 tests listed); **SmolMC 13/13 FAILED at
the summon step** (`commands.summon.failed` ×13 — the uniform ENT-edge-
tame2-01 mask, `edge_tame2_r2_smol1.log`); **stock 10 passed / 3 failed**
(297.07 s, `edge_tame2_r2_stock1.log`). The 3 failures were ALL new-
scenario expectation bugs, root-caused to source:

1. `stock_horse_food_heal_matrix`: `SETUP /damage ... got
   commands.damage.invulnerable` on the sugar row — the 20-tick
   `damageCooldownTime` rejection (LivingEntity.hurtServer 1293-1300).
   Fixed with an awaited 14-tick settle before each `/damage`.
2. `stock_zombie_horse_tame_and_red_mushroom`: expected 53.0 (wrong —
   `ZombieHorse.createAttributes` overrides MAX_HEALTH to **25.0**,
   DefaultAttributes:100); observed 24. Fixed the expectation to 25.0;
   the −1 became the r3 investigation (trap 16).
3. `stock_llama_breeding_offspring_invariants`: `left: 3, right: 2` —
   `finalizeSpawnChildFromBreeding` re-broadcasts EntityEvent 18 itself
   (Animal.java:237). Fixed to total 3 + an ExperienceOrb presence
   assert (Animal.java:238-240, MOB_DROPS).

### r3 fix-verification (14:56-14:58, `edge_tame2_r3.log`) + root-cause (probes)

The three r2 fixes re-run one at a time (`--test-threads=1`,
`edge_tame2_r3_stock_{heal,zombie,breeding}.log`): **breeding PASSED**
(EXIT=0); heal + zombie failed EARLIER than before — both at the base-
health precondition with exactly base − 1.0 ("got 52" = 53−1, "got 24" =
25−1). Four stock probes root-caused it (logs
`edge_tame2_probe{,2,3,5}_run.log`, kept):

- probe v1: pen entities lose −1.0 within 2 ticks; open [20,20]/[25,25]
  lose none in 12.
- probe v2: a plain zombie at [9,9] with NO pen still loses −1 at t6 —
  the pen is not the source.
- probe v3: even `NoAI:1b` entities take hits at t1/t11 — a ~10-tick
  period = a 1.0/tick source filtered by the `damageCooldownTime > 10`
  rejection (LivingEntity.hurtServer 1293-1300); hurt sounds sit at
  spawn + 0.5.
- **probe v5 (decisive)**: `Cb::DamageEvent type=minecraft:in_wall`
  every 10 ticks (t76/t86/t96) + `Cb::EntityPositionSync [3.5, 64.0,
  3.5]` one tick after a `summon minecraft:horse 3 64 3 {}` — Rust prints
  `3.0f64` as `"3"`, and vanilla centre-corrects `.`-less absolute x/z by
  +0.5 (WorldCoordinate.java:22-40; Vec3Argument.java:31-33;
  SummonCommand.java:43). The shifted entity's eye box (width×0.8 at
  eyeHeight 1.52, Entity.java:2450-2462) touches the pen wall ring →
  `isInWall` → 1.0/tick (LivingEntity.baseTick 422-424). Also proven:
  an idle entity overlapping a block is NOT unstuck (position frozen at
  [3.5,3.5] across 3 hits).

Fixes (trap 16): geometry-sensitive fixtures summon via the new
`summon_wait_frac` (appends `.0` to `.`-less literals); the heal matrix
moved to a new `pen3` (3×3 interior — the smallest pen hosting player +
horse-family with disjoint bboxes, no wall overlap, every strollable
position within reach); the zombie keeps pen2 but now lands exactly at
[9.0,64,9.0] (bbox + eye box wall-clear). Passing scenarios were NOT
touched (the tag matrix's integer positions are centre-corrected too —
harmless there, open field, response-based assertions; documented, not
"fixed").

### r3b/r3c/r3d targeted re-verification (17:09-17:41)

- **r3b** (`edge_tame2_r3b_stock_{heal,zombie}.log`, one at a time,
  `--test-threads=1`): **heal matrix PASSED** (73.90 s — pen3 + frac
  summon: h0 == 53.0 and the full 8-row chain exact). **Zombie FAILED**
  at leg 2: `/damage 20` → **0** (not 5.0) — the zombie had taken ≥5
  uncontrolled damage during leg 1.
- **probe6** (`edge_tame2_probe6_run.log`, kept): replicated leg 1 and
  dumped every damage/health/position event — `minecraft:on_fire` ×2
  during the roll window (h1 = 23). Root-cause: **the zombie horse
  sun-burns in 26.3** (trap 17 — `burn_in_daylight` tag + BODY-only sun
  protection + ~4%/tick ignition; first fire damage 1 tick after
  ignition). The horse family is not in the tag — the horse ramp never
  saw this.
- **r3c** (`edge_tame2_r3c_stock_zombie.log`): midnight fixture
  (`time set 18000`) — legs 1 AND 2 PASSED (the health chain was exact),
  but leg 3 session 1 timed out after the full 1800-tick window: the
  dump showed dozens of natural night-spawn mobs, and the real cause was
  **held food blocking the mount** (trap 18 — leg 2 left one red
  mushroom; `Horse.mobInteract` 171-173 feeds instead of mounting).
- **r3d** (`edge_tame2_r3d_stock_zombie.log`): **Zombie PASSED** (59.87
  s, EXIT=0). Shipped fixture: inline summon + IMMEDIATE fire-resistance
  effect (frozen server → the effect lands before the zombie's first
  tick; `hurtServer` 1259 nullifies every on_fire tick — zero RNG
  exposure), daylight kept (light 15 → no natural spawns), and the ramp
  clears the inventory first (the saturation scenario's proven pattern).

### r4 full re-run (17:42-17:48, `edge_tame2_r4_session.log`)

- Build: `edge_tame2_r4_build.log`, EXIT=0, **26 tests registered**
  (13 dual `sc_*` + 13 ignored `stock_*`).
- **SmolMC shard: 13/13 FAILED at the summon step** — `edge_tame2_r4_
  smol.log`, EXIT=101, 1.33 s, every failure the `commands.summon.failed`
  mask (13×) — the uniform ENT-edge_tame2-01 setup mask, byte-identical
  failure class to r2. The zombie twin's inline summon keeps the same
  mask (the effect line is never reached).
- **Stock witnesses: 13/13 PASSED** — `edge_tame2_r4_stock.log`,
  EXIT=0, `--ignored --test-threads=2`, **314.86 s**. This is the first
  fully-green stock round for the 13-case slice.
- rustfmt `--edition 2024`: clean on all slice files; `cargo check`
  (lib + tests): 0 errors, 0 warnings.

### r5 REJECT fix cycle + official re-run (20:45-21:10, `edge_tame2_r5a_*` + `edge_tame2_r5_*`)

The scoped REJECT (automated review — B-1..B-7 + R-1..R-8; full
disposition in the ledger section below) was fixed in code + doc, then
re-run fresh under new log names:

- **r5a pre-edit round** (`edge_tame2_r5a_session.log`, 20:54-21:00):
  build EXIT=0, 30 registered; SmolMC 15/15 red (uniform mask); stock
  15/15 PASS (337.12 s, EXIT=0, `--ignored --test-threads=2`) — both
  new witnesses green on their FIRST run. The pre-edit B-5 carried an
  angry-sound assertion that passed by luck; the follow-up source trace
  (`RandomStandGoal`: interval 400 via the AbstractHorse.getAmbientSoundInterval override 423-426 — NOT the Mob base 80, Mob.java:313-315 →
  `standIfPossible` → `setStanding(20)` → the `makeMad`
  `!isStanding()` guard 738-744) showed the sound is a CONDITIONAL
  vanilla outcome, so it was dropped as a wrong-expectation risk (full
  chain in the scenario LIMITS) — the deterministic core (mount packet
  + exactly one 6 + no 7 + ejection; the 6 broadcast at goal tick 76
  is unconditional on the failing branch) carries the subject.
- **r5 official** (`edge_tame2_r5_session.log`, 21:03-21:09): build
  EXIT=0, **30 registered** (15 dual `sc_*` + 15 ignored `stock_*`);
  **SmolMC shard 15/15 FAILED at the summon step**
  (`edge_tame2_r5_smol.log`, EXIT=101, 1.93 s — 15×
  `commands.summon.failed` + 15× the cmd-helper panic at
  edge_drops_support.rs:193, the uniform ENT-edge_tame2-01 mask,
  byte-identical failure class to r2/r4); **stock witnesses 15/15
  PASSED** (`edge_tame2_r5_stock.log`, EXIT=0, **349.80 s**,
  `--ignored --test-threads=2`).
- rustfmt `--edition 2024`: clean + `--check` stable on all slice
  files; the build log carries ZERO warnings (the trap-15 liveness
  chain for the awaited windows).

## Traps found while tracing

1. **Tame flag bit differs by family**: `AbstractHorse.FLAG_TAME` is bit
   0x02 of index 18 (AbstractHorse.java:123), NOT TamableAnimal's 0x04.
   Reusing `IDX_TAMED_FLAGS`-style masks across families would silently
   pass/fail wrongly.
2. **Temper and owner have NO wire surface**: both are plain fields
   (AbstractHorse.java:140, 155 — no `defineId`). Only consequences are
   assertable (consumption, sounds, roll outcomes, heal/ageUp/love).
3. **Mount packet vs same-tick roll race**: the ChunkMap sweep
   (SetPassengers, ChunkMap.java:1353-1368 via ServerLevel.tick:387)
   runs BEFORE the entity tick phase (ServerLevel.tick:412) — a roll on
   the mount tick emits EntityEvent 6/7 AFTER the mount packet within the
   same tick. A split mark (mount wait, then roll wait) would race the
   outcome packet past the second mark (~1/50 per mount). All mount
   scenarios therefore use ONE window per mount attempt.
4. **Boarding cooldown — PLAYER passengers are exempt (B2-corrected;
   the original claim was FALSE)**: `removePassenger` sets the
   dismounted passenger's `boardingCooldown = 60` (Entity.java:2761-2772,
   decayed 565-567, `canRide` 2699-2701 requires `<= 0`) — BUT
   `Player.removeVehicle` (Player.java:845-849) calls
   `super.removeVehicle()` and then resets `this.boardingCooldown = 0`
   in the same call. Every passenger in this slice is the player, so a
   post-ejection remount needs ZERO wait ticks; the ramp scenario pokes
   immediately and its per-session mount assertion is the live proof
   (a missing reset would block session 2+ and expire the roll window).
   The 60-tick window only binds NON-player passengers — the r5
   jockey-gate fixture adds a NoAI sheep passenger, but it is never
   dismounted-and-remounted (phase 2 kills it), so the window still
   binds nothing here (stated explicitly, not claimed as covered). The
   old `REMOUNT_AFTER_EJECT = 65` constant recorded the false contract
   and was removed. (r5 B-1: the `edge_tame2_support` module header's
   Mount-plumbing bullet retained the LAST unscoped copy of the false
   "remount after ANY dismount needs > 60 ticks" claim — now scoped to
   NON-player passengers, matching this trap, the support contract
   block and the horse.rs ramp doc.)
5. **`/summon` with NBT skips finalizeSpawn** (SummonCommand.java:46
   `finalize = false`): NBT rows keep the 53.0 attribute-base health and
   the verbatim (clamped) Strength; no-NBT rows randomize. The matrix
   asserts BOTH legs (53.0 vs [15,30]) as the observable proof.
6. **Health randomization lands one tick late**: the constructor sets
   health = 53.0; `randomizeAttributes` (finalizeSpawn) only clamps it
   down on the first `refreshDirtyAttributes` (LivingEntity.java:1196-
   1203 via tick ~3027) — reads must settle ≥ 1 tick after AddEntity
   (SETTLE=4 here).
7. **Damage cancels love**: `Animal.actuallyHurt` → `resetLove()`
   (Animal.java:91-95) — the feeding scenario must damage BEFORE the hay
   love feed, or the 18 leg would be erased.
8. **Eat sound variant depends on age at eating time**: `ageUp` runs
   BEFORE `eating()` in handleEating (AbstractHorse.java:505-515), so a
   grown baby plays the ADULT `entity.horse.eat` — the matrix asserts the
   adult name for every grown row.
9. **RED_MUSHROOM is a dead branch for horses**: `handleEating` carries
   it (467-470), but `horse_food.json` lacks it (only
   `zombie_horse_food.json` has it) → horses route red_mushroom to
   `makeMad`. The matrix pins the tag-level behavior, not the dead
   branch.
10. **Interact resets the shift state** (`handleInteract` 2133:
    `setShiftKeyDown(packet.usingSecondaryAction())`) — a post-dismount
    interact with `false` both clears shift (so `canRide` passes) and
    avoids the tamed `isSecondaryUseActive` inventory branch
    (AbstractHorse.java:678-681).
11. **`Level.addParticle` is empty server-side** (edge_breed_support
    trap): the ageUp HAPPY_VILLAGER and love HEART particles never reach
    the client — EntityEvent 18 / index 16 flips are the only observables.
12. **Angry sound variant is age-dependent at refusal time — unlike the
    eat sound**: the refusal path (`Horse.mobInteract` 175-178 →
    `makeMad`) never ageUps, so a `{Age:-100}` baby still plays
    `entity.baby_horse.angry` (`Horse.getAngrySound()` 159-161,
    SoundEvents.java:846) with the baby voice pitch `(rand-rand)*0.2 +
    1.5` ∈ (1.3, 1.7) (`LivingEntity.getVoicePitch` 2457-2459) — while
    the grown rows' EAT sound is the adult variant (trap 8). The
    2026-12-11 first stock run caught exactly this asymmetry (adult-name
    expectation found 0; wire id 856 = baby angry, pitch 1.4434721,
    volume 0.8 = `getSoundVolume()` 419-421).
13. **`ClientboundSoundPacket` positions are ×8 quantized**
    (`LOCATION_ACCURACY = 8.0F`, ClientboundSoundPacket.java:15, 25-27):
    the wire ints are `block*8` — a sound at `[3, 512, 30]` is at
    `(0.375, 64.0, 3.75)`. Reading the raw ints as block coordinates (as
    the first food-matrix run's dump invited) misplaces every sound;
    divide by 8 before any position reasoning. The harness decodes the
    raw ints (no existing assertion consumed them), so this slice's
    assertions match registry ids, not positions.
14. **A bare `/summon` must not carry a trailing space**: the shared
    `edge_breed_support::summon_wait` / `edge_drops_support::summon`
    format `summon minecraft:{kind} {x} {y} {z} {nbt}` unconditionally —
    an empty `nbt` leaves a trailing space, and BOTH backends reject it
    (`command.unknown.argument`: vanilla 26.3 `Commands.getParseException`
    510-512 sees the whitespace as leftover input; SmolMC
    `commands/dispatch.rs` `ParseResults::exception` fails on
    `cursor < input.len()` identically). The 26.3 error component even
    renders the offending token red-underlined. Probe evidence:
    `edge_tame2_probe_run.log` ROW1/3/5/6/7 (2026-12-11) — the same bare
    summon with/without the space. The slice routes around it with
    `summon_wait_trim` (see the harness request below).
15. **An un-awaited `bulk_steps` future is a zero-tick window (GATE-1
    B1)**: `bulk_steps` is `async` (edge_breed_support.rs:299 — internally
    `b.tick_bulk(k).await`); calling it WITHOUT `.await` creates a Future
    that is never polled, so no ticks pass and every subsequent
    `events_since(mark)` scan covers the empty gap — the "300-tick
    post-tame quiet" / "never ejected" assertions were trivially true.
    The compiler's `unused implementer of Future` warning at exactly
    those lines was the flag. All four call sites now `.await`, and the
    zero-warning build confirms the futures are polled. **r5 B-6
    correction**: the GATE-1 M6/M8 mutants' `left: []` kills prove the
    assertions are LIVE (they evaluate against the window) — they do NOT
    prove the window ELAPSED: a zero-tick window would produce the
    identical `left: []`. Window liveness is carried by (a) the awaited
    `bulk_steps` + the zero-warning build, and (b) mutants that flip a
    POSITIVE observation — the r5 M17 kills on an OBSERVED event 6 in
    the gate-open window (`right: [6]`-style), the strongest kill form.
    Lesson: after adding a bounded window, grep the build log for Future
    warnings before believing a quiet pass.
16. **Rust prints `3.0f64` as `"3"` — and vanilla centre-corrects `.`-less
    absolute x/z by +0.5 (r3 root-cause)**: `WorldCoordinate.parseDouble`
    (WorldCoordinate.java:22-40) does `if (!number.contains(".") &&
    !relative && center) value += 0.5D;` — `Vec3Argument.vec3()` is built
    with `centerCorrect = true` (Vec3Argument.java:31-33) and SummonCommand's
    `pos` argument is exactly that (SummonCommand.java:43); y is parsed with
    `centerCorrect = false` (WorldCoordinates.parseDouble). A command string
    built from an f64 position therefore lands the entity HALF A BLOCK off
    whenever the literal has no decimal point. Probe5 evidence
    (`edge_tame2_probe5_run.log`, 2026-12-11): `summon minecraft:horse 3 64 3 {}`
    → `Cb::EntityPositionSync [3.5, 64.0, 3.5]` one tick later, and
    `Cb::DamageEvent type=minecraft:in_wall` every 10 ticks — the shifted
    entity's eye box (width×0.8 = 1.117 at eyeHeight 1.52, Entity.java:
    2450-2462) touched the pen wall ring → `isInWall` → 1.0/tick
    (LivingEntity.baseTick 422-424), filtered to one hit per 10 ticks by
    the `damageCooldownTime > 10` rejection in `hurtServer` 1293-1300.
    The r3 heal matrix ("got 52" = 53−1) and zombie ("got 24" = 25−1)
    were both this. The slice now summons geometry-sensitive fixtures via
    `summon_wait_frac` (edge_tame2_support: appends `.0` to `.`-less
    literals). Corollary: an idle entity overlapping a block is NOT
    unstuck (probe5: 3 hits, position frozen at [3.5,3.5] for 20 ticks) —
    spawn-clear geometry must be exact, not "close enough to be pushed
    out". The passing scenarios that summon at integer-valued positions
    (tag matrix `[2.0,…]` etc.) are centre-corrected too — harmless there
    (open field, response-based assertions, all rows reach-proven by the
    r2 pass) and deliberately untouched.
17. **The zombie horse SUN-BURNS in 26.3** (r3b/r3c root-cause):
    `minecraft:zombie_horse` is listed in
    `unz/data/minecraft/tags/entity_type/burn_in_daylight.json`, and
    `Mob.aiStep` 507-510 runs `burnUndead` (540-553) → `isSunBurnTick`
    (556-568) for `EntityTypeTags.BURN_IN_DAYLIGHT` mobs: at full daylight
    (`br` = 1.0) the ignition roll `nextFloat()*30 < (br−0.4)*2` passes
    ~4%/tick, `igniteForSeconds(8)` starts, and the FIRST on_fire damage
    lands 1 tick later (`Entity.fireTick` 582-592: `remainingFireTicks %
    20 == 0`), then every 20 ticks. `ZombieHorse.sunProtectionSlot()`
    returns `EquipmentSlot.BODY` (ZombieHorse.java:191-193) — a summoned
    zombie horse carries nothing there, so nothing protects it. The horse
    family is NOT in the tag (the horse ramp never saw this). Fixtures:
    (a) `time set 18000` before the summon works (br = 0 deterministically
    — LevelReader.java:125-130, overworld ambientLight 0; both backends
    reply `commands.time.set.absolute` — TimeCommand.java:169-172,
    SmolMC `finish_clock`) but midnight admits natural spawns (the r3c run
    passed legs 1-2 and then timed out in a world with dozens of wandering
    mobs); (b) the SHIPPED fixture applies `effect give …
    minecraft:fire_resistance` IMMEDIATELY after an inline summon on the
    frozen server — no game tick runs between the two chat commands, so
    the effect lands before the zombie's first tick — and
    `LivingEntity.hurtServer` 1259 nullifies every on_fire tick (return
    false: no damage, no hurt sound, no DamageEvent). Daylight is kept so
    surface light 15 makes spawns impossible. probe6 evidence:
    `edge_tame2_probe6_run.log` (2× on_fire during the roll window drove
    `/damage 20` → 0).
18. **Held food BLOCKS mounting** (`Horse.mobInteract` 171-173: non-empty
    hand + `isFood` → `fedFood` and RETURN — the ride branch
    `super.mobInteract → doPlayerRide` only runs on an EMPTY hand): any
    mount-driven scenario must clear the inventory after a feeding leg.
    The r3c zombie run timed out on ramp session 1 exactly this way (leg 2
    left one red mushroom; the first ramp poke ate it instead of mounting).
    The saturation scenario already clears before its mount sweep
    (`inventory(b, &a, OP_A, &[])`); the zombie ramp now does the same.

## Open questions and uncertainties

- OQ-1: none — every asserted value was traced to `unz/` (see the
  mechanism inventory). The two RNG surfaces (roll timing, strength
  spawn range) are asserted only via bounded invariants.

## Not yet covered (investigated or known, no test)

GATE-1 r2 status: the former omissions 1, 3, 4 and 5 are now COVERED by
new scenarios (see the coverage table — `trader_llama_despawn_delay_nbt`,
`llama_breeding_offspring_invariants`, `llama_tamed_baby_love_isolation`,
`zombie_horse_tame_and_red_mushroom`). What remains genuinely untested,
with the corrected justifications:

- **WanderingTrader-leash mount refusal** (TraderLlama.doPlayerRide
  80-84) + the `canDespawn` leash/passenger gates (TraderLlama.java
  108-109) — KNOWN UNTESTED BRANCH, formally deferred per the
  coordinator's r1 decision: a stable leashed WanderingTrader fixture is
  out of scope for the horse/llama TAMING slice (WanderingTrader AI makes
  the fixture non-trivial; it is a mount/leash concern). Named future
  owner: the WanderingTrader/leash slice. NOT "unreachable/untestable".
- **Skeleton horse** (corrected GATE-1 omission 5(c) + r5 R-5 framing
  fix): `SkeletonHorse extends AbstractHorse` with NO
  `getAngrySound`/`getEatingSound`/`isFood` override → it inherits
  `horse_food` (no red_mushroom) and the base null sounds
  (AbstractHorse.java:363-369). The old "not tameable mounts" claim was
  false for HORSES and ZOMBIE horses — both ARE tameable via the
  mount-roll (covered by the horse/zombie scenarios). The r5 R-5
  correction for the SKELETON horse specifically: `SkeletonHorse
  .mobInteract` 176-177 returns `InteractionResult.PASS` while the
  animal is UNTAMED — an untamed skeleton horse can never be mounted or
  fed through the interaction surface, so the shared horse-family crazy
  goal (which requires `isVehicle()`) is UNREACHABLE for it: the goal
  is registered (AbstractHorse.java:160) but the interaction layer
  gates it out. A `{Tame:1b}` NBT summon would show the tamed flag, but
  NOTHING in the interaction surface can tame it — there is no
  skeleton-horse taming assertion to make, and the old "its taming path
  is the shared horse-family goal" framing overstated reachability.
- **Non-player-passenger boarding cooldown** (Entity.java:2761-2772 — the
  60-tick window that `Player.removeVehicle` 845-849 exempts players
  from): no non-player-passenger fixture exists in this slice; stated
  explicitly (B2), not claimed.
- **Offspring MAX_HEALTH exact value**: the [27.75, 30] RANGE is now
  asserted (r5 B-7 — the settled index-9 health of the undamaged
  offspring); the exact newValue is RNG (babyQuality 889) and only its
  range is the per-seed invariant. The parents' `setAge(6000)` is now
  asserted THROUGH the re-feed rejection (r5 B-2).
- **Tempt-goal follow** (r5 R-6): `TemptGoal` is registered for the
  whole family (`AbstractHorse.addBehaviourGoals` 173-179 —
  HORSE_TEMPT_ITEMS predicate; `ZombieHorse.addBehaviourGoals`
  127-133 — ZOMBIE_HORSE_FOOD predicate); `TemptGoal.canUse` 56-64
  targets the nearest player within TEMPT_RANGE and `shouldFollow` 67
  tests the main/offhand attract item. The FOLLOW behaviour (position
  changes while tempted) is never asserted in this slice — every
  assertion here is response/event/metadata-based and reach-safe under
  a follow (the B-3 fixture documents the interaction: a following
  horse only REDUCES its reach distance).
- **Zombie-horse persistence + despawn facts** (r5 R-6): `interact`
  57-61 sets `persistenceRequired` (no wire surface); `removeWhenFarAway`
  63-66 returns true — IDENTICAL to the Mob base (745-747), so the
  override changes nothing; `checkDespawn` (Mob.java 754-768) discards
  only a NON-persistent mob whose nearest player is beyond the category
  despawn distance — the pen fixtures are inside it, and the
  jockey-gate scenario documents the safety rather than asserting it.
- **Zombie-horse breeding impossibility** (r5 R-6): `canFallInLove`
  122-125 = FALSE — zombie horses have NO love path (the BreedGoal can
  never start); recorded for the future breeding author in the B-4
  ownership note above.
- **Zombie/skeleton-horse age-lock facts** (r5 R-6): `ZombieHorse
  .canAgeUp` 210-213 = FALSE (base `AgeableMob.canAgeUp` 225-227 =
  isBaby && !isAgeLocked) + the CANNOT_BE_AGE_LOCKED entity tag
  (zombie_horse, skeleton_horse, villager — EntityTypeTags.java:55,
  datagen EntityTypeTagsProvider.java:65, gate at AgeableMob.java:80) —
  no baby-zombie-horse feeding fixture exists in this slice.
- **Tamed secondary-use inventory** (r5 R-6): `AbstractHorse
  .mobInteract` 677-679 opens the custom inventory screen when
  `isTamed() && player.isSecondaryUseActive()` — the harness's interact
  packets always write `usingSecondaryAction = false` (support module
  header), so the branch is unreachable in this slice by construction.
- **Natural jockey spawn** (r5 R-6): `ZombieHorse.finalizeSpawn`
  135-149 spawns the jockey zombie ONLY for the NATURAL reason (iron
  spear at 143) — out of bounded reach for a /summon fixture; the
  jockey-gate scenario uses the NBT passenger form instead (the gate is
  a type test — passenger origin is irrelevant to it).
- **Dual-passenger ordering** (r5 R-6): `Entity.addPassenger`
  2736-2752 inserts a joining PLAYER at index 0 when the current first
  passenger is not a player (2746), and
  `ClientboundSetPassengersPacket` 16-22 serializes the server list IN
  ORDER — so a mount onto a jockey vehicle would wire as
  `[player, mob]`. The state is NOT exercisable here: mounting is
  blocked while a Mob passenger rides (the `!isVehicle()` gates —
  ZombieHorse.mobInteract:155 / AbstractHorse.mobInteract:676), so the
  ordering can never arise in this fixture; recorded, not asserted.
- **Zombie-jockey (living zombie) passenger variant** (r5 R-6): the
  validator's B-5 hint suggested `{Passengers:[{id:"minecraft:zombie"}]}`;
  the shipped fixture uses a NoAI sheep instead because a daylight
  zombie jockey sun-burns — passengers ARE fully ticked (ServerLevel
  .tickPassenger 879-901 → Entity.rideTick 2612-2618 → tick → aiStep)
  and `Mob.aiStep` 508-510 runs burnUndead UNGATED by NoAI (the
  isEffectiveAi gate at LivingEntity.java:3261-3263 stops only
  serverAiStep/goals) — it would die mid-window and fake an ejection
  (`setRemoved` 4364-4375 → removePassenger). Fire-resisting it would
  need an @e-on-passenger selector surface this slice has not verified,
  and a live-AI zombie also targets players (`canBeSeenAsEnemy`
  993-995 exempts only INVULNERABLE players; the consumption fixtures
  need a survival player). The gate clause is `instanceof Mob` — a type
  test any Mob satisfies identically.
- **Horse variant/markings NBT raw values**: covered by
  `edge_spawn_nbt::int_variant_tags` (index 19) — not repeated.
- **Saddle/body-armor equipping, chest equipping, leash**: adjacent
  slices (rides/containers/breeding).
- **Horse/donkey/mule breeding — UNOWNED GAP (r5 B-4, honesty fix)**:
  the old claim "the llama/horse breeding LEG is now covered here" was
  FALSE ownership. Only the LLAMA breeding leg is covered here
  (`llama_breeding_offspring_invariants` + the r5 B-2/B-7 legs), and
  the deferral target for the EQUINE families does not exist —
  `edge_breed_breeding.rs` carries ZERO horse/llama/mule/donkey
  references (validator-grep-verified; a recurrence of the
  false-ownership pattern). No slice owns horse/donkey/mule breeding
  today. Candidate facts for a future author (source-verified this
  round — verify-before-use): `AbstractHorse.canParent` 855-857
  (!isVehicle && !isPassenger && isTamed && !isBaby && health >= max &&
  isInLove); `Horse.canMate` 188-190 (canParent BOTH sides);
  `Horse.getBreedOffspring` 192-232 (mule cross with a Donkey
  194-201 — offspring MULE, no variant/markings; variant nextInt(9):
  <4 self / <8 partner / else random; markings nextInt(5): <2 self /
  <4 partner / else random; `setVariantAndMarkings` 92-94 packs
  variant \| markings<<8 into typeVariant); the horse love ENTRY path
  (`Animal.mobInteract` 144-160 breeding-item branch + the horse
  breeding-item tag) is UNVERIFIED here — the future author must derive
  it. Zombie-horse breeding is IMPOSSIBLE by source (`canFallInLove`
  FALSE, ZombieHorse.java 122-125 — no love path exists at all).

- **`doPlayerRide` mount-time eating+standing clear** (AbstractHorse:519-528) — r5 delta-audit NEW omission (a): wire-observable via flags index 18 (bits 0x10/0x20); testable with the existing makeMad-guard fixture (refuse stone → mount within 20 ticks → assert 0x20 cleared). Not asserted; recorded per the delta-audit INFO-4.
- **`actuallyHurt` → `resetLove` love-cancel branch** (Animal:92-95) — r5 delta-audit NEW omission (b): the FACT is recorded (trap 7) as an ordering constraint only; the branch itself (hay → 18 → damage → hay → 18 again) is testable and unasserted. Recorded per INFO-4.
- **`MountPanicGoal.shouldPanic` `!isMobControlled`** (AbstractHorse:1103-1114) — r5 delta-audit NEW omission (c): the same gate consumer as the jockey two-phase test; panic is position-observable, which the slice deliberately avoids (position assertions out of scope). Recorded per INFO-4.
- **`LlamaFollowCaravanGoal`** (Llama:122) — r5 delta-audit NEW omission (d): implicitly inside the WanderingTrader/leash deferral above but not named. Recorded per INFO-4.

## Negative / mutation validation evidence

The r1 round ran five mutants (M1-M5, logs `edge_tame2_mutations.log` +
`edge_tame2_mutM{1..5}.log`); the r4 round re-runs the full set plus the
GATE-1 process mutants and the r3 sensitivity mutants (M6-M12, logs
`edge_tame2_r4_mutations.log` + `edge_tame2_r4_mutM{1..12}.log`). All
run against stock vanilla 26.3 in the throwaway copy
(`${VL_WORK_DIR:-/tmp/vl-work}/ent-tame2-mut`, sources re-synced to the fixed slice, own
target clone). Each mutant flips exactly ONE expectation to a
plausible-wrong value, runs the exact stock witness, and must fail on the
flipped assertion with the real observed value (never a setup panic or
timeout). Restore + `cmp` against the authoring copy after every mutant
(all RESTORED-CMP-OK). Gate (memused<62000, swap waived by user) before
the single lock acquisition covering the whole session. The r5 round
(post-REJECT) re-verified ALL 17 anchors text-based (count==1 against
the r5 bytes) and freshly ran M10/M11 (extended anchors) + M13-M17 (one
per new asserting leg, two for B-5's phases) — logs
`edge_tame2_r5_mutations.log` + `edge_tame2_r5_mutM{10,11,13,14,15,16,17}.log`,
driver `edge_tame2_r5_mutate.sh`; see the r5 subsection below.

### r1 mutants (killed, 2026-12-11 12:20-13:00)

| # | Mutant (wrong belief) | Witness | Kill evidence |
| --- | --- | --- | --- |
| M1 | temper gate ignored → the 11th golden apple at 100/100 expected consumed | `stock_horse_guaranteed_tame_after_temper_saturation` | `edge_tame2_horse.rs:156` `left: 2` (vanilla: NOT consumed — AbstractHorse.java:506 gate holds) `right: 1` |
| M2 | tame bit is TamableAnimal's 0x04 | same | `edge_tame2_horse.rs:210` failed with `flags = 0b00000010` — vanilla sets 0x02 (AbstractHorse.java:123); 0x04 absent |
| M3 | ageUp always grows ({Age:-24000}+wheat expected grown) | `stock_llama_baby_wheat_ageup_boundary` | `edge_tame2_llama.rs:507` `left: Some(true)` (vanilla: still baby, -23800 < 0) `right: Some(false)` |
| M4 | heal unclamped (hay expected max+1.0) | `stock_llama_tame_wheat_saturation_hay_love_and_heal` | `edge_tame2_llama.rs:283` failed: observed full = 29 = the clamped max; \|29 − 30\| ≥ 1e-4 |
| M5 | refused-item angry sound is the ADULT variant (the exact bug the 2026-12-11 first run caught) | `stock_horse_food_tag_item_matrix_nine_branches` | `edge_tame2_support.rs:438` `left: 0` (no `entity.horse.angry` in the window — vanilla plays `entity.baby_horse.angry`) `right: 1` |

M5 doubles as the negative control for the trap-12 fix: it proves the
baby-variant assertion is not vacuous (the adult name matches nothing in
the window).

### r4 mutants (GATE-1 process set + r3 sensitivity) — 12/12 KILLED

Session 17:53-18:07 (`edge_tame2_r4_mutations.log`, driver
`edge_tame2_r4_mutate.sh`, throwaway copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-tame2-mut`
re-synced to the final sources, own 17G target; gate memused<62000 +
swap waiver before ONE lock acquisition; every mutant restores from the
authoring copy and `cmp`s clean — 12× RESTORED-CMP-OK). Every kill is a
mutant-specific assertion failure with the real observed value (never a
setup panic, timeout, or compile error):

| # | Mutant (wrong belief) | Witness | Kill evidence (r4) |
| --- | --- | --- | --- |
| M1 | temper gate ignored → the 11th golden apple at 100/100 expected consumed | `stock_horse_guaranteed_tame_after_temper_saturation` | `edge_tame2_horse.rs:175` `left: 2` (vanilla: NOT consumed — AbstractHorse.java:506 gate holds) `right: 1` |
| M2 | tame bit is TamableAnimal's 0x04 | same | `edge_tame2_horse.rs:229` failed: `flags = 0b00000010` — vanilla sets 0x02 (AbstractHorse.java:123); 0x04 absent |
| M3 | ageUp always grows ({Age:-24000}+wheat expected grown) | `stock_llama_baby_wheat_ageup_boundary` | `edge_tame2_llama.rs:525` `left: Some(true)` (vanilla: still baby, -23800 < 0) `right: Some(false)` |
| M4 | heal unclamped (hay expected max+1.0) | `stock_llama_tame_wheat_saturation_hay_love_and_heal` | `edge_tame2_llama.rs:286` failed: "expected 22; got 22" — the observed full = 22 = the clamped max, so \|full − (max+1)\| = 1 ≥ 1e-4 (the clamp holds) |
| M5 | refused-item angry sound is the ADULT variant | `stock_horse_food_tag_item_matrix_nine_branches` | `edge_tame2_support.rs:556` `left: 0` (no `entity.horse.angry` in the window — vanilla plays `entity.baby_horse.angry`) `right: 1` |
| M6 (B1) | post-tame quiet window required to CONTAIN an event 6 (`assert_eq vec![6]`) — sensitivity control | same saturation | `edge_tame2_horse.rs:259` `left: []` `right: [6]` — the assertion is LIVE (evaluated against the window) and vanilla emits nothing post-tame. r5 B-6 note: `left: []` alone cannot distinguish a live-quiet window from a zero-tick one — liveness rides on the awaited `bulk_steps` + the zero-warning build + r5's positive-observation mutants (M17 kills on an observed 6) |
| M7 (N5) | ramp failed roll required to emit a 7 | `stock_horse_temper_zero_first_roll_fails_and_ramp_tames` | `edge_tame2_horse.rs:414` failed: "a failing roll emits 6, not 7: [6]" — the deterministic temper-0 first roll (`nextInt(100) < 0` unsatisfiable) |
| M8 (N5+vacuous) | ramp post-tame window required to CONTAIN an event 6 | same ramp | `edge_tame2_horse.rs:397` `left: []` `right: [6]` — inside the now-awaited 200-tick window |
| M9 (B3) | standing-guard window 2 required to contain an angry sound | `stock_horse_make_mad_standing_guard` | `edge_tame2_horse.rs:777` failed on the observed SILENCE (window-2 event dump has no `entity.horse.angry` — the makeMad !isStanding() guard, AbstractHorse.java:738-744) |
| M10 (r3) | heal-matrix h0 precondition 53.0 → 54.0 | `stock_horse_food_heal_matrix` | `edge_tame2_horse.rs:648` failed: "got 53" — proves the precondition is live AND the pen3 + frac-summon fixture has zero hidden damage (no inWall, no other source) |
| M11 (r3) | zombie precondition 25.0 → 26.0 | `stock_zombie_horse_tame_and_red_mushroom` | `edge_tame2_horse.rs:952` failed: "got 25" — the fire-resistance fixture yields the exact 25.0 base (trap 17 neutralized) |
| M12 (B4) | wheat heal constant 2.0 → 3.0 | `stock_horse_food_heal_matrix` | `edge_tame2_horse.rs:700` failed: "expected 36, got 35" — the index-9 float proves the heal table is asserted (vanilla heal 2.0 → 35, not 36) |

M10-M12 are the r3 sensitivity additions: they prove the two fixed
preconditions (53.0 / 25.0) and the heal-table row are live assertions,
not vacuous — and that the fixed fixtures produce their exact base values
with zero uncontrolled damage.

### r5 mutants (anchor re-verification + new legs) — 7/7 fresh KILLED

Session 21:12-21:19 (`edge_tame2_r5_mutations.log`, driver
`edge_tame2_r5_mutate.sh`, throwaway copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-tame2-mut`
re-synced to the r5 bytes — SYNC-CMP-OK ×3; a tree diff verified the
copy is byte-identical to the authoring copy EXCEPT the three slice
files, which the driver syncs; gate memused<62000 + swap waiver before
ONE lock acquisition). **All 17 anchors re-verified text-based
count==1 against the r5 bytes before any run.**

Carry-over: M1-M9 + M12 target test logic byte-identical to r4 (the r5
edits are additive scenarios + comment/citation fixes only — tree-diff
verified) → their r4 KILL evidence carries (logs preserved:
`edge_tame2_r4_mutM{1..12}.log`, all RESTORED-CMP-OK ×12). M10/M11 had
to be re-run: their one-line anchors (`(h0 - 53.0)…` / `(h0 - 25.0)…`)
now match TWICE each — the r5 B-3/B-5 scenarios added same-form
assertions — so the anchors were extended (message-line context) and the
mutants freshly run against the r5 bytes.

| # | Mutant (wrong belief) | Witness | Kill evidence (r5, EXIT=101) |
| --- | --- | --- | --- |
| M10 (extended anchor) | heal-matrix h0 precondition 53.0 → 54.0 | `stock_horse_food_heal_matrix` | `edge_tame2_horse.rs:653` failed: "got 53" — the precondition is live and the pen3 + frac-summon fixture has zero hidden damage (13.30 s) |
| M11 (extended anchor) | zombie precondition 25.0 → 26.0 | `stock_zombie_horse_tame_and_red_mushroom` | `edge_tame2_horse.rs:958` failed: "got 25" — the fire-resistance fixture yields the exact 25.0 base (trap 17 neutralized) (12.61 s) |
| M13 (B-2) | post-breeding re-feed expected CONSUMED (slot 2→1) | `stock_llama_breeding_offspring_invariants` | `edge_tame2_llama.rs:1074` `left: 2` `right: 1` — vanilla consumes NOTHING (the parents' age 6000 ≠ 0 blocks the love clause; heal/ageUp/temper gates all skip) (29.11 s) |
| M14 (B-3) | horse love feed #1 expected ZERO 18 | `stock_horse_tamed_food_love_positive` | `edge_tame2_horse.rs:1218` `left: 1` `right: 0`, observed window codes `[18]` — the tamed-flag-only fixture DOES enter love (AbstractHorse.java:479-482) (17.21 s) |
| M15 (B-5 p1) | gate-closed window required to CONTAIN an event 6 | `stock_zombie_horse_jockey_gate_two_phase` | `edge_tame2_horse.rs:1432` failed: "got []" — the Mob-first-passenger gate closure is an observed fact over the 300 awaited ticks (codes1: []); window liveness = the awaited `bulk_steps` + zero-warning build + the run's 31.72 s wall time (sensitivity form per the corrected trap-15/B-6) |
| M16 (B-7) | offspring health range-pin misconception (30.0±1e-4) | `stock_llama_breeding_offspring_invariants` | `edge_tame2_llama.rs:1023` failed: "got 29.28559" — the real settled offspring float, inside [27.75,30] but not at the pin (25.46 s) |
| M17 (B-5 p2) | gate-open window expected SILENT | `stock_zombie_horse_jockey_gate_two_phase` | `edge_tame2_horse.rs:1520` `left: 1` `right: 0`, observed codes `[6]` — the POSITIVE-OBSERVATION kill: the temper-0 roll genuinely fires once the player is the first passenger (and it proves the world was ticking through phase 1 in the same session — the liveness form the corrected trap-15 cites, B-6) (41.91 s) |

All 7 kills are mutant-specific assertion failures with the real
observed value (never a setup panic, timeout, or compile error); every
restore `cmp`-clean (7× RESTORED-CMP-OK). M15/M17 are the
sensitivity/liveness pair for the two-phase gate: M15 proves the phase-1
silence assertion evaluates against the real awaited window; M17 proves
the phase-2 roll is live and observed.

## Stock witness results

**r4: 13/13 PASSED** (`edge_tame2_r4_stock.log`, 2026-12-11 17:42-17:48,
EXIT=0, 314.86 s, `--ignored --test-threads=2`, `VL_REFERENCE_ROOT` =
main checkout, server `.tools/mc-26.3`). Per-witness history:

| Witness | r2 | r3 (targeted) | r4 full |
| --- | --- | --- | --- |
| `stock_horse_guaranteed_tame_after_temper_saturation` | PASS | — | PASS |
| `stock_horse_temper_zero_first_roll_fails_and_ramp_tames` | PASS | — | PASS |
| `stock_horse_food_tag_item_matrix_nine_branches` | PASS | — | PASS |
| `stock_horse_food_heal_matrix` | FAIL (cooldown spacing — fixed) | **PASS r3b** (73.90 s — pen3 + frac summon; precondition 52 → 53.0 exact) | PASS |
| `stock_horse_make_mad_standing_guard` | PASS | — | PASS |
| `stock_zombie_horse_tame_and_red_mushroom` | FAIL (53.0 expectation + inWall — fixed) | **PASS r3d** (59.87 s — fire-resistance fixture + empty-hand ramp; r3b failed leg 2 on sun-burn, r3c on held-food mount block, both root-caused via probe6) | PASS |
| `stock_llama_tame_wheat_saturation_hay_love_and_heal` | PASS | — | PASS |
| `stock_llama_strength_clamp_matrix_and_finalize_spawn_ranges` | PASS | — | PASS |
| `stock_llama_baby_wheat_ageup_boundary` | PASS | — | PASS |
| `stock_trader_llama_tame_inherited` | PASS | — | PASS |
| `stock_llama_tamed_baby_love_isolation` | PASS | — | PASS |
| `stock_trader_llama_despawn_delay_nbt` | PASS | — | PASS |
| `stock_llama_breeding_offspring_invariants` | FAIL (love count 2→3 — fixed) | PASS (`edge_tame2_r3_stock_breeding.log`, EXIT=0) | PASS |

Process #5 individual re-runs (GATE-1: the witnesses whose behavior
changed in r2/r3, one at a time under `--test-threads=1`, fresh
`edge_tame2_r4_stock_indiv_*.log`, 17:48-17:51, driver
`edge_tame2_r4_indiv.log`): **3/3 PASSED** —
`stock_horse_guaranteed_tame_after_temper_saturation` EXIT=0 (62.34 s),
`stock_horse_temper_zero_first_roll_fails_and_ramp_tames` EXIT=0
(70.99 s), `stock_trader_llama_tame_inherited` EXIT=0 (48.26 s). The B2
proof stays inherent in the ramp: its session-2 mount assertion fires
with ZERO extra ticks after the temper-0 ejection (Player.java:845-849
cooldown reset).

**r5 official: 15/15 PASSED** (`edge_tame2_r5_stock.log`, 2026-12-11
21:03-21:09, EXIT=0, **349.80 s**, `--ignored --test-threads=2`,
`VL_REFERENCE_ROOT` = main checkout, server `.tools/mc-26.3`) — the
first fully-green round for the 15-case slice. The 13 r2-r4 witnesses
above are all PASS; the two NEW witnesses are green on their FIRST run
(also in the r5a pre-edit round, 15/15, 337.12 s,
`edge_tame2_r5a_stock.log`):

| New witness (r5) | r5a (pre-edit) | r5 official | r5 individual (1 thread) |
| --- | --- | --- | --- |
| `stock_horse_tamed_food_love_positive` (B-3) | PASS | PASS | PASS — 16.44 s (`edge_tame2_r5_stock_indiv_love.log`, EXIT=0) |
| `stock_zombie_horse_jockey_gate_two_phase` (B-5) | PASS (with the since-dropped conditional sound assertion) | PASS | PASS — 41.58 s (`edge_tame2_r5_stock_indiv_jockey.log`, EXIT=0) |

r5 individual re-runs (REFERENCE.md discipline: ONE stock thread for
the long exact-tick witnesses — the B-5 300-tick structural window;
driver `edge_tame2_r5_indiv.log`, 21:09-21:11): 2/2 PASSED as tabled
above. The breeding witness (`stock_llama_breeding_offspring_invariants`,
now carrying the B-2 + B-7 legs) passed in the official round AND the
r5a round.

## r5 REJECT-fix ledger (2026-12-11)

The r4 scoped REJECT (automated review — `VALIDATION_ENT_BATCH.md`
lines 924/927: B-1..B-7 + R-1..R-8) disposition, item by item:

- **B-1 FIXED**: the `edge_tame2_support` module header's Mount-plumbing
  bullet scoped the 60-tick remount claim to NON-player passengers
  (Player.removeVehicle 845-849 exemption) — the last unscoped copy of
  the false claim (trap 4 + the support contract block were already
  correct).
- **B-2 AUTHORED**: `sc_llama_breeding_offspring_invariants` gained the
  post-breeding re-feed rejection leg (nothing consumed, no eat sound,
  no 18 — the love clause's `getAge()==0` fails on the parents' new age
  6000; `canFallInLove()` is TRUE again after resetLove, so the age
  clause is the SOLE blocker — a mutant dropping it emits a second 18).
- **B-3 AUTHORED**: `sc_horse_tamed_food_love_positive` — the horse
  love-branch POSITIVE leg (`{Tame:1b}` NBT, no owner needed) + the
  full-rejection second feed.
- **B-4 FIXED**: the "Not yet covered" ownership record now states the
  truth — only the LLAMA breeding leg is covered here; horse/donkey/mule
  breeding is an UNOWNED GAP (`edge_breed_breeding.rs` has zero equine
  refs — validator-grep-verified), with source-verified candidate facts
  for a future author (canParent 855-857, canMate 188-190, mule cross
  194-201, variant/markings inheritance, setVariantAndMarkings 92-94)
  and the zombie-horse impossibility (canFallInLove FALSE 122-125).
- **B-5 AUTHORED**: `sc_zombie_horse_jockey_gate_two_phase` — phase 1
  (Mob passenger → gate CLOSED → structural silence over 300 awaited
  ticks) + phase 2 (passenger removed → mount → gate OPEN →
  deterministic temper-0 EntityEvent 6 + ejection). The failed roll's
  ANGRY SOUND is deliberately NOT asserted: makeMad is guarded by
  `!isStanding()` (AbstractHorse 738-744) and RandomStandGoal (interval
  400 — AbstractHorse override 423-426, NOT the Mob base 80 /
  Mob.java:313-315) sets the standing flag independently, so
  the sound is a CONDITIONAL vanilla outcome (asserting it would be a
  wrong expectation — the r5a pre-edit run passed by luck); the
  deterministic core (mount packet + 6 + no 7 + ejection; the 6 broadcast
  at goal tick 76 is unconditional on the failing branch) carries the
  subject. Fixture deviation documented: NoAI sheep passenger instead of
  the validator's zombie hint (a daylight zombie jockey sun-burns —
  passengers are fully ticked and burnUndead is ungated by NoAI — and
  would target players); the living-zombie variant is recorded in "Not
  yet covered" with the full source chain.
- **B-6 FIXED**: trap 15 + the M6 row reworded — `left: []` mutant
  kills prove assertion SENSITIVITY, not window liveness; liveness =
  the awaited `bulk_steps` + the zero-warning build + r5's
  positive-observation mutants (M17 kills on an observed 6).
- **B-7 AUTHORED**: the offspring MAX_HEALTH range leg — settled
  index-9 health ∈ [27.75, 30] with the full createOffspringAttribute
  880-903 derivation in the VANILLA block (parents 53→clamp 30, margin
  2.25, range 4.5, babyQuality ∈ [-0.5,0.5), reflection fold,
  onAttributeUpdated clamp at the first tick refresh).
- **R-1 FIXED**: the file-list headers (horse "3"→8, llama "4"→7 dual
  scenarios) + the registration count (15 dual / 30 registered) + the
  defect-table count (all 15 SmolMC tests).
- **R-2 FIXED**: the stale despawn wording (llama.rs trader LIMITS +
  support.rs TraderLlama block + the doc mechanism entry) — the
  DespawnDelay BRANCH is covered (`trader_llama_despawn_delay_nbt`);
  only the 47999 default is not waited out.
- **R-3 RECORDED (no code change)**: the B4 range-pin nuance — the heal
  matrix pins its base with the exact 53.0 precondition + exact
  per-item floats; the no-NBT randomization [15,30] remains a range
  (per-seed invariant). Recorded for the record; nothing to fix.
- **R-4 FIXED**: citation drift — spawnChildFromBreeding 211-222→215-224,
  finalizeSpawnChildFromBreeding 224-235+/226-241→226-242, canFallInLove
  178-179→178-180 (llama.rs ×2 + support.rs), createOffspringAttribute
  880-899→880-903, setBaby 213-219→219-220, plus fixes found while
  re-verifying for B-3/B-5: the heal gate 499-502→493-496 (horse.rs doc
  block), finalizeSpawn jockey 136-148→136-149, and the zombie-horse
  food-mount-block citations Horse.mobInteract 171-173→
  ZombieHorse.mobInteract 159-161 (×2 — the r4 comments cited the Horse
  class for a ZombieHorse behavior; same shape, wrong class).
- **R-5 FIXED**: the skeleton-horse framing — `SkeletonHorse
  .mobInteract` 176-177 returns PASS while untamed → no mount/feed path
  → the crazy goal is UNREACHABLE via interaction (registered but
  gated out); the old "its taming path is the shared goal" claim
  overstated reachability.
- **R-6 FIXED**: the "Not yet covered" list gained the tempt-goal follow
  (TemptGoal 34-51/56-64/67 + the family registrations), the zombie-horse
  persistence/despawn facts (interact 57-61, removeWhenFarAway 63-66 ≡
  Mob base 745-747, checkDespawn 754-768), the zombie-horse breeding
  impossibility (canFallInLove FALSE 122-125), the age-lock facts
  (canAgeUp 210-213 + CANNOT_BE_AGE_LOCKED tag), the tamed secondary-use
  inventory (AbstractHorse.mobInteract 677-679 — unreachable: the
  harness writes usingSecondaryAction=false), the natural jockey spawn
  (finalizeSpawn 135-149 + IRON_SPEAR 143), the dual-passenger ordering
  (addPassenger 2736-2752 — not exercisable: the isVehicle mount gates)
  and the living-zombie-jockey variant (the passenger-tick/burn chain).
- **R-7 NOTED (coordinator-level)**: the "zombie_horse ×14" brief
  ambiguity — an artifact of the batch brief's numbering, not a slice
  file; nothing to change in the slice.
- **R-8 NOTED**: rustfmt/SHA re-runnability — the validator had no
  shell; this round's logs (edge_tame2_r5_*) carry every exit code +
  SHA + line count so a shell-having validator can re-run
  `rustfmt --edition 2024 --check` + `shasum -a 256` independently.

Additional r5 source facts discovered while authoring (all verified in
`unz/`, all recorded in the mechanism inventory): the passenger tick
chain (tickNonPassenger/tickPassenger 859-901 + rideTick 2612-2618 —
passengers get commonTick + FULL tick via rideTick when in
entityTickList), addFreshEntityWithPassengers (ServerLevelAccessor
14-16 — passengers are level entities: AddEntity + tick + selector),
the isVehicle mount gates (ZombieHorse.mobInteract:155 /
AbstractHorse.mobInteract:676), the death-cleanup chain (setRemoved
4364-4375 → stopRiding → removePassenger 2722), the player-index-0
insertion (addPassenger 2746), the initial passenger sync
(ServerEntity.lastPassengers empty 79 + sendChanges 102-107), the packet
order (= getPassengers order, ClientboundSetPassengersPacket 16-22),
canBeSeenAsEnemy 993-995 (invulnerability, not game mode), the NoAI
gates (isEffectiveAi → serverAiStep only — burnUndead ungated),
checkDespawn 754-768, the horse love-clause form (`!isInLove()`, no
owner check) vs the llama's (`canFallInLove()`), canParent 855-857,
Horse.canMate/getBreedOffspring 188-232, TemptGoal 34-67, ZombieHorse
canFallInLove/canAgeUp/canBeLeashed/canUseSlot, SkeletonHorse
.mobInteract 176-177, and the CANNOT_BE_AGE_LOCKED tag membership.

## Harness issues and requests

The slice otherwise uses the existing harness surface (`until`,
`await_event*`, `set_passengers_events` from `edge_ride_support`,
`out::interact/player_input/client_tick_end`, `Cmd` reply keys; the
`Cb::Other` SetPassengers decode path is the established one
(`edge_ride_support`/`edge_persist_support`). One shared-helper defect
was found and routed around locally (trap 14):

**REQUEST (minimal shared patch, for the coordinator — not applied by
this slice)**: `edge_breed_support::summon_wait` and
`edge_drops_support::summon` both format
`summon minecraft:{kind} {x} {y} {z} {nbt}` unconditionally, so an empty
`nbt` leaves a trailing space that BOTH backends reject with
`command.unknown.argument`. Evidence: `edge_tame2_probe_run.log`
(2026-12-11) — ROW1/5/6/7 (trailing space) fail while ROW3 (identical
command without the space) succeeds; vanilla side
`Commands.getParseException` (Commands.java:510-512 →
`BUILT_IN_EXCEPTIONS.dispatcherUnknownArgument()`), SmolMC side
`commands/dispatch.rs` `ParseResults::exception` (`cursor < input.len()`
→ failure). The pre-2026-12-10 `ent-edge_spawn` copy's
`edge_spawn_support::summon_cmd` (lines 417-421) already branched on
`nbt.is_empty()` and avoided this — the current shared helpers lost that
branch. Proposed two-line-per-helper patch (identical shape in both):

```rust
let command = if nbt.is_empty() {
    format!("summon minecraft:{kind} {} {} {}", pos[0], pos[1], pos[2])
} else {
    format!("summon minecraft:{kind} {} {} {} {nbt}", pos[0], pos[1], pos[2])
};
```

Until that lands, new slices should use a trimming local wrapper (this
slice: `edge_tame2_support::summon_wait_trim`). Any existing stock test
calling the shared helpers with an empty `nbt` would hit the same red;
a grep of the current suite found only `edge_spawn_summon.rs:274` using
an empty nbt, and it goes through the older branching helper, so no
existing witness is currently red from this.

**NOTE (r3, trap 16 — vanilla behaviour, not a harness bug)**: the same
shared helpers (and ANY `format!`-built command from f64 coordinates)
carry the centre-correction hazard: Rust prints `3.0f64` as `"3"`, and
vanilla adds +0.5 to `.`-less absolute x/z literals
(WorldCoordinate.java:22-40 + Vec3Argument.java:31-33 +
SummonCommand.java:43). The r3 heal matrix and zombie horse were both
silently shifted half a block and took `minecraft:in_wall` damage from
the shifted eye box touching a wall. This slice's geometry-sensitive
fixtures now go through `edge_tame2_support::summon_wait_frac` (appends
`.0` to `.`-less literals). A coordinator patch for the shared helpers
could apply the same `frac_coord` shaping — but it changes where entities
land for every existing integer-position caller, so it needs its own
audit, not a drive-by.

## STATUS

All 15 dual cases (15 SmolMC + 15 stock witnesses) are **gate-1
validated — ACCEPT (automated review, 2026-12-11)**; integrated in
`8477841`. Four-gate record: gate-1 source ACCEPT (fresh non-author
validator; r4 full re-audit REJECT B-1..B-7 → r5 fix cycle → delta
re-audit ACCEPT_WITH_RESIDUALS blocking EMPTY; LOW-1..4 comment/
assert-message folds applied at integration with strip-diff code-identity
proof); gate-2 integrated-tree 0/15/15 rc=101 uniform ENT-edge_tame2-01
mask; gate-3 stock 15/15 349.80s + individual re-runs; gate-4 mutations
17/17 anchors + 7/7 fresh kills + validated carry reasoning. Equine
breeding recorded as named unowned gap G22 (coverage ledger). Prior
disposition: r5 = the post-scoped-REJECT fix cycle — B-1..B-7 + R-1..R-8
dispositioned in the ledger section. Staging provenance:
local staging directory (manifest `edge_tame2_r5_staging.txt`; the
r4 manifest `edge_tame2_staging.txt` preserved); the coordinator
integrated the four files + the additive `mod.rs` block (blank line +
`mod edge_tame2_support; mod edge_tame2_horse; mod edge_tame2_llama;`)
appended after the live tail in `8477841` — at integration the tail
already carried the committed edge_ai_goals2 + edge_proj3 blocks; the
three additive blocks coexist without touching each other.

Final r5 round (2026-12-11, `edge_tame2_r5_session.log` +
`edge_tame2_r5_indiv.log` + `edge_tame2_r5_mutations.log`; pre-edit
r5a round `edge_tame2_r5a_*` preserved):

- **Stock witnesses: 15/15 PASS** against vanilla 26.3 (EXIT=0,
  **349.80 s**, `--ignored --test-threads=2`) — the first fully-green
  round for the 15-case slice; both new witnesses green on their FIRST
  run; single-thread individual re-runs 2/2 PASS (jockey 41.58 s, love
  16.44 s — the REFERENCE.md one-thread discipline for the long
  exact-tick witness).
- **SmolMC shard: 15/15 red at the summon step** — the documented setup
  mask ENT-edge_tame2-01 (MobKind roster of 6), 15×
  `commands.summon.failed` + 15× the cmd-helper panic
  (edge_drops_support.rs:193), identical failure class to r2/r4; the
  stock witnesses carry the full contract.
- **Mutations: 17/17 anchors verified** (text-based count==1 against
  the r5 bytes); **7/7 fresh KILLED** on real observed values
  (M10/M11 extended-anchor re-runs + M13-M17 new legs — including the
  B-7 offspring float 29.28559 and the M17 positive-observation 6),
  every restore `cmp`-clean (7× RESTORED-CMP-OK); M1-M9/M12 carry their
  r4 kills (target logic byte-identical, anchors re-verified).
- Build: 30 tests registered, EXIT=0. rustfmt `--edition 2024` clean +
  `--check` stable; the build log carries ZERO warnings (the trap-15
  liveness chain for the awaited windows).
- The B-5 angry-sound assertion was DROPPED before the official round:
  makeMad's `!isStanding()` guard (AbstractHorse 738-744) + the
  independently-armed RandomStandGoal (interval 400 — AbstractHorse override 423-426, NOT the Mob base 80 /
  Mob.java:313-315) make the sound a CONDITIONAL vanilla outcome — asserting it
  would be a wrong expectation (the r5a run passed by luck). This is a
  correctness fix, NOT a weakening: no unconditional vanilla guarantee
  ever backed that assertion; the deterministic core (mount packet +
  exactly one 6 + no 7 + ejection) carries the subject, and M15/M17
  prove both phases.

No expectation was weakened, no test skipped or `#[ignore]`d on the
SmolMC side (the 15 ignored entries are the documented opt-in stock
witnesses), no main-checkout edit (the concurrent edge_ai_goals2
session's main-checkout changes are NOT mine — verified: my slice
files/doc are absent from main and my mod.rs block is copy-local), no
commit/push, shared harness untouched (the trailing-space patch remains
PROPOSED only). The mutation controls ran in the throwaway copy
re-synced to the r5 bytes (SYNC-CMP-OK ×3).
