# Blocks, placement and loot

Run `scripts/vanilla_likeness/test.sh vanilla_likeness::blocks::`.
All cases await independent contract approval. The latest full run
(`agent3-full.log`) ran 1,839 tests under `blocks::` with 1,072 passes and
767 failures.

| Mechanic | Vanilla source | Checked paths |
| --- | --- | --- |
| Mining progress | `ServerPlayerGameMode.handleBlockBreakAction` and `tick`, `BlockBehaviour.getDestroyProgress`, `Player.getDestroySpeed`, `Tool` and `ToolMaterial` | 86 block facts, 626 block/tool rows expanding to 1,212 cases. Includes 0.7 stop boundary, immediate and unbreakable cases. |
| Drops | `ServerPlayerGameMode.destroyBlock`, `Block.playerDestroy` and `popResource`, `data/minecraft/loot_table/blocks/` | 605 deterministic block and tool combinations. Compare the multiset of initial item stacks over five ticks after the source block breaks. |
| Slabs and wall torch | `SlabBlock.getStateForPlacement` and `canBeReplaced`, `StandingAndWallBlockItem`, `WallTorchBlock.canSurvive` | Side-half floating-point boundary, waterlogged double placement, support orientation |
| Gravity | `FallingBlock.onPlace` and `tick`, `FallingBlockEntity.fall` and `getAddEntityPacket` | Placed sand and gravel with two-tick delay, origin cell and original state ID |
| Fluids | `BucketItem.use`, `WaterFluid.getTickDelay`, `LavaFluid.getTickDelay`, `FlowingFluid.spreadToSides`, `LiquidBlock.shouldSpreadLiquid`, `FlowingFluid.getDropOff` | Water & lava bucket placement/pickup, source distance-7 decay & item pushing, overworld lava dropOff=2 30-tick spread, water meeting lava source (obsidian) & flow (cobblestone) + fizz |
| Doors & farming | `DoorBlock`, `HoeItem.useOn`, `CropBlock`, `SaplingBlock`, `BoneMealItem.useOn`, `LevelEvent.PARTICLES_PLANT_GROWTH` | Oak door two-half placement/toggle/open+close sounds/break drop, wooden hoe soil tilling + wear + sound, bonemeal advancing wheat + `LevelEvent 1505` and growing oak sapling |
| TNT | `TntBlock.useItemOn` and `prime`, `PrimedTnt.tick` and `explode` | Flint and steel and fire-charge consumption, feedback and initial velocity, direct 80-tick fuse |

## Defects

