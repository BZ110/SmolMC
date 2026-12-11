# World: chunk streaming, chunk/light encoding, entity tracking (`edge_chunks`)

Module: `crates/sessions/src/vanilla_likeness/world/edge_chunks_*.rs`
Run: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_chunks -- --test-threads=4`
Stock witnesses: `VL_REFERENCE_ROOT=$REPO_ROOT ... vanilla_likeness::world::edge_chunks_ -- --ignored --test-threads=2`
Every test here is **awaiting independent validation**.

Snapshot: isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/world-chunks`, 2026-12-08.

## STATUS (2026-12-08)

The slice is complete. The world shard compiles in the copy with no warnings.

- SmolMC: 52 tests, made up of 51 scenario tests and 1 port self-check. 7 pass and 45 fail (see Defects).
  - The passing tests are `edge_chunks_support_anchor_values`, `flat_plains_biome_containers_are_single_value`, `player_chest_placement_sends_no_block_entity_data`, `cow_at_exact_tracking_range_is_added`, `walking_player_sends_no_entity_motion`, `client_view_requests_clamp_to_two_and_server_view_without_radius_packet` and `vertical_section_crossing_sends_no_center_forget_or_chunk`.
  - SmolMC advertises view distance 2, so the view-request test degenerates on it. No chunk can enter or leave that view, so its pass is weak evidence.
- Stock: there are 51 witnesses, one per scenario test, and all 51 pass.
  - Run 2 passed 47 of them.
  - The other 4 were fixed and pass alone in runs 3 and 4. Those fixes are listed under Stock witness results.

No existing test or shared harness file was edited.

| File | Content |
| --- | --- |
| `edge_chunks_support.rs` | `dual!` macro, `ChunkTrackingView` port (`within`, `view_list`, `view_difference`), `SenderModel` (float-exact `PlayerChunkSender` port), Play `ClientInformation` encoder, a strict decoder for `ClientboundLevelChunkWithLightPacket` (heightmaps, paletted containers with raw bits, block entities, light) and for `LightUpdate`, a copy of the exact-tick console driver (`combat/pvp_support.rs` items are `pub(super)` to `combat`), and the anchor self-check |
| `edge_chunks_view.rs` | Login distances, the cylindrical initial set, the center at x = 15.999/16.0 with forget order, vertical section crossing, view requests 1/2/3/sv+1/sv/sv-1, far teleport |
| `edge_chunks_batch.rs` | Ack rates 4.99/5 (flooring), 0.5/0.25 cadence, 0/-3/NaN → 0.01, 63.5/64/65/1000 (64 clamp), surplus acks and the window of 10, pending chunks dropped without Forget |
| `edge_chunks_data.rs` | Heightmap types and values, block palette 4→5 bits at 17 entries, live palette keeps a removed state, single-value plains biomes, block-entity entries |
| `edge_chunks_light.rs` | Border-only LightUpdate, glowstone 1 at 14 / 0 at 15 blocks, sky light under a leaves roof, under bottom slabs and under top slabs |
| `edge_chunks_blocks.rs` | BlockUpdate vs SectionBlocksUpdate (1 vs 2 changes, two sections, two ticks), chest gets no BlockEntityData, sign gets BlockEntityData |
| `edge_chunks_track.rs` | Player range boundary, cow/item per-type ranges, pairing bundle with and without equipment, delta 32767 vs 32768, leaving ground, rotation quantisation and head, idle 60-tick resync, walking without motion, jump motion, crouch flag/pose timing, passengers, dimension change |

## Coverage

