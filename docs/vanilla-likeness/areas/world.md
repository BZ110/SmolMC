# World and multiplayer sessions

Run `scripts/vanilla_likeness/test.sh vanilla_likeness::world::`. Expectations
await independent validation. The latest full suite (`agent3-full.log`) ran 61
cases under `world::`, with 30 passes and 31 failures.

| Path | Vanilla source | Boundaries |
| --- | --- | --- |
| Remote keep-alive | `server/network/ServerCommonPacketListenerImpl.java` | 15 s cycle, delay-independent cadence, unsolicited response and no response |
| Teleport and movement | `server/network/ServerGamePacketListenerImpl.java` | Exactly one position packet per client tick, rotation-only and ClientTickEnd controls, pending teleport at age 20 and 21 |
| Chunk delivery | `server/network/PlayerChunkSender.java`, `server/level/ChunkMap.java` | A first batch capped at nine, distance order, initial outstanding cap one, subsequent cap ten and quota one |
| Game time | `server/MinecraftServer.java` `tickChildren` | Three 20-tick sparse updates across 60 ticks |
| Multiplayer lifecycle and commands | `ServerGamePacketListenerImpl.removePlayerFromWorld`, `PlayerList.remove`, `server/commands/ListPlayersCommand.java` | Ordered quit announcement and removals, ordinary caller sees both online names and peer receives no reply |
| Movement validation and command permission | `ServerGamePacketListenerImpl`, `StringUtil.isAllowedChatCharacter`, `TimeCommand`, `Commands.finishParsing` | NaN position and infinite yaw, the exact movement limit and the next float above it, section sign, non-operator time command |
| Chunk content and light | `LevelChunkSection.recalcBlockCounts`/`write`, `ClientboundLightUpdatePacketData`, `BlockLightEngine` | Non-empty and waterlogged section counts, populated masks and 14→13→12 attenuation beside a torch |
| Tracked sprint and crouch | `handlePlayerInput`, `handlePlayerCommand`, `Player.updatePlayerPose`, `Entity.setSharedFlag` | Separate shared flags and pose transitions for a nearby viewer, without another position packet |
| Worldgen and persistence | `FlatLevelSource`, `FlatLevelGeneratorSettings`, `BuiltinPreset`, `WorldSave` | Default flat Y-layers and plains biome, void column check, island worldgen surface, block/time/inventory/vitals/bed-respawn/chest persistence across restart, chunk-overlay isolation from `WorldProfile` and saved base |
| Weather | `ServerLevel.advanceWeatherCycle`, `WeatherCommand`, `Commands.finishParsing` | Clear default spawn weather, non-op `/weather` rejection, op `/weather rain` transition |
| Movement and edge cases | `ServerGamePacketListenerImpl`, `Entity.collide`, `ChunkMap.TrackedEntity`, `BlockDestruction`, `Player.attack`, `LivingEntity.knockback` | Solid wall collision correction, delta replication, survival anti-flight 80-tick kick, `PlayerAbilities` flight spoof, wrong teleport ack ID, player tracking range unpair/re-pair, block-break progress & `LevelEvent 2001`, held equipment broadcast, combat knockback into lava, dead/invalid/double-abort actions |
| Permissions, chat and UI feedback | `Commands.sendCommands`, `Commands.finishParsing`, `StringUtil.isAllowedChatCharacter`, `BlockItem.place`, `ChestBlockEntity`, `ClientboundSwingAnimationPacket`, title/scoreboard/bossbar packets | Root command tree filtering of level-2 commands, non-op execution check, `§` / length>256 chat rejection, `block.stone.place` volume/pitch/source, chest `BlockEvent` + open/close sounds, `SwingAnimation` 26.3 payload, `Service` UI packet codecs |

## Defects

