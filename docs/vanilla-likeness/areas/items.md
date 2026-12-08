# Inventory and items

Run `scripts/vanilla_likeness/test.sh vanilla_likeness::items::`.
The latest full run (`agent3-full.log`) ran 285 tests under `items::` with
233 passes and 52 failures. All cases await independent contract approval.

| Mechanic | Vanilla source | Checked paths |
| --- | --- | --- |
| Pickup, shift and swaps | `world/inventory/AbstractContainerMenu.java` `doClick`, `InventoryMenu.quickMoveStack` | Left/right division, max stacks, armor/offhand and hotbar routing, invalid destinations |
| Drag, pickup all, throwing | `AbstractContainerMenu.doClick`, `ContainerInput` | Interrupted and repeated drag stages, collection order and filters, negative/outside slot, single/all throw |
| Inventory synchronization | `ServerGamePacketListenerImpl.handleContainerClick`, `AbstractContainerMenu.broadcastChanges` | Predicted items and cursors, state ID, stale and invalid windows/corrective packets |
| Hands, creative and grid | `ServerGamePacketListenerImpl`, `InventoryMenu`, `ResultSlot` | Selected slots, Q/Ctrl+Q, offhand, creative slot actions, grid close and result routing |
| Item entities | `world/entity/item/ItemEntity.java`, `Player.drop`, `Inventory.add`, `ServerEntity.sendChanges` | Drop metadata and position/velocity, pickup from block or player, merge and range, lava, despawn timing and late pairing |
| Shared containers & pickup | `ChestBlock`, `ChestBlockEntity`, `AbstractFurnaceBlockEntity`, `ItemEntity.playerTouch`, `ServerGamePacketListenerImpl.handleContainerClick`, `AbstractContainerMenu.broadcastChanges` | Two players opening single chest, double chest (`generic_9x6`, 90 slots), and furnace (`ContainerData` smelting progress), plus contested ground item pickup race with exact conservation and single `TakeItem` winner |

## Defects

| ID | Class | Vanilla expectation and source | First observed deviation | Test under `items` |
| --- | --- | --- | --- | --- |
| ITM-01 | MISSING / POLICY | The required items exist in `Items`. Creative mode supports specific slot actions. | Four unsupported-item fixtures and five blocked creative setup cases (`set_game_mode: Disabled`). | `hands::creative_set_slot_works_in_creative` |
| ITM-02 | DISCREPANCY | Vanilla `AbstractContainerMenu` reports individual corrections for current state IDs and no update for correct predictions. | Full `SetContent` observed after correct prediction, invalid slot and several single-slot cases. | `sync::sync_correct_prediction_sends_no_container_packets` |
| ITM-03 | DISCREPANCY / INVESTIGATE | `AbstractContainerMenu.doClick` has two-pass PICKUP_ALL and a QUICK_CRAFT state machine. | Five collection failures and two interrupted/restarted drag failures. Recheck authoritative inventory evidence per case. | `pickup_all::pickup_all_second_pass_takes_from_full_stack`, `drag::drag_double_start_resets` |
| ITM-04 | DISCREPANCY | `Player.drop` uses aim and randomized velocity. `ItemEntity.tick`/`playerTouch` applies pickup delay and merge rules. | Pitch-up/down cases received the same vector, 10-tick block pickup and offhand priority diverged, and vanilla-space compatible merges failed. | `entity::drop_velocity_follows_pitch_down`, `entity::pickup_delay_of_block_drop_is_10_ticks` |
| ITM-05 | DISCREPANCY / INVESTIGATE | `ItemEntity.hurtServer` and `ServerEntity.sendChanges` govern lava damage, movement and resting synchronization. | No generic burn sound in the tested contact, and wire movement cadence differs. Lava contact preconditions and motion-based packet phase need isolated checks. | `entity::lava_burn_plays_generic_burn_sound`, `entity::item_at_rest_resyncs_every_60_ticks` |
| ITM-06 | POLICY | Vanilla single chests, double chests (`generic_9x6`), and furnaces share underlying container menus/state across all concurrent viewers. | First player opens cleanly (including double chest as `generic_9x6` with 90 slots); second viewer is blocked (`[System] The chest is in use.` / no open menu on second furnace viewer). Meanwhile, `contested_ground_item_pickup_has_exactly_one_winner` passes with exact conservation and one `TakeItem` collector. | `containers::chest_deposit_replicates_to_other_open_menu`, `containers::contested_chest_pickup_has_one_winner_and_no_lost_items`, `containers::double_chest_opens_generic_9x6_with_90_slots`, `containers::two_players_viewing_same_furnace_see_shared_smelting_progress` |
| ITM-07 | DISCREPANCY | `LivingEntity.drop` (797-801) calls `swing(MAIN_HAND, DEFAULT, prediction != PREDICTED)`; `swing` (2156-2170) sends `ClientboundSwingAnimationPacket` to tracking players, and to the dropper too unless the drop was client-predicted. A Q drop is predicted, so trackers see the swing and the dropper does not. | The item entity spawns and the dropper's slot shrinks, but no tracker receives a `SwingAnimation` for the dropper. (2026-12-06, Awaiting validation) | `hands::drop_swings_arm_for_trackers`, `hands::drop_does_not_swing_for_self` |

Audit note: `drop_velocity_is_randomised` compares six throws. Identical
encoded output is possible for random draws. An independent review needs
the probability bound for the specific wire bins and the sample count, or
a seeded test of the random stream. The test stays active. The independently
sourced direction and range cases provide a separate check.

Remaining gaps include double-chest viewers, contested item-entity pickup,
closing a menu while changing position or dimension, stack component equality,
and movement at wet/dry and partial-block boundaries.

## PvP-priority continuation: actual dropped item merges
22 main cases: 19 pass, three larger-second survivor ID failures for stone/egg/pearl. Exact total observed before failure, later removal and actor/observer assertions masked. Negative cases require both actual drops in merge range. Source ItemEntity.tryToMerge/areMergable/merge and ItemStack equality/cap; current HANDOFF includes stock outcome and further gaps.