| Mechanic | Vanilla source | Tests | Boundaries |
| --- | --- | --- | --- |
| Advertised distances | `DedicatedServerProperties` (view/simulation 10), `PlayerList.placeNewPlayer` | `login_advertiautomated non-author review session_default_view_and_simulation_distance` | default 10/10 |
| Tracking set | `ChunkMap.getPlayerViewDistance`, `ChunkTrackingView.isWithinDistance` (buffer 2) | `initial_tracked_chunks_equal_cylindrical_view_set` | corner (9,5) in, (9,6) out at vd 8; 329 / 49 chunks |
| Center and forgets | `ChunkMap.move`/`updateChunkTracking`/`applyChunkTrackingView`, `ChunkTrackingView.difference` | `chunk_center_moves_exactly_at_x_16_...`, `vertical_section_crossing_...`, `far_teleport_...` | x 15.999 vs 16.0; section-only change; intersecting vs disjoint squares; center before forgets; x-major order |
| Client view request | `handleClientInformation`, `ChunkMap.tick` | `client_view_requests_clamp_...` | requests 1→2 and 2 (lower clamp); sv+1 and sv (upper clamp); sv-1; no SetChunkCacheRadius |
| Batch quota | `PlayerChunkSender.sendNextChunks`/`collectChunksToSend`/`onChunkBatchReceivedByClient` | 11 `ack_rate_*` tests | 4.99 vs 5.0; <1 cadence; 0, negative, NaN; 63.5, 64, 65, 1000 |
| Window | same | `surplus_acks_keep_outstanding_at_zero_and_window_at_ten` | outstanding floored at 0 (not 13); one ack frees one slot |
| Pending drops | `PlayerChunkSender.dropChunk` | `pending_chunk_leaving_view_is_dropped_without_forget` | sent vs never-sent chunks |
| Heightmaps | `Heightmap.Types.sendToClient`, `SimpleBitStorage(9, 256)`, `blocks_motion*` tags | `chunk_heightmaps_are_three_client_types_with_9_bit_values` | glass, torch and leaves columns per type |
| Palettes | `Strategy.createForBlockStates/createForBiomes`, `PalettedContainer.onResize`/`write` | `block_palette_widens_...`, `live_palette_keeps_...`, `flat_plains_biome_...` | 0 / 2 / 16 / 17 entries; never shrinks |
| Block entities in chunk | `ClientboundLevelChunkPacketData.BlockEntityInfo` | `chunk_lists_placed_chest_and_furnace_...` | packed xz nibbles; tag absent |
| Light broadcast | `ChunkHolder.broadcastChanges` → `getPlayers(pos, true)` → `isChunkOnTrackedBorder` | `light_update_packets_go_only_to_border_chunks` | interior vs border chunk |
| Light propagation | `LightEngine.getOpacity`, `ChunkSkyLightSources.isEdgeOccluded`, `shapeOccludes` | `glowstone_...`, `leaves_roof_...`, `bottom_slab_...`, `top_slab_...` | distance 13/14/15 across chunk and section edges; leaves dampening 1; slab face shapes |
| Block change batching | `ChunkHolder.blockChanged`/`broadcastChanges` | 4 `*block*update*` tests | 1 vs 2 changes; two sections in ascending order; two ticks; nothing before the tick |
| Block-entity updates | `broadcastBlockEntityIfNeeded`, `BlockEntity.getUpdatePacket` | `player_chest_placement_...`, `sign_placement_...` | null vs non-null update packet; data after the block |
| Tracking range | `TrackedEntity.updatePlayer`, `EntityTypes` ranges, `getScaledTrackingDistance` | `players_track_each_other_at_exact_range_...`, `cow_*`, `item_*` | exactly R vs R + 1/32 (horizontal, inclusive); view cap |
| Pairing | `ServerEntity.addPairing`/`sendPairingData` | `pairing_bundle_*`, `late_watcher_receives_passengers_...` | equipment only if non-empty; slot ordinal; passengers on both sides |
| Move packets | `ServerEntity.sendChanges`/`createMovePacket`, `VecDeltaCodec` | `move_delta_32767_...`, `leaving_ground_...`, `idle_player_...` | 32767 vs 32768 units; onGround flip; `tickCount % 60` |
| Rotation | `Mth.packDegrees`, `RotateHead`, `Player.aiStep` | `rotation_is_quantised_...` | 1.40° vs 1.40625°; pitch-only change |
| Motion | `EntityTypes.PLAYER.dontTrackDeltas`, `jumpFromGround` (`needsSync`) | `walking_player_sends_no_entity_motion`, `jump_sends_entity_motion_to_trackers` | negative case vs jump |
| Entity data | `sendDirtyEntityData` (`sendToTrackingPlayersAndSelf`), `Player.updatePlayerPose` | `crouch_flag_then_pose_...` | flag on tick 1, pose on tick 2, self and tracker |
| Dimension change | `ServerPlayer.teleport(TeleportTransition)`, `ChunkMap.removeEntity`, `dropChunk` `isAlive` | `dimension_change_untracks_...` | no Forget after Respawn; mutual untrack and re-pair |

