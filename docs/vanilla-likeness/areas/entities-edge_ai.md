# Entities edge slice: mob AI, goals, targeting and behavior (`edge_ai`)

Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_ai -- --test-threads=4`.
Stock witnesses: `VL_REFERENCE_ROOT=$REPO_ROOT CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_ai -- --ignored --test-threads=2`.
The ambient witness is long (up to 1020 server ticks); if it is flaky under
parallelism, run it alone with `-- --ignored --test-threads=1` and the filter
`vanilla_likeness::entities::edge_ai_ambient`.
All cases: **gate-1 validated — ACCEPT (2026-12-10)**. Expectations come only from `unz/`.

Modules (all under `crates/sessions/src/vanilla_likeness/entities/`):

| File | Content |
| --- | --- |
| `edge_ai_support.rs` | decoders/geometry: `rotate_heads`, `damage_from`/`damage_to`, `health_below`, bit-faithful `Mth.packDegrees`/`unpackDegrees` ports, `bearing_yaw_deg` (MC yaw convention `atan2(-dx, dz)`), `horizontal_disp`, `dist3`, `pen` (3-high glass containment ring) |
| `edge_ai_targeting.rs` | target acquisition and selection: HurtByTargetGoal retaliation at an invisible player, NearestAttackableTargetGoal nearest-player choice, chase head-yaw tracking |
| `edge_ai_swell.rs` | Creeper swell/detonation gated on line of sight (glass-ring seal, gated on `Cb::Explode`) |
| `edge_ai_animals.rs` | PanicGoal fleeing (pig, sheep) and TemptGoal attraction (cow, pig, sheep) |
| `edge_ai_ambient.rs` | first ambient-sound bound (zombie, the 1000-baseTick guarantee of `Mob.baseTick`) |

## Coverage

| Mechanic | Vanilla source (`unz/`) | Tests (SmolMC name; stock witness is `stock::<name>` in the same module) | Boundaries / variants |
| --- | --- | --- | --- |
| Retaliation vs invisible player | `world/entity/ai/goal/target/HurtByTargetGoal.java` (`HURT_BY_TARGETING` = `forCombat().ignoreLineOfSight().ignoreInvisibilityTesting()`, no range set; `canUse` once per `getLastHurtByMobTimestamp`; `start` sets target, `unseenMemoryTicks = 300`); `world/entity/ai/targeting/TargetingConditions.java` `test` (visibility-percent gate); `world/entity/LivingEntity.java` `getVisibilityPercent`/`getArmorCoverPercentage`; `world/entity/monster/zombie/Zombie.java:129` (`NearestAttackableTargetGoal(Player, mustSee)`) + `:136` (FOLLOW_RANGE 35); `world/entity/ai/attributes/Attributes.java:24` (ENTITY_INTERACTION_RANGE 3.0); `server/network/ServerGamePacketListenerImpl.java:2091` (attack buffer 3.0); `world/entity/ai/goal/MeleeAttackGoal.java` | `hurt_by_target_anger_at_an_invisible_player` | natural acquisition range 2.45 (35 x 0.07) vs punch reach 6.0 (eye-to-AABB 4.7 at 5.0 blocks); pre-window silence + post-punch melee |
| Nearest-player selection | `world/entity/ai/goal/target/NearestAttackableTargetGoal.java` `findTarget` (getNearestPlayer, min `distanceToSqr`, strict `<`) + `:38` (`randomInterval = reducedTickDelay(10) = 5`); `server/level/ServerEntityGetter.java` `getNearestEntity`; `world/entity/ai/goal/Goal.java:52` (`positiveCeilDiv(ticks, 2)`) | `nearest_attackable_target_goal_selects_the_nearest_player` | victim 8.0 vs decoy 14.0 (both inside the acquisition bound of BOTH backends: SmolMC 16, vanilla FOLLOW_RANGE 35); per-seed invariant "victim = player nearer the zombie at check time" |
| Chase head-yaw tracking | `world/entity/ai/goal/MeleeAttackGoal.java` `tick` (`setLookAt(target, 30, 30)` every tick); `world/entity/ai/control/LookControl.java` `tick` (rotateTowards, max 30 deg/tick); `world/entity/Mob.java:832` (`getMaxHeadYRot` 75), `:836` (`clampHeadRotationToBody`); `server/level/ServerEntity.java` `sendChanges` (RotateHead when the packed byte changes); `util/Mth.java:176` (`packDegrees` = `(byte) floor(angle*256/360)`) | `chasing_zombie_head_yaw_tracks_the_target` | >= 1 RotateHead within 80 ticks; last packed yaw decodes within 45 deg of the zombie->player bearing |
| Creeper swell LOS gate | `world/entity/ai/targeting/TargetingConditions.java` `test` 89-95 (mob acquisition requires `hasLineOfSight`); `world/entity/LivingEntity.java:3556-3568` (`hasLineOfSight` eye-to-eye, `ClipContext.Block.COLLIDER`, MISS = clear); `world/entity/ai/goal/target/NearestAttackableTargetGoal.java:40` (`forCombat().range(followDistance)`); `world/entity/monster/Creeper.java:75` (target prio 1, Player, mustSee), `:68` (SwellGoal prio 2), `:54` (DEFAULT_EXPLOSION_RADIUS 3); `world/entity/ai/goal/SwellGoal.java` `canUse` (false without a target) | `creeper_swell_requires_line_of_sight_to_the_player` | phase 1: sealed 60 ticks -> no `Cb::Explode`, creeper still tracked; phase 2: ring removed -> Explode radius 3.0 within 90 ticks, creeper removed |
| Panic flee | `world/entity/ai/goal/PanicGoal.java` (`shouldPanic` = `getLastDamageSource().is(PANIC_CAUSES)`; `findRandomPosition` = `DefaultRandomPos.getPos(mob, 5, 4)`; `start` -> `navigation.moveTo(pos, speedModifier)`; `canContinueToUse` = `!navigation.isDone()`); `net/minecraft/tags/DamageTypeTags.java:42` + `data/minecraft/tags/damage_type/panic_causes.json` (`#minecraft:is_player_attack`); `world/entity/animal/pig/Pig.java:83` (PanicGoal 1.25) + `:98` (speed 0.25); `world/entity/animal/sheep/Sheep.java:78` (1.25) + `:111` (0.23) | `pig_panics_and_flees_after_being_hit`, `sheep_panics_and_flees_after_being_hit` | punch registers a DamageEvent <= 10 ticks; flee displacement > 0.5 blocks <= 60 ticks (flee speeds 0.3125 / 0.2875 blocks/tick) |
| Tempt attraction | `world/entity/ai/goal/TemptGoal.java` (`TEMPT_TARGETING` = `forNonCombat().ignoreLineOfSight()` + main/off-hand item predicate; `canUse` -> `getNearestPlayer(range(TEMPT_RANGE))`; `tick` -> `moveTo(player, speedModifier)`, `stopNavigation` within `stopDistance` 2.5; `calmDown` = `reducedTickDelay(100)` = 50; `canContinueToUse` = `canUse` holds the MOVE flag); `world/entity/ai/attributes/Attributes.java:47` (TEMPT_RANGE 10.0); `world/entity/animal/cow/AbstractCow.java:45` (1.25, COW_FOOD) + `:60` (speed 0.2); `world/entity/animal/pig/Pig.java:88` (1.2, PIG_FOOD); `world/entity/animal/sheep/Sheep.java:80` (1.1, SHEEP_FOOD); `data/minecraft/tags/item/cow_food.json` (wheat), `pig_food.json` (carrot, potato, beetroot), `sheep_food.json` (wheat) | `cow_follows_the_player_holding_wheat`, `pig_follows_the_player_holding_a_carrot`, `sheep_follows_the_player_holding_wheat` | approach to < 4.5 blocks within 60 ticks (speeds 0.25 / 0.3 / 0.253); still < 6.0 after +20 ticks (stop distance 2.5 + MOVE flag locked) |
| Ambient first-sound bound | `world/entity/Mob.java:327` (`baseTick`: `random.nextInt(1000) < ambientSoundTime++`), `:342` (`resetAmbientSoundTime` = `-getAmbientSoundInterval()` = -80), `:128` (field, starts 0); `server/level/ServerLevel.java:1127` (`playerlist.broadcast` within `sound.getRange(volume)` = 16.0); `sounds/SoundEvents.java:1811` (`entity.zombie.ambient`) | `zombie_first_ambient_sound_within_the_1000_tick_bound` | first sound guaranteed <= 1000 baseTicks; detected within a 1020-tick window; NoAI zombie + creative observer; observer closes gap past 10 blocks to stay in the 16-block sound range |