| ID | Class | Vanilla expectation and source | First observed deviation | Test under `world` |
| --- | --- | --- | --- | --- |
| WLD-01 | DISCREPANCY | `ServerCommonPacketListenerImpl.keepConnectionAlive` waits 15,000 ms per challenge. | Initial challenge at tick 240, expected 300 at 20 TPS. The later assertion about reply-delay independence is masked. | `session::keep_alive_cadence_is_independent_of_reply_delay` |
| WLD-02 | MISSING / DISCREPANCY | `handleKeepAlive` rejects unsolicited responses. A pending challenge expires on the second period with `disconnect.timeout`. | No translated Play Disconnect at the unsolicited reply or the expected unanswered deadline. Whether the unanswered path closes earlier or later requires a timestamp sweep. | `session::unsolicited_keep_alive_reply_disconnects_at_receipt`, `session::unanswered_keep_alive_times_out_after_second_period` |
| WLD-03 | MISSING | `handleMovePlayer` rejects two position reports without `handleClientTickEnd`. | No invalid-movement disconnect. | `session::duplicate_position_without_client_tick_end_disconnects` |
| WLD-04 | MISSING | `updateAwaitingTeleport` resends a pending teleport when movement arrives after age 20. | No resend at age 21. | `session::unconfirmed_teleport_resends_on_movement_after_tick_twenty` |
| WLD-05 | DISCREPANCY | `PlayerChunkSender.collectChunksToSend` sorts by squared chunk distance. `onChunkBatchReceivedByClient` opens ten outstanding slots. | First batch distances `[0, 2, 1, 2]`. One batch after first feedback, expected ten. | `chunks::first_chunk_batch_has_vanilla_quota_order_and_framing`, `chunks::chunk_ack_opens_ten_slots_and_subsequent_ack_frees_one` |
| WLD-06 | MISSING | `MinecraftServer.forceGameTimeSynchronization` broadcasts an empty clock-map packet every 20 ticks. | No sparse periodic time packet in the 60-tick window. | `session::periodic_game_time_updates_have_empty_clock_map` |
| WLD-07 | MISSING / DISCREPANCY | `removePlayerFromWorld` sends a translated leave announcement, `ListPlayersCommand` is available to non-ops and `Commands.finishParsing` sends a two-part response for an unavailable command. | Entity and list removal arrived without a translated leave message. `/list` returned `[System] Command unavailable.` The restricted time command gave one message, expected two. | `multiplayer::quit_broadcasts_leave_and_removes_player_from_view_and_list`, `multiplayer::list_reports_both_players_only_to_non_operator_caller`, `multiplayer::non_operator_time_set_is_unknown_and_does_not_change_clock` |
| WLD-08 | DISCREPANCY / MISSING | `containsInvalidValues`, `handlePlayerPositionChange` and `tryHandleChat` check movement and text before dispatch. | No translated Play Disconnect for NaN, infinite yaw or a section sign. The exact legal speed boundary passed, with no correction at the next float above it. | `session::movement_corrects_one_float_above_speed_boundary`, `session::command_with_section_sign_disconnects_before_dispatch` |
| WLD-09 | DISCREPANCY / INVESTIGATE | `LevelChunkSection.write` transmits both counts beside its block states. `ClientboundLightUpdatePacketData` supplies populated light layers. | Three fixture blocks were present in the decoded states but both counts were 0. The torch arrived but the block-light mask was 0 with both direct edits and ordinary player placement. | `chunk_data::chunk_section_counts_source_water_and_waterlogged_slab`, `chunk_data::player_placed_torch_has_block_light_in_late_join_chunk` |
| WLD-10 | DISCREPANCY | `FlatLevelGeneratorSettings` places default flat bedrock at `y = -64`..`-61`. `the_void` decorates its biome with `VoidStartPlatformFeature`: stone at `y = -61` for checkerboard distance <= 16 from `(8, 8)`, cobblestone at `(8, -61, 8)` (corrected 2026-12-06; this row previously said all air). | Built-in `flat` places bedrock/dirt/grass at `y = 60..63` (`y = -64` is `air`); built-in `void` places `oak_planks` at `(0, 63, 0)` and leaves `(0, -61, 0)` air. | `generation::flat_default_layers_match_vanilla_y_levels_and_plains_biome`, `generation::void_preset_has_start_platform_and_otherwise_air_column` |
| WLD-11 | MISSING / DISCREPANCY | `WeatherCommand` requires op level 2 (`command.unknown.command` on non-op) and triggers `GameEvent(START_RAINING=1)`. | Non-op `/weather` returns `[System] Command unavailable.`; weather transition returns `Err(InvalidRequest)` via `ControlError` / no rain packet. | `weather::non_operator_weather_command_is_rejected`, `weather::weather_cycle_and_command_exist_in_server_protocol` |
| WLD-12 | MISSING / DISCREPANCY | Survival hovering 80+ ticks triggers `multiplayer.disconnect.flying` even with spoofed `PlayerAbilities(flying=true)`; wrong `accept_teleport` ID keeps pending teleport and resends at age 21. | No kick after 85 ticks of hovering; wrong teleport ID `100` clears pending teleport without resend. (Isolated collision mutation in `target/vl-recovered/logs/agent3-mutation-movement.log` killed wall-clip test while control stayed green; persistence mutation in `agent3-mutation-persistence.log` killed block-save test while clock control stayed green.) | `movement::survival_player_hovering_above_ground_kicked_for_flying_after_80_ticks`, `movement::survival_player_cannot_enable_flying_via_player_abilities_packet`, `movement::teleport_confirm_with_wrong_id_does_not_clear_pending_teleport` |
| WLD-13 | DISCREPANCY / MISSING | Root `ClientboundCommandsPacket` filters level-2 commands from non-ops; non-op `/gamemode creative` fails with `command.unknown.command`; chat `§` disconnects with `multiplayer.disconnect.illegal_characters`. | Command tree leaks all 12 level-2 literals (`bossbar`, `clear`, `effect`, `gamemode`, `give`, `kill`, `scoreboard`, `summon`, `time`, `title`, `tp`, `world`); non-op `/gamemode creative` actually sets creative (`[System] Set game mode to creative.`); `§` drops TCP (`UnexpectedEof`) without Play Disconnect packet. | `commands::non_operator_command_tree_excludes_gamemaster_commands`, `commands::non_operator_gamemaster_commands_are_all_rejected_without_side_effects`, `commands::chat_message_with_illegal_section_sign_disconnects` |
| WLD-14 | MISSING | Self-attack triggers `ServerGamePacketListenerImpl.handleAttack` disconnect with `multiplayer.disconnect.invalid_entity_attacked`. | Self-attack packet is silently ignored without disconnection. | `protocol_edge::attack_self_disconnects_with_invalid_entity_attacked` |
| WLD-15 | MISSING | `Block.spawnDestroyParticles` emits `LevelEvent 2001` (`PARTICLES_AND_SOUND_DESTROY_BLOCK`); `BlockItem.place` plays block place sound at `SoundSource.BLOCKS=4`, volume `(vol+1)/2`, pitch `pitch*0.8`. | `BlockDestruction` progress stages 1..9 and `-1` replicate to watcher without `LevelEvent 2001` (only `2019`/`2020`); placing `stone` broadcasts `BlockUpdate` without `block.stone.place` sound. | `multiplayer::player_breaking_block_broadcasts_level_event_2001_and_destruction_stage_to_watcher`, `feedback::block_placement_plays_vanilla_block_place_sound_at_block_center` |