## Traps found while tracing (each changes an expected value)

1. **Light updates go only to border chunks.**
   - Mechanism: `ChunkHolder.broadcastChanges` sends `ClientboundLightUpdatePacket` to `getPlayers(pos, true)`. That is `ChunkMap.isChunkOnTrackedBorder`: the chunk is tracked and at least one of its 8 neighbours is not.
   - Effect: a light change in an interior chunk produces no light packet; the client relights it itself.
   - Stock confirmed this.
   - This contradicts existing tests (see Open questions).
2. **The tracking set is `vd + 1` wide.**
   - Mechanism: `contains()` uses `includeNeighbors = true` (buffer 2).
   - Effect: vd 8 → 329 chunks, vd 2 → a full 7x7 square (stock-confirmed: 329).
3. **The server view distance is not `+1`.**
   - Mechanism: `setServerViewDistance` clamps to `[2, 32]` and adds nothing.
   - Effect: the harness requests 8, so stock (server 10) tracks with vd 8.
4. **No ForgetLevelChunk on a dimension change.**
   - Mechanism: `Entity.setRemoved` sets the removal reason before `ChunkMap.removeEntity`. `dropChunk` sends Forget only `if player.isAlive()`.
   - Effect: after Respawn the leaver gets RemoveEntities for the others but no Forget packets. Stock confirmed this.
5. **`ChunkMap.tick` runs every server tick even when the server is frozen.**
   - It covers entity tracking, block/light broadcast and chunk sending (`ServerChunkCache.tick`, `MinecraftServer.tickChildren`).
   - Consequence: per-tick stock assertions use the `tick rate 4` console-boundary driver.
6. **Server players simulate movement.**
   - Mechanism: `Player.getMoveSimulationType` is `AUTHORITATIVE_SIDE_AND_SERVER`, so `travel` → `Entity.move` re-derives `onGround` every player tick.
   - Effect: "standing but not on ground" is undone by the player's own tick. The ground test therefore hovers 2 blocks up.
7. **Players that share a spawn cell push each other.**
   - Mechanism: `Entity.push` → `needsSync`.
   - Effect: extra SetEntityMotion and off-interval updates (seen on stock in the first run). Tracking scenarios move the watcher 5 blocks away.
8. **The 60-tick forced position can carry a rotation.**
   - Mechanism: on an update tick where `tickCount % 60 == 0`, the rotation rides on `PosRot` with a zero delta (seen on stock).
   - Effect: the rotation test accepts a zero delta but never a non-zero one.
9. **Block palettes of 1..4 bits are always written and read as 4.**
   - Mechanism: `FOUR_BITS_LINEAR`.
   - Effect: two distinct states give 4 bits and 256 longs; 17 give 5 bits and 342 longs. Live palettes never shrink.
10. **Head yaw lags the body rotation for players.**
    - Mechanism: `Player.aiStep` copies yRot after `ChunkMap.tick`.
    - Effect: RotateHead follows the Rot packet and never precedes it.
11. **Stock `Backend::set_hotbar_slots` / `move_player` call `tick step`.**
    - They only work while frozen. This slice uses its own `hotbar` helper.

## Defects

Repro for every row:
`CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_chunks_<file>::<test>`.