Self-check (plain `#[test]`): `edge_ai_support_self_check` — `packDegrees`
round-trips and the 360/256 = 1.40625 deg quantisation (incl. the Java byte
wrap 135 -> -121), the bearing convention (west +90, east -90, south 0, north
180), `wrap_deg`, `horizontal_disp`, `dist3`.

## Defects

Repro: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh <test path>`.
The class is the first failure class; later assertions of a test are reached only
once that is fixed. Each defect below is confirmed vanilla-correct by its stock
witness passing (the identical scenario runs against vanilla 26.3).

| ID | Class | Tests | Vanilla expectation (source) | Observed on SmolMC |
| --- | --- | --- | --- | --- |
| ENT-edge_ai-01 | MISSING | `edge_ai_targeting::hurt_by_target_anger_at_an_invisible_player` | A mob that was attacked retaliates against its attacker even when the attacker is invisible: `HurtByTargetGoal` uses `HURT_BY_TARGETING = forCombat().ignoreLineOfSight().ignoreInvisibilityTesting()` with no range set (`world/entity/ai/goal/target/HurtByTargetGoal.java`); the zombie targets the attacker and `MeleeAttackGoal` closes in | The invisible player takes no damage before the punch (correct: natural acquisition is blocked) and the punch registers (DamageEvent for the zombie), but the zombie never retaliates — SmolMC excludes invisible players from the per-tick target candidate list outright (`replication/mobs.rs:799` `game.effects.is_invisible()` -> skip), so a retaliation target is never set |
| ENT-edge_ai-02 | MISSING | `edge_ai_animals::cow_follows_the_player_holding_wheat`, `...::pig_follows_the_player_holding_a_carrot`, `...::sheep_follows_the_player_holding_wheat` | `TemptGoal` attracts the animal to a player holding its food tag: `canUse` -> `getNearestPlayer(range(TEMPT_RANGE = 10))`, `tick` -> `moveTo(player)` (`world/entity/ai/goal/TemptGoal.java`); food tags `data/minecraft/tags/item/{cow,sheep,pig}_food.json` (wheat / wheat / carrot+potato+beetroot) | None of the three animals approaches the food holder (60-tick timeout x3): SmolMC has no TemptGoal / held-item attraction logic in the mob tick (`replication/mobs.rs`) |
| ENT-edge_ai-03 | MISSING | `edge_ai_ambient::zombie_first_ambient_sound_within_the_1000_tick_bound` | `Mob.baseTick` guarantees a first ambient sound within 1000 baseTicks: `if (isAlive && random.nextInt(1000) < ambientSoundTime++)` (`world/entity/Mob.java:327`), broadcast within `SoundEvent.getRange` 16.0 (`server/level/ServerLevel.java:1127`) | No `entity.zombie.ambient` (nor any Sound packet for the zombie) reaches the observer in 1020 ticks, although the zombie is tracked, moves and emits RotateHead: SmolMC does not emit mob ambient sounds |

## Traps found while tracing

1. **The DamageEvent lands a few server ticks after the attack packet.**
   `handleAttack` -> `hurtServer` -> `broadcastDamageEvent` is processed on a
   server tick, not on packet arrival. The first panic test sampled the event
   stream after `tick(2)` and saw nothing (a false failure). Fixed with a
   bounded `step_until(mark, 10)`; the same fix went into the T1 punch check.
   SmolMC probe confirmed the event (source_type 34, cause 1, direct 1, ~t4).
2. **SmolMC sends sounds as `sound: -1` + an inline `"minecraft:..."` name.**
   A numeric-only SoundEvent-id filter misses `entity.zombie.ambient` entirely.
   The ambient test now uses `sound_count` (matches both forms). The first-run
   ambient failure is only trustworthy after this fix; the re-run is definitive.
3. **Creeper primed sound and swell-dir metadata are unreliable on SmolMC**
   (ENT-edge_sync-09). First-run dumps: one creeper swelled and exploded without
   emitting either signal; another run emitted one primed sound at a wrong
   position (`[20, 512, 20]`) and one swell-dir `(16, Int(1))`. The swell test
   therefore gates on `Cb::Explode` — the one detonation signal both backends
   emit reliably.
4. **Never assert the explosion centre y.** SmolMC reports y = 64.49 where
   vanilla reports 64.0 (CMB-edge_mobs-05); the swell test asserts radius and
   removal only.
5. **`Goal.canContinueToUse` defaults to `canUse`**
   (`world/entity/ai/goal/Goal.java:17-19`). This is why the strict 7-block
   swell-abort band is not isolatable over the wire: once the target is past
   3 blocks the aborted `SwellGoal` stops, and `MeleeAttackGoal`
   (`Creeper.java:71`, prio 4) re-approaches and re-swells. The abort is only
   wire-visible via `DATA_SWELL_DIR` (index 16), which SmolMC does not emit
   reliably (trap 3).
6. **Harness deadlock guard.** Helpers that take `st()` (`entity()`,
   `position()`) must never be called inside `until`/`step_until` predicates
   (`harness/mod.rs:112`); hoist the id/position into locals. The nearest-
   target test originally called `a.entity()` inside its predicate and
   deadlocked; fixed by hoisting `a_id`.
7. **SmolMC ignores `/summon` NBT, including `NoAI`** (LXM-05 /
   ENT-edge_sync-04). The ambient zombie can drift out of the 16-block sound
   range; the test closes half the gap whenever it passes 10 blocks (a no-op on
   stock, where NoAI keeps the zombie at its spawn point).
8. **The invisibility shared-flag bit is not synced on `effect give`.** SmolMC
   re-broadcasts shared flags only on combat/burn events, so gating on the 0x20
   bit after `effect give @s minecraft:invisibility 100 0 true` hangs (that is
   an edge_sync concern, not an AI one). The gate was removed; the pre-window
   negative is instead backed by the post-punch attack inside the same
   scenario (positive evidence the attack machinery is live).
9. **A long `move_player` is rejected by SmolMC's faithful movement check.**
   SmolMC implements vanilla's per-packet movement validation (`movecheck.rs`: a
   packet whose SQUARED distance from the last accepted position exceeds
   `limit` = 100 — i.e. more than 10 blocks — is rubber-banded back), while
   stock's `move_player` uses `tp` (a command that bypasses the check). The same
   setup therefore succeeds silently on stock and fails on SmolMC. The
   nearest-target test first placed its decoy 40 blocks away with one move
   packet; on SmolMC the decoy stayed beside the victim and the zombie attacked
   it — misread as a targeting defect until a `step_until` timeout dump showed
   the DamageEvent landing on the decoy. Fixed by stepping the decoy in <= 8-block
   increments (backend-independent) to 14.0 blocks from the zombie, inside both
   acquisition bounds. Any future dual-backend test that places a player far away
   must step the move; `move_player` alone will not cross 10 blocks on SmolMC.

## Open questions

- SmolMC's flat 16-block acquisition bound (`d2 <= 256.0`, `mobs.rs:898`) is
  the `Mob.createMobAttributes` default (`Mob.java:175`), not a per-species
  FOLLOW_RANGE — the zombie's is 35 (`Zombie.java:136`). The nearest-target test
  uses an 8.0-block victim so it stays inside both bounds; whether SmolMC
  under-acquires a valid vanilla target in the 16-35 block band is a separate
  (SmolMC-visible) defect probe and is not authored here.
- (Two questions from the first draft were resolved during this slice and became
  defects: the absent ambient-sound cadence — ENT-edge_ai-03; and the blanket
  exclusion of invisible players from the target candidate list also blocking
  `HurtByTargetGoal` retaliation — ENT-edge_ai-01.)

## Not covered (with reasons)

- **The strict 7-block swell-abort band** (`SwellGoal.tick` `distanceToSqr >
  49.0`): already covered SmolMC-only by
  `entities::ai_deep::creeper_swell_aborts_when_player_retreats_beyond_seven_blocks`.
  A dual/wire version is not isolatable: `Goal.canContinueToUse` defaults to
  `canUse` (traps 5-6 above are the mechanism), so beyond 3 blocks the aborted
  SwellGoal stops and MeleeAttackGoal re-approaches and re-swells; the abort
  itself is only wire-visible through `DATA_SWELL_DIR`, which SmolMC does not
  emit reliably (ENT-edge_sync-09). A first-run dump confirmed the cascade: two
  creepers hurt and knocked back by each other's blasts both exploded.
- **Creeper fall-swell boost** (`Creeper.java:92-94`: `swell += fallDistance *
  1.5`, capped at `maxSwell - 5`): the trigger needs a measurable fall, and
  SmolMC has no fall damage / fall-distance pipeline yet (ENT-edge_phys-06
  prerequisite), so the boost cannot be set up deterministically.
- **Zombie LOS memory window** (`TargetGoal` keeps the target for
  `reducedTickDelay(60)` = 30 ticks without sight): no per-seed wire separation
  from the `randomInterval = 5` acquisition roll within a bounded window.
- **Skeleton strafe / retreat bands**: RNG-driven and needs a bow-equipment
  fixture the spawn support does not have (budget decision).
- **Tempt wrong-food negative control**: stroll speed (<= 0.25 blocks/tick) is
  close to tempt speed (0.25-0.3), so a "wrong food" negative window cannot be
  separated from random-stroll approach per-seed. The food-tag binding is
  source-derived; only the positive attraction is wire-tested.
- **Ambient inter-sound gap** ([81, 1080] ticks after the -80 reset): a second-
  sound check would need up to 1080 more ticks per witness (runtime).
- **Panic duration and speed factors** (2.0 / 1.25 / 1.25): no speed sync on
  the wire and the flee target is random within the +/-5 box, so only "flees
  away" is observable.
- **Explosion centre y**: CMB-edge_mobs-05 (SmolMC y = 64.49 vs vanilla 64.0).
- **FloatGoal 0.8 jump**: physics scope (`entities::edge_phys`).
- **Sprint / swim / fall-flying flag bits**: edge_sync scope.
- **LookAtPlayerGoal 2% roll**: the random-roll branch is not wire-separable
  from RandomLookAround within a bounded window.
- **Non-spawnable species** (chicken, villager, golem): spawn-support budget
  decision; the AI paths they would add (tempt with seeds, trade targeting,
  golem attack) are not in this slice's scope.

## Stock witness results

10 stock witnesses, all passing (`edge_ai_stock1.log`, 152.40 s,
`--test-threads=2`). Each SmolMC scenario runs identically against vanilla 26.3
and passes, confirming every expectation and setup is vanilla-correct; the 5
SmolMC failures are SmolMC-side defects (ENT-edge_ai-01..03), not scenario bugs.

After fixing the T2 setup (trap 9: the decoy was placed with a single 40-block
move packet that SmolMC's faithful movement check rejects; stock's `tp` bypasses
it), the stock T2 witness was re-run against the corrected scenario (decoy
stepped to 14.0 blocks from the zombie) and passes (`edge_ai_stock_t2b.log`,
53.57 s, `--test-threads=1`). The other 9 witnesses are untouched by the T2
change and remain as validated in `edge_ai_stock1.log`.

## STATUS

SmolMC: 11 tests (10 scenarios + 1 self-check) — **6 passed, 5 failed**
(`edge_ai_smol3.log`, 10.20 s).
Passed: `edge_ai_support_self_check`,
`nearest_attackable_target_goal_selects_the_nearest_player`,
`creeper_swell_requires_line_of_sight_to_the_player`,
`chasing_zombie_head_yaw_tracks_the_target`, `pig_panics_and_flees_after_being_hit`,
`sheep_panics_and_flees_after_being_hit`.
Failed (all defect reports, each stock-confirmed vanilla-correct):
`hurt_by_target_anger_at_an_invisible_player` (ENT-edge_ai-01),
`cow/pig/sheep_follows_the_player_holding_*` (ENT-edge_ai-02),
`zombie_first_ambient_sound_within_the_1000_tick_bound` (ENT-edge_ai-03).
Stock: 10 witnesses — **10 passed** (`edge_ai_stock1.log`); the corrected T2
geometry re-validated in `edge_ai_stock_t2b.log`. The nearest-target scenario
was fixed during this slice (trap 9: a backend-dependent decoy placement, not a
SmolMC defect), so it is not in the defect list.