Closest-ready chunk ordering is asserted within each batch. Chunk readiness
before the first batch and tie ordering depend on vanilla's chunk scheduler.
The high-window test requires enough ready chunks to fill the window. The
suite fixture provides a large eligible view without overwriting vanilla
quota values. Dedicated coverage is still needed for unload and center moves,
valid and invalid teleport acknowledgment, client loaded gating, chat, command
permissions and coordinates, tracking deltas, abilities, world generation,
weather and persistence. Vanilla's duplicate-login path starts above the
current synthetic post-authentication hook.

The light-mask decoder was checked against the installed 26.3
`ByteBufCodecs.BIT_SET` at runtime. It uses a length-prefixed little-endian
byte array. The first broad run's light decoder assumed a long array and
its light result is obsolete. The focused rerun after the correction ran
22 cases, with five passes and 17 failures.

The subsequent 24-case rerun had six passes and 18 failures. A one-chunk
crossing from x=0.5 to x=-0.25 reported the negative center and retained
the origin chunk. A torch placed through UseItemOn reproduced the missing
block light in the late joiner's chunk.

## Edge-case expansion, 2026-12-08 (World complete)

The World category now has the same edge-case coverage as Combat. Seven
slices, a systematic completeness audit and a residual pass authored tests
from `unz/`. Each scenario has a stock vanilla 26.3 witness running the same
code. The completion record is the audit matrix in
[world-edge_waudit](world-edge_waudit.md). Its rows cover every serverbound
handler, every clientbound World packet with its emission sites, PlayerList,
ChunkMap and entity tracking, ServerLevel tick phases, all 102 command classes
and their 548 translation keys, all 59 game rules, world border, dimensions,
saved player data, scoreboard, teams, bossbars, titles and experience. Each
row is covered by a named test, or marked not coverable because vanilla gives
no useful RNG bound, nothing is visible on the wire, or it depends on the
environment (for example Mojang session keys). No row is left waiting on a
harness capability. Status of every new case: **Awaiting independent
validation**. The authoring rules are in
[WORLD_EDGE_BRIEF.md](../WORLD_EDGE_BRIEF.md).