| ID | Class | Tests | Vanilla expectation (source) | Observed SmolMC |
| --- | --- | --- | --- | --- |
| WLD-edge_chunks-01 | POLICY | `login_advertiautomated non-author review session_default_view_and_simulation_distance` | Login view 10 and simulation 10 (`DedicatedServerProperties`) | (2, 2) |
| WLD-edge_chunks-02 | DISCREPANCY | `initial_tracked_chunks_equal_cylindrical_view_set`, `chunk_center_moves_exactly_at_x_16_and_forgets_follow_center` | vd 2 tracks the 7x7 `isWithinDistance` set; a one-chunk shift forgets column x = -3 (7 chunks), center first (`ChunkTrackingView`, `applyChunkTrackingView`) | 25-chunk 5x5 square; forgets (-2, -2..2) |
| WLD-edge_chunks-03 | DISCREPANCY / MISSING | all 13 `edge_chunks_batch::*` | Batch sizes from `PlayerChunkSender` (rate clamp 0.01..64, NaN→0.01, floor of the quota, window 10, outstanding ≥ 0, pending drops without Forget) | No batch after an unsolicited ack plus movement; the connection closes (EOF) after an ack followed by Play `ClientInformation` (rates 63.5/64/65/1000) |
| WLD-edge_chunks-04 | DISCREPANCY | `block_palette_widens_...`, `live_palette_keeps_...`, `chunk_heightmaps_...`, `chunk_lists_placed_chest_and_furnace_...`, `leaves_roof_...`, `bottom_slab_...`, `top_slab_...` | A late joiner's chunk packet serialises the live chunk (`ClientboundLevelChunkPacketData(LevelChunk)`) | The chunk packet carries the base terrain. Edits arrive afterwards as BlockUpdates, so palettes, heightmaps, block entities and light in the packet lack them (e.g. the glass state is 0 in the packet) |
| WLD-edge_chunks-05 | DISCREPANCY | `light_update_packets_go_only_to_border_chunks` | No LightUpdate for interior chunks (`isChunkOnTrackedBorder`) | LightUpdate for (0,0), (-1,-1), (0,-1), (-1,0), (1,0), (0,1) |
| WLD-edge_chunks-06 | MISSING | `glowstone_light_is_1_at_14_blocks_and_0_at_15`, `sign_placement_sends_block_entity_data_after_block_update` | glowstone / oak_sign exist | `MISSING FUNCTIONALITY` cannot represent glowstone, oak_sign |
| WLD-edge_chunks-07 | DISCREPANCY | 4 `edge_chunks_blocks::*block*update*` | Creative break → BlockUpdate (1 change) or SectionBlocksUpdate (≥2 per section) at the next tick (`ChunkHolder.broadcastChanges`) | No block packet to the watcher within 3 driven ticks |
| WLD-edge_chunks-08 | DISCREPANCY | `cow_just_beyond_tracking_range_is_not_added`, `players_track_each_other_at_exact_range_...` | Not visible at R + 1/32 with R = min(range, vd*16) = 32 (`TrackedEntity.updatePlayer`) | Cow at 32.03125 added; players not untracked |
| WLD-edge_chunks-09 | DISCREPANCY | `pairing_bundle_has_...`, `pairing_bundle_omits_...` | Bundle [AddEntity, EntityData (non-default), UpdateAttributes, Equipment only non-empty slots] (`sendPairingData`) | No bundle delimiters, no UpdateAttributes, Equipment with all 6 slots including empty ones |
| WLD-edge_chunks-10 | DISCREPANCY | `move_delta_32767_...`, `leaving_ground_...`, `rotation_is_quantised_...`, `idle_player_gets_zero_delta_resync_every_60_ticks` | Delta Pos/Rot packets, PositionSync only past 32767 units or on an onGround flip, packed rotation, zero-delta Pos every 60 ticks (`ServerEntity`) | EntityPositionSync for every change (also yaw 1.4 with RotateHead 0); no take-off packet in 5 ticks; no periodic resync |
| WLD-edge_chunks-11 | MISSING | `jump_sends_entity_motion_to_trackers` | SetEntityMotion (0, 0.42F, 0) after a jump (`jumpFromGround` `needsSync`) | none |
| WLD-edge_chunks-12 | DISCREPANCY | `crouch_flag_then_pose_reach_self_and_tracker_on_consecutive_ticks` | EntityData flag 0x02 at tick 1, pose 5 at tick 2, to self and tracker | nothing to A itself within 3 ticks |
| WLD-edge_chunks-13 | MISSING (operator gate) | `far_teleport_...`, `item_*` (2), `late_watcher_receives_passengers_...`, `dimension_change_...` | `/tp`, `/summon item`, `/ride`, `/execute in` | `grant_operator` MISSING FUNCTIONALITY |

