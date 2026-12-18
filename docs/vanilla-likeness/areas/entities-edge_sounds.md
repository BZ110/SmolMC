# Entities edge slice: `edge_sounds` — mob sound-id membership vs the species sound-variant registries (coverage-ledger G16 / M126)

Slice: `edge_sounds` (G16 "Sound-variant selection" — ledger gap M126:
"spawned mob ambient-sound id ∈ species variant registry; bounded
invariant"). Mode: EXPAND/AUDIT (tests only; no production, no shared
harness, no existing-test edits). Copy: isolated working copy created from
main via `scripts/vanilla_likeness/isolated_copy.sh ent-sounds`, `unz/`
symlinked read-only, build cache an APFS clone of a recent compatible
target. All tests are **gate-1 validated — two-round review + fix round +
fold + light re-audit: FOLD ACCEPTED (automated review, 2026-12-12)**; see
STATUS below.

## Scope

The slice's core research question: for the six SmolMC-summonable kinds
(cow, pig, sheep, zombie, skeleton, creeper), which sound events exist in
26.3, how are ids selected (fixed vs variant registry), and what does the
server actually put on the wire — on stock vanilla and on SmolMC?

1. **Sound-surface map** (below): every sound class of the six kinds with
   `unz/` citations — ambient/hurt/death/step ids plus the pig EAT slot
   (the fifth `PigSoundSet` field), the cow/pig sound-variant registries,
   volume/source/pitch rules, and SmolMC's actual emission surface
   (`crates/sessions/src/replication/`).
2. **Bounded-invariant tests** (single-RNG-exact outcomes excluded per the
   ledger): ambient id ∈ species set AND consistent with the variant the mob
   drew (synched metadata oracle); hurt/death ids likewise; exact volume
   (cow 0.4 vs 1.0) and source category (NEUTRAL/HOSTILE); pitch range
   (0.8, 1.2) for voice sounds, exact (1.0, 0.15) for steps; the creeper
   ambient negative with a same-scenario hurt control; the post-hurt ambient
   interval [t+82, t+1081] impossible/guaranteed bands; deterministic
   variant forcing via `/data merge` (stock) with exact ids + the dirty
   metadata row; the pig baby sound set; the pig EAT slot per drawn
   variant + the baby set, fed via `ServerboundInteractPacket` with a
   carrot (T8).
3. **Partially overlapping** (existing coverage, re-asserted ADDITIVELY —
   the same rows with stronger field contracts, no conflicting expectation):
   first ambient sound of a fresh mob (`edge_ai_ambient`, 1020-tick bound,
   `entity.zombie.ambient` — T1 re-asserts the zombie row with the
   variant-registry membership contract); sheep hurt/death properties
   (`combat/mobs.rs` — T2/T3 re-assert the sheep rows); zombie hurt + Silent
   contrast (`edge_spawn_nbt.rs`); creeper primed sound context
   (`edge_ai_swell`, `edge_targets_creeper`); fishing cast/retrieve sounds
   (`entities/fishing`); block/player sound contracts (`world/feedback`,
   `combat/edge_audit_sounds`).

## Sound-surface map (deliverable)

### A. Per-kind event ids and fields (all from `unz/`)

