# World: movement validation, teleports, vehicles and pose (`edge_move`)

Module: `crates/sessions/src/vanilla_likeness/world/edge_move_*.rs`
Run: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_move -- --test-threads=4`
Stock witnesses: `VL_REFERENCE_ROOT=$REPO_ROOT ... vanilla_likeness::world::edge_move -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

Snapshot: isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/world-move`, 2026-12-08.

## STATUS

Complete (2026-12-08). The `world::edge_move` shard compiles in the isolated
copy with no warnings (files formatted with rustfmt). SmolMC side: 94 tests
(91 scenario tests + 3 boundary-port self-checks): 11 pass, 83 fail (see
Defects). The 8 passing scenario tests pass only because SmolMC rejects
nothing or never kicks: the "accepted at the limit" halves of the speed
pairs (`single_move_at_resting_limit_accepted`,
`second_move_in_tick_at_limit_200_accepted`,
`fifth_move_in_tick_keeps_multiplier_500`,
`rotation_only_packet_counts_towards_allowance`,
`status_only_packet_counts_towards_allowance`), the never-kicked float
cases (`creative_mayfly_exempts_from_float_kick`,
`hover_box_one_double_lower_touches_ground`) and
`fall_flying_without_elytra_does_not_start`; their partners fail. Stock:
91 witnesses, **all 91 pass** in one run of the final code
(`--test-threads=2`, 941.87 s). No existing file was edited; no expectation
was changed.

Files:

| File | Content |
| --- | --- |
| `edge_move_support.rs` | `dual!` macro (SmolMC test + ignored stock witness per scenario); copy of the `combat/pvp_support.rs` exact-tick driver that also unfreezes stock (the speed check needs `runsNormally()`); vanilla-arithmetic boundary finder (`first_true`, bisection over double bit patterns); `too_fast`/`speed_bound_x`; packet views (PlayerPosition, MoveVehicle, SetPassengers, PlayerRotation, Disconnect); fixtures (`place`, `watcher`, `spectator_watcher`, `op_setup`, `make_operator`, `set_mode`, `give_effect`, `equip_chest`, `summon`, `mount`, `block`) |
| `edge_move_speed.rs` | "moved too quickly": resting-motion limit, packet multiplier 2/5/6, rotation-only and status-only packets in the multiplier, creative/spectator, ±infinity clamping, `player_movement_check`, fall-flying 300 multiplier, `elytra_movement_check` |
| `edge_move_wrongly.rs` | "moved wrongly" and new-collision revert: through/into walls per game mode, pre-existing overlap, vertical phasing (always-zero vertical error), stuck multipliers of cobweb / weaving cobweb / powder snow / sweet berry bush at the 0.0625 threshold, creative in cobweb, fall damage applied by a reverted landing |
| `edge_move_float.rs` | 80-tick float kick: exact tick, slow falling, levitation, creative, gravity attribute 0.04 / 0.16 / 0, `noBlocksAround` margin, boat (160 ticks) |
| `edge_move_teleport.rs` | Acknowledgement (NaN, wrong id, duplicate), pending teleport rotation and status-only resend at age 21, acknowledged position as movement (two-packet allowance with zero motion), `/tp` relative bits for six argument shapes, `/rotate`, `Relative.ALL` from trampled farmland |
| `edge_move_vehicle.rs` | Boat speed limit (exactly 100, no multiplier), infinite clamp, boat through wall, invalid vehicle packets on foot, minecart rider reset cadence (20/21 ticks) and distance (1.0 / next double), horse jump power 0/1, horse inventory tamed/untamed |
| `edge_move_command.rs` | START_SPRINTING at food <= 6, START_FALL_FLYING condition matrix (no elytra, ground, air, levitation, damage 430/431, water, passenger), pose forced by space (slab, block, spectator, feet) |

## How expectations were derived

Only from `unz/net/minecraft/**` (paths below are relative to it). The
central method is `server/network/ServerGamePacketListenerImpl.java`
(`handleMovePlayer`, `handlePlayerPositionChange`, `shouldCheckPlayerMovement`,
`isEntityCollidingWithAnythingNew`, `noBlocksAround`, `tickPlayer`,
`getMaximumFlyingTicks`, `updateAwaitingTeleport`, `teleport`,
`handleAcceptTeleportPacket`, `handleMoveVehicle`, `handlePlayerCommand`,
`handleClientTickEnd`), traced into `world/entity/Entity.java` (`move`,
`collide`, `makeStuckInBlock`, `applyEffectsFromBlocks`, `doCheckFallDamage`,
`checkFallDamage`, `teleportSetPosition`), `world/entity/LivingEntity.java`
(`aiStep`, `travelInAir`, `jumpFromGround`, `canGlide`, `canGlideUsing`,
`calculateFallDamage`), `world/entity/player/Player.java`
(`updatePlayerPose`, `tryToStartFallFlying`, `makeStuckInBlock`),
`server/level/ServerPlayer.java` (`teleport`, `teleportTo`,
`teleportRelative`, `forceSetRotation`, `broadcastToPlayer`),
`world/entity/Relative.java`, `server/commands/TeleportCommand.java`,
`server/commands/RotateCommand.java`, `world/level/block/{WebBlock,
PowderSnowBlock,SweetBerryBushBlock,FarmlandBlock,Block}.java`,
`world/entity/vehicle/boat/AbstractBoat.java`,
`world/entity/animal/equine/{AbstractHorse,Horse}.java`,
`world/TickRateManager.java`, `world/phys/AABB.java`,
`world/level/LevelReader.java`, `world/level/gamerules/GameRules.java`.

Boundaries are computed by porting vanilla's double arithmetic (operation
order included) and bisecting the bit patterns of positive doubles
(`first_true`), so every "at / one double above" pair is a true ±1-ulp pair.
Each port has a `#[test]` self-check.

### Traps found while tracing (each changes an expected value)

- **The single-packet speed limit is not 100.** `expectedDist` is
  `getDeltaMovement().lengthSqr()`, and a resting server player's motion is
  `(0, -0.08 * 0.98F, 0)`, so the limit is `100 + 0.0784000015258789²`
  (~10.000307 blocks). Stock confirms both sides
  (`stock_single_move_*`). See Open questions for the existing
  `session::movement_corrects_one_float_above_speed_boundary`.
- **The speed check is skipped on a frozen server** (`runsNormally()`), so
  stock witnesses must unfreeze; the support driver does.
- **The multiplier counts every movement packet** since the last player
  tick, rotation-only and status-only included (they all reach
  `handlePlayerPositionChange`), and drops back to 1 above 5.
- **No game-mode exemption from the speed check.** Creative and spectator
  are exempt only from "moved wrongly" (spectators also skip the revert via
  `noPhysics`).
- **Infinity is not an invalid value.** Only NaN disconnects; ±Infinity is
  clamped to ±3.0E7 / ±2.0E7 and then rejected by the speed check (player)
  or the vehicle speed check, without a disconnect.
- **The vertical error never counts**: `if (yDist > -0.5D || yDist < 0.5D)
  yDist = 0.0D` is always true. A vertical move through a one-block floor
  or ceiling whose target box is clear is accepted.
- **A revert goes back to the start, not to the collision point**
  (`teleport(startX, startY, startZ, ...)`).
- **Stuck multipliers only matter through the 0.0625 threshold.** They are
  set at the end of each player tick (`aiStep` → `applyEffectsFromBlocks`)
  and consumed by the first `move` of the next packet; an accepted move is
  still snapped to the full target.
- **A reverted landing still deals the fall damage**
  (`doCheckFallDamage(0, 0, 0, isOnGround)` after the revert).
- **`tickPlayer` keeps counting without packets.** After the floating
  packet no further packets are needed; the kick lands on the 81st player
  tick after the first floating packet. The first packet after lifting off
  does not float because `verticalCollisionBelow` still comes from the
  grounded tick.
- **Slow falling is not a float exemption** (`getGravity` is unchanged;
  only `getEffectiveGravity` is).
- **Acknowledging a teleport is a movement**: the acknowledged position goes
  through `handlePlayerPositionChange` with the teleport-zeroed motion and
  the same tick's packet count. A second acknowledgement with the same id
  disconnects. A NaN acknowledgement with a wrong id is ignored (the id is
  checked first).
- **`/tp` sends DELTA bits** for every relative coordinate (`/tp ~1 ~ ~` is
  255, not 7) and both rotation bits when no rotation is given.
- **Spectators are not tracked by non-spectators**
  (`ServerPlayer.broadcastToPlayer`); spectator cases use a spectator watcher.
- **Vehicle limit has no packet multiplier and no motion term for a
  player-controlled boat** (motion zero, `AbstractBoat.tick`).
- **Non-controlling riders get a position reset on their first packet**
  (`vehiclePositionLastResetAt` starts at 0) and then at most once per 21
  ticks unless the target is more than 1 block away.

## Coverage

| Mechanic | Vanilla source | Tests (SmolMC name; stock witness is `stock_<name>`) | Boundaries |
| --- | --- | --- | --- |
| Speed limit, one packet, resting motion | `ServerGamePacketListenerImpl.handlePlayerPositionChange`, `LivingEntity.travelInAir` | `edge_move_speed::single_move_at_resting_limit_accepted`, `single_move_one_double_above_resting_limit_rejected` | last good double of `100 + 0.0784000015258789²` / next double |
| Packet multiplier | same, `knownMovePacketCount` in `tickPlayer` | `second_move_in_tick_at_limit_200_accepted`, `second_move_in_tick_above_limit_200_rejected`, `fifth_move_in_tick_keeps_multiplier_500`, `sixth_move_in_tick_resets_multiplier_to_one` | 200 ± 1 ulp from the start of the tick; 5 vs 6 packets (`> 5` → 1) |
| Non-position packets in the multiplier | `handleMovePlayer` → `handlePlayerPositionChange` for every variant | `rotation_only_packet_counts_towards_allowance`, `status_only_packet_counts_towards_allowance` | 12.25 blocks accepted after a rotation-only / status-only packet |
| No game-mode exemption from the speed check | `shouldCheckPlayerMovement` | `creative_player_is_speed_checked`, `spectator_player_is_speed_checked` | 11 blocks rejected |
| Clamping, infinity | `containsInvalidValues`, `clampHorizontal`, `clampVertical` | `positive_infinite_x_is_clamped_and_rejected`, `negative_infinite_y_is_clamped_and_rejected`, `positive_infinite_z_pos_rot_is_clamped_and_rejected`, `negative_infinite_x_pos_rot_is_clamped_and_rejected` | ±Infinity on x, y, z; Pos and PosRot variants; no disconnect |
| Gamerules | `GameRules.PLAYER_MOVEMENT_CHECK`, `ELYTRA_MOVEMENT_CHECK` | `player_movement_check_false_accepts_eleven_blocks`, `elytra_movement_check_false_accepts_thirty_block_glide` | off → no check |
| Fall-flying allowance | `metersPerTick` 300, `LivingEntity.jumpFromGround`, `Player.tryToStartFallFlying` | `gliding_second_move_at_limit_600_accepted`, `gliding_second_move_above_limit_600_rejected`, `without_elytra_same_move_rejected_at_limit_200` | `600 + 0.42F²` ± 1 ulp; same distance without elytra |
| Moved wrongly / revert | `handlePlayerPositionChange` (`fail`, `noCollision`, `isEntityCollidingWithAnythingNew`) | `edge_move_wrongly::survival_move_through_wall_is_reverted`, `creative_move_through_wall_is_accepted`, `creative_move_into_wall_is_reverted`, `spectator_move_into_wall_is_accepted` | survival / creative / spectator through and into a wall |
| Pre-existing overlap | `isEntityCollidingWithAnythingNew`, `Entity.collide` | `move_within_block_player_is_inside_is_accepted`, `move_from_inside_block_into_another_is_reverted` | same block vs newly reached block |
| Vertical error ignored | `yDist = 0.0D` | `move_down_through_one_block_floor_is_accepted`, `move_up_through_ceiling_is_accepted` | floor and ceiling |
| Server-enforced stuck factors | `Entity.move`, `WebBlock`, `PowderSnowBlock`, `SweetBerryBushBlock`, `LivingEntity.aiStep` | `cobweb_*`, `weaving_cobweb_*`, `powder_snow_*`, `sweet_berry_bush_*` (at / above each), `creative_cobweb_long_step_is_accepted` | shortfall² = 0.0625 ± 1 ulp for multipliers 0.25, 0.5, 0.8999999761581421, 0.800000011920929 |
| Fall damage on a reverted landing | `doCheckFallDamage` after `teleport(start)`, `LivingEntity.calculateFallDamage` | `reverted_landing_still_applies_fall_damage` | fall distance 6 → 3 damage |
| Float kick | `tickPlayer`, `getMaximumFlyingTicks`, `noBlocksAround` | `edge_move_float::hovering_player_kicked_on_tick_81_not_80`, `slow_falling_does_not_exempt_from_float_kick`, `levitation_exempts_from_float_kick`, `creative_mayfly_exempts_from_float_kick`, `half_gravity_doubles_float_limit_to_160`, `double_gravity_keeps_float_limit_80`, `zero_gravity_never_float_kicked` | tick 80 vs 81, 160 vs 161, exemptions |
| Float proximity margin | `noBlocksAround` (`inflate(0.0625)`, `expandTowards(0, -0.55, 0)`, `BlockPos.containing`) | `hover_box_just_clear_of_ground_is_floating`, `hover_box_one_double_lower_touches_ground` | y 64.6125 vs one double lower |
| Vehicle float kick | `handleMoveVehicle` `clientVehicleIsFloating`, `AbstractBoat.getDefaultGravity` | `lifted_boat_kicked_on_tick_161` | 160 vs 161 |
| Teleport acknowledgement | `handleAcceptTeleportPacket` | `edge_move_teleport::accept_with_nan_and_matching_id_disconnects`, `accept_with_nan_and_wrong_id_is_ignored`, `duplicate_accept_disconnects` | id checked before values; second ack |
| Pending teleport | `updateAwaitingTeleport`, `absSnapRotationTo` | `pending_teleport_applies_rotation_and_resends_on_status_at_age_21` | age 20 (no resend, rotation applied, position ignored) vs 21 (status-only resend) |
| Acknowledged position is a move | `handleAcceptTeleportPacket` → `handlePlayerPositionChange` | `accept_position_offset_is_applied_as_movement`, `accept_position_at_two_packet_limit_accepted`, `accept_position_above_two_packet_limit_rejected` | resting single-packet limit ± 1 ulp (test names keep the original "two packet" wording; see Open questions) |
| Relative flags | `TeleportCommand.getRelatives`/`performTeleport`, `RotateCommand`, `Relative`, `Block.pushEntitiesUp`, `ServerPlayer.teleportRelative` | `tp_relative_position_sets_all_position_and_delta_bits` (255), `tp_absolute_without_rotation_keeps_rotation_relative` (24), `tp_absolute_with_rotation_has_no_relative_bits` (0), `tp_relative_rotation_sends_differences` (24), `tp_relative_yaw_only_sets_y_rot_bit` (8), `tp_relative_y_only_sets_y_and_delta_y_bits` (90), `rotate_absolute_sends_rotation_packet`, `rotate_relative_sends_differences`, `trampled_farmland_pushes_player_with_all_relative_flags` (511) | every one of the nine bits appears in at least one asserted set |
| Vehicle speed / moved wrongly | `handleMoveVehicle`, `AbstractBoat.tick` | `edge_move_vehicle::boat_move_of_exactly_ten_blocks_accepted`, `boat_move_one_double_above_ten_blocks_rejected`, `boat_second_packet_has_no_multiplier`, `boat_infinite_x_is_clamped_and_rejected`, `boat_through_wall_is_reverted` | exactly 100 / next double; 110.25 in a second packet |
| Invalid vehicle packets | `handleMoveVehicle` `containsInvalidValues` | `move_vehicle_nan_on_foot_disconnects`, `move_vehicle_infinite_yaw_on_foot_disconnects` | on foot |
| Non-controlling rider reset | `vehiclePositionLastResetAt` branch | `minecart_rider_reset_not_repeated_after_20_ticks`, `minecart_rider_reset_repeated_after_21_ticks`, `minecart_rider_target_exactly_one_block_away_not_reset`, `minecart_rider_target_beyond_one_block_reset` | 20 vs 21 ticks; distance 1.0 vs next double |
| Rider commands | `handlePlayerCommand` START_RIDING_JUMP / OPEN_INVENTORY, `AbstractHorse` | `horse_jump_with_power_zero_is_ignored`, `horse_jump_with_power_one_plays_jump_sound`, `open_inventory_on_tamed_horse_opens_mount_screen`, `open_inventory_on_untamed_horse_does_nothing` | power 0/1, tamed/untamed |
| Sprint | `handlePlayerCommand` START_SPRINTING | `edge_move_command::sprint_starts_with_food_at_most_six` | food <= 6 |
| Fall flying start | `tryToStartFallFlying`, `canGlide`, `canGlideUsing`, `ItemStack.nextDamageWillBreak` | `fall_flying_without_elytra_does_not_start`, `fall_flying_on_ground_does_not_start`, `fall_flying_in_air_with_elytra_starts`, `fall_flying_with_levitation_does_not_start`, `fall_flying_with_elytra_damage_430_starts`, `fall_flying_with_elytra_damage_431_does_not_start`, `fall_flying_in_water_does_not_start`, `fall_flying_as_passenger_does_not_start` | every `canGlide` condition; damage 430 vs 431 |
| Pose forced by space | `Player.updatePlayerPose`, `canPlayerFitWithinBlocksAndEntitiesWhen` | `top_slab_overhead_forces_crouching_pose`, `block_overhead_forces_swimming_pose`, `spectator_under_block_keeps_standing_pose`, `block_at_feet_leaves_pose_unchanged` | 1.5 / 1.0 / spectator / nothing fits |

## Defects

Repro: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_move_<file>::<test>`.

| ID | Class | Tests | Vanilla expectation (source) | Observed in SmolMC |
| --- | --- | --- | --- | --- |
| WLD-edge_move-01 | MISSING | `edge_move_speed::single_move_one_double_above_resting_limit_rejected`, `second_move_in_tick_above_limit_200_rejected`, `sixth_move_in_tick_resets_multiplier_to_one`, `creative_player_is_speed_checked`, `without_elytra_same_move_rejected_at_limit_200`, the four `*_infinite_*_is_clamped_and_rejected` | "moved too quickly" rejection (`handlePlayerPositionChange`) | No PlayerPosition at all: moves above every limit (and ±Infinity coordinates) are accepted. The "at limit" / multiplier-acceptance cases pass only because nothing is rejected. |
| WLD-edge_move-02 | DISCREPANCY | `edge_move_wrongly::survival_move_through_wall_is_reverted`, `creative_move_into_wall_is_reverted`, `reverted_landing_still_applies_fall_damage` | Revert to the start position (`teleport(startX, startY, startZ, ...)`) | Teleport to the collision point (`[1.7, 64, 0.5]`; landing case `[4.5, 65, 0.5]`), so the fall-damage assertion is never reached |
| WLD-edge_move-03 | DISCREPANCY | `creative_move_through_wall_is_accepted`, `move_down_through_one_block_floor_is_accepted`, `move_up_through_ceiling_is_accepted` | Creative exempt from "moved wrongly"; vertical error always 0, so a clear target is accepted | Clipped to the collision point (`[1.7, 64, 0.5]`, `[0.5, 70, 0.5]`, `[0.5, 64.2, 0.5]`) |
| WLD-edge_move-04 | DISCREPANCY | `edge_move_float::hovering_player_kicked_on_tick_81_not_80`, `hover_box_just_clear_of_ground_is_floating` | `multiplayer.disconnect.flying` on player tick 81 after the floating packet | No kick (SmolMC's float check, if any, needs repeated packets; see also WLD-12) |
| WLD-edge_move-05 | MISSING | `edge_move_teleport::accept_with_nan_and_matching_id_disconnects`, `duplicate_accept_disconnects` | `invalid_player_movement` disconnect | No disconnect |
| WLD-edge_move-06 | DISCREPANCY | `accept_with_nan_and_wrong_id_is_ignored` | Wrong-id acknowledgement ignored, connection stays | Connection dropped without a Play Disconnect (`UnexpectedEof`) |
| WLD-edge_move-07 | MISSING | `pending_teleport_applies_rotation_and_resends_on_status_at_age_21`, `accept_position_above_two_packet_limit_rejected` | Resend at age 21 with the applied rotation; speed-checked acknowledgement | No resend (cf. WLD-04/12); no rejection (WLD-edge_move-01) |
| WLD-edge_move-08 | DISCREPANCY | `accept_position_offset_is_applied_as_movement`, `accept_position_at_two_packet_limit_accepted` | Watcher keeps tracking the moved player | Watcher stopped tracking the mover after the wall revert (`entity 1 not tracked by viewer`; earlier runs show `RemoveEntities` right after the revert teleport) |
| WLD-edge_move-09 | MISSING | `trampled_farmland_pushes_player_with_all_relative_flags` | Trampling → `pushEntitiesUp` → PlayerPosition (0, 0.0625, 0), relatives 511 | No PlayerPosition |
| WLD-edge_move-10 | MISSING | `edge_move_vehicle::move_vehicle_nan_on_foot_disconnects`, `move_vehicle_infinite_yaw_on_foot_disconnects` | `multiplayer.disconnect.invalid_vehicle_movement` | No disconnect |
| WLD-edge_move-11 | MISSING (fixture) | all other `edge_move_vehicle` tests, `lifted_boat_kicked_on_tick_161`, `fall_flying_as_passenger_does_not_start` | boat / minecart / horse scenarios | `fixture_mob` cannot spawn `oak_boat` / `minecart` here (`InvalidRequest`); horse NBT needs the operator gate |
| WLD-edge_move-12 | MISSING (fixture) | `elytra` cases in `edge_move_speed` and `edge_move_command` | elytra in the chest slot | `fixture_inventory`: "cannot represent item elytra" |
| WLD-edge_move-13 | MISSING (fixture) | cobweb, powder snow, sweet berry bush cases | blocks | `fixture_block`: "cannot represent block cobweb / powder_snow / sweet_berry_bush[age=0]" |
| WLD-edge_move-14 | MISSING (fixture) | weaving, levitation, slow falling cases | effects | `fixture_effect`: `InvalidRequest` |
| WLD-edge_move-15 | MISSING (fixture) | spectator cases | game mode 3 | `fixture_game_mode(3)`: `InvalidRequest` |
| WLD-edge_move-16 | MISSING (operator gate) | gamerule, attribute, `/tp`, `/rotate`, horse, damaged-elytra cases | operator commands | `grant_operator`: no operator list in SmolMC |
| WLD-edge_move-17 | INFRA | `move_within_block_player_is_inside_is_accepted`, `move_from_inside_block_into_another_is_reverted`, `top_slab_overhead_forces_crouching_pose`, `block_overhead_forces_swimming_pose`, `block_at_feet_leaves_pose_unchanged` | blocks placed inside / overlapping a live player | SmolMC's terrain edit refuses a collision box inside a live player (`edit_terrain ... stayed Busy`) |
| WLD-edge_move-18 | INFRA | `sprint_starts_with_food_at_most_six` | — | `fixture_vitals` sends no SetHealth even when food changes (PRECONDITION food 20) |

## Open questions

- **Existing test likely wrong:** `world/session.rs`
  `movement_corrects_one_float_above_speed_boundary` expects a correction
  for `x0 + 10.0.next_up()`. With the resting motion term
  (`expectedDist = 0.0784000015258789²`) that move is accepted by vanilla:
  `stock_single_move_at_resting_limit_accepted` accepts x = x0 + 10.000307
  (> `10.0.next_up()`), and stock rejects only one double above that. Not
  edited; the suite owner should re-derive that test (its WLD-08 note).
- `accept_position_at/above_two_packet_limit_*`: the names keep the first
  design (acknowledgement in the same tick as the revert, allowance 200).
  On stock the revert reply only arrives at the start of the next tick, so
  the acknowledgement is necessarily a tick later; the assertions now use
  the single-packet resting limit (see the doc block). Rename if desired.
- `world/movement.rs` `survival_player_hovering_above_ground_kicked_for_flying_after_80_ticks`
  re-sends a hover packet every tick from 3 blocks up; as the server
  player's travel motion grows, a late packet can see
  `verticalCollisionBelow` from a tick whose travel reached the ground,
  which would reset the float state. Not stock-witnessed here; the new
  exact tests avoid repeated packets.

## Not covered (with reasons)

- **Load gating of PlayerInput / PlayerCommand** (`hasClientLoaded`):
  covered with stock witnesses (2026-12-08) by `edge_wres_net_load::*`
  (PlayerInput, PlayerCommand, UseItem, UseItemOn, SpectatorAction, and the
  59/60-tick timeout boundary with movement), using `Stock::join_with` with
  `AutoReply { player_loaded: false, .. }` (world-edge_wres.md).
- **Ladders, scaffolding, water/lava, ice, soul sand, honey speed**: not
  server-enforced for players (only `stuckSpeedMultiplier` changes the
  packet move; block speed/jump factors and friction act on the motion of
  the server's own travel, which `tickPlayer` discards with `absSnapTo`).
  Their only server-visible effect, fall-distance resets, is in
  `world::movement_deep` and `survival::fall`.
- **Step height 0.6 / slabs / stairs / snow layers**: covered by
  `world::movement_deep::step_height_zero_point_six_*`; a packet move
  carries its own vertical delta, so stepping adds nothing server-side.
- **Spin-attack (riptide) float exemption and pose**: needs riptide in
  rain or water with exact use timing; not attempted in this slice.
- **Sleeping pose / leave bed**: covered by `survival::beds` and
  `combat::edge_death2_respawn`.
- **`isSingleplayerOwner`**: not applicable to a dedicated server.
- **Teleport id wrap at `Integer.MAX_VALUE`**: unreachable.
- **Horse movement validation** (`handleMoveVehicle` for a ridden
  LivingEntity, `onClimbable` fall reset): the boat covers the shared
  code; a horse would add only its 80-tick float limit.

## Stock witness results

Final run (all files as copied back, driver at 2 TPS):
`VL_REFERENCE_ROOT=$REPO_ROOT ... vanilla_likeness::world::edge_move -- --ignored --test-threads=2`
→ `test result: ok. 91 passed; 0 failed` (941.87 s).

History, for the record:
- First runs at 4 TPS: every speed / wrongly witness passed; several long
  float-kick windows and two others tripped `INFRA: stock tick boundaries
  ~22 ms apart (catch-up tick)` under concurrent load. The driver was moved
  to 2 TPS; no expectation changed.
- The first teleport design expected the revert teleport while the tick
  gap was still open. Stock showed (and `MinecraftServer.tickServer`
  confirms: `packetProcessor.processQueuedPackets()` runs at the start of
  each tick) that client packets are handled at the start of the next
  tick, so the reply only arrives then. The acknowledgement cases were
  re-derived for an acknowledgement one player tick after the revert
  (single-packet resting limit) and the pending trigger was switched from
  the speed check to a wall collision (same vanilla `teleport(start)`
  with zero motion, and it also produces a pending teleport on SmolMC).
- Spectator cases first failed on stock because a spectator is not
  broadcast to non-spectators (`ServerPlayer.broadcastToPlayer`); they now
  use a spectator watcher.

## Negative / mutation evidence

Every boundary is asserted as a pair against stock: the "at" side passes and
the "one double above" side is rejected, so a server with the limit off by
one ulp, or without the motion term, fails one side of each pair. SmolMC's
observed values (no speed rejection, revert to the collision point) fail the
corresponding tests, which shows the assertions detect those behaviours. No
SmolMC mutation was run in this slice.