## Open questions

1. **Existing lighting tests contradict vanilla light routing.**
   - Affected: `world/lighting_deep.rs` `breaking_placed_torch_clears_block_light_to_zero` and `placing_opaque_block_on_lit_path_updates_light_dynamically`.
   - These tests require a live `LIGHT_UPDATE` for chunk (0, 0) to a builder standing in it.
   - Vanilla never sends one: (0, 0) is interior for every view distance ≥ 1.
   - Proof: `ChunkHolder.broadcastChanges` → `playerProvider.getPlayers(pos, true)` → `ChunkMap.isChunkOnTrackedBorder`.
   - The stock witness `light_update_packets_go_only_to_border_chunks` confirms it: no interior LightUpdate was observed.
   - Those assertions would fail against stock. They were not edited; the suite owner should decide.
2. **Landing after hovering is unresolved.**
   - On stock, a y = 64 / on_ground = true packet after hovering at y = 66 produced MoveEntity(dy -8192, on_ground false), not a PositionSync(true).
   - The source trace (`handlePlayerPositionChange` → `setOnGroundWithMovement`) did not explain it, so landing is not asserted.
3. **The view-distance change notification is covered by `edge_wres_net_dist` (2026-12-08).**
   - `SetChunkCacheRadius` / `SetSimulationDistance` are sent only by `PlayerList.setViewDistance` / `setSimulationDistance`, reachable through the JSON-RPC management server (`serversettings/view_distance/set`), which the stock harness now enables (`StockOptions::management_server`).
   - See world-edge_wres.md: radius packet before the forgets, raw (unclamped) packet value, clamp to [2, 32] in `ChunkMap` only, simulation packet to every player.

## Not yet covered (reason)

- ~~`SetChunkCacheRadius` / `SetSimulationDistance` on a server-side change~~: covered by `edge_wres_net_dist::*` (world-edge_wres.md).
- Global (≥ 9-bit) block palettes (257 distinct states) and indirect biome palettes: stock needs `/fillbiome` and many states; SmolMC has no biome editing. Not attempted because of cost.
- `teleportDelay > 400` forced sync (about 802 ticks for players): too long for the 4 TPS stock driver (over 200 s). It is deterministic but not attempted.
- Chunk-to-chunk ordering of block broadcasts: `chunkHoldersToBroadcast` iteration order is unspecified, so there is nothing to assert.
- Spectator `spectators_generate_chunks`, minecart/arrow move-packet variants, and passenger tracking-range extension: out of time.

## Stock witness results

| Run | Passed | Notes |
| --- | --- | --- |
| Run 1 | 46 / 51 | 5 failures, fixed as below |
| Run 2 (after fixes) | 47 / 51 | 4 failures, fixed as below |
| Runs 3–4 (alone) | 5 / 5 | Includes the renamed `leaving_ground_forces_one_position_sync_then_airborne_deltas` |

Run 1 failures and fixes:
- `one_block_change...` was an `INFRA` catch-up tick. It passed when rerun alone.
- `flat_plains_biome...` read chunk (0, 0) before it arrived. It now waits for the chunk.
- `walking...` failed because of player overlap pushing (trap 7). The watcher now moves away.
- `rotation...` was hit by a periodic zero-delta Pos (trap 8). The test now counts only rotation-carrying packets.
- `ground...` failed because of server-side movement simulation (trap 6). It was redesigned to hover.

Run 2 failures and fixes:
- The chest tests hit `ENV` because `Backend::set_hotbar_slots` uses `tick step` on an unfrozen server (trap 11).
- The ground test had its landing assertion removed (open question 2).
- The rotation test now accepts a zero-delta `PosRot` (trap 8).

Final state: all 51 stock witnesses pass.

Negative/mutation evidence: every SmolMC failure above is the vanilla assertion rejecting an observed wrong value, while the same assertion passes on stock.