| kind | ambient | hurt | death | step | makeSound volume | source | voice pitch |
| --- | --- | --- | --- | --- | --- | --- | --- |
| cow | `entity.cow.ambient` / `entity.cow_moody.ambient` (variant) | variant `.hurt` | variant `.death` | variant `.step` (0.15/1.0) | **0.4** (`AbstractCow.getSoundVolume:84-86`) | NEUTRAL 6 | (0.8, 1.2) |
| pig | adult: `entity.pig.ambient` / `entity.pig_mini.ambient` / `entity.pig_big.ambient`; baby: `entity.baby_pig.ambient` | same pattern | same pattern | adult: `entity.pig.step` SHARED for all variants; baby: `entity.baby_pig.step` (0.15/1.0) | 1.0 | NEUTRAL 6 | (0.8, 1.2) |
| sheep | `entity.sheep.ambient` (`Sheep.java:204`) | `entity.sheep.hurt` (`:209`) | `entity.sheep.death` (`:214`) | `entity.sheep.step` (`:220`, 0.15/1.0) | 1.0 | NEUTRAL 6 | (0.8, 1.2) |
| zombie | `entity.zombie.ambient` (`Zombie.java:312`) | `.hurt` (`:317`) | `.death` (`:322`) | `.step` (`:326`, `:339-341`, 0.15/1.0) | 1.0 | HOSTILE 5 (`Monster.java:37-40`) | (0.8, 1.2) |
| skeleton | `entity.skeleton.ambient` (`Skeleton.java:74`) | `.hurt` (`:79`) | `.death` (`:84`) | `.step` (`:89`, via `AbstractSkeleton.playStepSound:101-103`, 0.15/1.0) | 1.0 | HOSTILE 5 | (0.8, 1.2) |
| creeper | **NONE** (`Mob.getAmbientSound:411-413` returns null; `Creeper` never overrides) | `entity.creeper.hurt` (`Creeper.java:166`) | `entity.creeper.death` (`:171`) | **no species step** (no override; `Entity.playStepSound:1574-1578` default plays the BLOCK's step sound) | 1.0 | HOSTILE 5 | (0.8, 1.2); primed: `entity.creeper.primed` 1.0/**0.5** (`Creeper.java:140`) |

Mechanics behind the table:

- **Ambient trigger** — `Mob.baseTick` (`Mob.java:322-333`):
  `if (isAlive && random.nextInt(1000) < ambientSoundTime++) { reset; playAmbientSound(); }`.
  A fresh entity's counter starts at 0 → first possible fire at baseTick 2,
  **guaranteed by baseTick 1001**. `playAmbientSound` → `makeSound(getAmbientSound())`
  (`Mob.java:317-319`) → `playSound(event, getSoundVolume(), getVoicePitch())`
  (`LivingEntity.java:1561-1565`).
- **Hurt** — `LivingEntity.hurtServer` full-damage branch → `Mob.playHurtSound`
  which FIRST resets the ambient counter to `-getAmbientSoundInterval()`
  (`Mob.java:313-315,336-343`), then `makeSound(getHurtSound(source))`.
  The interval is **species-dependent**: zombie/skeleton/creeper → **-80**
  (`Mob` base :313-315; no definer on the `Monster` chain), cow/pig/sheep →
  **-120** (`Animal.getAmbientSoundInterval`, `Animal.java:126-129`;
  `Cow→AbstractCow→Animal`, `Pig→Animal` :67, `Sheep→Animal`). Post-hurt
  ambient: hostile — impossible in t+1..t+81 (counter ≤ 0), first possible
  t+82 (roll 0, p=1/1000), **guaranteed by t+1081** (counter 1000);
  Animal-kind — impossible in t+1..t+121, first possible t+122,
  **guaranteed by t+1121**. T6 asserts the hostile band (zombie).
- **Death** — lethal hit: `makeSound(getDeathSound())` + `die` →
  `broadcastEntityEvent(3)` (`LivingEntity.java:1331-1338`). The
  EntityEvent-3 handler (`handleEntityEvent` case 3,
  `LivingEntity.java:2201-2204`) plays the same id with an inline
  `(r1-r2)*0.2+1.0` pitch — note it has NO baby offset (+1.0 vs
  `getVoicePitch`'s +1.5). The `/kill` server path is NOT that handler:
  `KillCommand.kill:33-45` → `LivingEntity.kill:319-322` →
  `hurtServer(genericKill, Float.MAX_VALUE)` → the dead branch
  `:1331-1338` → `makeSound(getDeathSound())` (voice pitch).
- **Pitch** — `getVoicePitch` (`LivingEntity.java:2457-2458`, one ternary):
  `(r1 - r2) * 0.2 + 1.0`, `nextFloat() ∈ [0,1)` ⇒ strictly inside
  (0.8, 1.2) for adults; babies +1.5 ⇒ (1.3, 1.7) — summonable with
  `{Age:-24000}` (= `getBabyStartAge`, `AgeableMob.java:260-262`; the T5/T8
  baby pattern, trap 11).
- **Volume** — `makeSound` uses `getSoundVolume()`: 0.4 ONLY for the cow
  (`AbstractCow.java:84-86`); every other kind 1.0
  (`LivingEntity.java:2454-2456`). Step sounds bypass it (explicit 0.15/1.0).
- **Source** — animals NEUTRAL = 6 (`Entity.java:4037-4039` default);
  monsters HOSTILE = 5 (`Monster.java:37-40`); ordinals per
  `SoundSource.java` declaration order.
- **Step cadence** — `Entity.applyMovementEmissionAndPlaySound`
  (`Entity.java:948-975`): `moveDist += horizontal * 0.6`; fires on a
  non-air supporting block while `onGround` once `moveDist > nextStep`
  (initial 1.0 at `Entity.java:310`; then `(int)moveDist + 1`,
  `Entity.java:1356-1358`) ⇒ one step per ~1.67 blocks walked.
- **EAT (pig — the fifth `PigSoundSet` field)** — `PigSoundVariant.java:26`
  declares the five-field record (ambient/hurt/death/step/**eat**); adult
  sets register `entity.{soundEventIdentifier}.eat` per variant
  (`SoundEvents.java:2005`), the baby set uses `PIG_EAT_BABY` =
  `entity.baby_pig.eat` (`SoundEvents.java:1259`, used at `:2006`).
  Reachability: `Pig.isFood:279-281` (PIG_FOOD = carrot/potato/beetroot,
  `VanillaItemTagsProvider.java:160`) → `Pig.mobInteract:185-205` →
  `Animal.mobInteract:144-174` → `playEatingSound` at `:156` (adult love
  branch `age==0 && canFallInLove`) or `:164` (`canAgeUp` branch) →
  `Pig.playEatingSound:174-177` → `makeSound(getSoundSet().eatSound())` →
  volume 1.0, source NEUTRAL 6, voice pitch. Baby-shape caution: the feed
  branch is gated on `canAgeUp()` = `isBaby && !isAgeLocked`
  (`Animal.mobInteract:161`, `AgeableMob.java:225-227`) — an `AgeLocked:1b`
  baby NEVER eats (probe shape 4: zero sounds); use `{Age:-24000}` (no
  growth race; feeding keeps the age negative:
  `getSpeedUpSecondsWhenFeeding`, `AgeableMob.java:277-279` +
  `ageUp`, `:116-126`). Probe evidence: `sounds_probe4.log` (all four
  shapes).
- **Packet** — `ClientboundSoundPacket` (`network/protocol/game/`):
  sound holder (registry id, or 0 + inline identifier + optional fixed
  range), SoundSource enum, `pos = (int)(coord * 8.0)` triple, volume,
  pitch, seed. Broadcast range `SoundEvent.getRange` = 16 blocks for
  volume ≤ 1 (`SoundEvent.java:40-41`); recipients = players in range
  (`ServerLevel.playSeededSound:1117-1127` → `PlayerList.broadcast`).
- **Variant registries** — `Registries.COW_SOUND_VARIANT`
  (`Registries.java:257`) / `PIG_SOUND_VARIANT` (`:275`); entries
  bootstrapped `classic, moody` / `classic, big, mini`
  (`CowSoundVariants.bootstrap`, `PigSoundVariants.bootstrap`). Ids built by
  `SoundEvents.registerCowSoundVariants/registerPigSoundVariants`
  (`SoundEvents.java:1990-2010`): `"entity." + <set id> + "." + <slot>`,
  pig adult step slot = shared `PIG_STEP`, baby sets = fixed
  `entity.baby_pig.*` (`SoundEvents.java:1257-1261`). Selection:
  `Cow.finalizeSpawn:79-84` / `Pig.finalizeSpawn:334-337` →
  `pickRandomSoundVariant(registryAccess, level.getRandom())` =
  `Registry.getRandom` (uniform). `/summon` runs `finalizeSpawn`
  (`SummonCommand.java:73`) AFTER NBT load (`:62`) — so summon NBT cannot
  pre-select the variant. The drawn variant is synched entity data
  (cow index 19, pig index 20 — `edge_sync_types.rs` index map); pairing
  sends NON-DEFAULT values only (`SynchedEntityData.getNonDefaultValues:103-118`,
  `DataItem.isSetToDefault` vs the define-time value), and CLASSIC is the
  define-time default (`Cow/Pig.defineSynchedData`) ⇒ **absent index =
  classic; present Holder = that exact variant**. `/data merge entity`
  re-runs `readAdditionalSaveData` (`EntityDataAccessor.java:49`) and can
  force a variant after the draw (nothing re-randomises afterwards).

### B. SmolMC emission surface (observed in `crates/sessions/src/`)

- `replication/mobs.rs` `hurt_mob`: `minecraft:entity.{prefix}.hurt` on the
  first (fresh) hit and `minecraft:entity.{prefix}.death` on death, via
  `sim_mob_sound(pos, name, hostile, 1.0)` — **volume 1.0 and pitch 1.0
  hardcoded**; prefix from `MobKind::sound_prefix` (fixed classic ids only:
  cow/pig/sheep/zombie/skeleton/creeper — no variant model).
- `replication/entities.rs` `sim_mob_sound`/`sim_sound_near`: 16-block
  delivery (`dist_sq < 256`) matching `SoundEvent.getRange`;
  `protocol-777/src/pvp.rs` `mob_sound`: source 5 (hostile) / 6 (neutral) —
  ordinals match `SoundSource`; `positioned_sound`: `(v * 8.) as i32`
  matches `ClientboundSoundPacket` quantisation; inline sound name
  (varint 0 + identifier + optional range) matches the holder codec.
- `replication/mobs.rs`: `entity.creeper.primed` (pitch 0.5) and
  `entity.skeleton.shoot` exist; `mobs/husbandry.rs` `mob_interact:158-217`:
  `entity.cow.milk`, `entity.sheep.shear`, sheep dyeing (`item.dye.use`) —
  and **NO food branch**: a carrot/potato/beetroot on a pig exits at the
  coat guard — `let Some(coat) = &mob.coat else { return false }`
  (`husbandry.rs:188-189`; a pig's `coat` is `None`: `mobs.rs:442`
  `(kind == MobKind::Sheep).then(...)`; `:197-202` are the SHEEP
  dye-validity guards, unreachable for a pig) — so **EAT: absent** (the
  T8 twin is a designed MISSING red, ENT-edge_sounds-05). The interact
  packet itself is accepted end-to-end (inbound stub `lib.rs:3146-3152` →
  decode `pvp.rs:203-213` → dispatch `combat.rs:4440-4452`), so this is
  NOT a setup mask.
- **AMBIENT: absent** — no ambient-sound emission anywhere in
  `crates/sessions/src/` (grep-verified). **STEP: absent.** **EAT: absent**
  (see above). Sound-variant registries: absent (classic ids only). Cow
  volume: 1.0 vs vanilla 0.4. Hurt/death pitch: fixed 1.0 (inside the
  vanilla range, randomisation absent — wire-invisible under bounded pitch
  assertions).

## Files and registration

New files only (prefix `edge_sounds_`), registered in the copy's
`crates/sessions/src/vanilla_likeness/entities/mod.rs` (suite owner adds in
main):

```rust
mod edge_sounds_support;
mod edge_sounds_matrix;
mod edge_sounds_variants;
mod edge_sounds_cadence;
```

| File | Contents |
| --- | --- |
| `edge_sounds_support.rs` | id tables per kind/slot (with variant unions, incl. the pig EAT slot), variant-registry metadata oracle (index 19/20 + registry resolution), `SoundHit` decoding (registry id OR inline name), position de-quantisation, pitch-range helper |
| `edge_sounds_matrix.rs` | T1 ambient membership + creeper negative; T2 hurt matrix; T3 death matrix; T7 zombie step; T8 pig eat per variant set + baby set (all `dual!`) |
| `edge_sounds_variants.rs` | T4 cow forced variant via `/data merge`; T5 pig forced variant + baby sound set (`dual!`; stock-carried, SmolMC selector mask) |
| `edge_sounds_cadence.rs` | T6 post-hurt ambient interval [t+82, t+1081] (`dual!`; the long exact-tick witness) |

Registered test names (8 duals = 16 tests, 8 ignored stock witnesses):

- `ambient_ids_match_the_species_variant_registry_and_the_creeper_has_none`
- `hurt_sound_ids_match_the_species_variant_registry`
- `death_sound_ids_match_the_species_variant_registry`
- `zombie_step_sound_rides_the_chase_at_volume_015_pitch_1`
- `pig_eat_sound_matches_the_variant_set`
- `cow_sound_variant_forced_via_data_merge_drives_every_sound_id`
- `pig_sound_variant_forced_and_baby_pig_uses_the_baby_set`
- `ambient_after_hurt_is_impossible_before_82_and_guaranteed_by_1081`

## Coverage matrix

| # | Mechanic (source) | Scenario | Backends | Expected SmolMC | Expected stock |
| --- | --- | --- | --- | --- | --- |
| T1 | ambient membership + variant oracle + creeper negative (`Mob.baseTick`, `AbstractCow/Pig.getAmbientSound`, `Mob.getAmbientSound:411`) | 5-kind ring + creeper in reach, 1 hurt control, 1020-tick window | dual | **red MISSING** (no ambient at all; control + creeper-negative rows pass) | green |
| T2 | hurt membership + properties (`LivingEntity.hurtServer` → `Mob.playHurtSound`) | 6 kinds at reach, one bare-hand hit each | dual | pig/sheep/zombie/skeleton/creeper green; **cow red DISCREPANCY** (volume 1.0 vs 0.4) | green |
| T3 | death membership + properties (lethal branch, EntityEvent 3) | Strength-amplified sword kill per kind (first hit lethal on SmolMC)| dual | all green except **cow red** (volume) | green |
| T7 | zombie step while chasing (`Zombie.playStepSound`, `Entity.java:948-975`) | survival player, zombie 8 blocks east, 120-tick window; R2: walked-≥1.67 trigger PROVEN in-scenario (MoveEntity deltas @1/4096 + EntityPositionSync) before the existence row | dual | **red MISSING** (no step emission; smol3 PROVES 7.016 blocks walked) | green (acquisition roll bound documented) |
| T4 | forced cow variant (`/data merge` → `Entity.load` → index 19 dirty row → exact ids, volume 0.4) | summon → oracle → merge to other variant → ambient/hurt/death | dual | **red setup mask** (selector: players only; ENT-edge_sync-02 family) + no variant model | green |
| T5 | forced pig variant + baby set (`Pig.getSoundSet:304-306`, `SoundEvents.java:2000-2010`) | adult merged + `Age:-1,AgeLocked:1b` baby (plain `Age:-1` grows up in one tick — trap 11), shared 1080-tick window | dual | **red setup mask** (same) | green |
| T6 | post-hurt ambient interval (`Mob.java:336-343` reset; zombie HOSTILE interval -80 → bands [t+1,t+81] impossible / t+1081 guaranteed; cow/pig/sheep would be -120 → [t+1,t+121]/t+1121 — `Animal.java:126-129`) | NoAI zombie punched, per-tick stepping ×1081 | dual | **red MISSING** (guaranteed band never reached) | green (long exact-tick witness) |
| T8 | pig EAT slot per variant set + baby set (`PigSoundVariant.java:26` five-field record, `SoundEvents.java:2005-2006`, `:1259`; reachability `Pig.isFood:279-281` → `Pig.mobInteract:185-205` → `Animal.mobInteract:144-174` → `playEatingSound:156/164` → `Pig.playEatingSound:174-177`) | carrot hotbar → adult INTERACT (oracle variant) → `{Age:-24000}` baby INTERACT (baby-flag pairing evidence; trap 13: AgeLocked babies cannot eat) | dual | **red MISSING** (ENT-edge_sounds-05: `mob_interact` has no food branch; eat rows `got 0`; baby precondition = no age model — NOT a setup mask: interact accepted end-to-end) | green (94.78s run) |

## Defects (SmolMC side)

Confirmed by the isolated-copy shard runs (`sounds_smol1.log` first run,
`sounds_smol2.log` post-T4/T5-fix re-run, `sounds_smol3.log` fix-round
re-run with T8 — 8/8 failed in smol3, every failure is an expected red;
classes per AUTHORING §6):

| ID | Class | Test(s) | Vanilla expectation (source) | Observed on SmolMC | Repro |
| --- | --- | --- | --- | --- | --- |
| ENT-edge_sounds-01 | MISSING | T1 (`ambient_ids_...`), T6 (`ambient_after_hurt_...`) | ambient `ClientboundSoundPacket` per the `Mob.baseTick` cadence (`Mob.java:322-333`), interval reset `-getAmbientSoundInterval()` on hurt (`Mob.java:336-343`; -80 hostile / -120 cow-pig-sheep — `Animal.java:126-129`) | no ambient sound of ANY kind in a 1020-tick window (5 species rows) and none in the post-hurt [t+1, t+1081] band; the creeper hurt control and the creeper negative rows pass | `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_sounds_matrix::ambient` |
| ENT-edge_sounds-02 | DISCREPANCY | T2/T3 cow rows (also T4 if its mask lifts) | cow sound volume 0.4 (`AbstractCow.getSoundVolume:84-86`) | `pvp::mob_sound` hardcodes volume 1.0 for every mob sound (`protocol-777/src/pvp.rs:820-823`, fed by `sim_mob_sound`/`sim_send_sound`, `replication/entities.rs:292-320`); every other field of every other species is correct (ids, sources 5/6, pitch 1.0 ∈ (0.8,1.2), positions) | same filter, cow row |
| ENT-edge_sounds-03 | MISSING | T7 (`zombie_step_sound_...`) | zombie step sounds while walking (`Zombie.playStepSound:339-341`, 0.15/1.0) | the zombie demonstrably moves (`MoveEntity` packets in the window) but emits no step sound | step filter |
| ENT-edge_sounds-04 | MISSING | T4/T5 (variant forcing) | sound-variant registries + `/data merge` forcing + metadata index 19/20 | no variant model (classic ids only); the merge target fails with `argument.entity.notfound.entity` (entity selectors match players only — ENT-edge_sync-02 family), so the SmolMC twin is a setup mask and the stock witnesses carry the contract | variant filters |
| ENT-edge_sounds-05 | MISSING | T8 (`pig_eat_sound_...`) | pig EAT slot: `Pig.isFood:279-281` (PIG_FOOD = carrot/potato/beetroot, `VanillaItemTagsProvider.java:160`) → `Pig.mobInteract:185-205` → `Animal.mobInteract:144-174` → `playEatingSound:156/164` → `Pig.playEatingSound:174-177` → variant-set `eatSound` (`PigSoundVariant.java:26`, `SoundEvents.java:2005-2006`) | `mob_interact` (`replication/mobs/husbandry.rs:158-217`) has NO food branch — a carrot on a pig exits at the coat guard, `let Some(coat) = &mob.coat else { return false }` (`husbandry.rs:188-189`; a pig's `coat` is `None`: `mobs.rs:442`; `:197-202` are the sheep-only dye-validity guards). NOT a setup mask: the interact packet is accepted end-to-end (inbound stub `lib.rs:3146-3152` → decode `pvp.rs:203-213` → dispatch `combat.rs:4440-4452`), the carrot fixture works (`ids.rs:1673`), pigs are summonable — the twin fails on the eat-existence rows themselves (`entity.pig.eat got 0`; baby precondition: no age model, pairing carries health only; `entity.baby_pig.eat got 0`) | T8 filter |

Residual (wire-invisible, documented): SmolMC hurt/death pitch is fixed 1.0
instead of `(r1-r2)*0.2+1.0` — inside the vanilla range, so bounded pitch
assertions cannot see the missing randomisation.

## Traps found while tracing

1. **`/summon` NBT cannot pre-select the sound variant**: `SummonCommand`
   loads NBT first (`:62`) then `finalizeSpawn` re-draws (`:73`,
   `Cow.finalizeSpawn:83`). Only `/data merge` after the draw forces it.
2. **Pairing carries non-default values only**: a classic cow has NO index
   19 row, yet a SetEntityData packet may exist for other indices (health).
   Absence of the index = classic; presence of the packet ≠ variant drawn.
3. **The creeper negative is not an id-absence check**: there is no
   `entity.creeper.ambient` id anywhere, so "no creeper ambient" must be
   attributed by position against the creeper's real repertoire
   {hurt, death, primed} — a backend inventing an id fails the repertoire
   row; a hurt control in the same window proves the pipeline works.
4. **Pig adult step is shared** (`entity.pig.step` for all three variants —
   `SoundEvents.java:2000-2010`): the variant registry does not vary the
   pig step slot; only cow step varies.
5. **`edge_ai_ambient`'s "[81, 1080]" gap citation is off by one**: the
   post-increment compare makes the first possible post-hurt fire t+82 and
   the guarantee t+1081 (counter -80 → fires when `-80 + k - 1 > roll`).
   This slice asserts the corrected bands. The same off-by-one applies to
   the fresh-mob guarantee: the accepted `edge_ai_ambient.rs:18-21,42-43`
   cites "1000 baseTicks", but the counter starts at 0 and the baseTick-k
   check compares against k-1, so the guarantee is the **#1001** baseTick —
   this slice's 1001 bound is correct. Noted for the suite owner.
6. **Only `AbstractCow` overrides `getSoundVolume`** (0.4): volume assertions
   must be species-aware; step sounds bypass `getSoundVolume` entirely
   (explicit 0.15/1.0).
7. **SmolMC hardcodes hurt/death pitch 1.0** — inside vanilla's (0.8, 1.2),
   so bounded pitch assertions cannot see the missing randomisation
   (residual, documented; asserting pitch != 1.0 would be wrong — vanilla
   can produce exactly 1.0 when both rolls are equal).
8. **`/kill` death-sound path** — the server path is `KillCommand.kill:33-45`
   → `LivingEntity.kill:319-322` → `hurtServer(genericKill, MAX_VALUE)` →
   dead branch `:1331-1338` → `makeSound(getDeathSound())` (voice pitch,
   +1.5 babies); the separate EntityEvent-3 handler at `:2201-2204` uses an
   inline `(r1-r2)*0.2+1.0` with NO baby offset — not wire-tested here
   because SmolMC entity selectors block `/kill` targeting (mask).
9. **Step sounds need ~1.67 blocks of horizontal ground movement**
   (`moveDist += horiz * 0.6` vs `nextStep` 1.0): NoAI forbids movement,
   strolls are random, knockback slides stay below the threshold, and
   teleports bypass `move()` — only a chase (zombie vs survival player) is
   near-deterministic; its acquisition roll (1/5 per tick) makes the 120-tick
   window a justified distribution bound ((4/5)^100 = 0.8^100 ≈ 2.04e-10 miss).
10. **SmolMC sound-source ordinals match vanilla** (5 hostile / 6 neutral —
    `pvp.rs mob_sound`), and its position quantisation (`(v*8.) as i32`) and
    inline-name holder form match `ClientboundSoundPacket` — the wire shape
    is right; the content (ids/volumes/ambient) is where the gaps are.
11. **A plain `Age:-1` summon is a baby for exactly ONE tick.** The stock
    T5 first run proved it empirically: the `Age:-1` pig emitted adult
    classic ids (`entity.pig.ambient` ×7 in the window, adult hurt/death,
    no `baby_pig.*`). Source: `AgeableMob.aiStep:210-219` runs
    `if (canAgeUp()) ++age` every tick with `canAgeUp = isBaby &&
    !isAgeLocked` (`AgeableMob.java:225-227`), so age -1 grows to 0 (adult)
    after one tick. `AgeLocked:1b`
    (`AgeableMob.readAdditionalSaveData:176-184`) pins the baby; T5 now
    summons `{Age:-1,AgeLocked:1b}` and asserts the synched baby flag
    (index 16 = true) as the precondition's positive evidence. (The stock
    witness caught this — a SmolMC-only author would have shipped the wrong
    premise.)
12. **A partial-damage hit that kills skips the death sound.** Inside the
    20-tick `damageCooldownTime` window a weaker-than-last hit applies only
    `damage - lastHurt` with `tookFullDamage = false`
    (`LivingEntity.java:1293-1307`), and the lethal branch plays the death
    sound only under `tookFullDamage` (`LivingEntity.java:1331-1338`).
    T4/T5 therefore punch bare-handed first, wait the window out (11 ticks)
    and only then apply Strength + sword for the kill hits.
13. **An `AgeLocked` baby NEVER eats — the feed branch is gated on
    `canAgeUp()`, not `isBaby()`.** `Animal.mobInteract:161` runs the
    eating-sound branch only `if (this.canAgeUp())`, and
    `canAgeUp = isBaby && !isAgeLocked` (`AgeableMob.java:225-227`); the
    adult love branch requires `age == 0` (`Animal.mobInteract:153`). So a
    `{Age:-1,AgeLocked:1b}` pig — the trap-11 baby pattern — emits NO eat
    sound at all (probe shape 4, `sounds_probe4.log`: zero sounds). T8's
    baby is `{Age:-24000}` (= `getBabyStartAge`, `AgeableMob.java:260-262`):
    24000 ticks from adulthood, so the one-tick growth race cannot fire
    inside the window, and feeding it computes
    `getSpeedUpSecondsWhenFeeding(24000)` = 120s → `ageUp` keeps the age
    negative (`AgeableMob.java:116-126`, `:277-279`) — still a baby when
    `playEatingSound` runs (probe shape 3: `entity.baby_pig.eat`). A plain
    `{Age:-1}` baby DOES eat when interacted immediately (probe shape 2),
    but races `aiStep` growth on a real-time server — rejected for
    determinism.

## Open questions

1. Is ambient/step sound emission in SmolMC's product scope, or deliberately
   deferred? (Current state: MISSING per the ledger; the reds stand until a
   product decision.)
2. **RESOLVED in the fix round — pig eat sound (the original citation was
   wrong, sibling-class error).** The eat path is NOT `TamableAnimal.feed`:
   `Pig extends Animal` directly (`Pig.java:67`; `TamableAnimal` is a
   sibling, `:35`). The real chain: `Pig.isFood:279-281`
   (`ItemTags.PIG_FOOD` = carrot/potato/beetroot,
   `VanillaItemTagsProvider.java:160`) → `Pig.mobInteract:185-205` →
   `Animal.mobInteract:144-174` → `playEatingSound` at `:156` (adult love
   branch) / `:164` (canAgeUp branch) → `Pig.playEatingSound:174-177` →
   `makeSound(getSoundSet().eatSound())`. T8 wire-tests it on both backends
   (empirical stock probe: `sounds_probe4.log`).
3. Does the stock registry sync order (`classic, moody` / `classic, big,
   mini` bootstrap vs SmolMC's alphabetical list) need matching for clients
   to resolve holders? Wire tests resolve through each server's own synced
   registry, so they are order-agnostic; client-side rendering is out of
   `unz/` scope.
4. `/sound`/`/playsound` command playback (SmolMC `commands/misc.rs` lists
   the categories) belongs to the commands area, not this slice.

## Not covered / exclusions (each justified)

- **Single RNG outcomes** (which variant a summon draws, the exact ambient
  tick, the packet seed): ledger exclusion #2 — bounded invariants and the
  metadata oracle replace them; the seed is client-side-only anyway.
- **Step sounds of the five non-chase kinds**: no deterministic way to force
  ≥1.67 blocks of horizontal ground movement on stock or SmolMC (see trap 9);
  traced fully, wire-tested only through the zombie representative.
- **Baby voice pitch (1.3, 1.7) beyond the pig**: the +1.5 baby pitch offset
  is species-independent (`LivingEntity.getVoicePitch` + `:2457-2459`), and
  the pig is the ONLY one of the six kinds with a distinct baby sound set
  (`entity.baby_pig.*`, covered by T5 on stock via `{Age:-1,AgeLocked:1b}` —
  trap 11). Baby cow/zombie/... emit their ADULT ids at baby pitch (probe
  evidence: baby cow `entity.cow.hurt` vol 0.4 pitch 1.61), so per-species
  baby rows would re-assert the same universal rule; not wire-tested
  individually.
- **`/kill` death-sound path**: SmolMC selector mask; same id/volume family
  covered via the melee lethal branch (T3).
- ~~**Pig eat sound**: unreachable for pigs~~ — WRONGLY excluded in the
  first round (sibling-class error; see open question 2). Now covered by T8
  (`pig_eat_sound_matches_the_variant_set`, stock witness green + SmolMC
  twin classified).
- **Creeper primed sound**: owned by `edge_ai_swell` / `edge_targets_creeper`
  (not re-asserted here; the T1 repertoire row tolerates it).
- **Client-side sound rendering/attenuation**: no `net/minecraft/client` in
  `unz/`.
- **Swim / swim-splash sounds (zombie, skeleton, creeper)**:
  `Monster.getSwimSound:57-60` (`HOSTILE_SWIM`) and
  `Monster.getSwimSplashSound:62-65` (`HOSTILE_SPLASH`) sit in the three
  hostile kinds' inheritance chain but are neither mapped nor wire-tested:
  they are unreachable in the `smolmc-flat` profile (flat world — grass at
  y=63, dirt, bedrock; no water body anywhere,
  `scripts/vanilla_likeness/reference_server.py:12-14`) and SmolMC has no
  swim-sound emission. Legitimate ENVIRONMENT exclusion — stated per fold
  round P2b (previously neither mapped nor excluded).

## Run results

SmolMC shard, isolated copy, `--test-threads=4` (logs
local log/artifact (`sounds_smol1.log`) — first run —
`sounds_smol2.log` — re-run after the T4/T5 fixes, and
`sounds_smol3.log` — fix-round re-run with T8 added; gate log
`sounds_gate.log`, runner `sounds_run.sh` — gate-before-lock, documented
fallback admission, `CARGO_BUILD_JOBS=2 nice -n 10`, dedicated
`CARGO_TARGET_DIR`):

**smol3: 16 registered (8 duals), 0 passed, 8 failed, 8 ignored (stock
twins), 15080 filtered out, 20.92 s.** The previous seven failures are
byte-for-byte the same surface as smol2 (T7's message now carries the R2
walked proof: "PROVEN: 7.016 blocks walked"); the eighth is the new T8
twin. Every failure is an expected red — first failure per test:

| Test | First failure | Class |
| --- | --- | --- |
| T1 `ambient_ids_match_...` | 5 rows: no ambient id within the 1020-tick window (creeper control + negative rows PASS) | MISSING (ENT-edge_sounds-01) |
| T2 `hurt_sound_ids_...` | single row: `cow hurt volume 1 != 0.4` (other 5 species fully green: ids, sources, pitch, positions) | DISCREPANCY (ENT-edge_sounds-02) |
| T3 `death_sound_ids_...` | single row: `cow death volume 1 != 0.4` (all 6 kills completed via the Strength first-hit path; EntityEvent 3 + death ids/sources/pitches green) | DISCREPANCY (ENT-edge_sounds-02) |
| T4 `cow_sound_variant_forced_...` | `/data merge entity @e[...]` → `argument.entity.notfound.entity` (cmd precondition panic) | setup mask (ENT-edge_sync-02 family + ENT-edge_sounds-04) |
| T5 `pig_sound_variant_forced_...` | same selector failure | setup mask (same) |
| T6 `ambient_after_hurt_...` | no ambient in [t+1, t+1081] after the hurt at t=1 (hurt packet + DamageEvent precondition PASS) | MISSING (ENT-edge_sounds-01) |
| T7 `zombie_step_sound_...` | zombie moves (MoveEntity in window) but no `entity.zombie.step` | MISSING (ENT-edge_sounds-03) |
| T8 `pig_eat_sound_...` | adult (drawn variant 'classic'): `expected exactly 1 'entity.pig.eat', got 0` (pig present at [2.5,64,2.5], no Sound event in window); baby precondition: index 16 absent (pairing carries health only — no age model); baby: `entity.baby_pig.eat got 0` | MISSING (ENT-edge_sounds-05; baby precondition = documented backend gap, not a mask — the eat rows themselves are reached) |

Wire-shape evidence captured in the T6/T7 dumps: SmolMC hurt packets are
inline-name (`sound: -1, inline: "minecraft:entity.zombie.hurt"`), source 5
(HOSTILE), volume 1.0, pitch 1.0, position `[20, 512, 20]` = summon
position × 8 (quantisation correct) — the packet SHAPE matches
`ClientboundSoundPacket`; the content gaps are the defects above.

## Stock witness results

**Stock invocations (recorded for direct provenance).** Every stock run is
`scripts/vanilla_likeness/test.sh <filter> -- --ignored --test-threads=N`
executed from the isolated copy with `isolated_copy.sh --env` applied to the
environment; `test.sh` then execs
`cargo test -p smolmc-sessions --features vanilla-likeness --config
'profile.dev.package.smolmc-world.opt-level=2' --config
'profile.dev.package.smolmc-chunks.opt-level=2' <filter> <args>` (the env
toolchain when the copy has no `.tools/cargo`). `VL_REFERENCE_ROOT` points
at the main checkout's imported 26.3 reference tree; the harness
(`harness/stock.rs`) reserves the port with an exclusive file lock, starts
`reference_server.py` itself (profile `smolmc-flat`) and only then connects
the same harness `Client` — a green stock test is therefore direct evidence
the unmodified vanilla server answered. JDK: OpenJDK 25.0.5. Stock runs use
at most 2 threads; T6's long exact-tick witness uses 1.

Run 1 — `edge_sounds_matrix::stock` (4 witnesses, `--ignored
--test-threads=2`, `VL_REFERENCE_ROOT` = the main checkout's imported 26.3,
live unmodified vanilla, OpenJDK 25; log local log/artifact (`sounds_stock1.log`)):

**4 passed, 0 failed (95.07 s).**

| Witness | Result | What it proves on live vanilla |
| --- | --- | --- |
| T1 `ambient_ids_...` | PASS | every ambient-carrying kind emits its first ambient inside the 1020-tick window; the id equals the variant-oracle id exactly (synched index 19/20 read through the server's own synced registry); cow ambient volume 0.4; sources NEUTRAL/HOSTILE; pitch in (0.8, 1.2); positions quantised at the stationary (NoAI) mobs; the creeper emits NO ambient (only the control hurt at its position) |
| T2 `hurt_sound_ids_...` | PASS | one landed hit per kind -> exactly one variant-oracle hurt id per kind; cow volume 0.4, others 1.0; sources/pitch/positions exact |
| T3 `death_sound_ids_...` | PASS | sword kill per kind -> EntityEvent 3 + exactly one variant-oracle death id; cow death volume 0.4 |
| T7 `zombie_step_...` | PASS | the chasing zombie emits `entity.zombie.step` (0.15, 1.0, HOSTILE) inside the chase corridor within 120 ticks |

Run 2 (first attempt) — `edge_sounds_variants::stock` (2 witnesses,
`--ignored --test-threads=2`, log local log/artifact (`sounds_stock2.log`)):

**1 passed, 1 failed (97.53 s), rc=101.**

| Witness | Result | Note |
| --- | --- | --- |
| T4 `cow_sound_variant_forced_...` | PASS | `/data merge entity` forcing works on stock: the merged Holder drives every sound id (ambient/hurt/death), volume 0.4, pitch/source exact |
| T5 `pig_sound_variant_forced_and_baby_...` | FAIL | the `Age:-1` pig behaved as an ADULT classic pig — root cause found and fixed, see trap 11 below |

T5 root cause (empirical, probe `sounds_probe3.log`): a plain `{Age:-1}`
summon pairs the baby flag (index 16 = true) at spawn, but
`AgeableMob.aiStep:210-219` runs `if (canAgeUp()) ++age` every tick
(`canAgeUp = isBaby && !isAgeLocked`, `AgeableMob.java:225-227`), so age -1
grows to 0 (adult) after ONE tick. The probe confirmed it: 5 ticks after a
plain `Age:-1` summon the pig emitted adult `entity.pig.hurt`, while a
`{Age:-1,AgeLocked:1b}` pig emitted `entity.baby_pig.hurt` at pitch 1.4698
(inside the baby range (1.3, 1.7)); a baby cow control emitted
`entity.cow.hurt` at volume 0.4 (baby does not change `getSoundVolume`).
T5 now summons the baby `{Age:-1,AgeLocked:1b}` and asserts the synched baby
flag (index 16 = true) as the precondition's positive evidence before any
baby-sound row. T4 also gained cooldown hygiene (bare-hand hurt punch first,
then wait out the damage-cooldown window before the Strength sword kills —
trap 12). Re-run after the fix: log local log/artifact (`sounds_stock2b.log`),
result recorded below.

Run 3 — `edge_sounds_cadence::stock` (1 long exact-tick witness,
`--ignored --test-threads=1`, log local log/artifact (`sounds_stock3.log`)):

**1 passed, 0 failed (68.08 s), rc=0.** The witness proves on live vanilla
that after a landed hurt at tick t the mob emits NO ambient inside
[t+1, t+81] (the post-increment compare `nextInt(1000) < ambientSoundTime++`
with the -80 counter reset, `Mob.java:313-315`/`322-333`/`336-343`) and that
an ambient DOES arrive by t+1081, stepping one tick at a time for 1081
per-tick observations.

Run 2 re-run (fixed T4/T5) — same filter, log
local log/artifact (`sounds_stock2b.log`): **2 passed, 0 failed (94.32 s),
rc=0.** T4 and T5 both green on live vanilla 26.3 with the bare-hand-first
hurt sequence, the damage-cooldown wait, and the `{Age:-1,AgeLocked:1b}`
baby. **All 7 stock witnesses are now green** (4 + 2 + 1 across
`sounds_stock1.log`, `sounds_stock2b.log`, `sounds_stock3.log`), so every
SmolMC red in the shard below is a true parity gap or a documented setup
mask, not an expectation error.

Fix-round run 4 — `edge_sounds_matrix::stock` AFTER the B1/R2/R3 changes
(5 witnesses: T1 with the R3 unattributable-SoundEntity check, T7 with the
R2 walked-proof gate, and the NEW T8 pig-eat witness; `--ignored
--test-threads=2`, log local log/artifact (`sounds_stock_t8b.log`)):

**5 passed, 0 failed (94.78 s), rc=0.** T8 green on live vanilla: the
carrot-fed adult emits exactly one oracle-variant eat id (fields exact:
volume 1.0, source NEUTRAL 6, pitch in (0.8,1.2), position at the pig) and
the `{Age:-24000}` baby emits `entity.baby_pig.eat` at baby pitch. The R3
check stays silent on both backends (no SoundEntity traffic in T1's
window), and the R2 walked-proof passes (the stock chase walks ≥1.67
blocks). Pre-fix empirical reproducer for the eat path (the four feed
shapes, including the AgeLocked-baby no-eat finding): probe log
local log/artifact (`sounds_probe4.log`) (1 passed, rc=0; probe file
removed from the deliverable afterwards).

## Mutation / negative controls (gate-4 prep)

Throwaway isolated copy (same isolation contract as the deliverable copy,
separate `CARGO_TARGET_DIR`; NOT the deliverable copy; production files
there are mutated, run, restored, sha256-verified after every case; logs
local log/artifact (`sounds_mut_<id>.log`), driver `sounds_mutate.sh`, gate
log shared). Kill criterion for the already-red
tests: the mutation's OWN effect must appear as NEW failure rows on top of
the smol2 baseline signature (baseline: T2/T3 = single cow-volume row).
Mutation anchors verified unique and on the real emission paths before each
run (`mobs.rs` `sound_prefix`:129-136 / `is_hostile`:108-110 / hurt+death
`sim_mob_sound` branches; `pvp.rs` sound-packet position loop :865-871 and
`mob_sound` :820-823).

| ID | Assertion family | Mutation (production anchor) | Targeted test | Baseline rows | Post-mutation rows | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| MA | sound id | `Self::Pig => "pig"` → `"piglin"` (`mobs.rs:132`) | T2 hurt | cow volume | + `pig: expected exactly 1 hurt packet (entity.pig.hurt), got 0` (dump shows `entity.piglin.hurt` emitted) | **KILL** (clean) |
| MB | sound source | zombie dropped from `is_hostile` (`mobs.rs:109`) | T2 hurt | cow volume | + `zombie: hurt source 6 != 5` | **KILL** (clean) |
| MC | pitch | hurt pitch 1.0 → 1.25 (`mobs.rs` hurt branch) | T2 hurt | cow volume | + 6 rows `hurt pitch 1.25 outside (0.8, 1.2)` (all kinds) | **KILL** (clean) |
| MD | position | sound position `(v+3.0)*8` (`pvp.rs:871`) | T2 hurt | cow volume | + 6 rows `hurt position ... is ~4.2 blocks from` (all kinds) | **KILL** (clean) |
| ME | emission gate / control | creeper hurt suppressed (`if fresh && prefix != "creeper"`) | T2 hurt + T1 ambient | cow volume / 5 ambient rows | T2 + `creeper: expected exactly 1 hurt packet, got 0`; T1 + `creeper: expected exactly 1 control entity.creeper.hurt; got 0` | **KILL** (clean, double — rerun 2; see incident below) |
| MF | death id | death sound renamed `.death` → `.hurt` (`mobs.rs` death branch) | T3 death | cow volume (REPLACED, see note) | 6 rows `expected exactly 1 death packet (entity.X.death), got 0` (ALL species; the cow volume row disappears — `matrix.rs:497-504` `continue`s after the death-count failure, so the cow row is replaced, not joined; kill verdict unaffected — the death rows are the mutation's own delta) | **KILL** (clean, rerun 2; see incident below) |
| MG | volume (REPAIR control) | cow volume 1.0 → 0.4 via name check (`pvp.rs:822`, mirrors `AbstractCow.getSoundVolume`) | T2 + T3 | cow volume row | **both tests PASS** (0 failed × 2) | **REPAIR CONTROL PASS** |
| MH | eat id (fix round; STUB emission) | pig interact plays the CLASSIC eat id on the real emission path (`husbandry.rs` `mob_interact` stub via `sim_mob_sound` — NOT `livestock_sound`, which excludes the interacting player and would be invisible to the twin) | T8 twin | adult eat `got 0` + baby precondition + baby eat `got 0` | **adult eat row FLIPS GREEN** (classic draw: the stub's sound observed with fields exact) + NEW deterministic row `adult eat ids leaked into the baby window: ["entity.pig.eat"]` (the stub fires for the baby too) | **KILL** (NO-TEST-MATCH guard passed; RESTORED+VERIFIED incl. husbandry sha) |

MG is not a kill control but a non-vacuity proof: with ONLY the cow volume
fixed, T2/T3 go fully green — every other assertion in them (six-kind ids,
sources 5/6, pitch bands, positions, kill completion, EntityEvent 3) already
passes against SmolMC, and the cow volume row is precisely ENT-edge_sounds-02.

**Honest limitation — already-red tests cannot mutate-kill.** T1/T4/T5/T6/T7
are MISSING/mask-red on SmolMC (no ambient/step emission at all, selector
mask): a content mutation there produces NO observable delta (the mutated
sound never fires), so they cannot serve as mutation detectors. All six kill
families are therefore anchored on T1-control/T2/T3 rows, which carry
observable content today. T6's interval band and T7's step emission remain
unmutated until the MISSING functionality lands.

**Incident (documented, recovered): stale-artifact contamination.** The first
ME/MF reruns linked a STALE mutated `protocol-777` rlib: cargo fingerprints
are mtime-based and the driver's `restore` puts files back with the backup's
OLD mtime, so a crate mutated by a previous run (MD's `pvp.rs` +3 position)
and NOT rewritten by the current run was judged fresh. Detected by
cross-signature analysis (MD's position rows appeared in ME's output; MF's
event dumps showed `[50, 536, 28]`), logs preserved as
`sounds_mut_ME_contaminated.log` / `sounds_mut_MF_contaminated.log` /
`sounds_mut_MF_contaminated2.log`. A second incident (driver exit=127 during
an ME rerun, restore skipped, mobs.rs left ME-mutated) was recovered by
restoring both production files from the main checkout and verifying pristine
before rerunning. Driver fixed: `touch` BOTH mutable files after every apply
forces both crates to rebuild. ME/MF were rerun clean afterwards (the verdicts
above are from the clean reruns: `sounds_mut_ME.log`, `sounds_mut_MF.log`,
both RESTORED+VERIFIED, post-run `cmp` against the main checkout confirms
pristine). MA-MD were verified uncontaminated by row analysis (each shows
exactly its own delta, no foreign-family rows; MA's dump positions exact).

## LIMITS

- Stock witnesses keep mobs stationary via `{NoAI:1b}`; a backend that
  ignores NoAI lets mobs wander out of the 16-block sound range over long
  windows (T1/T4/T5/T6) — for an ambient-capable backend that could turn
  existence rows into ENV failures. SmolMC today fails those rows earlier
  (no ambient at all = designed MISSING red).
- T7's target acquisition is an RNG roll (bound: 0.8^100 ≈ 2.04e-10 miss
  per 120 ticks);
  a flake there is ENV class, not a parity statement.
- Position tolerances: T1/T2 use 0.5/2.0 blocks (quantisation ≤ 0.125 +
  NoAI-ignoring drift); T3/T6 assert no position (kill-loop/knockback
  movement). Exact quantised positions for mobs are covered structurally by
  `ClientboundSoundPacket`'s `(int)(coord*8)` and the block-sound witnesses
  in `world/feedback.rs`; this slice adds the mob-side membership/field
  contracts.
- The same NoAI-ignoring drift threatens the POSITION rows, not only the
  existence rows: `sounds_smol2.log` proves SmolMC ignores `{NoAI:1b}` —
  T6's "stationary" zombie emitted `MoveEntity` deltas up to [1517, 0,
  2438] (≈ 95×152 blocks per packet) within its 1081-tick window. When
  ambient emission lands, T1's 0.5-block position/range rows will likely
  fail for ENV (drift), not parity; the drift-handling pattern to adopt
  there is `edge_ai_ambient.rs:66-70` (observer closes half the gap per
  window chunk once the mob passes 10 blocks).
- The cadence bands are interval-aware: T6 asserts the HOSTILE band
  (zombie, `getAmbientSoundInterval()` = 80, `Mob` base :313-315 — no
  definer on the `Monster` chain); cow/pig/sheep inherit **-120** from
  `Animal` (:126-129), so their post-hurt bands would be [t+1, t+121]
  impossible / t+122 first possible / t+1121 guaranteed. Re-grep of
  `getAmbientSoundInterval` DEFINERS across `unz/`: `Mob` (base 80),
  `Animal` (120), Turtle, AgeableWaterCreature, AbstractHorse, Cat,
  Ocelot, HappyGhast, AbstractGolem, WaterAnimal, Guardian — none of the
  six kinds defines its own, but the six split across two inheritance
  chains (Monster → 80; Animal → 120).

## STATUS

**gate-1 validated (automated review, 2026-12-12 — round 1 REJECT on B1 [pig
eat sound: unjustified omission, false TamableAnimal premise — coordinator
verified the finding true against unz/ before routing] → fix round [B1 option
(a) + R1-R11] → targeted re-audit ACCEPT_WITH_RESIDUALS blocking EMPTY,
integration sanctioned conditional on the M1-M5 fold + P1/P2 → fold [comment/
doc-only, THREE-route class proof] → light re-audit: FOLD ACCEPTED —
integrate unconditional. Integrated in `53838e1`. The probe-first workflow
corrected the reviewer's own baby-shape proposal ({Age:-1,AgeLocked:1b} is
source-impossible for eat — canAgeUp gate; the delivered {Age:-24000} rig
ruled source-true, concession explicit). Four-gate record: gate-1 source
ACCEPT (above); gate-2 integrated-tree slice 0/8/8 rc=101 == smol3 exactly +
entities 144/573/436 == breed2-era + sounds exactly — ZERO discrepancies, 0
regressions; gate-3 stock 8/8 (stock1 4/4 + stock2b 2/2 + stock3 1/1 + T8
1/1, all rc=0); gate-4 mutations 6/6 kills + MG repair + MH stub controls
(the MH design-review catch — sim_mob_sound vs the player-excluding
livestock_sound — confirmed end-to-end). Required honesty items (recorded
in the validation ledger): R8 closed in the FIX-ROUND doc at the "Partially
overlapping" scope item — reviewer P1 WITHDRAWN as a search-pattern error
(`overlaps` vs `overlapping`), NOT a line shift and NOT closed by the fold;
R10 closed as a process note only — `sounds_mutate.sh:232` `>` remains
unfixed (non-blocking scratch tool); M6-M10 deferred — executable-touching
ones (M6/M7/M8) require a full re-audit + reruns of sounds_stock_t8b +
sounds_smol3, doc ones (M9/M10) a light re-audit. Narrative below is
accurate at its run times: authored, self-reviewed against `unz/`, compiled
and run in the isolated copy. Stock witnesses: 8/8 green on live vanilla
26.3 (`sounds_stock1/2b/3/t8b.log`; the fix-round run re-verified T1/T2/T3
after the R2/R3 changes); SmolMC shard: 0/8/8 with every failure a designed
red or documented mask (`sounds_smol3.log`); mutation controls: 6/6 kills
+ 2 repair/stub controls (MG, MH — `sounds_mut_*.log`, see the mutation
section including the contamination incident and recovery). Fix round
(B1/R1/R2/R4 + folds R3/R5-R9/R11) applied on top; the B1 pre-fix stock
probe (`sounds_probe4.log`) empirically settled the eat path incl. the
AgeLocked-baby no-eat finding (trap 13). All review labels here are
automated review, never independent human review.
