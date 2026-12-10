# Living entities and projectiles

Run `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::`.
All cases await independent contract approval. The latest full suite
(`agent3-full.log`) ran 40 cases under `entities::`, with 31 passes and
9 failures.

## Entities E2E expansion checkpoint, 2026-12-10

The Entities end-to-end expansion (objective: exhaustively expand the
Entities suite) recovered two unfinished waves into this worktree:

- **ENT batch** (isolated copies ENT-FISH/-LIFE/-LOOT/-PROJ, recovered 2026-12-10,
  files byte-identical to the copies): `fishing_deep.rs`, `lifecycle_deep.rs`,
  `loot_xp_matrix.rs`, `projectile_matrix.rs`. Only
  [entities-loot_xp_matrix.md](entities-loot_xp_matrix.md) has an area doc; the
  ENT-LIFE agent report is preserved at
  `scratchpad/entities/ENT-LIFE-final-report.md`. No stock witnesses were run
  for this batch. An independent source-only validation is in progress
  (`scratchpad/entities/VALIDATION_ENT_BATCH.md` when delivered).
- **Wave-1 edge batches** (isolated copies ent-edge_drops/-spawn/-phys/-sync,
  recovered 2026-12-10): 23 `edge_*` files plus the four slice docs
  [entities-edge_drops.md](entities-edge_drops.md),
  [entities-edge_spawn.md](entities-edge_spawn.md),
  [entities-edge_phys.md](entities-edge_phys.md),
  [entities-edge_sync.md](entities-edge_sync.md). The drops and spawn docs had
  unfilled placeholders; the coordinator filled them from the authoring logs
  (marked as reconstructed). One setup fix landed with the recovery: the
  edge_drops inventory helper expected a `/item replace` feedback key vanilla
  never sends (`EntityItemAccessor.java:73,85-86`); it now expects
  `commands.item.entity.replace.success.single.known_item`, which unblocks its
  10 stock witnesses for a rerun that is still pending.

Integrated baseline run 2026-12-10 (`scratchpad/recovered-entities-run1.log`,
main worktree at `6305978` + the recovered files, `target/vl-check`,
`--test-threads=4`): **719 registered, 99 passed, 410 failed, 210 ignored**
(the ignored are opt-in stock witnesses). Against the previous wave-1 full run
(292 tests, 75 passed): 0 lost passes, 0 new failures outside the new modules
(the 203 new failures are all `edge_*` first-failure defect reports; pass list
comparison in `scratchpad/recovered-run1.pass` vs
`scratchpad/wave1-fail.pass`). Per slice: edge_drops 5/101/82, edge_spawn
8/36/43, edge_phys 10/43/52, edge_sync 1/23/23 (pass/fail/ignored).

### ENT batch independent validation, 2026-12-10

The fresh non-author validator audited the four ENT files source-only against
`unz/` (full report: `scratchpad/entities/VALIDATION_ENT_BATCH.md`; the
coordinator re-verified both CRITICAL citations directly in `unz/` before
acting):

- `lifecycle_deep.rs` (8) and `loot_xp_matrix.rs` (16): **source-accepted**
  (8/8 and 16/16); every SmolMC failure is an honest setup mask
  (summon NBT ignored, MobKind limited, no XP orbs, no fall damage, no
  breeding). They remain Awaiting validation for the stock/mutation gates.
- `fishing_deep.rs` T1: **REJECTED and corrected** — vanilla never discards a
  dry-ground bobber: the authoritative zero-delta move clears `onGround`
  every other tick (`Entity.java:826-836,730-734,3968-3982`), so `life`
  (`FishingHook.java:164-172`) oscillates in {0,1}; corroborated by the live
  stock observation in REFERENCE.md finding #3. The test now asserts
  persistence over [rest+1180, rest+1300] and is renamed
  `bobber_on_dry_ground_is_never_discarded_by_the_1200_life_rule`; on current
  SmolMC it is a defect report (monotonic counter removes at cast+1200).
- `projectile_matrix.rs` melee test: **REJECTED and corrected** — attacking a
  non-`redirectable_projectile` arrow disconnects with
  `multiplayer.disconnect.invalid_entity_attacked`
  (`ServerGamePacketListenerImpl.java:2091-2119`; tag lists only
  fireball/wind_charge/breeze_wind_charge), matching the established
  dual-backend contract `combat/edge_melee_validation.rs::arrow_target`. The
  original test's SmolMC "ok" was a false pass fossilizing the documented
  CMB-27/CMB-edge_melee-11 "silently ignores" bug. The corrected test
  `melee_attack_on_embedded_arrow_disconnects_with_invalid_entity_attacked`
  is a defect report until production disconnects like vanilla.
- The validator confirmed three REAL SmolMC discrepancies the candidate tests
  detect: arrow water inertia (0.99 air drag applied inside water), embedded
  arrow pickup lockout ≥1 tick past vanilla's worst case, and missing
  lava↔arrow ignition. It also found the bite-window tests are blocked by a
  SmolMC water-surface/bobber-equilibrium deviation (bobber rests ~0.15 above
  the 8/9 water surface, `blockPosition()` = air ⇒ vanilla `isInWater` false).
