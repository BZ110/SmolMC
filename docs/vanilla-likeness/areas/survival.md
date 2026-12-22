# Survival

Run `scripts/vanilla_likeness/test.sh vanilla_likeness::survival::`.
The latest integrated-tree run (`agent/runs/shard-hny3fxtd`, survival prefix,
HEAD `5bd52bf` + beds slice) executed 378 tests under `survival::` with 301
passes and 77 failures (all pre-existing: air, fall modifiers/sounds, effects
attribute cluster, potion catalog, exhaustion PVP, lava_burn race).

| Mechanic | Vanilla source | Checked paths |
| --- | --- | --- |
| Exhaustion and vitals | `world/food/FoodData.java`, `ServerPlayer.java` `doTick`, `Player.java` | Strict exhaustion threshold, clamping, saturation depletion order, fast and slow regeneration, Easy starvation, movement and damage exhaustion |
| Consumption | `world/item/component/Consumable.java`, `Foods.java`, `LivingEntity` item-use ticks | Use duration, nutrition/saturation, full-food restrictions, observers, sounds, remainders, golden apples and milk |
| Falling | `ServerGamePacketListenerImpl.handlePlayerPositionChange`, `LivingEntity.calculateFallDamage`, block `fallOn` | Integer/float boundary vectors, partial moves, landing, Jump Boost, Resistance, Slow Falling, absorption, water, hay, beds and slime |
| Breathing | `LivingEntity.baseTick`, `Entity.isEyeInFluid`, `ServerEntity.sendDirtyEntityData` | Air depletion and replenishment, drowning, event 67, water breathing and shallow water |
| Fire and lava | `BaseFireBlock`, `LavaFluid`, `Entity.baseTick`, `LivingEntity.hurtServer` | Ignition, repeat burn and lava damage, exhaustion, water extinguish and status flags |
| Effects | `world/effect/MobEffectInstance.java` and effect subclasses, `LivingEntity`, `ServerPlayer.onEffectAdded` / `onEffectUpdated` | Amplifiers, attribute changes, instant and periodic effects, overlapping durations, expiry and synchronization |
| Beds & respawn | `world/level/block/BedBlock.java`, `ServerPlayer.startSleepInBed`, `PlayerList.respawn`, `BedRule` | Daytime `bed.no_sleep` overlay, nighttime `Pose.SLEEPING` + 100-tick night skip, broken-bed respawn `GameEvent(NO_RESPAWN_BLOCK_AVAILABLE=0, 0.0)` |

## Defects

| ID | Class | Vanilla expectation and source | First observed deviation or status | Test under `survival` |
| --- | --- | --- | --- | --- |
| SUR-01 | MISSING | 26.3 `Items` and `MobEffects` register the foods and effects used in the generated/parameterized cases. | 71 explicit unsupported fixture outcomes in inherited full run. | `effects::add_packet_blindness` or the inventory failures listed in `full2-failures.tsv` |
| SUR-02 | DISCREPANCY / INVESTIGATE | `FoodData.tick` consumes exhaustion above 4.0, saturation before food, with branch-specific regeneration/thresholds. | Exhaustion and regen state streams differ. Several observations depend on the separate movement exhaustion and damage path and need isolated baselines. | `food::exhaustion_8_0_consumes_only_one_food` |
| SUR-03 | DISCREPANCY | `Foods` supplies nutrition and saturation modifier. `FoodData` computes saturation in Java `float`. | Beef/porkchop saturation shows `1.8` versus expected `1.8000001`, and completion or periodic use feedback also differs in separate tests. | `eating::eat_beef`, `eating::observer_hears_chewing_cadence` |
| SUR-04 | DISCREPANCY / INVESTIGATE | `LivingEntity.baseTick` decrements air per underwater tick and replenishes it by four. `Entity.baseTick` and the lava block-effect timeline control burn damage. | Air packets reported at ten-tick intervals under water (batched ≥10 sync; S3 slice). **lava_burn resolved 2026-12-22**: the row's flip is a delivery-order race (ingress-first reads the post-move pose → no exit-tick re-ignition; pass-first reads the stale pose → re-ignition) — no explicit tie-break, single current_thread runtime, codegen-sensitive. The row's exact-tick assertion MATCHES vanilla (`Entity.checkInsideBlocks` path sweep, `LavaFluid.entityInside`); the gap is production: `hazard_contact` is pose-only with no movement sweep. Fix slice: add the vanilla path sweep to the hazard pass (re-derives `combat/fluid_tests.rs` pinned exit timeline); row then passes under any order. | `air::air_decreases_one_per_tick_underwater`, `fire::lava_burn_lasts_fourteen_hits_after_leaving` |
| SUR-05 | DISCREPANCY | `MobEffectInstance.update`, `LivingEntity.tickEffects`, and effect classes define hidden-effect restoration and periodic pulses. | Two overlap cases lack the update restoring the weaker effect. Packet flags and periodic effects diverge. | `effects::stronger_shorter_effect_hides_and_restores_weaker` |
| SUR-06 | FIXED (2026-12-22, beds slice) | `BedBlock.useWithoutItem` sets respawn & sends daytime `block.minecraft.bed.no_sleep` overlay; nighttime click sets `Pose.SLEEPING` (2) and skips night after 100 ticks; broken-bed respawn emits `GameEvent(0, 0.0)`. `SleepStatus.sleepersNeeded = max(1, ceil(active*pct/100.0F))` gates the skip; join/leave recompute the list (`ChunkArea.onTrackingStart/End`); sleepers recheck the bed rule per tick (`Player.tick`, `LivingEntity.baseTick`); a successful sleep fires `SLEPT_IN_BED` (announced once while `show_advancement_messages`). | Resolved: daytime overlay, `Pose.SLEEPING`/`SLEEPING_POS_ID` + 100-tick skip, `GameEvent(0,0)` respawn, quorum rows (pct 33/50/67/0), join/leave recount, daylight/bed-gone wake, kill wake, advancement all green (`beds` + `beds_gaps_effects`, 12/12; validator ACCEPT-WITH-FINDINGS; mutation KILLED on the `dark_outside` threshold). **Amendment record**: `nighttime_bed...skips_after_100_ticks` was an AUTHORED-RED (baseline shard-mir8vxbd:15): 2 players at pct 100 → needed 2 → one sleeper can never skip; fixed to pct 50 (needed `max(1,ceil(1.0F))=1`, `SleepStatus.java:26-28` + `ServerLevel.java:350-352`), observer + skip intent preserved. Follow-ups recorded: A1 join-within-<1-tick-of-deadline stale quorum (pull-forward mitigates), A2 leaver receives leave-recount overlay (vanilla removes first), C1 advancement wire deltas (`Arg::Str` name, no hover). | `beds::daytime_bed_interaction_sets_respawn_and_sends_no_sleep_overlay`, `beds::nighttime_bed_interaction_enters_sleeping_pose_and_skips_after_100_ticks`, `beds::broken_bed_respawn_sends_no_respawn_block_available_game_event`, `beds_gaps_effects::*` |

For independent rechecks, extract failures with
`rg '^vanilla_likeness::survival::' target/vl-recovered/logs/full2-failures.tsv`.
In `burning_deals_one_every_20_ticks`, an inherited late fix sets food to 17
and saturation to zero. This disables vanilla natural regeneration before
sampling damage and preserves the original one-point expectation. Drowning
tests that inspect total health need the same kind of isolation from regen.
End-to-end cases that can be run repeatedly after the full run should include
lava contact, air transitions, exhaustion and water surface boundaries.