| Slice | Document | SmolMC pass / fail | Stock witnesses |
| --- | --- | --- | --- |
| Session lifecycle and chat: keep-alive, latency, chat validation and spam, `/msg` family, player list, suggestions, pick item, load gating | [world-edge_session](world-edge_session.md) | 3 / 42 | 38, all pass |
| Movement and teleports: speed limits, moved wrongly, float kick, teleport acks and resend, vehicles, pose | [world-edge_move](world-edge_move.md) | 11 / 83 | 91, all pass |
| Chunks, light, tracking: view sets, batches, chunk and light encoding, block updates, tracking ranges and move packets | [world-edge_chunks](world-edge_chunks.md) | 7 / 45 | 51, all pass |
| Time, weather, sleep, border: 26.3 clocks and timelines, `/time`, `/weather` ramps, sleeping rules, every `/worldborder` subcommand | [world-edge_env](world-edge_env.md) | 1 / 51 | 51, all pass |
| Commands and permissions: exact command trees, parse errors, selectors, world, teleport, admin, block, execute and suggestion commands | [world-edge_cmds](world-edge_cmds.md) | 1 / 43 | 43, all pass |
| Persistence, worldgen, dimensions: rejoin and restart data, presets, portals, travel, the End | [world-edge_dims](world-edge_dims.md) | 4 / 53 | 47, all pass |
| Social surface: player list actions, game modes, teams, scoreboard, bossbars, titles, XP | [world-edge_social](world-edge_social.md) | 1 / 74 | 73, all pass |
| Completeness audit and matrix: data and functions, remaining command keys, gateways, palettes, handlers, game rules, advancements, debug packets | [world-edge_waudit](world-edge_waudit.md) | 9 / 137 | 138, all pass |
| Residual pass: permission levels 1–3, same-world restart, load gating, live view distance, feature packs, resource packs, spawn protection, `place`, raids, debug subscriptions | [world-edge_wres](world-edge_wres.md) | 10 / 58 | 59, all pass |
| **Total** | | **47 / 586** | **591** |