| ID | Class | Vanilla expectation and source | Evidence | Test under `blocks` |
| --- | --- | --- | --- | --- |
| BLK-01 | INFRA, fixed | `ServerboundPlayerActionPacket.Action` encodes STOP as 3, with ABORT at 2. | The inherited encoder sent 2 for STOP and 1 for ABORT. The corrected encoder and 26.3 wire self-test preserve all existing block expectations. | `mining_matrix::stone__diamond_pickaxe::stop_after_n_ticks_accepted` |
| BLK-02 | MISSING / POLICY | Vanilla block and tool facts come from `Blocks`, `Items` and tag registries. | Some requested tools or states cannot be represented. Direct fixture edits to some container states return `FeatureDisabled`; use actual BlockItem placement when testing a supported container rather than classifying it as missing. | `drops::cases::stone__copper_pickaxe` |
| BLK-03 | DISCREPANCY | `FallingBlock.getDelayAfterPlace` returns two and `FallingBlockEntity.fall` carries the original state. | Gravel notice appeared one tick early in the first new full run; sand was absent at the tick-one check. Keep the assertions separate from placement preconditions. | `placement::unsupported_gravel_becomes_falling_block_after_two_ticks` |
| BLK-04 | INVESTIGATE | In `ServerPlayerGameMode.tick`, a too-early STOP arms delayed destruction, which completes once progress is at least 1.0. | For high tool progress, the next tick can already meet the full threshold. Review the negative mining case's end-of-tick observation against chunk broadcast order before treating its failure as a discrepancy. | `mining_matrix::*::stop_after_n_minus_1_ticks_rejected` |
| BLK-05 | DISCREPANCY | `WaterFluid.getTickDelay` (5), `LavaFluid.getTickDelay` (30, `dropOff=2` overworld), `LiquidBlock.shouldSpreadLiquid` obsidian/cobblestone + fizz. | Bucket placement, water distance-7 decay and pushing item downstream pass; tick-5 water flow, tick-30 lava `level=2` spread, lava cooling fizz and falling water onto lava source obsidian fail. | `fluids::water_bucket_source_spreads_sideways_after_five_ticks`, `fluids::lava_bucket_spreads_sideways_after_thirty_ticks_in_overworld`, `fluids::falling_water_onto_lava_source_forms_obsidian` |
| BLK-06 | INFRA, fixed | `Server::settle()` previously waited only 6 ms of packet silence while `worlds::lighting` `spawn_blocking` held `pending_commit`. | Fixed `Server::settle()` to wait until `!has_pending_block_commit()` and added `settle()` around `start`/`stop` in `mining_matrix.rs`. Two consecutive `blocks::` runs (`agent3-blocks-run1.log` and `agent3-blocks-run2.log`) both finished at `1065 passed; 764 failed; 0 ignored` with zero TSV diff, and `bricks__diamond_pickaxe` passed 5/5 repeats. | `drops::cases::bricks__diamond_pickaxe` |
| BLK-07 | MISSING | `TntBlock.useItemOn` accepts either flint and steel or a fire charge to prime the block. | Fire charge produced no primed-entity spawn. Flint and steel priming and the direct fuse check passed in the same run. | `explosions::fire_charge_primes_tnt_with_launch_sound_and_consumption` |
| BLK-08 | MISSING | `BoneMealItem.useOn` / `LevelEvent 1505` (`PARTICLES_PLANT_GROWTH`) emits `LevelEvent 1505` when fertilizing crops. | `bonemeal_on_wheat` advances wheat age and plays `item.bone_meal.use` sound, but omits `LevelEvent 1505`. | `doors_farming::bonemeal_on_wheat_advances_age_emits_level_event_1505_and_consumes` |

## Reference and audit evidence

`scripts/vanilla_likeness/blocks_derive.py` reproduced `generated.rs`
byte-for-byte in a disposable copy from `Blocks.java`, block tags and loot
data. The generator records 43 block/table groups outside its deterministic
evaluator. Random loot and contextual conditions require separate tests.

In the isolated slab mutation, reversing the chosen half made both side-click
tests fail with the complementary state ID. See `mutation-slab-side.log`.
In the isolated mining divisor mutation (`30. -> 20.` in `gameplay.rs:146`,
see `agent3-mutation-mining.log`), `stone__diamond_pickaxe::stop_after_n_minus_1_ticks_rejected`
failed while the instant `torch__hand::start_destroys_instantly` control passed.

The drop runner settles START and STOP without advancing time and checks
the same five-tick loot window even when expected drops arrive immediately.
This catches late extra drops while preserving the full-progress precondition.
The old all-failing drop log and mining counts mix wrong action inputs with
unimplemented behavior. Keep them for reproduction of the infrastructure
defect. Use the corrected-wire rerun for gameplay classification.

Priorities for expansion include separate delayed mining completion and
cancel tests, block and tool durability/sound feedback, gravity landing and
placement cancellation, fluids, light propagation, neighbor updates, fire,
doors, redstone, explosions and representative RNG-bounded loot cases.

## PvP-priority continuation: pumpkin and copper
52 pumpkin and 132 waxing main cases all blocked before interaction (pumpkin state and honeycomb item respectively). 6/6 final stock reps passed; initial pumpkin stock sound-ID issue corrected only in new candidate. Source maps and precise state/consumption/drop/sound assertions in pumpkin_carve and copper_wax. Multi-block waxing fixtures deferred.
