# Entities edge slice: `edge_conv` — `ConversionType` copy-rules (scout row D5)

Slice: `edge_conv` (P2, scout inventory row D5 — **Transformations: the
`convertCommon` COPY-RULES**). Mode: EXPAND/AUDIT (tests only; no production,
no shared harness, no existing-test edits). Copy: `${VL_WORK_DIR:-/tmp/vl-work}/ent-conv`
(created from the main checkout via `scripts/vanilla_likeness/isolated_copy.sh
ent-conv`). All tests are **gate-1 validated — ACCEPT (2026-12-11)** and integrated on main (`84a55b7`).

## Scope

What `ConversionType.convert` / `convertCommon` copies from the `from` mob
onto the `to` mob, observed through the post-conversion entity sync. The
conversion EVENTS (creeper blast, pig→zombified piglin, villager→witch,
zombie→drowned, hard-difficulty villager→zombie villager) and the
golden-apple+weakness cure are already covered by
`entities/edge_breed_transform.rs` and are NOT re-tested here; the NBT
pre-state itself (summon tags → pairing) is covered by
`entities/edge_spawn_nbt.rs`. This slice pins the per-field COPY contract of
`unz/net/minecraft/world/entity/ConversionType.java`:

- `SINGLE.convert` `:21-79` — copyPosition `:24`, passengers `:22-40`,
  vehicle `:42-47`, equipment `:49-61` (`params.keepEquipment()`), fall/flags
  `:63-72`, leash `:73-76`;
- `convertCommon` `:113-186` — absorption `:114`, active effects `:115-121`,
  baby `:123-125`, AgeableMob age `:127-133`, Brain ANGRY_AT `:135-140`,
  canPickUpLoot `:142-144`, leftHanded/NoAi/persistenceRequired `:146-150`,
  customNameVisible `:152`, onFire `:153`, permanentlyInvulnerable `:154`,
  invulnerableTime `:155`, noGravity `:156`, portalCooldown `:157`, silent
  `:158`, entityTags `:159-162`, COMPONENTS_TO_COPY `:163-169`
  (= {CUSTOM_NAME, CUSTOM_DATA}, `:100`), team `:171-178`, zombie
  canBreakDoors `:180-184`;
- `SPLIT_ON_DEATH.convert` `:83-97` — the cube-mob death split
  (`AbstractCubeMob.remove` `:191-212`) reaches the same `convertCommon`.

Conversion vehicles (all stock-reachable): lightning `Pig.thunderHit`
(`Pig.java:222-238`, `single(this, false, true)`), lightning
`Villager.thunderHit` (`Villager.java:800-818`, `single(this, false, false)`),
the drowning tracker (`ConversionTracker.java:96`, `single(mob, true, true)`),
cube-mob splitting (`AbstractCubeMob.java:205`, `SPLIT_ON_DEATH`),
`Passengers` summon NBT (`EntityType.java:404-417`) + lightning,
`/ride ... mount` (`RideCommand.java:42-62`) + mooshroom shearing
(`MushroomCow.java:130-141,179-192`), and a lead
(`Entity.java:2539-2554` → `Leashable.java:337-344`) + lightning.

Pre-state NBT reaches the mob through `Entity.load` (`Entity.java:2325-2400`)
+ `readAdditionalSaveData` (`LivingEntity.java:820-860` equipment,
`Mob.java:450-460` NoAI/LeftHanded, `AgeableMob.java:175-184` Age,
`Zombie.java:377-384` IsBaby). `/summon <e> <pos> <nbt>` runs with
`finalize = false` (`SummonCommand.java:46`) — the pre-state is exactly the
NBT (no `finalizeSpawn` randomisation; trap 1).

## Files and registration

New files (copy only; registered in the COPY's `entities/mod.rs` by appending
at the end — the coordinator re-registers additively in main):

- `crates/sessions/src/vanilla_likeness/entities/edge_conv_support.rs`
  — team-packet (`0x6f`), entity-link (`0x66`), SetPassengers (`0x6d`)
  decoders, pairing-snapshot reader, AddEntity-uuid reader, the exact
  weakness-particle expectation.
- `crates/sessions/src/vanilla_likeness/entities/edge_conv_scenarios.rs`
  — 7 scenarios + `dual!` registration (one SmolMC `#[tokio::test]` and one
  ignored stock witness each = 14 tests).

`mod` lines appended at the end of `entities/mod.rs`:

```rust
mod edge_conv_support;
mod edge_conv_scenarios;
```

Run commands (from the copy; `CARGO_TARGET_DIR` points at an APFS clone of
the main `target/vanilla-likeness-opt` cache):

```sh
export CARGO_TARGET_DIR=$PWD/target/vanilla-likeness-opt
CARGO_BUILD_JOBS=2 nice -n 10 scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_conv -- --test-threads=4
VL_REFERENCE_ROOT=$REPO_ROOT CARGO_BUILD_JOBS=2 nice -n 10 scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_conv -- --ignored --test-threads=2
```

## Coverage matrix (source-derived; every row traced in `unz/`)