Integrated run on main (`target/vl-status/world-final.log`, 8 threads,
113.65 s): **1,650 World registrations: 117 pass, 939 fail, 594 ignored.**
The pre-expansion baseline (`world-baseline.log`) had 426 registrations
(70 pass, 353 fail, 3 ignored). No pre-existing World test changed result.
Witnesses that tripped `INFRA:`/ENV guards under multi-agent load passed on
a rerun alone; the slice documents list them. No expectation was weakened.

### Harness capabilities added for World

- `harness-world-2026-12-08.patch` adds `StockOptions`:
  - operator levels 0–4 through `ops.json`, and `op-permission-level`;
  - any `server.properties` key;
  - view and simulation distance, live through vanilla's JSON-RPC
    management server;
  - same-world `restart`;
  - `join_with` without PlayerLoaded.
- `world-edge_wres-harness.patch` adds `AutoReply::resource_pack` (answers
  configuration-phase pack pushes) and `StockOptions::client_inbound_limit`
  for packets above the 256 KiB client frame limit.
- The defaults are unchanged. Self-tests and stock demonstration witnesses
  cover each capability.

### Most common first failures in the new cases

PRM-01, the missing operator grant and console, dominates. Many tests now
also need `ops.json` levels or `server.properties` keys that SmolMC lacks.
Notable behavioural defects:
- **Chat and commands:** player chat is relayed as SystemChat; parse errors
  collapse to "Command unavailable."; the non-op command tree leaks 12
  literals and has none of the 10 vanilla non-op commands.
- **Movement:** there is no "moved too quickly" check; rejected moves snap to
  the collision point; no float kick; no teleport resend.
- **Load gating:** the gate is one tick short, and UseItem and UseItemOn are
  handled before PlayerLoaded.
- **Chunks and tracking:**
  - Late joiners get base terrain followed by block edits.
  - The view set is 5x5 instead of 7x7.
  - Chunk batches stall after an ack.
  - LightUpdate is sent for interior chunks.
  - The 32-block tracking edge is not enforced.
  - Every movement goes out as a position sync.
- **Persistence:** position, game mode, fire and game time are not kept
  across a rejoin or restart.
- **Time and sleep:** the join time sync lists only the overworld clock, at
  rate 0. Beds skip straight to morning with literal chat text.
- **Player list:** it lacks latency and hat actions.

The full tables are in each slice document (`WLD-edge_<slice>-NN`).

### Existing tests the slices believe are wrong (not edited)

Each item is recorded with source and stock evidence in its slice document,
for independent review:
- `commands_matrix::scoreboard_players_set_add_remove_and_reset`: vanilla
  sends ResetScore with no objective.
- `commands_matrix` `tag @s list` with no tags: vanilla gives
  `commands.tag.list.multiple.empty`.
- `lighting_deep::{breaking_placed_torch_clears_block_light_to_zero,
  placing_opaque_block_on_lit_path_updates_light_dynamically}`: vanilla sends
  no LightUpdate for an interior chunk.
- `session::movement_corrects_one_float_above_speed_boundary`: the limit
  includes the resting-motion term.
- `clocks[0]` readers in `commands_matrix`, `commands_deep`,
  `gamerules_modes`, `multiplayer_races` and `survival/beds.rs`: a full sync
  carries two clocks in hash-map order.
- `edge_dims_level::difficulty_persists_across_restart`:
  `DedicatedServer.forceDifficulty` resets it to the property (EASY). Only
  the lock persists.
- `movement::` hovering-kick: fragile on stock, not witnessed.

### Scope notes

- The harness uses `enforce-secure-profile=false` (unsigned chat). Vanilla's
  dedicated default is `true`. Signed chat needs Mojang keys and is
  environment-dependent.
- Hand-offs outside World with no tests anywhere: signs, books, beacons,
  trades, maps, technical blocks (structure, jigsaw, test blocks), the
  crafter slot-state packet, `lava_source_conversion`. They belong to Blocks,
  Items and Entities.