- Setup fix with the same window: `edge_drops_support.rs::is_noise` now skips
  `chat.type.advancement.*` toasts — the stock closeout rerun
  (`scratchpad/entities/edge_drops_stock_rerun.log`: **77/82 passed**) showed
  netherite-hoe setups firing a `chat.type.advancement.challenge` toast that
  the reply matcher mistook for the command feedback; the 5 mining-XP stock
  witnesses are rerunning with the fix (`edge_drops_stock_rerun2.log`).
- Corrected tests + fresh verification runs are queued behind the build lock
  (`scratchpad/entities/ent_correction_verify.sh`; logs
  `ent_verify_*.log`), then go back to the same validator session for re-audit.

Wave 2 is running: `edge_ai` (mob AI/goals/targeting), `edge_breed`
(breeding/taming/growth/transformations) authoring, a source inventory scout,
and the ENT-batch validator. `edge_ride` (vehicles/mounts) is queued next.

| Mechanic | Vanilla source | Checked paths |
| --- | --- | --- |
| Mob pairing | `server/commands/SummonCommand.java`, `server/level/ServerEntity.java`, `network/protocol/game/ClientboundAddEntityPacket.java` | Cow, pig, sheep, zombie, skeleton and creeper type, requested coordinates, stationary spawn and data 0 |
| Health and identity | `world/entity/Entity.java`, `LivingEntity.java`, `SynchedEntityData`, species `createAttributes` initializers | Correct initial float at metadata index 9 after AddEntity, same-species IDs and UUIDs distinct |
| Utility throws | `world/item/{SnowballItem,EggItem,EnderpearlItem}.java`, `world/entity/projectile/Projectile.java` | Air use, one launch with owner, motion bounds for triangular spread and LpVec3 quantization, one item consumed |
| Cooldown | `ItemStack.use`, `world/item/component/UseCooldown.java`, `ItemCooldowns.tick`, `ServerPlayerGameMode.useItem` | Pearl at ticks 19 and 20, consumption and cooldown messages |
| Bow | `world/item/BowItem.java` `releaseUsing`, `getPowerForTime` | Two- and three-tick threshold, nonlinear half draw, cap at full draw, no arrow before release and consumption on valid shot |
| Entity lifecycle | `LivingEntity.tickDeath`, `Entity.baseTick`, `Entity.calculateFallDamage`, `LivingEntity.dropFromLootTable`, `ServerEntity` | Death `EntityEvent(3)` -> `+20` tick `EntityEvent(60)` + `RemoveEntities`, gravity/fall damage on midair cow, mob death drops matching loot-table item pools, entity ID uniqueness across spawn/despawn cycles |
| AI & goals | `SwellGoal`, `Mob.isSunBurnTick`, `MeleeAttackGoal`, `GroundPathNavigation`, `RangedBowAttackGoal`, `PanicGoal` | Creeper swell + 30-tick fuse explosion, daytime skeleton/zombie sunburn, zombie melee pursuit/attack, zombie obstacle navigation & creative player ignore, nighttime skeleton arrow shot, hurt cow panic sprint |
| Experience & projectile impact | `LivingEntity.dropExperience`, `Player.giveExperiencePoints`, `ThrownEnderpearl`, `AbstractArrow`, `Snowball`, `FireChargeItem`, `FishingHook` | Zombie (5 XP) & passive (1–3 XP) orb spawn and level-up boundary, arrow gravity/drag trajectory & full-draw impact, pearl teleport + 5 damage + `DamageEvent`, snowball zero-damage knockback, fire charge block placement, fishing rod cast & retract |
| Fishing | `FishingHook` constructor, `shouldStopFishing`, `retrieve`, `FishingRodItem.use`, `ServerEntity`, `ClientboundSoundPacket` | Standing eye origin, level and steep initial velocity, hook owner and hand selection, dry retrieval wear, cast and retrieve sound fields |
| Vehicles | `AbstractBoat`, `Minecart`, `Entity.getControllingPassenger`, `ServerGamePacketListenerImpl.handleMoveVehicle`, `PositionAndRotation` | Asymmetric paddle metadata, mounting and dismounting, rider position correction for a stationary ordinary-rail cart |

## Defects