Observation surfaces (index = `SynchedEntityData.defineId` declaration order,
`edge_breed_support` module doc): Entity 0 shared flags (bit 0 on fire),
2 custom name, 3 name visible, 4 silent, 5 no gravity; Mob 15 mob flags
(bit 0 NoAi, bit 1 leftHanded); Zombie/AgeableMob 16 baby; LivingEntity
9 health, 10 effect particles. Equipment = `ClientboundSetEquipmentPacket`
(pairing `ServerEntity.java:355-370` + `detectEquipmentUpdates`
`LivingEntity.java:2943,3093-3193`). Passengers = `0x6d` (pairing
`ServerEntity.java:372-379` + changes `:100-106`). Team = `0x6f` member
packets (`ServerScoreboard.java:120-138`, method 3 ADD / 4 REMOVE). Leash =
`0x66` (`Leashable.java:337-344` + pairing `ServerEntity.java:381-387`).

| # | Source (ConversionType.java unless noted) | Branch | Vehicle | Observable | Test | State |
|---|---|---|---|---|---|---|
| 1 | `:24` copyPosition | SINGLE | all five conversions | AddEntity pos exact | S1,S2,S5,S6,S7 (sanity) | covered |
| 2 | `:22-40` passenger re-boarding | SINGLE | pig+cow rider → ZOMBIFIED_PIGLIN (lightning) | `SetPassengers(piglin,[cow])`; cow takes its lightning DamageEvent and is not removed within the observation window (the bolt's second scan — `LightningBolt.java:41,105,135-153` — lands 5.0 more; the cow's death completes ~20 ticks after it) | S5 | covered |
| 3 | `:42-47` vehicle takeover | SINGLE | mooshroom riding a boat → COW (shear) | `SetPassengers(boat,[mooshroom])` → `SetPassengers(boat,[cow])` | S6 | covered |
| 4 | `:49-61` equipment copy | SINGLE keepEquipment=true | zombie→DROWNED (drowning) | `SetEquipment(drowned,[(0,iron_sword)])` | S3 | covered |
| 5 | `:49` equipment gate | SINGLE keepEquipment=false | baby villager→WITCH (lightning) | villager pairs gold_ingot; witch's equipment never contains the villager's gold_ingot (a witch's own `aiStep` drink-potion is tolerated — `Witch.java:137-152`, trap 16) | S2 | covered (negative) |
| 6 | `:73-76` leash copy | SINGLE | leashed pig → ZOMBIFIED_PIGLIN (lightning) | pairing `SetEntityLink(piglin,player)` | S7 | covered |
| 7 | `:115-121` active effects | common | zombie+weakness→DROWNED; slime+weakness→children | index 10 = `entity_effect` ARGB FF 48 4D 48 exact | S3,S4 | covered |
| 8 | `:123-125` baby (target overrides setBaby) | common | baby pig → ZOMBIFIED_PIGLIN (`Zombie.setBaby`, `Zombie.java:188-199`) | index 16 true | S1 | covered |
| 9 | `:123-125` baby (target no-op) | common | baby villager → WITCH (`Mob.setBaby` no-op `Mob.java:1452`) | witch index 16 NOT true (villager's true = positive trigger) | S2 | covered (negative) |
| 10 | `:146` leftHanded | common | pig{LeftHanded:1b} → ZP | index 15 bit 1 | S1 | covered |
| 11 | `:147` NoAi | common | pig{NoAI:1b} → ZP | index 15 bit 0 | S1 (direct); S5,S7 (pre-state) | covered |
| 12 | `:152` customNameVisible | common | pig/villager → ZP/WITCH | index 3 true | S1,S2 | covered |
| 13 | `:153` onFire shared flag | common | pig{Fire:20s} → ZP | FIRST entity-data packet index 0 bit 0 (ephemeral — trap 3) | S1 | covered |
| 14 | `:156` noGravity | common | pig{NoGravity:1b} → ZP | index 5 true | S1 | covered |
| 15 | `:158` silent | common | pig{Silent:1b} → ZP | index 4 true | S1 | covered |
| 16 | `:163-169` CUSTOM_NAME component | common | named pig/villager/slime → targets | index 2 OptText exact | S1,S2,S4 | covered |
| 17 | `:171-178` team transfer | common | zombie{Team:"convteam"}→DROWNED | method-3 ADD(drowned uuid str) BEFORE method-4 REMOVE(zombie uuid str); summon-time ADD precondition | S3 | covered |
| 18 | `SPLIT_ON_DEATH :83-97` → convertCommon | split | slime{Size:1} death → 2..=4 children | EntityEvent 60, parent removed, every child copies name + effects | S4 | covered |
| 19 | `:114` absorption | common | — | — | — | NOT covered (no wire surface; see below) |
| 20 | `:127-133` AgeableMob age/forcedAge/forcedAgeTimer | common | — | — | — | NOT covered (see below) |
| 21 | `:135-140` Brain ANGRY_AT | common | — | — | — | NOT covered |
| 22 | `:142-144` canPickUpLoot | common | — | — | — | NOT covered |
| 23 | `:148-150` persistenceRequired | common | — | — | — | NOT covered |
| 24 | `:154` permanentlyInvulnerable | common | — | — | — | NOT covered |
| 25 | `:155` invulnerableTime | common | — | — | — | NOT covered |
| 26 | `:157` portalCooldown | common | — | — | — | NOT covered |
| 27 | `:159-162` entityTags | common | — | — | — | NOT covered |
| 28 | `:163-169` CUSTOM_DATA component | common | — | — | — | NOT covered |
| 29 | `:180-184` zombie canBreakDoors | common | — | — | — | NOT covered |
| 30 | `:25` deltaMovement, `:63` fallDistance, `:64` shared flag 7, `:65-68` hurt memory/hurtTime/yBodyRot/onGround, `:69-72` sleepingPos | SINGLE | — | — | — | NOT covered |

**Empirically bounded tolerance note (S6 cow position).** S6's cow-position
assertion (x/z within 0.1 of the boat, dy in [-0.1, 0.5)) is EMPIRICALLY
bounded: the oak boat sets no `passengerAttachments` (its
`EntityTypes.java:269-271` registration carries only `noLootTable()` +
`sized(1.375, 0.5625)` + `eyeHeight(0.5625)` + tracking range), and the
seat-attachment y-offset that produced the stock run 3 observation (cow at
boat_y + 0.1875) lives in the deeper attachment/rider-position machinery,
which this round did not source-trace. The x/z half is anchored by
`copyPosition` (`ConversionType.java:24` — the cow spawns at the mooshroom's
exact position on the boat); the dy band brackets the observed 0.1875 with
margin. If a future round sources the attachment offset, tighten the band to
it.

### Not covered — with reasons (source-traced)

- **`:114` absorption** — `absorptionAmount` is a plain field
  (`LivingEntity.java:262,3638-3644`), not in any `SynchedEntityData`
  accessor list (`LivingEntity.java:184-190`), so there is NO direct wire
  surface. The only indirect observable is damage absorption (health drops
  less after a post-conversion hit), which requires an exact damage
  computation plus an attack action — beyond this slice's post-conversion-sync
  scope. (The effect that SETS it — `AbsorptionMobEffect.java:25`
  `4*(1+amplifier)` — is itself covered by row 7's effect-copy rule.)
- **`:127-133` AgeableMob age/forcedAge/forcedAgeTimer** — the copy needs
  BOTH mobs `AgeableMob`. The only stock-reachable AgeableMob→AgeableMob
  conversions are mooshroom→cow (shear) and tadpole→frog — but (a) the mooshroom
  shear gate requires an ADULT (`readyForShearing()` = `!isBaby()`,
  `MushroomCow.java:193-195`), so no baby state crosses; (b) a tadpole is not
  an `AgeableMob` (`Tadpole.java:46` extends `AbstractFish`, own `age` field)
  so `:127` fails for it. The raw `age`/`forcedAge` values have no wire
  surface (only the baby-flag crossing does, `AgeableMob.java:145-153`), and
  `forcedAgeTimer` is observable only via the HAPPY_VILLAGER particles
  (`AgeableMob.aiStep` `:203-208`) whose source state needs a breeding-derived
  value (no NBT tag reads `forcedAgeTimer`). See open question 2.
- **`:135-140` Brain ANGRY_AT** — server AI memory, no sync.
- **`:142-144` canPickUpLoot** — not synced; and the source state is itself
  RNG at spawn (`Zombie.finalizeSpawn` `:424-426`, 55%·difficulty) — no
  deterministic pre-state. (Also note `/summon ... <nbt>` never runs
  finalizeSpawn — trap 1.)
- **`:148-150` persistenceRequired** — plain field, not synced.
- **`:154` permanentlyInvulnerable / `:155` invulnerableTime / `:157`
  portalCooldown** — plain fields (`Entity.java:2345-2347` — the `OnGround`
  load at `:2344` is a different field), not synced; no protocol-visible
  effect in a conversion scenario.
- **`:159-162` entityTags** — `Entity.java:257-271` lists every synced
  `Entity` accessor; tags are NOT among them (saved `:2290`, loaded `:2365`
  only) — server-side only. No wire observable.
- **`:163-169` CUSTOM_DATA** — saved (`Entity.java:2293-2294` — `output.store
  ("data", CustomData.CODEC, ...)`) and loaded (`:2363` — `input.read("data",
  CustomData.CODEC)`) but never synced (not in the accessor list). No wire
  observable.
- **`:180-184` zombie canBreakDoors** — plain field (`Zombie.java:97`), no
  accessor; observable only through BreakDoorGoal door-breaking behaviour
  (needs door AI interaction), not through sync.
- **`:25` deltaMovement / `:63` fallDistance / `:65-68`
  lastHurtByPlayerMemoryTime, hurtTime, yBodyRot, onGround / `:69-72`
  sleepingPos** — NOT covered on a physics-ephemerality / exact-expectation
  basis, not a no-wire basis: deltaMovement has a quantized wire presence in
  BOTH `SET_ENTITY_MOTION` (`vel`; harness `packets.rs`
  `cb::SET_ENTITY_MOTION` `:1675-1678`) and — more directly — the target's
  own `AddEntity` packet (`ClientboundAddEntityPacket.java:26,36-38`
  movement = `ServerEntity.getLastSentMovement()` ← `ServerEntity.java:92`
  `getDeltaMovement()` captured at pairing, which runs AFTER
  `ConversionType.java:25` copied it — `Mob.java:1347` convert → `:1354`
  `addFreshEntity`; harness decodes `lp_vec3`, `packets.rs:1379-1389` with
  `vel` at `:1384`; the mutation-2 log shows AddEntity `vel` on the wire).
  The exclusion is about the EXPECTED VALUE: the source's deltaMovement is
  travel-damped every tick between the `Motion` NBT load (`Entity.java:2331`)
  and the conversion, so an exact assertion needs the damping modeled over
  the deterministic tick count (or cross-referenced against the source's
  last `EntityMotion` vel) — the same "exact computation beyond this slice's
  scope" class as absorption. onGround: every post-pairing packet carrying
  it (move-packet `on_ground` bit) reflects the per-tick physics
  recomputation, never the copied value, and AddEntity carries no onGround
  field (`ClientboundAddEntityPacket.java:72-84` write). yBodyRot/hurt memory
  follow the same physics/health-cycle life. sleepingPos: mobs never sleep
  via AI; the `sleeping_pos` NBT seed (`LivingEntity.java:841-848` — sets the
  position + `Pose.SLEEPING`) has untraced downstream wake/pose behaviour —
  no guess-backed expectation per AUTHORING §1. Conclusion unchanged: no
  assertion-worthy conversion contract for these rows within a
  post-conversion-sync scope.
- **`:64` shared flag 7 (fall flying)** — the pre-state is not stably
  representable: `updateFallFlying` clears flag 7 every tick when
  `!canGlide()` (`LivingEntity.java:3378-3384`), a bare pig has no elytra,
  and the piglin target (keepEquipment=false) loses glide ability immediately
  — the copied flag would exist only inside the AddEntity snapshot with no
  stable pre-state to copy FROM. See open question 3.
- **SPLIT_ON_DEATH passenger/leash sub-branches (`:84-94`)** — a summoned
  split slime carries neither a passenger nor a leash within the split window
  in this rig; the branch is exercised only through its shared
  `convertCommon` (row 18). The leash-DROP side (`from.dropLeash()`) has no
  asserted observable either (the piglin case covers the leash-COPY side).

## Defects (SmolMC side)

Classified per `AUTHORING.md` §6. All are EXPECTED reds: the pre-state setup
is masked on SmolMC (documented per test). Stock witnesses carry the
load-bearing evidence.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed SmolMC | Repro |
|---|---|---|---|---|---|
| ENT-edge_conv-01 | MISSING | `pig_flag_battery_copies_the_convert_common_state` | summon NBT (Fire/NoGravity/Silent/CustomName/CustomNameVisible/NoAI/LeftHanded/Age) reaches the entity (`Entity.java:2325-2400` + type `readAdditionalSaveData`) and the lightning conversion copies it (`ConversionType.java:113-186`) | pig summons OK, then the CustomName precondition fails first: index 2 = `None`, expected `"ConvPig"` (`edge_conv_scenarios.rs:186`) — `/summon` drops the NBT (`commands/handlers.rs:853-930` — six MobKinds, no NBT); lightning sim hits players only (`replication/entities.rs:461-517` LIMITS "no ... mob conversions") | `cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::entities::edge_conv_scenarios::pig_flag_battery -- --test-threads=1` |
| ENT-edge_conv-02 | MISSING | `baby_villager_becomes_witch_losing_baby_and_equipment` | villager summonable + convertible (`Villager.java:800-818`) | `/summon minecraft:villager ... {Age:-1000,...}` → `commands.summon.failed` (`edge_drops_support.rs:193`) — `villager` not a MobKind (`handlers.rs:912-913`) — setup mask | same filter, witch test |
| ENT-edge_conv-03 | MISSING | `zombie_pool_conversion_copies_equipment_effects_and_team` | Team/equipment NBT + drowning conversion copy (`ConversionType.java:49-61,115-121,171-178`) | `/team add` + zombie summon succeed, then 0 method-3 team packets for the zombie's stringUUID `534d4f4c-4d43-4000-8000-00006b49d203` (`edge_conv_scenarios.rs:574`) — Team NBT dropped (ENT-edge_conv-01 family); `@e[type=zombie]` selectors fail (ENT-edge_sync-02); no drowning conversion modeled | same filter, pool test |
| ENT-edge_conv-04 | MISSING | `slime_split_copies_name_and_effects` | slime summonable + split copies (`AbstractCubeMob.java:191-212`) | `/summon minecraft:slime ... {Size:1,...}` → `commands.summon.failed` (`edge_drops_support.rs:193`) — `slime` not a MobKind — setup mask | same filter, slime test |
| ENT-edge_conv-05 | MISSING | `pig_passenger_reboards_onto_the_converted_mob` | Passengers NBT + re-boarding (`EntityType.java:404-417`, `ConversionType.java:22-40`) | pig summons OK, then the passenger cow's AddEntity never arrives within 10 ticks (`edge_breed_support.rs:220`) — Passengers NBT dropped (no cow mounted); lightning hits no mobs → no conversion | same filter, passenger test |
| ENT-edge_conv-06 | MISSING | `mooshroom_in_boat_takes_over_vehicle_on_shear_conversion` | boat+mooshroom summonable, `/ride` exists (`RideCommand.java:42-62`), shear conversion copies the vehicle (`ConversionType.java:42-47`) | `/summon minecraft:oak_boat ...` → `commands.summon.failed` (`edge_drops_support.rs:193`) — `oak_boat` not a MobKind (first non-MobKind in the scenario); no `/ride` command in `commands/mod.rs` — setup mask | same filter, mooshroom test |
| ENT-edge_conv-07 | MISSING | `leashed_pig_keeps_its_leash_through_conversion` | lead use leashes the mob (`Entity.java:2539-2554`) and conversion copies the leash (`ConversionType.java:73-76`) | pig summons OK, then `SetEntityLink(pig -> player)` not observed within 6 ticks (`edge_breed_support.rs:220`) — no lead-use implementation | same filter, leash test |

## Run results

### SmolMC backend (runs 1-5 — 2026-12-11; FINAL = run 5)

`scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_conv --
--test-threads=4` from the copy (gates recorded per run; `build.lock` held):

- **Run 5 (final source): rc=101 — 0 passed, 7 failed, 7 ignored (stock),
  14882 filtered out, 1.80 s.** Log:
  `scratchpad/entities/edge_conv_smolmc_run5.log`. Runs 2-4 produced the
  IDENTICAL failure set (run 4 vs run 1 `diff` of the failure lists: empty);
  run 5 re-confirms it after the S2 contract fix (which only touches a
  post-precondition assertion — SmolMC's S2 still dies at the villager
  summon, before it).
- Every failure is an EXPECTED red at its documented precondition (defect
  table above — exact first-failure text per test recorded there); none is
  an assertion-weakening opportunity. The scenarios whose pre-state SmolMC
  CAN partly build (S1 pig, S3 zombie, S5 pig, S7 pig) fail at the first
  NBT-dependent precondition, exactly as the masks predict.
- Compile: `edge_conv_build2.log` rc=0 (two `non_snake_case` warnings from
  the camelCase test name were resolved by renaming to
  `..._convert_common_state`; no other warnings).

### Stock backend

`VL_REFERENCE_ROOT=$REPO_ROOT ... -- --ignored
--test-threads=2` — see **Stock witness results** below — FINAL run 5:
**7/7 rc=0** (runs 1-3: three harness-usage bugs found and fixed, never
weakened).

## Traps found while tracing

1. **`/summon <e> <pos> <nbt>` runs with `finalize = false`**
   (`SummonCommand.java:46` — only the no-NBT forms finalize). So
   `Mob.finalizeSpawn` never runs on an NBT summon: its 5% left-handed
   randomisation (`Mob.java:1192`), the zombie 5% baby/jockey group odds
   (`Zombie.java:428-460`) and the AgeableMob group-baby logic
   (`AgeableMob.java:48-60`) do NOT touch the pre-state. Without this, the
   `LeftHanded:1b` assertion would be flaky 95% of runs.
2. **`Fire` NBT must be POSITIVE to count as on fire** — `isOnFire()` is
   `remainingFireTicks > 0` (`Entity.java:2936-2939`); `Fire:-1s` (the old
   "infinite fire" convention) does NOT set the flag here. Used `Fire:20s`
   (400 ticks; the pig survives the ~5-tick conversion window against 1 HP/s).
3. **The copied on-fire flag is EPHEMERAL** — `convertCommon:153` copies the
   shared-flag BOOLEAN, not `remainingFireTicks`, so the target's first
   `Entity.tick` re-clears flag 0 (`Entity.java:603`). The copy is only
   observable in the FIRST entity-data packet (the pairing snapshot —
   `ServerEntity.java:97` captures non-default values at `addFreshEntity`,
   after `convert()` ran). Assert from the event stream, not live meta.
4. **The `MobEffectInstance` copy constructor preserves `visible`/`ambient`**
   (`MobEffectInstance.java:75-79,99-106`) — `/effect give` instances
   (`ambient=false`, visible, `EffectCommands.java:84`) stay visible through
   the conversion, so index 10 carries them; the particle is
   `ColorParticleOption(ENTITY_EFFECT, ARGB(255, color))`
   (`MobEffect.java:56-65`, `ColorParticleOption.java:23-27` = 4-byte INT).
5. **Effect particles can miss the pairing snapshot** — the snapshot is
   captured at the `ServerEntity` constructor (`:97`); effects added during
   `convert()` flush via `updateDataBeforeSync`
   (`LivingEntity.java:863-867`) from `sendChanges` (`ServerEntity.java:100-101`)
   and arrive in the first dirty-data packet ~1 tick later. Bound the wait
   (done: 10 ticks).
6. **VILLAGER_DATA has no harness codec** — a bare villager summon keeps it
   at the defined default (`Villager.java:469,491-499` — only an explicit
   `VillagerData`/`VillagerDataFinalized` tag changes it), so the villager's
   pairing packet decodes cleanly. Do NOT add villager-data NBT in this
   slice's scenarios.
7. **Age-NBT babies grow up** — `canAgeUp` +1/tick (`AgeableMob.aiStep`
   `:209-227`); use `Age:-1000` so the baby state survives until the
   conversion (`edge_spawn_nbt` trap: `Age:-1` flips in 1-2 ticks).
8. **Team key = the entity's `stringUUID`** (`Entity.java:316-317,3622-3624`;
   `ConversionType.java:174` uses `getStringUUID()`, NBT load `:2373` the
   same) — derived from the AddEntity uuid bytes (`FriendlyByteBuf.writeUUID`
   writes MSB then LSB big-endian, `network/FriendlyByteBuf.java:439-442`;
   `uuid_str` helper, `edge_drops_support.rs:470`).
9. **Slime `Size` NBT is size-1** (`AbstractCubeMob.java:111`
   `setSize(getIntOr("Size", 0) + 1, false)`) — `Size:1` = actual size 2.
10. **The bolt scan hits passengers AND vehicles** — the cow passenger takes
    the default `thunderHit` (5.0 lightning, no ignition for a non-burning
    entity — `Entity.java:3116-3123`), and boats/minecarts would be
    DESTROYED by it (`VehicleEntity.hurtServer` accumulates `damage*10`,
    destroys above 40 — `VehicleEntity.java:36-71`; 5.0 = 50). That is why
    the vehicle-takeover row uses the SHEAR conversion (no lightning) instead.
11. **Leash geometry window** — the holder must be far enough from the bolt
    centre to avoid the scan (outside the ±3 box → >3.3 blocks in an axis)
    but within leash limits: no break ≤12 (`Leashable.java:175-177,197-199`),
    no elastic pull ≤ 6.0 − both widths ≈ 4.5 (`:178-180,201-203`), and the
    initial lead use needs interact range ≤3.0 of the pig box
    (`ServerGamePacketListenerImpl.java:2137`). Two-stage: leash at 2.5
    blocks, then move the holder to 4.0.
12. **`await_event` fires on the FIRST matching event** — packets following
    it in the same tick may not be pumped yet; every metadata read after a
    conversion is preceded by bounded settle steps (the `edge_breed_transform`
    pattern; `await_converted` helper settles 3 ticks).
13. **The effect-command response and the index-10 particle sync can land in
    the SAME pump batch** — stock run 1: marking AFTER `effect_to` and awaiting
    the particle event timed out with an EMPTY event window, while the accepted
    `edge_breed_transform` cure test (same `effect_to`, same index) reads the
    LIVE meta after `steps(2)` and passes. The particle sync is flushed by
    `ServerEntity.sendChanges` → `updateDataBeforeSync` → `updateDirtyEffects`
    (`ServerEntity.java:100-101`, `LivingEntity.java:863-867,916-924,936-941`)
    on the tick the command ran — the same batch that carries the command
    response. Never mark after `effect_to`; settle and read live meta (S3/S4
    now follow the cure-test pattern).
14. **Boats auto-mount nearby mobs every tick** — `AbstractBoat`'s tick scans
    its bounding box inflated by (0.2, -0.01, 0.2) and calls
    `entity.startRiding(this)` for every pushable, unmounted, non-CANNOT_BE_PUSHED_ONTO_BOATS
    `LivingEntity` while no player controls the boat (`AbstractBoat.java:278-296`).
    Stock run 1: a mooshroom summoned 1.0 block from an oak_boat was ALREADY
    riding it when `/ride` ran → `commands.ride.already_riding`. Pre-state
    geometry must keep the mob ≥3.0 blocks from the vehicle (S6 now summons
    at [5.5, 64, 0.5], the boat at [2.5, 64, 0.5]). `getMaxPassengers()` is
    2 and a player fits `hasEnoughSpaceFor` (`:683-685,831-833`), so a player
    inside that box is ALSO auto-mounted — the shear operator must stand
    outside it (S6: [5.0, 64, 0.5], within the ~3.0 interact gate but x > 3.45).
15. **A mounted passenger's absolute position is never re-sent** — for a
    passenger, `ServerEntity.sendChanges` takes the rotation-only branch
    (`ServerEntity.java:151-160`: `MoveEntity.Rot` + dirty data, no position
    packet); the client derives the rider position from the vehicle. The
    harness client's `entities[id].pos` for a rider therefore stays STALE at
    its pre-mount value (stock run 3: mooshroom read [5.5, 64.0, 0.5] — the
    summon spot — while the cow was correctly added at the boat seat
    [2.5, 64.1875, 0.5]). Position assertions across a vehicle conversion
    must key off the VEHICLE's live position, not the source mob's.
16. **A witch's equipment is NOT deterministic — its own `aiStep` drinks
    potions** — every server tick `Witch.aiStep` rolls: 15% water-breathing
    when eye-in-water, 15% fire-resistance while burning, 5% healing when
    hurt, 50% swiftness when its target is >11 blocks away
    (`distanceToSqr > 121`); any hit calls
    `setItemSlot(MAINHAND, potion)` (`Witch.java:137-152`) → a SetEquipment
    addressed to the witch that has NOTHING to do with the conversion.
    Stock mutation run 1 proved it: flipping S2's `witch_eq.is_empty()`
    negative to `!is_empty()` PASSED on vanilla (a drink-roll fired in that
    window) while the original passed in run 4 — both "true" at different
    instants. The faithful contract is "the villager's gold_ingot is not
    copied" (asserted by item name), NOT "the witch has no equipment".
    Generalisation: never assert equipment-ABSENCE on a mob with an
    equipment-changing AI; assert the absence of the SPECIFIC copied item.

## Open questions

1. **Absorption (`:114`)** — confirm in a combat-scoped slice whether a
   post-conversion absorption copy is worth an exact damage-computation
   witness (health-index observable) or stays excluded.
2. **forcedAgeTimer (`:131`)** — the HAPPY_VILLAGER particle observable
   (`AgeableMob.aiStep:203-208`) needs a source with `forcedAgeTimer > 0`;
   no NBT tag reads it and breeding is the only setter found
   (`ageUp(seconds, forced=true)` callers: Dolphin/Panda feeding). A
   breeding-driven mooshroom→cow witness was not attempted — trace the
   breeding cooldown chain first.
3. **Shared flag 7 (`:64`)** — is there a stable elytra-glide pre-state for
   a converting mob (elytra equipment NBT + `FallFlying:1b`)? The target's
   immediate loss of glide (keepEquipment=false) makes even the snapshot
   window racy; needs a dedicated trace of `updateFallFlying` for the
   pre-conversion ticks.
4. **canBreakDoors (`:180-184`)** — a door-breaking behaviour witness
   (hard-difficulty zombie with `CanBreakDoors:1b` → drowned breaks a door)
   was not attempted; it is AI-interaction, not sync, and outside this
   slice's observation model.

## Stock witness results

### Stock run 1 — 2026-12-11 (`--ignored --test-threads=2`, rc=101)

Log: `scratchpad/entities/edge_conv_stock_run1.log`. Gate: mem 57551 < 62000,
swap 681 < 2000. **4 passed / 3 failed / 0 ignored, 62.44 s.**

Passed on vanilla 26.3 (the copy-rules hold as traced):

- `stock_pig_flag_battery_copies_the_convert_common_state` (S1 — flags/name/
  baby battery through `single(this, false, true)`),
- `stock_baby_villager_becomes_witch_losing_baby_and_equipment` (S2 — baby
  LOST via the `Mob.setBaby` no-op + equipment NOT copied, `keepEquipment=false`),
- `stock_pig_passenger_reboards_onto_the_converted_mob` (S5 — `:22-40`),
- `stock_leashed_pig_keeps_its_leash_through_conversion` (S7 — `:73-76`).

Failed — ALL THREE were harness-usage bugs in MY tests (vanilla is the source
of truth; fixed, NOT weakened; root causes + source citations in traps 13/14):

- S3/S4 (`zombie_pool...`, `slime_split...`): marked AFTER `effect_to` and
  awaited the index-10 particle event — the particle sync lands in the SAME
  pump batch as the effect-command response, so the post-mark window never
  saw it. Fixed to the accepted `edge_breed_transform` pattern (settle 2
  ticks, read live meta). The post-conversion copy assertions (drowned/
  children carrying the particles via their pairing snapshot) are unchanged.
- S6 (`mooshroom_in_boat...`): the mooshroom was summoned 1.0 block from the
  boat; `AbstractBoat`'s tick auto-mount (`:278-296`) had already boarded it
  when `/ride` ran → `commands.ride.already_riding`. Fixed by summoning the
  mooshroom 3.0 blocks away (outside the inflated box); `/ride` still does
  the mounting.

### Stock run 2 — 2026-12-11 (`--ignored --test-threads=2`, rc=101)

Log: `scratchpad/entities/edge_conv_stock_run2.log`. Gate: mem 57088 < 62000,
swap 681 < 2000. **6 passed / 1 failed, 116.23 s.**

- S3 (`zombie_pool...`) and S4 (`slime_split...`) now PASS — the trap-13 fix
  (settle + live-meta pre-state instead of mark-after-`effect_to`) was correct.
- S6 (`mooshroom_in_boat...`) still red: the build predated the `place` fix —
  the poke was sent from 10 blocks and vanilla's ~3.0 interact gate
  (`ServerGamePacketListenerImpl.java:2126-2137`) dropped it (empty window,
  no cow). Fixed by placing the operator at [5.0, 64, 0.5] (≈2.1 blocks from
  the boat-mounted mooshroom's box, outside the boat's auto-mount box —
  `getMaxPassengers()`=2 `AbstractBoat.java:831-833` + `hasEnoughSpaceFor`
  `:683-685` would otherwise auto-mount the operator and pollute the exact
  `[cow]` assertion).

### Stock run 3 — 2026-12-11 (`--ignored --test-threads=2`, rc=101)

Log: `scratchpad/entities/edge_conv_stock_run3.log`. Gate: mem 56126 < 62000,
swap 681 < 2000. **6 passed / 1 failed, 119.97 s.**

- S6 progressed past the shear (the `place` fix worked: the cow WAS added at
  the boat seat [2.5, 64.1875, 0.5] — the full shear→convert→vehicle chain
  ran on vanilla) and failed on MY stale position reference: the harness
  client's mooshroom position stayed [5.5, 64.0, 0.5] (the summon spot)
  because a passenger's own `ServerEntity` sends rotation-only packets
  (`ServerEntity.java:151-160`) — trap 15. Fixed by keying the `copyPosition`
  assertion off the BOAT's live position (x/z exact, y = seat offset band
  [-0.1, 0.5)).

### Stock run 4 — 2026-12-11 (`--ignored --test-threads=2`, rc=0)

Log: `scratchpad/entities/edge_conv_stock_run4.log`. Gate: mem 55967 < 62000,
swap 681 < 2000. **7 passed / 0 failed, 119.49 s** — every copy-rule witness
passes on vanilla 26.3 from that source (S3's 660-tick drowning window is the
long pole; it also exercised the >60 s harness notice without failing).

Companion SmolMC run from the SAME source: `edge_conv_smolmc_run4.log`,
rc=101, 0 passed / 7 failed — the failure set is byte-identical to run 1
(`diff` of the failure lists: empty), i.e. all seven remain the expected
precondition reds of the defect table, no new failure modes.

NOTE: run 4's S2 row passed on a LUCKY window — mutation run 1 (below)
proved its `witch_eq.is_empty()` form non-deterministic (the witch's own
`aiStep` drink-roll, trap 16). Run 5 carries the fixed contract.

### Stock run 5 — 2026-12-11, FINAL (`--ignored --test-threads=2`, rc=0)

Log: `scratchpad/entities/edge_conv_stock_run5.log`. Gate: mem 55532 < 62000,
swap 681 < 2000. **7 passed / 0 failed, 117.96 s** from the final staged
source (S2 equipment contract fixed to "no villager gold_ingot", trap 16).
Companion SmolMC run: `edge_conv_smolmc_run5.log` rc=101, 0/7 — identical
expected-red set.

## Mutation / negative controls

### Mutation run 1 — 2026-12-11 (throwaway clone, rc=0 — CONTROL FOUND A REAL BUG)

Log: `scratchpad/entities/edge_conv_mutation.log`. Clone:
`${VL_WORK_DIR:-/tmp/vl-work}/ent-conv-mut` (source-only clone, target symlinked to the
copy's cache; discarded after). Mutation: flip S2's `witch_eq.is_empty()`
negative to `!witch_eq.is_empty()` (expect the witch to HAVE equipment), run
`stock_baby_villager...` alone on vanilla.

**Result: the flipped test PASSED (rc=0)** — while the unflipped form passed
in stock run 4. Both "true" at different instants: the witch's own `aiStep`
drink-rolls (`Witch.java:137-152`) can equip a POTION mid-window (trap 16).
The mutation control did its job — it proved the ORIGINAL assertion was
non-deterministic and fixed the contract to "the villager's gold_ingot is
not copied" (asserted by item name). This is a harness-usage fix, not a
weakening: the copy-rule under test (`keepEquipment=false` -> no villager
item) is asserted exactly, and the positive trigger (the villager's own
gold_ingot SetEquipment in the same window) keeps the row non-vacuous.

### Mutation run 2 — 2026-12-11 (throwaway clone, rc=101 — CONTROL PASSED)

Log: `scratchpad/entities/edge_conv_mutation2.log`. Fresh clone of the FIXED
source; mutation: flip the corrected S2 assertion to REQUIRE the villager's
gold_ingot on the witch, run `stock_baby_villager...` alone on vanilla.

**Result: rc=101 — RED**, `Got [(0, "potion")]`: the assertion fails when the
contract is violated in the asserted direction, and the same window shows the
witch carrying ONLY its own drink-potion (never the villager's gold_ingot,
which the villager's pairing SetEquipment proves visible at item 1022 in the
same window). The corrected negative is therefore non-vacuous in BOTH
directions: presence detectable (positive trigger + mutation RED), absence of
the copied item asserted exactly. Trap 16 captured on the wire:
`t86 Equipment { id: 4, slots: [(0, Stack { item: 1271 (potion),
components: [(53, Potion { potion: Some(24), ... })] })] }`.

The throwaway clone was discarded after the run (symlink removed first; the
shared target cache kept only the rebuilt artifacts of the fixed source).

## STATUS

Authored in the isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-conv`.
**gate-1 validated — ACCEPT (2026-12-11); integrated on main (`84a55b7`).**
All four gates carry empirical evidence: **gate-1** fresh non-author validator
ACCEPT (blocking list EMPTY; 9 areas + the S2 corrected-contract determinism,
the index-16/17 sentinel safety, the weakness-particle FF 48 4D 48 bytes and a
chased-and-cleared expiry hazard independently re-derived from `unz/`), then a
targeted **re-review PASS** after two DOC-ONLY polish rounds (F1–F9, then the
F7 residual re-basing the deltaMovement/onGround NOT-covered reason on the
AddEntity-`vel` wire surface + the expected-value/damping problem) — both
coordinator-verified chain-exact (reverse-apply → old-SHA match) and doc-only;
**gate-2** SmolMC 0/7/7 on main (`edge_conv_integ.log`, rc=101, binds the run
logs to the polished/integrated bytes — all 7 reds fail at their intended
setup-masked preconditions: `/summon` drops mob NBT + villager/slime/mooshroom/
oak_boat are not MobKinds + no `/ride` + no lead-use); **gate-3** stock 7/7
rc=0 117.96s (run 5, the contract carriers for the masked types); **gate-4**
mutation run 2 KILL (rc=101) on the S2 contract-volatile line (author throwaway
clone, validator-reviewed; the mutated assert is byte-identical post-polish, so
the kill binds to the integrated bytes; run 1's surviving mutant is what exposed
the original non-determinism → the contract fix). Defects ENT-edge_conv-01..07
(all MISSING, all setup-masked). 30-row copy-rule matrix (18 covered
stock-verified + 12 source-traced not-covered); 16 traps.

Final evidence (logs under `scratchpad/entities/`):

| Run | Backend | rc | Result | Log |
|---|---|---|---|---|
| build2 | compile | 0 | clean after the snake_case rename | `edge_conv_build2.log` |
| smolmc_run5 (final source) | SmolMC | 101 | 0/7 — all expected precondition reds (defect table; failure set identical since run 1) | `edge_conv_smolmc_run5.log` |
| stock_run5 (final source) | stock 26.3 | 0 | **7/7 pass** | `edge_conv_stock_run5.log` |
| mutation run 1 | stock 26.3 | 0 | flipped `is_empty` PASSED → found the non-determinism (trap 16) | `edge_conv_mutation.log` |
| mutation run 2 | stock 26.3 | 101 | flipped contract REQUIREMENT went RED → assertion non-vacuous | `edge_conv_mutation2.log` |

(Intermediate runs 1-3 documented above: run 1 4/7 → three harness-usage bugs
found and fixed, never weakened; run 2 6/7 → S6 interact-gate fix; run 3 6/7
→ S6 passenger-position-reference fix; run 4 7/7 → mutation run 1 exposed the
S2 `is_empty` non-determinism → run 5 carries the fixed contract.)