| ID | Class | Vanilla expectation and source | Observed | Test under `entities` |
| --- | --- | --- | --- | --- |
| ENT-01 | MISSING | `ServerItemCooldowns.onCooldownEnded` sends the owner a zero-duration update when `ItemCooldowns.tick` expires the cooldown. | Observed `(tick 1, 20)` and `(tick 21, 20)` with no `(tick 21, 0)` expiry packet. | `projectiles::ender_pearl_cooldown_rejects_at_19_and_accepts_at_20` |
| ENT-02 | MISSING / DISCREPANCY | `LivingEntity.tickDeath` waits 20 ticks after `EntityEvent(3)` then broadcasts `EntityEvent(60)` poof particles before `discard()`. Mob fall physics apply `calculateFallDamage`. | Killed mob removes at `+20` ticks without `EntityEvent(60)` poof; midair-spawned cow falls to `y=64` with `0` fall damage (no metadata health reduction). | `lifecycle::killed_mob_sends_death_event_3_then_poof_60_and_removal_at_20_ticks`, `lifecycle::mob_spawned_in_midair_falls_under_vanilla_gravity_and_takes_fall_damage` |
| ENT-03 | MISSING | Killing mobs in `LivingEntity.dropExperience` spawns `experience_orb` entities (`5` XP zombie, `1–3` XP passive) granting XP/levels on pickup. | No `experience_orb` entities spawn across 25 ticks after killing zombies or cows. | `xp::killing_zombie_spawns_experience_orb_worth_five_xp`, `xp::passive_mob_kill_spawns_one_to_three_xp`, `xp::killing_two_zombies_crosses_level_one_at_seven_xp` |
| ENT-04 | MISSING / DISCREPANCY | `ThrownEnderpearl` damage (`5.0`) and `AbstractArrow` impacts emit `ClientboundDamageEventPacket`; `FireChargeItem.useOn` places `fire` on solid blocks; `AbstractArrow` hits mobs along aim ray. | Pearl dealt 5 damage without `DamageEvent(ender_pearl)`; fire charge threw a projectile instead of placing `fire`; full-draw arrow failed to hit cow `#1800000048` on initial fixture trajectory. (Bow power curve mutation in `target/vl-recovered/logs/agent3-mutation-bow.log` killed `bow_draw_ten_ticks_has_nonlinear_power` while keeping `cow::add_entity_fields` green.) | `projectiles::ender_pearl_impact_teleports_thrower_and_deals_five_ender_pearl_damage`, `projectiles::fire_charge_on_solid_block_places_fire_and_consumes_item`, `projectiles::full_draw_arrow_hits_mob_and_deals_vanilla_damage_range` |
| ENT-05 | DISCREPANCY | `FishingRodItem.use` uses `SoundSource.NEUTRAL` (6), volumes 0.5 and 1.0, pitch in `[0.4F / 1.2F, 0.5]`, and the player's feet coordinates through `ClientboundSoundPacket`. | Both events used source 7, volume 1.0, pitch 1.0 and fixed-point Y 524 at player Y 64.0. | `fishing::cast_and_retrieve_emit_separate_neutral_sounds` |
| ENT-06 | DISCREPANCY | `FishingHook(Player, Level, …)` with yaw and pitch zero starts 0.3 blocks south at the eye height from `Avatar.STANDING_DIMENSIONS`. | Pairing origin `[0.5, 65.52, 0.5]` instead of `[0.5, 65.62000000476837, 0.8]`. This failure precedes the velocity assertion. | `fishing::level_cast_starts_at_eye_height_and_flies_along_aim` |
| ENT-07 | INVESTIGATE | `FishingHook.tick`, `Entity.move`, and `ServerEntity` can report a dry ground contact. `FishingHook.retrieve` returns two wear when on ground. | The ground flag stayed false in the observed window. The wear assertion did not run. | `fishing::retrieving_empty_grounded_hook_wears_rod_by_two` |

Death, damage and loot outcomes already tested for sheep are listed with
[combat](combat.md).

## Independent source and mutation evidence

`Entity` declares eight base accessors. `LivingEntity` declares living flags
then health and initializes the latter to max health, above its tracked
default of 1. `ServerEntity` pairs with the non-default values. Its syncable
attribute packet enumerates instantiated attributes. The initial health
metadata tests therefore avoid assuming that every registered attribute
always appears on the wire.

The isolated `resume-mutation.yIBCBZ` copy changed `let health =
kind.max_health();` in `crates/sessions/src/replication/mobs.rs` to subtract
1. Baseline cow spawn fields and metadata both passed. Mutation spawn fields
still passed. `cow::initial_health_metadata` failed with actual
`Float(9.0)` and expected `Float(10.0)`. Log is
`target/vl-recovered/logs/mutation-mob-health.log`.

The isolated fishing mutation removed the offhand from the held-rod check.
Both hand-selection tests passed before the edit. The offhand case failed
after the edit and the no-rod control still passed. The original production
source was restored in the copy. See `antigravity-fishing-mutation.log`
under `target/vl-recovered/logs/`.

## Remaining coverage

Track AI goals and path selection, mob equipment and syncable attribute
updates, variant metadata, gravity and collisions, spawning/natural groups,
death and loot across species, breeding and growth, XP collection and level
boundaries, projectile flight/impact/critical damage, and the behavior of
fishing, eggs and pearls after an impact. Randomness in these paths needs
range invariants or a justified deterministic fixture.
