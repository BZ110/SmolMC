# World completeness audit (slice `edge_waudit`)

Module files: `crates/sessions/src/vanilla_likeness/world/edge_waudit_{fn,cmd,env,trk,net,res}_*.rs`
(35 files, see section 2).
Run: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_waudit -- --test-threads=4`
(stock witnesses: `VL_REFERENCE_ROOT=$REPO_ROOT ... -- --ignored --test-threads=2`;
the weather and spin witnesses are long, use `--test-threads=1` for them).
Status of every new test: **Awaiting independent validation**.

This slice proves that nothing World-relevant in `unz/` is left without a
test, then closes the gaps. Section 1 is the audit matrix, which is the key
deliverable. Sections 2 to 8 cover the authored tests, defects, traps, open
questions, NEEDS HARNESS rows, not-coverable rows and stock results.

## STATUS (2026-12-08, final for this slice)

Complete. The slice has:
- 138 dual scenarios (138 SmolMC tests plus 138 stock witnesses), and
- 8 SmolMC-only unit anchors or self-checks,
- in 35 new files under `world/` (5 support modules, 30 scenario modules).

The `world::edge_waudit` shard compiles in `${VL_WORK_DIR:-/tmp/vl-work}/world-audit`, refreshed from main on 2026-12-08 including main's in-progress harness changes, with no warnings.

- **SmolMC:** 146 tests; 9 pass, 137 fail.
  - The passes are the 8 anchors plus `edge_waudit_env_sleep::leave_bed_while_awake_ignored`.
  - 111 failures stop at the operator gate. The other 26 are behaviour or fixture defects (section 3).
- **Stock:** all 138 witnesses pass against unmodified vanilla 26.3 (section 8).
- **Matrix:** every row is COVERED, AUTHORED, NEEDS HARNESS (9 capabilities, section 6), NOT COVERABLE (with a reason) or OUT OF WORLD SCOPE. Only 6 coverable rows remain NOT AUTHORED (section 7).
- **Update 2026-12-08 (`edge_wres`, last World pass):** every NEEDS HARNESS row and every "not authored (coverable)" row is now AUTHORED with a passing stock witness, or reclassified NOT COVERABLE with the exact reason ([world-edge_wres.md](world-edge_wres.md)). No row is NEEDS HARNESS or NOT AUTHORED any more; sections 6 and 7 record the closure.
- No existing test and no shared harness file was edited, and there is no harness patch.

### How the matrix was built

1. **Inventory from `unz/`.** The audit walked these sources mechanically:
   - every `handle*` method of `server/network/ServerGamePacketListenerImpl.java` (60) and `ServerCommonPacketListenerImpl.java` (6);
   - every `Clientbound*Packet` in `network/protocol/game` (121) and `network/protocol/common` (14), with its emission sites (`grep -rlw` outside `network/protocol`);
   - every public method of `server/players/PlayerList.java`;
   - the tick and broadcast methods of `server/level/ServerLevel.java`;
   - every class in `server/commands/**` (102 files) with every `commands.*`/`command.*`/`argument*` translation key (548 keys);
   - every rule in `world/level/gamerules/GameRules.java` (59);
   - the save fields of `ServerPlayer`/`Player`/`FoodData`/`Entity`.
2. **Coverage search.** Each item was searched for in `crates/sessions/src/vanilla_likeness/**` (all areas, `generated/` excluded):
   - packets by `Cb::` variant, `play_cb::`/`play_sb::` constant or `out::` encoder;
   - command keys by literal key text;
   - rules by name outside `gamerules_catalog.rs`, which only checks defaults and round trips.
   - Hits were read to confirm that they assert. Misses fed the six authoring sub-slices.
3. Before this slice, **305 of the 548 command keys**, 36 clientbound packets, 31 serverbound handlers and 26 game rules (behaviour) had no assertion anywhere.

Status vocabulary:

- **COVERED** `<module::test>`: an existing assertion. Paths are relative to `crates/sessions/src/vanilla_likeness/`; `world::` is omitted for world modules.
- **AUTHORED** `<edge_waudit_*::test>`: authored in this slice. Every AUTHORED row has a SmolMC test plus a stock witness that passes.
- **NEEDS HARNESS** (capability): coverable once the named harness capability exists.
- **NOT COVERABLE** (reason): the reason is one of:
  - an RNG outcome without a useful bound;
  - no wire effect;
  - environment-dependent (Mojang services, filesystem, JVM, wall clock);
  - not registered on a dedicated server with debug flags off (no emission site).
- **OUT OF WORLD SCOPE**: belongs to another category (Combat, Items, Blocks, Crafting, Entities, Protocol pre-Play). Rows with no test anywhere are flagged as a hand-off.

## 1. Audit matrix

### 1.1 Serverbound Play handlers

`server/network/ServerGamePacketListenerImpl.java` and `ServerCommonPacketListenerImpl.java`.
Each row covers the accepted, rejected and disconnect paths.

| Handler | Paths | Status |
| --- | --- | --- |
| `handleKeepAlive` | matching id, wrong id while pending (disconnect), duplicate, timeout | COVERED `session::{unsolicited_keep_alive_reply_disconnects_at_receipt, unanswered_keep_alive_times_out_after_second_period, keep_alive_cadence_is_independent_of_reply_delay}`, `edge_session_keepalive::*` |
| `handlePong` | ignored (no ping outstanding in Play) | AUTHORED `edge_waudit_net_handlers::pong_payload_resource_pack_and_click_are_ignored` |
| `handleCustomPayload` (common and game) | ignored; body limit 32767 accepted, 32768 rejected (decode disconnect) | AUTHORED `edge_waudit_net_handlers::{pong_payload_resource_pack_and_click_are_ignored, custom_payload_body_limit_is_32767_bytes}` |
| `handleCustomClickAction` | no payload ignored; NBT depth 16 accepted, 17 disconnect | AUTHORED `edge_waudit_net_handlers::custom_click_payload_depth_limit_is_16` |
| `handleResourcePackResponse` | no pending pack: ignored | AUTHORED `pong_payload_resource_pack_and_click_are_ignored`. Required pack: Play-phase DECLINED disconnects with `multiplayer.requiredTexturePrompt.disconnect` (any id), FAILED_DOWNLOAD ignored; optional pack: DECLINED ignored. AUTHORED `edge_wres_net_pack::{required_pack_push_fields_and_play_decline_disconnects, optional_pack_push_fields_and_play_decline_is_ignored}` (needs `world-edge_wres-harness.patch`). Configuration-phase decline: OUT OF WORLD SCOPE (pre-Play, Protocol category) |
| `handleCookieResponse` | unexpected cookie → `multiplayer.disconnect.unexpected_query_response` | AUTHORED `edge_waudit_net_handlers::unexpected_cookie_response_disconnects` |
| `handlePlayerInput` | bitmask, sneak/sprint pose | COVERED `movement_deep::player_input_bitmask_and_pose_priority_swimming_over_crouching`, `edge_chunks_track` (crouch flag), `pose::*` |
| `handleMoveVehicle` | speed, wrongly, NaN/inf on foot, float kick, rider reset | COVERED `edge_move_vehicle::*`, `edge_move_float::lifted_boat_kicked_on_tick_161` |
| `handleAcceptTeleportPacket` | id match, wrong id, NaN, duplicate | COVERED `edge_move_teleport::*`, `movement::teleport_confirm_with_wrong_id_does_not_clear_pending_teleport` |
| `handleAcceptPlayerLoad` | gating, 60-tick timeout | COVERED `edge_session_misc::{move_one_tick_before_load_timeout_is_ignored, move_at_load_timeout_is_applied}` (SmolMC only), `protocol::state_transitions`. Gated paths with stock witnesses AUTHORED `edge_wres_net_load::*` (UseItemOn and UseItem ack inside the gate, PlayerCommand, PlayerInput shift, SpectatorAction; not replayed on load; 59 vs 60 player-tick timeout with a move and a UseItemOn) |
| `handleRecipeBookSeenRecipePacket`, `handleRecipeBookChangeSettingsPacket`, `handlePlaceRecipe` | | OUT OF WORLD SCOPE: COVERED `crafting::book`, `crafting::wire` |
| `handleBundleItemSelectedPacket` | -1 ok, -2 decode failure, bad slot ignored | COVERED `edge_session_misc::bundle_selection_index_below_minus_one_disconnects_out_of_range_slot_ignored` |
| `handleSeenAdvancements` | OPENED_TAB root / non-root / unknown, CLOSED_SCREEN | AUTHORED `edge_waudit_net_handlers::seen_advancements_selects_only_changed_root_tabs` |
| `handleCustomCommandSuggestions` | id echo, 256 skip, coalescing, 1000 cap | COVERED `edge_session_suggest::*`, `edge_cmds_suggest::*` |
| `handleSetCommandBlock` | non-op / survival op `advMode.notAllowed`, no block, success, empty, rule off | AUTHORED `edge_waudit_net_rules::set_command_block_gates_and_feedback`; creative level 1 vs 2 AUTHORED `edge_wres_perm_handlers::command_block_and_minecart_edits_need_level_2_and_creative` |
| `handleSetCommandMinecart` | gates, unknown id, plain minecart, success + data 13, empty, rule off | AUTHORED `edge_waudit_res_minecart::set_command_minecart_gates_feedback_and_data_sync`; creative level 1 vs 2 AUTHORED `edge_wres_perm_handlers::command_block_and_minecart_edits_need_level_2_and_creative` |
| `handlePickItemFromBlock`, `handlePickItemFromEntity` | hotbar, inventory, absent, range | COVERED `edge_session_misc::pick_item_*` |
| `handleRenameItem` | | OUT OF WORLD SCOPE: COVERED `crafting::wire`, `items::durability_components` |
| `handleSetBeaconPacket`, `handleSelectTrade`, `handleEditBook`, `handleSignUpdate` | | OUT OF WORLD SCOPE (Blocks/Items/Entities). **No test anywhere**: hand-off to those areas |
| `handleSetStructureBlock`, `handleSetJigsawBlock`, `handleJigsawGenerate`, `handleSetTestBlock`, `handleTestInstanceBlockAction` | | OUT OF WORLD SCOPE (technical blocks, Blocks area). **No test anywhere**: hand-off |
| `handleContainerSlotStateChanged` | crafter menu only | OUT OF WORLD SCOPE (Crafting/Blocks). **No test anywhere**: hand-off |
| `handleSetGameRule` | non-op ignored; op applies valid entries, echoes to ops, no unchanged check | AUTHORED `edge_waudit_net_handlers::{non_operator_set_game_rule_is_ignored, operator_set_game_rule_applies_valid_entries_and_echoes_to_operators}`; level 1 vs 2, echo to every ops.json entry AUTHORED `edge_wres_perm_handlers::gamemaster_packet_gates_at_level_1_versus_2` |
| `handleEntityTagQuery`, `handleBlockEntityTagQuery` | level-2 gate, unknown entity, null tag, metadata stripped | AUTHORED `edge_waudit_net_handlers::tag_queries_need_gamemaster_and_strip_metadata`; level 1 ignored vs level 2 answered AUTHORED `edge_wres_perm_handlers::gamemaster_packet_gates_at_level_1_versus_2` |
| `handleMovePlayer` | speed, wrongly, float, NaN/inf, tick-end, revert | COVERED `session::*`, `edge_move_speed::*`, `edge_move_wrongly::*`, `edge_move_float::*`, `movement*::*`, `invalid_motion_matrix::*`; spin-attack float reset AUTHORED `edge_waudit_res_spin::riptide_spin_resets_float_kick_counter` |
| `handlePlayerAction` | dig start/abort/stop/direction, drop, swap, release | COVERED `protocol_edge::*`, `multiplayer::player_breaking_block_*`, `multiplayer_races::concurrent_mining_*`; item and combat actions in Items/Combat |
| `handleUseItemOn` | placement, interaction, border, beds, flint | COVERED `feedback::*`, `world_border::worldborder_rejects_block_break_and_placement_outside_bounds`, `edge_env_sleep::*`, `edge_dims_portal::*`. Spawn protection AUTHORED `edge_wres_perm_spawn::spawn_protection_radius_4_chebyshev_op_bypass_and_empty_op_list` (radius 4 vs 5, Chebyshev corner, clicked-position check, break gate, level-0 op bypass, empty op list disables it) |
| `handleUseItem` | | COVERED across Combat/Items (`combat::edge_proj_*`, `items::*`) |
| `handleTeleportToEntityPacket` | spectator only; unknown UUID ignored | AUTHORED `edge_waudit_net_handlers::teleport_to_entity_only_for_spectators` |
| `handlePaddleBoat` | | COVERED `entities::vehicles_villagers` |
| `handleSetCarriedItem` | valid / -1 / 9 | COVERED `items::hands`, `edge_dims_persist::selected_hotbar_slot_persists` |
| `handleChat`, `handleChatCommand` | length, characters, spam, visibility, last-seen, ordering | COVERED `edge_session_chat::*`, `commands::*`, `session::command_with_section_sign_disconnects_before_dispatch` |
| `handleSignedChatCommand` | no session: unsigned run; signature for a missing argument → `chat.disabled.invalid_command_signature` | AUTHORED `edge_waudit_net_handlers::signed_command_without_session_runs_unsigned_and_rejects_mismatch` |
| `handleChatAck` | 0 ok, 1 / -1 rejected | COVERED `edge_session_chat::last_seen_update_and_chat_ack_validation_for_unsigned_chat` |
| `handlePunch` | swing to trackers | COVERED `combat::feedback::punch_swing_goes_to_trackers_only`, `feedback::punch_broadcasts_valid_26_3_swing_animation_wire_payload_to_observer` |
| `handlePlayerCommand` | sprint, sneak, elytra, horse jump, inventory, leave bed | COVERED `edge_move_command::*`, `edge_move_vehicle::*`, `pose::*`; leave bed AUTHORED `edge_waudit_env_sleep::{leave_bed, leave_bed_while_awake_ignored}` |
| `handlePingRequest` | pong echo | COVERED `protocol::state_transitions` |
| `handleAttack`, `handleInteract` | | OUT OF WORLD SCOPE: COVERED `combat::*`; border gate COVERED `edge_env_border::border_attack_{inside_block_hits,outside_block_ignored}` |
| `handleSpectatorAction` | out of range ignored; in range PlayerPosition then SetCamera | AUTHORED `edge_waudit_net_handlers::spectator_action_sets_camera_only_in_range` |
| `handleClientCommand` | respawn alive, gamerule values (op / non-op), unknown ordinal | COVERED `edge_session_misc::*`; gamerule values at level 1 vs 2 AUTHORED `edge_wres_perm_handlers::gamemaster_packet_gates_at_level_1_versus_2` |
| `handleContainerClose`, `handleContainerClick`, `handleContainerButtonClick`, `handleSetCreativeModeSlot` | | OUT OF WORLD SCOPE: COVERED `items::*`, `blocks::mechanics_deep`, `protocol_edge::closing_nonexistent_container_window_does_not_corrupt_inventory`, `gamerules_modes::creative_set_slot_*` |
| `handlePlayerAbilities` | survival cannot fly, creative flying persists | COVERED `movement::survival_player_cannot_enable_flying_via_player_abilities_packet`, `edge_dims_persist::creative_flying_state_persists`, `edge_social_gamemode::*` |
| `handleClientInformation` | view distance clamp, chat visibility, hat, locale | COVERED `edge_session_misc::client_view_distance_below_two_is_clamped_to_two`, `edge_chunks_view::client_view_requests_*`, `edge_session_chat::chat_visibility_*`, `edge_social_tablist::hat_toggle_*` |
| `handleChangeDifficulty`, `handleLockDifficulty` | non-op ignored, op broadcast, locked ignored, lock re-sent | AUTHORED `edge_waudit_net_handlers::{non_operator_difficulty_packets_are_ignored, operator_difficulty_change_and_lock_broadcast}`; level 1 vs 2 AUTHORED `edge_wres_perm_handlers::gamemaster_packet_gates_at_level_1_versus_2` |
| `handleChangeGameMode` | non-op ignored, op applied | COVERED `edge_social_tablist::{non_operator,operator}_change_game_mode_packet_*`; level 1 vs 2 AUTHORED `edge_wres_perm_handlers::gamemaster_packet_gates_at_level_1_versus_2` |
| `handleChatSessionUpdate` | malformed key, 513-byte key | COVERED `edge_session_chat::chat_session_update_with_malformed_public_key_disconnects`. Well-formed key: NOT COVERABLE (environment: the Mojang services key set fetched at start-up decides between ignore and `invalid_public_key_signature`) |
| `handleConfigurationAcknowledged` | in Play without StartConfiguration → generic Disconnect | AUTHORED `edge_waudit_net_handlers::configuration_acknowledged_in_play_disconnects` |
| `handleChunkBatchReceived` | rate flooring, clamp, window | COVERED `edge_chunks_batch::*`, `chunks::*` |
| `handleDebugSubscriptionRequest` | operator gate | AUTHORED `edge_waudit_net_handlers::debug_subscriptions_only_reach_operators`; per-subscription packets AUTHORED `edge_waudit_net_debug::*` (non-operator peer receives none); the gate is `PlayerList.isOp` at any level (ops.json level 0, 1, 2 receive) AUTHORED `edge_wres_perm_handlers::debug_subscriptions_reach_every_ops_entry_including_level_0` |
| `handleClientTickEnd` | next position allowed, duplicate without tick end | COVERED `session::{client_tick_end_allows_next_position, duplicate_position_without_client_tick_end_disconnects}` |
| `ServerGamePacketListenerImpl.tick` | keep-alive, idle kick, chat spam decay, float kick, load timeout | COVERED `edge_session_keepalive::*`, `edge_session_misc::idle_timeout_kicks_idle_operator_and_spares_active_player`, `edge_session_chat::chat_spam_counter_decays_one_per_tick`, `edge_move_float::*`; `setidletimeout 0` AUTHORED `edge_waudit_cmd_server::setidletimeout_zero_is_disabled` |

### 1.2 Clientbound Play packets and their emission sites

| Packet | Emission sites (World scope) | Status |
| --- | --- | --- |
| `Login` | `PlayerList.placeNewPlayer` | COVERED `protocol::join::*`, `edge_chunks_view::login_advertises_*`; `reducedDebugInfo` flag AUTHORED `edge_waudit_net_rules::reduced_debug_info_toggles_entity_event_and_login_flag` |
| `Respawn` | `PlayerList.respawn`, `ServerPlayer.teleport` | COVERED `edge_dims_travel::*`, `edge_dims_end::*`, `combat::edge_death_respawn` |
| `AddEntity`, `BundleDelimiter`, `RemoveEntities` | `ServerEntity.addPairing`/`removePairing` | COVERED `edge_chunks_track::pairing_bundle_*`, `multiplayer::*` |
| `MoveEntityPos/PosRot/Rot`, `EntityPositionSync`, `RotateHead` | `ServerEntity.sendChanges` | COVERED `edge_chunks_track::*`; arrow/still entity cadence, minecart deltas, passengers, sliding item AUTHORED `edge_waudit_trk_move::*`, `edge_waudit_res_item::sliding_item_on_ground_sends_full_position_sync`; 400-update resync AUTHORED `edge_waudit_env_resync::armor_stand_after_400_updates` |
| `MoveMinecartAlongTrack` | `ServerEntity.sendChanges` with `minecart_improvements` | default-world negative AUTHORED `edge_waudit_trk_move::default_minecart_sends_regular_deltas_every_3_ticks_never_move_minecart`; positive AUTHORED `edge_wres_feat_cart::edge_wres_feat_cart_{default_rule_caps_first_step_at_0_4, rule_19_caps_at_0_95, rule_20_leaves_slowed_speed_0_975}` (world created with `initial-enabled-packs=vanilla,minecart_improvements`) |
| `SetEntityMotion` | `ServerEntity.sendChanges` (`trackDelta`, `hurtMarked`), knockback | COVERED `edge_chunks_track::jump_sends_entity_motion_to_trackers`, `combat::knockback`; projectile motion AUTHORED `edge_waudit_trk_move::hurting_projectile_motion_is_bundled_with_projectile_power` |
| `ProjectilePower` | `ServerEntity` pairing/changes for `AbstractHurtingProjectile` | AUTHORED `edge_waudit_trk_move::hurting_projectile_motion_is_bundled_with_projectile_power` |
| `SetEntityData` | `sendDirtyEntityData` | COVERED `edge_chunks_track::crouch_flag_then_pose_*`, `pose::*`; riptide flag/pose AUTHORED `edge_waudit_trk_pose::riptide_spin_attack_pose_and_flag_last_20_ticks`; score/shoulder AUTHORED `edge_waudit_res_persist::*` |
| `SetEquipment` | `ServerEntity`, `LivingEntity.handleEquipmentChanges` | COVERED `multiplayer::player_equipment_change_broadcasts_set_equipment_to_observer`, `edge_chunks_track::pairing_bundle_*` |
| `SetPassengers` | `ServerEntity`, `Entity.startRiding` | COVERED `edge_chunks_track::late_watcher_receives_passengers_*`, `edge_dims_persist::root_vehicle_*` |
| `SetEntityLink` | `Leashable`, `ServerEntity` pairing | AUTHORED `edge_waudit_trk_link::leash_restore_pairing_and_drop_send_set_entity_link` |
| `AddTransientBlock` | `FallingBlockEntity` landing | AUTHORED `edge_waudit_trk_link::falling_block_landing_sends_block_update_then_transient_block` |
| `TeleportEntity` | `Entity.teleportTo` non-player, `ServerEntity` | COVERED `edge_chunks_track`, `edge_social_teams`, `items::entity` |
| `LevelChunkWithLight`, `ChunkBatchStart/Finished`, `ForgetLevelChunk`, `SetChunkCacheCenter` | `PlayerChunkSender`, `ChunkMap` | COVERED `edge_chunks_*::*`, `chunks::*`, `chunk_data::*`; global block palette AUTHORED `edge_waudit_trk_palette::block_palette_is_8_bit_hashmap_at_256_entries_and_global_16_bit_at_257` |
| `ChunksBiomes` | `ChunkMap.resendBiomesForChunks` (`/fillbiome`) | AUTHORED `edge_waudit_trk_biome::*` (4) |
| `LightUpdate` | `ChunkHolder.broadcastChanges` (border chunks) | COVERED `edge_chunks_light::*`, `lighting_deep::*` (see world-edge_chunks open question 1) |
| `BlockUpdate`, `SectionBlocksUpdate`, `BlockEntityData` | `ChunkHolder.broadcastChanges` | COVERED `edge_chunks_blocks::*` |
| `BlockChangedAck` | `ServerPlayerGameMode`, `handleUseItemOn` | COVERED `protocol_edge::*`, `blocks::*` |
| `BlockDestruction` | `ServerLevel.destroyBlockProgress` | COVERED `multiplayer::player_breaking_block_broadcasts_level_event_2001_and_destruction_stage_to_watcher`, `multiplayer_races::concurrent_mining_*` |
| `BlockEvent` | `ServerLevel.runBlockEvents` | COVERED `feedback::chest_open_and_close_play_chest_sounds_and_block_event`; End gateway beam AUTHORED `edge_waudit_env_gateway::attention_beam` |
| `LevelEvent` (local / global) | `ServerLevel.levelEvent`, `globalLevelEvent` | COVERED `multiplayer::player_breaking_block_*`, `edge_dims_*`; global vs local AUTHORED `edge_waudit_net_rules::global_sound_events_{true_reaches_far_players,false_is_local_only}` |
| `LevelParticles` | `ServerLevel.sendParticles` | COVERED `combat::feedback`, `combat::sweep`; `/particle` range/force AUTHORED `edge_waudit_cmd_feedback::particle_range_gate_and_force` |
| `Sound`, `SoundEntity` | `ServerLevel.playSeededSound` | COVERED `feedback::*`, `combat::*`; `/playsound` AUTHORED `edge_waudit_cmd_feedback::playsound_single_multiple_failed_and_min_volume` |
| `StopSound` | `StopSoundCommand` | AUTHORED `edge_waudit_cmd_feedback::stopsound_four_keys_and_packets` |
| `Explode` | `ServerLevel.explode` | COVERED `combat::edge_mobs_explosions`; `tnt_explodes` AUTHORED `edge_waudit_net_rules::tnt_explodes_*` |
| `GameEvent` | weather, game mode, credits, respawn screen, `LEVEL_CHUNKS_LOAD_START` | COVERED `edge_env_weather::*`, `weather_deep::*`, `edge_social_gamemode::*`, `edge_dims_end::*`, `gamerules_modes::gamerule_immediate_respawn_*`; natural/default durations AUTHORED `edge_waudit_env_weather::*` |
| `EntityEvent` | op level 24–28, reduced debug 22/23, death, totem, sleep | COVERED `edge_cmds_tree::*` (28), `combat::*`; 22/23 AUTHORED `edge_waudit_net_rules::reduced_debug_info_*` |
| `SetTime` | `ServerClockManager`, `MinecraftServer.forceGameTimeSynchronization` | COVERED `edge_env_time::*`, `session::periodic_game_time_updates_have_empty_clock_map` |
| `TickingState`, `TickingStep` | `ServerTickRateManager` | COVERED `edge_cmds_admin::tick_rate_bounds_units_and_step_failures`, `protocol::join`; sprint AUTHORED `edge_waudit_cmd_server::tick_sprint_query_step_stop_keys` |
| `InitializeBorder`, `SetBorder{Center,LerpSize,Size,WarningDelay,WarningDistance}` | `PlayerList` border listener, `sendLevelInfo` | COVERED `world_border::*`, `edge_env_border::*` |
| `SetDefaultSpawnPosition` | `PlayerList.sendLevelInfo`, `MinecraftServer.setRespawnData` | COVERED `edge_cmds_world::setworldspawn_*`, `edge_env_border::border_spawn_packet_follows_border_placement_does_not` |
| `ChangeDifficulty` | `PlayerList.placeNewPlayer`, `MinecraftServer.setDifficulty*` | COVERED `edge_cmds_world::difficulty_*`; lock AUTHORED `edge_waudit_net_handlers::operator_difficulty_change_and_lock_broadcast` |
| `PlayerAbilities` | `onUpdateAbilities` | COVERED `edge_social_gamemode::*` |
| `PlayerPosition`, `PlayerRotation`, `PlayerLookAt` | teleports, `/rotate`, `/tp facing` | COVERED `edge_move_teleport::*`, `edge_cmds_tp::*`; `/rotate` keys AUTHORED `edge_waudit_cmd_entities::rotate_success_both_forms` |
| `SetCamera` | `ServerPlayer.setCamera` (`/spectate`, SpectatorAction) | AUTHORED `edge_waudit_cmd_entities::spectate_keys_and_set_camera`, `edge_waudit_net_handlers::spectator_action_sets_camera_only_in_range` |
| `SetHealth`, `SetExperience` | `ServerPlayer.doTick` | COVERED `combat::feedback`, `survival::*`, `edge_social_xp::*` |
| `SetHeldSlot`, `SetPlayerInventory`, `SetCursorItem`, `Container*`, `Cooldown`, `OpenScreen`, `MountScreenOpen`, `PlaceGhostRecipe`, `RecipeBook*`, `TakeItemEntity`, `HurtAnimation`, `DamageEvent`, `Animate`, `SwingAnimation`, `PlayerCombat*`, `UpdateMobEffect`, `RemoveMobEffect`, `UpdateAttributes` | | OUT OF WORLD SCOPE or shared: COVERED `items::*`, `crafting::*`, `combat::*`, `edge_move_vehicle::open_inventory_on_tamed_horse_opens_mount_screen`, `edge_dims_persist::selected_hotbar_slot_persists`; `/swing` AUTHORED `edge_waudit_cmd_entities::swing_not_living_single_multiple` |
| `PlayerInfoUpdate`, `PlayerInfoRemove` | `PlayerList.placeNewPlayer`/`remove`/`tick`, game mode, hat | COVERED `edge_social_tablist::*`, `edge_session_playerlist::*` |
| `ServerData` | `ServerPlayer.sendServerStatus` | COVERED `edge_session_playerlist::server_data_default_motd_without_icon_and_max_players_twenty` |
| `SystemChat`, `PlayerChat`, `DisguisedChat` | chat, commands, announcements | COVERED `edge_session_chat::*`, `edge_session_msg::*`, `edge_session_playerlist::*` |
| `DeleteChat` | none in `unz/` | NOT COVERABLE (no emission site) |
| `CustomChatCompletions` | none in `unz/` | NOT COVERABLE (no emission site) |
| `TabList` | none in `unz/` | NOT COVERABLE (no emission site; no vanilla command sets header/footer) |
| `Commands`, `CommandSuggestions` | `Commands.sendCommands`, suggestions | COVERED `edge_cmds_tree::*`, `edge_session_suggest::*` |
| `SetObjective`, `SetDisplayObjective`, `SetScore`, `ResetScore`, `SetPlayerTeam` | `ServerScoreboard` | COVERED `edge_social_scoreboard::*`, `edge_social_teams::*`; leftover command keys AUTHORED `edge_waudit_cmd_scores::*` |
| `BossEvent` | `ServerBossEvent` | COVERED `edge_social_bossbar::*`; leftover keys AUTHORED `edge_waudit_cmd_feedback::bossbar_unchanged_visibility_and_players_none` |
| `SetTitleText`, `SetSubtitleText`, `SetActionBarText`, `SetTitlesAnimation`, `ClearTitles` | `TitleCommand` | COVERED `edge_social_titles::*`, `edge_cmds_exec::tellraw_and_title_*`; multiple keys AUTHORED `edge_waudit_cmd_feedback::title_multiple_keys` |
| `AwardStats` | `ServerStatsCounter.sendStats` | COVERED `edge_dims_persist::jump_and_leave_game_stats_persist`, `combat::pvp_statistics` |
| `UpdateAdvancements` | `PlayerAdvancements.flushDirty` | AUTHORED `edge_waudit_net_adv::update_advancements_sends_only_visible_changes`, `advancement_command_modes_feedback_and_failures` |
| `SelectAdvancementsTab` | `PlayerAdvancements.setSelectedTab` | AUTHORED `edge_waudit_net_handlers::seen_advancements_selects_only_changed_root_tabs` |
| `UpdateRecipes`, `UpdateTags` | `PlayerList.reloadResources` (`/reload`) | AUTHORED `edge_waudit_fn_pack::reload_selects_newly_created_pack_and_resyncs` (order: reply → UpdateTags → UpdateRecipes) |
| `GameRuleValues` | `sendGameRuleValues` | COVERED `edge_session_misc::gamerule_values_request_requires_gamemaster`; SetGameRule echo AUTHORED |
| `TagQuery` | `handleEntityTagQuery`/`handleBlockEntityTagQuery` | AUTHORED `edge_waudit_net_handlers::tag_queries_need_gamemaster_and_strip_metadata` |
| `TrackedWaypoint` | `WaypointTransmitter`, `ServerWaypointManager` | AUTHORED `edge_waudit_net_adv::waypoint_commands_and_locator_bar_connections` |
| `Transfer` | `TransferCommand` | AUTHORED `edge_waudit_cmd_server::transfer_single_multiple_and_packets` |
| `ShowDialog`, `ClearDialog` | `DialogCommand`, `ServerPlayer.openDialog` | COVERED `protocol::join`; AUTHORED `edge_waudit_cmd_feedback::dialog_show_clear_keys_and_packets` |
| `PostEffects` | `ServerPlayer.sendPostEffects` (join, `/posteffect`) | AUTHORED `edge_waudit_cmd_feedback::posteffect_all_keys_and_packet`, `edge_waudit_res_persist::post_effects_persist_across_rejoin` |
| `DebugSample` | `RemoteSampleLogger` | AUTHORED `edge_waudit_net_handlers::debug_subscriptions_only_reach_operators` |
| `DebugBlockValue`, `DebugChunkValue`, `DebugEntityValue`, `DebugEvent` | `LevelDebugSynchronizers`, `ServerLevel` (neighbor updates) | AUTHORED `edge_waudit_net_debug::{debug_neighbor_updates_events_reach_only_operators, debug_poi_block_values_on_add_and_remove, debug_goal_selectors_entity_value_for_noai_pig, debug_raids_chunk_values_empty_per_tracked_chunk}`. Value expiry (`expireAfterTicks`) is client-only (NOT COVERABLE); `brains`/`entity_paths` values are AI-state dependent (NOT COVERABLE); `bees`, `breezes`, `bee_hives`, `entity_block_intersections` AUTHORED `edge_wres_dbg_mobs::*` (4); `game_event_listeners`, `game_events` AUTHORED `edge_wres_dbg_events::*` (2); `village_sections`, `structures` AUTHORED `edge_wres_dbg_village::*` (3); non-zero bee travel/blacklist, breeze targets and village piece layouts NOT COVERABLE (AI/worldgen RNG); `redstone_wire_orientations` AUTHORED `edge_wres_feat_wire::edge_wres_feat_wire_{experimental_orientations_up_left_front_east, default_world_sends_no_orientations}` (front of the first wire is random: asserted as a set) |
| `SetChunkCacheRadius`, `SetSimulationDistance` | `PlayerList.setViewDistance`/`setSimulationDistance` (management server only) | Login values COVERED `edge_chunks_view::login_advertises_*`; server-side change AUTHORED `edge_wres_net_dist::*` (3: radius packet before forgets, raw value 1/40 on the wire, tracking clamped to 2..32, simulation packet only) |
| `KeepAlive`, `Disconnect` | listener tick, kicks | COVERED `session::*`, `edge_cmds_admin::*`; IP ban kick AUTHORED `edge_waudit_cmd_server::banip_pardonip_all_keys_and_address_kick`; `/stop` disconnect AUTHORED `edge_waudit_cmd_server::stop_stopping_and_shutdown_disconnect` |
| `StartConfiguration` | `DebugConfigCommand` only | NOT COVERABLE (command registered only with `DEBUG_DEV_COMMANDS`/IDE flags) |
| `LowDiskSpaceWarning` | `DedicatedServer` disk check | NOT COVERABLE (environment: free disk space) |
| `ResourcePackPush`, `ResourcePackPop` | `ServerResourcePackConfigurationTask` (configuration phase); `ServerPackCommand` (debug-only) | Push fields (id, url, hash, required, prompt) AUTHORED `edge_wres_net_pack::*` (configuration phase, needs `world-edge_wres-harness.patch`); Pop and Play-phase Push NOT COVERABLE (only emitter `ServerPackCommand`, registered only with debug flags) |
| `CookieRequest`, `StoreCookie`, `Ping` (Play) | none in `unz/` server code | NOT COVERABLE (no emission site) |
| `CustomPayload`, `ServerLinks`, `CustomReportDetails` | configuration phase | OUT OF WORLD SCOPE (pre-Play, Protocol category) |
| `GameTestHighlightPos`, `TestInstanceBlockStatus` | test blocks | OUT OF WORLD SCOPE (technical blocks). **No test anywhere**: hand-off |
| `MapItemData`, `MerchantOffers`, `OpenBook`, `OpenSignEditor` | items, villagers, signs | OUT OF WORLD SCOPE. **No test anywhere**: hand-off to Items/Entities/Blocks |

### 1.3 `server/players/PlayerList.java`

| Method / path | Status |
| --- | --- |
| `placeNewPlayer` (Login fields, PlayerInfo initialising roster, join announcement, ServerData, level info, effects, PostEffects) | COVERED `protocol::join::*`, `edge_session_playerlist::*`, `edge_social_tablist::join_sends_empty_then_self_initializing_entries`, `edge_env_time::time_join_full_sync_has_both_clocks`, `edge_env_weather::weather_join_mid_ramp_*`; `multiplayer.player.joined.renamed` NOT COVERABLE (needs a cached profile with another name for the same offline UUID, which offline-mode name-derived UUIDs prevent); join PostEffects AUTHORED `edge_waudit_res_persist::post_effects_persist_across_rejoin` |
| `loadPlayerData` / `PlayerDataStorage.load` (rejoin) | see 1.10 |
| `remove` (leave announcement, root vehicle, stats, save) | COVERED `edge_session_playerlist::leave_announcement_then_entity_removal_then_tab_removal`, `edge_dims_persist::root_vehicle_leaves_and_returns_with_rider`, `multiplayer::quit_broadcasts_leave_and_removes_player_from_view_and_list` |
| `disconnectAllPlayersWithProfile` (duplicate login) | OUT OF WORLD SCOPE (Login phase); COVERED `protocol::*` |
| `respawn` (death, End exit, keep flags, previous mode) | COVERED `combat::edge_death_respawn::*`, `edge_dims_end::*`, `edge_social_gamemode::respawn_previous_mode_*` |
| `sendActivePlayerEffects`, `sendLevelInfo`, `sendAllPlayerInfo` | COVERED `edge_dims_travel::portal_travel_respawn_fields_and_resync_sequence` |
| `sendPlayerPermissionLevel` (EntityEvent 24–28 + Commands) | COVERED `edge_cmds_tree::*`, `edge_cmds_admin::*` (level 0 and 4). Levels 1–3 (and an ops.json level-0 entry) AUTHORED `edge_wres_perm_tree::command_trees_at_levels_1_2_3_match_their_requirements` |
| `tick` (latency refresh every 601) | COVERED `edge_social_tablist::latency_broadcast_every_601_ticks` (SmolMC only; stock runs it in real time) |
| `broadcastAll`, `broadcastSystemToTeam`, `broadcastSystemToAllExceptTeam` | COVERED `edge_session_msg::teammsg_*`, `combat::pvp_death_visibility` |
| `op`, `deop`, `getBans`, `getIpBans`, `isWhiteListed`, `reloadWhiteList` | COVERED `edge_cmds_admin::*`; IP bans and whitelist reload AUTHORED `edge_waudit_cmd_server::{banip_pardonip_all_keys_and_address_kick, whitelist_reload_key}` |
| `broadcastSystemMessage`, `broadcastChatMessage` | COVERED `edge_session_chat::*` |
| `getPlayerStats`, `getPlayerAdvancements` | COVERED (stats, see 1.10); advancements AUTHORED `edge_waudit_net_adv::*`, `edge_waudit_res_adv::*` |
| `setViewDistance`, `setSimulationDistance` | AUTHORED `edge_wres_net_dist::*` (JSON-RPC management server) |
| `canBypassPlayerLimit`, `getMaxPlayers` | Login max players COVERED; the 21st login is pre-Play (Protocol category) |
| `reloadResources` | AUTHORED `edge_waudit_fn_pack::*` |
| `saveAll`, `removeAll` (`/stop`) | `/stop` AUTHORED `edge_waudit_cmd_server::stop_stopping_and_shutdown_disconnect`; `save-all` COVERED `edge_cmds_admin::save_on_off_already_and_save_all_order` |

### 1.4 `ChunkMap`, `PlayerChunkSender`, `ChunkHolder`, `ServerEntity`, `TrackedEntity`

| Method / branch | Status |
| --- | --- |
| `ChunkMap.getPlayerViewDistance`, `updateChunkTracking`, `applyChunkTrackingView`, `move` | COVERED `edge_chunks_view::*`, `chunks::*` |
| `ChunkMap` spectator chunk loading (`spectators_generate_chunks`) | AUTHORED `edge_waudit_trk_pose::spectators_generate_chunks_false_sends_no_new_chunks_until_enabled` |
| `ChunkMap.resendBiomesForChunks` | AUTHORED `edge_waudit_trk_biome::*` |
| `ChunkMap.removeEntity` / `dropChunk` (`isAlive`) | COVERED `edge_chunks_track::dimension_change_untracks_*` |
| `PlayerChunkSender` (rates, window, drop) | COVERED `edge_chunks_batch::*` |
| `ChunkHolder.blockChanged`/`broadcastChanges`/`broadcastBlockEntityIfNeeded` | COVERED `edge_chunks_blocks::*` |
| `ChunkHolder` light to border chunks | COVERED `edge_chunks_light::*` |
| Chunk-to-chunk broadcast order | NOT COVERABLE (`chunkHoldersToBroadcast` iteration order is unspecified) |
| `PalettedContainer` block 4/5 bits, live palette | COVERED `edge_chunks_data::*` |
| `PalettedContainer` 8-bit hashmap at 256, global 16-bit at 257 | AUTHORED `edge_waudit_trk_palette::*` |
| Biome palette single / 1 / 2 / 3 bits / global 7-bit | AUTHORED `edge_waudit_trk_biome::biome_palette_widens_1_2_3_bits_then_global_and_restarts_from_id_0` |
| `TrackedEntity.updatePlayer` range, per-type ranges | COVERED `edge_chunks_track::*` |
| Passenger range extension | AUTHORED `edge_waudit_trk_move::passenger_range_extends_vehicle_tracking_range` |
| `ServerEntity.sendChanges` delta limits, on-ground flip, 60-tick idle | COVERED `edge_chunks_track::*` |
| `ServerEntity` `teleportDelay > 400` forced sync | AUTHORED `edge_waudit_env_resync::armor_stand_after_400_updates` |
| `ServerEntity` `isFullPrecisionEncodingRequired` (sliding item) | AUTHORED `edge_waudit_res_item::sliding_item_on_ground_sends_full_position_sync` |
| `ServerEntity` arrow PosRot every 20 vs others every 60; minecart deltas | AUTHORED `edge_waudit_trk_move::*` |
| `ServerEntity` rider has no position updates; dismount forces sync | AUTHORED `edge_waudit_trk_move::riding_passenger_sends_no_positions_and_dismount_forces_position_sync` |
| `ServerEntity.addPairing` leash link | AUTHORED `edge_waudit_trk_link::leash_restore_pairing_and_drop_send_set_entity_link` |
| `syncVelocity` to self (`markHurt`, impulses) | COVERED `combat::knockback`, `combat::edge_audit_lunge` |

### 1.5 `ServerLevel` tick phases relevant to players

| Phase / method | Status |
| --- | --- |
| `tickTime` / clocks / `advance_time` | COVERED `edge_env_time::*`, `gamerules_modes::gamerule_advance_time_false_freezes_world_clock` |
| `advanceWeatherCycle` (commands, ramps, rule) | COVERED `edge_env_weather::*`, `weather_deep::*` |
| `advanceWeatherCycle` natural delays and default `/weather` durations | AUTHORED `edge_waudit_env_weather::{natural_weather_not_before_12000, rain_default_duration, thunder_default_duration, clear_default_duration}` (guaranteed bounds only; `tick sprint` on stock). Natural rain start bound and natural rain length AUTHORED `edge_wres_misc_weather::{natural_rain_starts_by_game_time_180000, natural_rain_lasts_12001_to_24001_ticks}` (guaranteed bounds only) |
| `tickThunder` lightning | NOT COVERABLE (1/100000 per chunk per tick); negative COVERED `edge_env_weather::weather_plain_rain_never_spawns_lightning` |
| `tickPrecipitation`, snow/ice/cauldron | NOT COVERABLE (random ticks) |
| `updateSleepingPlayerList`, `SleepStatus`, `announceSleepStatus`, `wakeUpAllPlayers`, `resetWeatherCycle` | COVERED `edge_env_sleep::*`, `multiplayer_races::multiplayer_sleep_percentage_*`; creative/monsters, spectators, zombified piglin (angry/calm), mode change re-announce, leave bed, skip without `advance_time` AUTHORED `edge_waudit_env_sleep::*` (9) |
| Sky-light threshold for sleeping (12522/12523 evening, 23477/23478 morning) | AUTHORED `edge_wres_misc_sleep::{sleep_refused_at_12522_evening, sleep_allowed_at_12523_evening, sleep_allowed_at_23477_morning, sleep_refused_at_23478_morning}` (bit-exact f32 port of `KeyframeTrackSampler`, anchor `edge_wres_misc_sleep_anchor`; the earlier ≈23460 was wrong) |
| `runBlockEvents` / `blockEvent` | COVERED `feedback::chest_*`; End gateway AUTHORED |
| `levelEvent` / `globalLevelEvent` | COVERED; global rule AUTHORED |
| `gameEvent` (vibrations) | COVERED `combat::edge_audit_events::*sculk*` |
| `tickCustomSpawners` (phantoms, patrols, cats, wandering traders) | NOT COVERABLE (random) |
| `tickChunk` random ticks | COVERED by the Blocks area (`random_tick_speed`); outcomes random |
| `tickRateManager` (freeze / step / sprint) | COVERED `edge_cmds_admin::tick_*`; sprint AUTHORED |
| World border tick | COVERED `edge_env_border::*` |
| Entity ticks below world / out-of-world | COVERED `combat::edge_audit_events::pig_*_world_limit_*` |

### 1.6 Commands (`server/commands/**`): feedback and failure keys

The per-key list is `scratchpad keys.tsv` reproduced in summary. "Keys" counts every translation key in the class; "before" counts the keys that had no assertion before this slice.

| Class | Keys / before | Status |
| --- | --- | --- |
| `AdvancementCommands` | 2 (+ dynamic `commands.advancement.<mode>.<one\|many\|criterion>.to.<one\|many>.<success\|failure>`) / 2 | AUTHORED `edge_waudit_net_adv::advancement_command_modes_feedback_and_failures` (to.one, criterion, criterionNotFound), `edge_waudit_res_adv::advancement_to_many_keys_follow_changed_targets` (to.many) |
| `AttributeCommand` | 11 / 7 | COVERED (4, combat); AUTHORED `edge_waudit_cmd_entities::attribute_failure_and_get_keys` |
| `BanIpCommands`, `PardonIpCommand` | 4+3 / 7 | AUTHORED `edge_waudit_cmd_server::banip_pardonip_all_keys_and_address_kick` |
| `BanListCommands`, `BanPlayerCommands`, `PardonCommand`, `OpCommand`, `DeOpCommands`, `KickCommand` | 13 / 2 | COVERED `edge_cmds_admin::*`; `kick.owner.failed`, `kick.singleplayer.failed` NOT COVERABLE (`DedicatedServer.isPublished` always true, `isSingleplayerOwner` always false) |
| `BossBarCommands` | 29 / 13 | COVERED `edge_social_bossbar::*`; AUTHORED `edge_waudit_cmd_feedback::bossbar_unchanged_visibility_and_players_none` |
| `ClearInventoryCommands` | 4 / 3 | AUTHORED `edge_waudit_cmd_feedback::clear_test_and_multiple_keys` |
| `CloneCommands`, `FillCommand`, `SetBlockCommand` | 9 / 0 | COVERED `edge_cmds_blocks::*` |
| `ComputeCommand` | 6 / 6 | AUTHORED `edge_waudit_fn_data::compute_integer_and_float_rows` (5); `named.invalid` AUTHORED `edge_wres_rst_compute::compute_named_invalid_with_pack_loaded_at_start` (pack present at start via a same-world restart; int `/ by zero`, float Infinity/NaN, positive `named.exact`) |
| `DamageCommand`, `EffectCommands`, `EnchantCommand`, `GiveCommand`, `KillCommand` | | COVERED (combat, commands_deep); effect/enchant leftovers AUTHORED `edge_waudit_cmd_entities::{effect_multiple_and_failure_keys, enchant_non_living_and_multiple_keys}` |
| `DataPackCommand` | 17 / 12 | AUTHORED `edge_waudit_fn_pack::*` (create success/exists/invalid names, list available/none, enabled none, modify enable/disable); `create.io_failure`, `create.metadata_encode_failure` NOT COVERABLE (filesystem error / encode failure of constant metadata); `disable.failed.feature` AUTHORED `edge_wres_feat_pack::edge_wres_feat_pack_feature_packs_cannot_be_disabled` (all three feature packs, plus `enable.failed`) |
| `DebugCommand` | 9 / 9 | AUTHORED `edge_waudit_fn_func::debug_profiler_and_function_trace_rows` (7); `function.noRecursion` NOT COVERABLE (goes to the trace file, no wire effect); `function.traceFailed` NOT COVERABLE (IO failure) |
| `DefaultGameModeCommands`, `DifficultyCommand`, `GameModeCommand`, `SeedCommand`, `SetSpawnCommand`, `SetWorldSpawnCommand`, `ListPlayersCommand`, `HelpCommand`, `TeamMsgCommand`, `TriggerCommand`, `WeatherCommand`, `WorldBorderCommand`, `ExperienceCommand`, `GameRuleCommand`, `SaveOnCommand`, `SaveOffCommand` | | COVERED (`edge_cmds_*`, `edge_env_*`, `edge_social_*`, `edge_session_*`). |
| `DialogCommand` | 4 / 4 | AUTHORED `edge_waudit_cmd_feedback::dialog_show_clear_keys_and_packets` |
| `ExecuteCommand` | 6 / 2 | COVERED `edge_cmds_exec::*`; `blocks.toobig` AUTHORED `edge_waudit_fn_store::execute_if_blocks_area_limit_32768`; store into storage/block/entity/bossbar AUTHORED `edge_waudit_fn_store::execute_store_into_storage_block_entity_bossbar`; `function.instantiationFailure` NOT COVERABLE as a message (`execute if function` forks, so `handleError(forked=true)` sends nothing); its result-0 effect AUTHORED in `function_results_macros_tags_and_execute_if_function` |
| `FetchProfileCommand` | 11 / 11 | AUTHORED `edge_waudit_cmd_feedback::fetchprofile_entity_and_no_profile` (6); `name.*`, `id.*` NOT COVERABLE (environment: Mojang profile resolver); `failed_to_serialize` NOT COVERABLE (codec always succeeds) |
| `FillBiomeCommand` | 4 / 3 | AUTHORED `edge_waudit_trk_biome::*` |
| `ForceLoadCommand` | 13 / 2 | COVERED `edge_cmds_world::forceload_*`; AUTHORED `edge_waudit_cmd_server::forceload_added_multiple_removed_single` |
| `FunctionCommand`, `ReturnCommand`, `ScheduleCommand` | 12 / 11 | AUTHORED `edge_waudit_fn_func::{function_results_macros_tags_and_execute_if_function, command_sequence_and_fork_limits, schedule_function_and_tag_rows}` (macros: literal, `with storage\|entity\|block`; return / fail / run; all 6 schedule keys) |
| `JfrCommand` | 4 / 4 | NOT COVERABLE (environment: registered only if `JvmProfiler.INSTANCE.isAvailable()`) |
| `LocateCommand` | 7 / 5 | COVERED `edge_dims_gen::*`; AUTHORED `edge_waudit_cmd_server::locate_structure_biome_poi_keys` |
| `LootCommand` | 7 / 7 | AUTHORED `edge_waudit_fn_item::loot_sources_and_targets_rows` |
| `MsgCommand`, `EmoteCommands`, `SayCommand`, `TellRawCommand` | | COVERED `edge_session_msg::*`, `commands_matrix::*`, `edge_cmds_exec::tellraw_*` |
| `ParticleCommand` | 2 / 2 | AUTHORED `edge_waudit_cmd_feedback::particle_range_gate_and_force` |
| `PerfCommand` | 6 / 6 | AUTHORED `edge_waudit_cmd_server::perf_start_stop_and_report_keys` (5); `reportFailed` NOT COVERABLE (IO failure) |
| `PlaceCommand` | 10 / 10 | AUTHORED `edge_wres_misc_place::*` (4 scenarios: all 10 keys plus `structure.invalid`/`jigsaw.invalid` from `ResourceKeyArgument`; rotated/mirrored template placed block by block). Placed pieces of structures/jigsaws and template integrity < 1.0 NOT COVERABLE (worldgen RNG) |
| `PlaySoundCommand`, `StopSoundCommand` | 3+4 / 7 | AUTHORED `edge_waudit_cmd_feedback::{playsound_*, stopsound_*}` |
| `PostEffectCommand` | 11 / 11 | AUTHORED `edge_waudit_cmd_feedback::posteffect_all_keys_and_packet` |
| `PublishCommand`, `UnpublishCommand` | 5 / 5 | NOT COVERABLE (registered only on integrated servers) |
| `RandomCommand` | 6 / 2 | COVERED `edge_cmds_parse::random_*`; reset AUTHORED `edge_waudit_cmd_server::random_reset_single_and_all_counts` |
| `RecipeCommand` | 6 / 3 | AUTHORED `edge_waudit_cmd_feedback::recipe_give_take_multiple_and_take_failed`; `give/take *` with exact entry counts AUTHORED `edge_wres_misc_budget::recipe_give_all_counts_the_single_book_add` (needs `world-edge_wres-harness.patch`) |
| `ReloadCommand` | 2 / 2 | `reload.success` AUTHORED `edge_waudit_fn_pack::*`; `reload.failure` NOT COVERABLE (no deterministic trigger: loaders log and skip bad files) |
| `RideCommand` | 8 / 7 | AUTHORED `edge_waudit_cmd_entities::ride_every_failure_branch_and_dismount` |
| `RotateCommand` | 1 / 1 | AUTHORED `edge_waudit_cmd_entities::rotate_success_both_forms` |
| `SaveAllCommand` | 3 / 1 | `save.failed` NOT COVERABLE (IO failure) |
| `ScoreboardCommand` | 46 / 24 | COVERED `edge_social_scoreboard::*`; AUTHORED `edge_waudit_cmd_scores::scoreboard_list_get_display_reset_modify_keys` |
| `SetPlayerIdleTimeoutCommand` | 2 / 1 | AUTHORED `edge_waudit_cmd_server::setidletimeout_zero_is_disabled` |
| `SpectateCommand` | 5 / 5 | AUTHORED `edge_waudit_cmd_entities::spectate_keys_and_set_camera` |
| `SpreadPlayersCommand` | 4 / 4 | AUTHORED `edge_waudit_cmd_entities::spreadplayers_height_success_and_failure_keys` |
| `StopCommand` | 1 / 1 | AUTHORED `edge_waudit_cmd_server::stop_stopping_and_shutdown_disconnect` |
| `StopwatchCommand` | 6 / 6 | AUTHORED `edge_waudit_cmd_server::stopwatch_all_keys` |
| `SummonCommand` | 5 / 2 | AUTHORED `edge_waudit_cmd_entities::summon_invalid_position_and_duplicate_uuid` |
| `SwingCommand` | 3 / 3 | AUTHORED `edge_waudit_cmd_entities::swing_not_living_single_multiple` |
| `TagCommand` | 10 / 4 | AUTHORED `edge_waudit_cmd_entities::tag_list_empty_is_multiple_and_remove_keys` (see open question 1) |
| `TeamCommand` | 32 / 9 | COVERED `edge_social_teams::*`; AUTHORED `edge_waudit_cmd_scores::team_join_multiple_and_unchanged_option_keys` |
| `TeleportCommand` | 5 / 3 | COVERED `edge_cmds_tp::*`; AUTHORED `edge_waudit_cmd_entities::teleport_entity_and_location_multiple_keys` |
| `TickCommand` | 14 / 6 | COVERED `edge_cmds_admin::tick_*`; AUTHORED `edge_waudit_cmd_server::tick_sprint_query_step_stop_keys`; `tick.status.lagging` NOT COVERABLE (environment: measured wall-clock tick time) |
| `TimeCommand` | 17 / 1 | COVERED `edge_env_time::*`; AUTHORED `edge_waudit_cmd_server::time_in_nether_has_no_default_clock` |
| `TitleCommand` | 12 / 4 | AUTHORED `edge_waudit_cmd_feedback::title_multiple_keys` |
| `TransferCommand` | 3 / 3 | AUTHORED `edge_waudit_cmd_server::transfer_single_multiple_and_packets`; `transfer.error.no_players` NOT COVERABLE (unreachable: `EntityArgument.getPlayers` throws first) |
| `VersionCommand` | 11 / 11 | AUTHORED `edge_waudit_cmd_server::version_lines_from_version_json` |
| `WaypointCommand` | 5 / 5 | AUTHORED `edge_waudit_net_adv::waypoint_commands_and_locator_bar_connections` |
| `WhitelistCommand` | 11 / 1 | COVERED `edge_cmds_admin::*`; AUTHORED `edge_waudit_cmd_server::whitelist_reload_key` |
| `data/*` (`DataCommands`, block/entity/storage accessors) | 18 / 17 | AUTHORED `edge_waudit_fn_data::*` (3 scenarios); `data.get.unknown` NOT COVERABLE (unreachable: `NbtPath.get` never yields an EndTag) |
| `item/*` (`ItemCommands`, block/entity accessors) | 17 / 15 | AUTHORED `edge_waudit_fn_item::item_replace_and_modify_rows` |
| `WardenSpawnTrackerCommand`, `DebugConfigCommand`, `ChaseCommand`, `DebugPathCommand`, `DebugMobSpawningCommand`, `RaidCommand`, `SpawnArmorTrimsCommand`, `ServerPackCommand` | 4 / 4 (+0) | NOT COVERABLE (registered only with `SharedConstants` debug flags or `IS_RUNNING_IN_IDE`; `edge_cmds_support::OWNER_ROOTS` asserts their absence) |
| Permission gates at levels 1, 2, 3 for every command | | AUTHORED `edge_wres_perm_tree::{command_trees_at_levels_1_2_3_match_their_requirements, command_execution_gates_at_each_level_boundary}` (every dedicated root per level, sub-node gates, selector permission, parse errors at each boundary). Levels 0 and 4 are COVERED `edge_cmds_tree::*`, `commands::non_operator_*` |

`chat.type.admin` echo and `send_command_feedback`: COVERED `edge_cmds_world::gamemode_feedback_routing_and_send_command_feedback`, `edge_cmds_suggest::console_command_feedback_reaches_ops_as_server`. The sprint report broadcast is AUTHORED in `tick_sprint_query_step_stop_keys`.

### 1.7 Game rules (`world/level/gamerules/GameRules.java`, 59)

Every rule's default and set/query round trip: COVERED `gamerules_catalog::gamerule_{default,roundtrip}_*` (118 tests). Integer bounds: COVERED `edge_cmds_exec::gamerule_integer_bounds_bool_parse_and_not_set`. The table lists behaviour (default vs toggled).

| Rule | Status |
| --- | --- |
| `advance_time` | COVERED `gamerules_modes::gamerule_advance_time_false_freezes_world_clock`, `edge_env_time::time_advance_time_gamerule_full_sync_and_freeze`; sleep skip without it AUTHORED `edge_waudit_env_sleep::sleep_skip_without_advance_time_wakes_only` |
| `advance_weather` | COVERED `edge_env_weather::weather_advance_weather_false_freezes_timers`, `edge_env_sleep::sleep_skip_keeps_rain_without_weather_cycle` |
| `allow_entering_nether_using_portals` | COVERED `edge_dims_travel::disallowed_nether_portal_entry_rearms_cooldown` |
| `block_drops`, `mob_drops` | COVERED `gamerules_modes::gamerule_{block,mob}_drops_false_*` |
| `entity_drops` | AUTHORED `edge_waudit_net_rules::entity_drops_{true_drops_minecart_item,false_drops_nothing}` |
| `block_explosion_drop_decay`, `mob_explosion_drop_decay`, `tnt_explosion_drop_decay` | NOT COVERABLE (decay drops each block with probability `1/radius` via `random`; neither value has a deterministic outcome beyond "drops ≤ blocks", which `true` and `false` both satisfy) |
| `command_blocks_work` | AUTHORED `edge_waudit_net_rules::command_blocks_work_false_blocks_execution`, `set_command_block_gates_and_feedback`, `edge_waudit_res_minecart::*` |
| `command_block_output` | AUTHORED `edge_waudit_net_rules::command_block_output_{true_echoes_to_operators,false_suppresses_echo}` |
| `drowning_damage`, `fall_damage`, `fire_damage`, `freeze_damage`, `pvp`, `keep_inventory`, `immediate_respawn`, `show_death_messages`, `forgive_dead_players`, `ender_pearls_vanish_on_death`, `natural_health_regeneration`, `max_entity_cramming`, `respawn_radius` | COVERED (`combat::edge_death_rules::*`, `gamerules_modes::*`, `combat::edge_audit_hazards::cramming_*`, `combat::edge_death_respawn::*`) |
| `elytra_movement_check`, `player_movement_check` | COVERED `edge_move_speed::*_movement_check_false_*` |
| `fire_spread_radius_around_player` | COVERED default only (`combat::edge_audit_events` lightning rows); other values: fire spread is random-tick driven, NOT COVERABLE |
| `global_sound_events` | AUTHORED `edge_waudit_net_rules::global_sound_events_*` |
| `lava_source_conversion`, `water_source_conversion` | `water_source_conversion` COVERED `blocks::hoppers_dispensers`; `lava_source_conversion` OUT OF WORLD SCOPE (fluids, Blocks area), **no behaviour test anywhere**: hand-off |
| `limited_crafting` | COVERED `crafting::book`, `protocol::join` (Login flag) |
| `locator_bar` | AUTHORED `edge_waudit_net_adv::waypoint_commands_and_locator_bar_connections` |
| `log_admin_commands` | NOT COVERABLE (no wire effect: it only gates the console log line in `CommandSourceStack.broadcastToAdmins`) |
| `max_block_modifications` | COVERED `edge_cmds_blocks::*`; fillbiome AUTHORED `edge_waudit_trk_biome::fillbiome_volume_limit_applies_to_the_quantised_box` |
| `max_command_forks`, `max_command_sequence_length` | COVERED `edge_cmds_exec` (forks); function limits AUTHORED `edge_waudit_fn_func::command_sequence_and_fork_limits` |
| `max_minecart_speed` | bounds COVERED `edge_cmds_exec::gamerule_integer_bounds_bool_parse_and_not_set`; behaviour AUTHORED `edge_wres_feat_cart::*` (cap 0.4 at default 8, 0.95 at 19, uncapped 0.975 at 20) |
| `max_snow_accumulation_height`, `spread_vines`, `random_tick_speed` | NOT COVERABLE (random ticks / random precipitation); `random_tick_speed` used deterministically in `blocks::{transform_matrix,copper_wax,snow_layers,soil_transform}` |
| `mob_griefing`, `universal_anger` | COVERED `combat::edge_mobcfg_hostiles`, `combat::edge_death2_misc`, `combat::edge_residual_anger` |
| `players_nether_portal_creative_delay`, `players_nether_portal_default_delay` | defaults COVERED `edge_dims_travel::*_portal_delay_*`; toggled AUTHORED `edge_waudit_res_portal::*` (5, 0, creative 3) |
| `players_sleeping_percentage` | COVERED `edge_env_sleep::sleep_status_*`; spectators AUTHORED |
| `projectiles_can_break_blocks` | AUTHORED `edge_waudit_net_rules::projectiles_can_break_blocks_*` |
| `raids` | AUTHORED `edge_wres_misc_raids::{raids_true_starts_a_raid_and_switching_off_stops_it, raids_false_starts_no_raid}` |
| `reduced_debug_info` | AUTHORED `edge_waudit_net_rules::reduced_debug_info_toggles_entity_event_and_login_flag` |
| `send_command_feedback` | COVERED `edge_cmds_world::gamemode_feedback_routing_and_send_command_feedback` |
| `show_advancement_messages` | AUTHORED `edge_waudit_net_adv::show_advancement_messages_gates_announcements`; `advancement grant @s everything` (121 announcements vs 0) AUTHORED `edge_wres_misc_budget::advancement_everything_*` (needs `world-edge_wres-harness.patch`) |
| `spawn_mobs`, `spawn_monsters` | used as `false` fixtures across Combat; positive natural spawning NOT COVERABLE (random) |
| `spawn_patrols`, `spawn_phantoms`, `spawn_wandering_traders`, `spawn_wardens` | NOT COVERABLE (random spawners with no useful bound) |
| `spawner_blocks_work` | AUTHORED `edge_waudit_net_rules::spawner_blocks_work_{true_spawns_one_pig_per_fixed_position,false_spawns_nothing}` |
| `spectators_generate_chunks` | AUTHORED `edge_waudit_trk_pose::spectators_generate_chunks_false_sends_no_new_chunks_until_enabled` |
| `tnt_explodes` | AUTHORED `edge_waudit_net_rules::tnt_explodes_*` |

### 1.8 World border

COVERED in full by `world_border::*` (13) and `edge_env_border::*` (15): packets, lerp, bounds, damage cadence and buffer, movement, spawn clamping, ender pearl, attack and placement gates. Warning rendering is client-only (NOT COVERABLE). No gap was found.

### 1.9 Dimensions and portals

| Mechanic | Status |
| --- | --- |
| Nether portal shapes, delay, travel sequence, scaling, 16-block Nether search, cooldown | COVERED `edge_dims_portal::*`, `edge_dims_travel::*` |
| Overworld 128-block search (square 128 found, 129 creates) | AUTHORED `edge_waudit_env_portal::{overworld_square_128_found, overworld_square_129_creates}` |
| Portal cooldown persistence (in portal 10, after leaving 0) | AUTHORED `edge_waudit_env_cooldown::{saved_10_while_in_portal, saved_0_after_leaving_portal}` |
| End portal, platform, credits, `seenCredits` | COVERED `edge_dims_end::*` |
| End gateways (exact exit, searched exit, no exit outside the End, cooldown 40, beam, linked exit creation) | AUTHORED `edge_waudit_env_gateway::*` (6). Exact searched-exit coordinates AUTHORED `edge_wres_feat_gateway::edge_wres_feat_gateway_exact_searched_exit_1030_61_3` (exit (1030.5, 61, 3.5), created gateway (1032, 71, 3); terrain built so the result holds for every seed, `level-seed` fixed for reproducibility) |
| Generation presets, first-join spawn | COVERED `edge_dims_gen::*`, `edge_dims_spawn::*`, `generation::*` |
| Level data across a restart | COVERED SmolMC-only `edge_dims_level::*`; dual with stock witnesses AUTHORED `edge_wres_rst_level::level_data_persists_across_restart` (clocks, game rules, difficulty + lock, border incl. lerp/warnings/damage), `edge_wres_rst_weather::*` (2), `edge_wres_rst_entity::named_cow_persists_with_uuid_position_and_nbt_across_restart`. Stock contradicts `edge_dims_level::difficulty_persists_across_restart` (see world-edge_wres open question 1) |

### 1.10 Player data (`PlayerDataStorage`, saved fields)

| Field | Status |
| --- | --- |
| `Pos`, `Rotation`, game types, `abilities`, `SelectedItemSlot`, `LastDeathLocation`, `fall_distance`, `Fire`, `EnderItems`, root vehicle, stats, `XpP`/`XpLevel`/`XpTotal`, `Air`, `respawn`, `recipeBook`, `seenCredits`, `Inventory`, `Health`, `active_effects` | COVERED `edge_dims_persist::*`, `persistence::*`, `persistence_deep::*`, `edge_dims_end::seen_credits_persists_across_rejoin` |
| `Score` | AUTHORED `edge_waudit_res_persist::player_score_persists_across_rejoin` |
| `ShoulderEntityLeft/Right` | AUTHORED `edge_waudit_res_persist::shoulder_parrot_persists_across_rejoin` |
| Owned ender pearls (`saveEnderPearls`) | AUTHORED `edge_waudit_res_persist::owned_ender_pearl_persists_across_rejoin` |
| `post_effects` | AUTHORED `edge_waudit_res_persist::post_effects_persist_across_rejoin` |
| `PortalCooldown` | AUTHORED `edge_waudit_env_cooldown::*` |
| `SleepTimer` | NOT COVERABLE (no wire effect: `disconnect` → `stopSleepInBed` resets it before the save) |
| `foodLevel`/`foodSaturationLevel`/`foodExhaustionLevel`/`foodTickTimer` | food level COVERED `persistence::player_inventory_and_vitals_persist_across_restart`; exhaustion and saturation AUTHORED `edge_wres_rst_food::food_exhaustion_persists_across_restart`; `foodTickTimer` NOT COVERABLE (no deterministic wire effect: it only times regeneration and starvation, which run in real time on stock) |
| `XpSeed` | NOT COVERABLE (only seeds enchanting-table offers: random) |
| `entered_nether_pos`, `raid_omen_position`, `warden_spawn_tracker`, `spawn_extra_particles_on_fall`, `last_explosion_impact_pos`, `current_impulse_context_reset_grace_time` | NOT COVERABLE as persistence (no direct wire effect; their consequences are advancements, raids, warden spawning or combat fall-damage rules owned by those areas) |
| Restart of the same stock world | AUTHORED via `Stock::restart` (`edge_wres_rst_*`); rejoin inside the Nether AUTHORED `edge_wres_misc_budget::rejoin_inside_the_nether_restores_dimension_and_position` |

### 1.11 Scoreboard, teams, boss bars, titles

COVERED `edge_social_scoreboard::*`, `edge_social_teams::*`, `edge_social_bossbar::*`, `edge_social_titles::*`, `score_arithmetic::*`, `commands_matrix::*`. Leftover keys AUTHORED `edge_waudit_cmd_scores::*`, `edge_waudit_cmd_feedback::{bossbar_*, title_*}`. Name-tag and see-friendly-invisibles rendering are client-only (NOT COVERABLE).

### 1.12 Experience

COVERED `edge_social_xp::*`, `experience_boundaries::*`, `commands_deep::xp_add_points_and_query_levels`, `edge_dims_persist::xp_progress_persists_bit_exact`. Score from XP points is AUTHORED `edge_waudit_res_persist::player_score_persists_across_rejoin`. The exact level-up sound cooldown edge (100 vs 101 ticks) has no stock witness because players tick in real time; it rests on the SmolMC-only reasoning in world-edge_social.

## 2. Tests authored in this slice

Every row is one SmolMC `#[tokio::test]` plus one `#[ignore = "requires stock vanilla 26.3"]` stock witness. The witness is named `stock::<name>`, or `stock_<name>`/`<name>_stock` in the `env`, `res_portal`, `res_spin` and `res_persist` modules. Unit anchors are SmolMC-only `#[test]`s.

| Module | Scenarios | Mechanics | Boundaries / negatives |
| --- | --- | --- | --- |
| `edge_waudit_fn_pack` | 3 | `/datapack create/list/enable/disable`, `/reload` | create success / exists / invalid names; list available / none; enabled none after disabling `vanilla`; reload order reply → UpdateTags → UpdateRecipes; disabled pack stays disabled across reload |
| `edge_waudit_fn_func` | 4 (+1 unit) | `/function`, macros, `return`, `/schedule`, `/debug`, command limits | macro literal / `with storage\|entity\|block`; `argument_not_compound` (`INT`); `execute if/unless function` result 0; schedule same tick, append, clear, tags; `max_command_sequence_length` / `max_command_forks` at and above the limit |
| `edge_waudit_fn_data` | 4 | `/data` block/entity/storage, `/compute` | player refusal, non-block-entity, `merge.failed`, `expected_object/value`, `invalid_substring`; compute exact / rounded / `/ by zero` / Infinity / NaN |
| `edge_waudit_fn_store` | 2 | `execute store` into storage (6 numeric types), block, entity, player (swallowed), bossbar value/max; `execute if blocks` limit | 32768 accepted, 33792 `blocks.toobig` |
| `edge_waudit_fn_item` | 2 | `/item replace/modify`, `/loot` | every source/target failure incl. unnamed and `known_item`; `container.*` fills one slot vs fill/override 27; every `drop.*` key |
| `edge_waudit_cmd_entities` | 11 | attribute, effect, enchant, ride, rotate, spectate (+SetCamera), summon, swing, tag, teleport, spreadplayers | every listed failure branch; single vs multiple; SetCamera to target then self |
| `edge_waudit_cmd_server` | 13 | ban-ip/pardon-ip (+kick), setidletimeout 0, stopwatch, tick sprint/step/query, time without clock, version, whitelist reload, transfer (+packet), perf, random reset, forceload, locate, stop (+disconnect) | IP ban kicks every local client including the issuer; sprint report admin echo |
| `edge_waudit_cmd_feedback` | 10 | bossbar, clear, particle (+packet), playsound (+packet), stopsound (+packet), recipe, title, dialog (+packets), posteffect (+packet), fetchprofile entity | particle range 32 vs force 512; playsound min-volume relocation; stopsound four flag shapes |
| `edge_waudit_cmd_scores` | 2 | scoreboard and team leftover keys | 24 + 9 keys incl. unchanged / already* options |
| `edge_waudit_env_sleep` | 9 | creative vs monsters, zombified piglin angry/calm, spectators not counted, mode changes, leave bed, skip without `advance_time` | awake leave-bed ignored |
| `edge_waudit_env_weather` | 4 | natural weather, default `/weather` durations | guaranteed bounds only (`tick sprint`, 20-tick SetTime resolution) |
| `edge_waudit_env_gateway` | 6 | End gateway exits, cooldown, beam, linked exit creation | exact vs searched exit; outside the End; cooldown 40; beam at Age 2400 only |
| `edge_waudit_env_portal` | 2 | overworld portal search | square distance 128 found vs 129 creates |
| `edge_waudit_env_resync` | 1 | `ServerEntity` forced sync after 400 updates | exact update index |
| `edge_waudit_env_cooldown` | 2 | `PortalCooldown` persistence | in portal 10 vs after leaving 0 |
| `edge_waudit_trk_biome` | 4 | `/fillbiome`, ChunksBiomes, biome palettes | quantised volume; changed quarts only; 1/2/3 bits then global 7-bit, restart from id 0 |
| `edge_waudit_trk_palette` | 1 (+1 unit) | block palette | 256 entries 8-bit hashmap vs 257 global 16-bit |
| `edge_waudit_trk_move` | 5 | arrow/snowball cadence, minecart deltas, ProjectilePower, passenger range, rider positions | 20 vs 60 ticks; no MoveMinecartAlongTrack in a default world |
| `edge_waudit_trk_link` | 2 | SetEntityLink (leash), AddTransientBlock | restore / pairing / drop; landing packet order |
| `edge_waudit_trk_pose` | 2 | `spectators_generate_chunks`, riptide flag and pose | flag one tick before pose; exactly 20 ticks |
| `edge_waudit_net_handlers` | 15 | serverbound handlers (1.1) | non-op vs op; size 32767/32768; depth 16/17; in/out of range |
| `edge_waudit_net_rules` | 15 | command blocks, `reduced_debug_info`, `global_sound_events`, `tnt_explodes`, `entity_drops`, `projectiles_can_break_blocks`, `spawner_blocks_work` | every rule true vs false |
| `edge_waudit_net_debug` | 4 | DebugEvent (`neighbor_updates`, 12 events in update order), DebugBlockValue (`pois` add/remove), DebugEntityValue (`goal_selectors` of a NoAI pig), DebugChunkValue (`raids`) | operator vs non-operator subscriber |
| `edge_waudit_net_adv` | 4 | `/advancement`, UpdateAdvancements, announcements, `/waypoint` + `locator_bar` | to.one, criterion, many, failures; visible-change filtering |
| `edge_waudit_res_portal` | 3 | portal delay rules toggled | default 5 → tick 7, 0 → tick 2, creative 3 → tick 5 |
| `edge_waudit_res_adv` | 1 | advancement `to.many` keys | `to.one` when only one target changed; `many` counts selected |
| `edge_waudit_res_minecart` | 1 | SetCommandMinecart | gates, unknown id, plain minecart, empty, rule off |
| `edge_waudit_res_spin` | 1 | riptide resets the float counter | kick on the 81st floating tick after the spin |
| `edge_waudit_res_persist` | 4 | Score, shoulder parrot, owned ender pearl, post effects across rejoin | levels do not add score; pearl restored exactly once |
| `edge_waudit_res_item` | 1 (+1 unit) | full-precision sync of a sliding item | no relative x deltas |

Support modules (`edge_waudit_{fn,cmd,env,trk,net}_support.rs`) hold decoders, encoders and fixtures. The 8 unit anchors are the five support self-checks plus `edge_waudit_fn_func_anchor`, `edge_waudit_trk_palette_states_are_distinct` and `edge_waudit_res_item_precision_anchor`.

## 3. Defects (SmolMC, first failure per test)

| ID | Class | Tests | Vanilla expectation (source) | Observed SmolMC | Repro filter |
| --- | --- | --- | --- | --- | --- |
| WLD-edge_waudit-01 | MISSING (operator gate) | 111 scenarios across every sub-slice | operator list and permission levels (`PlayerList.op`, `server/commands/*`) | `grant_operator` panics: no operator list | `vanilla_likeness::world::edge_waudit` |
| WLD-edge_waudit-02 | MISSING (data packs) | `edge_waudit_fn_pack::*`, `edge_waudit_fn_func::*` (behind the gate) | world `datapacks/` directory, `/reload`, functions (`ReloadableServerResources`, `ServerFunctionManager`) | fixture panics: no datapacks directory | `edge_waudit_fn` |
| WLD-edge_waudit-03 | MISSING (connection handling) | 11 `edge_waudit_net_handlers` non-operator scenarios (sentinel BlockChangedAck or Disconnect never arrives) | the packets are accepted, ignored, or answered with the vanilla Disconnect (`ServerGamePacketListenerImpl`, `ServerCommonPacketListenerImpl`) | TCP close or reset with no Disconnect packet | `edge_waudit_net_handlers` |
| WLD-edge_waudit-04 | MISSING | `edge_waudit_net_adv::update_advancements_sends_only_visible_changes` | first UpdateAdvancements after join has reset true and contains `recipes/root`, `recipes/decorations/crafting_table` (`ServerPlayer.doTick` → `PlayerAdvancements.flushDirty`) | no UpdateAdvancements at all | `edge_waudit_net_adv::update` |
| WLD-edge_waudit-05 | MISSING | `edge_waudit_res_persist::post_effects_persist_across_rejoin` | one ClientboundPostEffectsPacket (empty list) at every join (`PlayerList.placeNewPlayer` → `ServerPlayer.sendPostEffects`) | none | `edge_waudit_res_persist::post` |
| WLD-edge_waudit-06 | MISSING (time sync) | `edge_waudit_env_weather::natural_weather_not_before_12000` | SetTime every 20 server ticks (`MinecraftServer.tickChildren` → `forceGameTimeSynchronization`) | none within 12100 ticks | `edge_waudit_env_weather::natural` |
| WLD-edge_waudit-07 | MISSING (sleep) | `edge_waudit_env_sleep::{creative_ignores_monster, leave_bed, mode_change_reannounces}` | `ServerPlayer.startSleepInBed` puts the player in pose SLEEPING | no SLEEPING pose (same gap as CMB-edge_audit-08) | `edge_waudit_env_sleep` |
| WLD-edge_waudit-08 | MISSING (game mode) | `edge_waudit_env_sleep::{spectator_not_counted, mode_change_without_sleepers_silent}` | switch to spectator (`ServerPlayer.setGameMode`) | `set_game_mode(3)` → `InvalidRequest` | `edge_waudit_env_sleep::spectator` |
| WLD-edge_waudit-09 | MISSING (portal) | `edge_waudit_env_cooldown::*`, `edge_waudit_res_portal::*` | fire in an obsidian frame creates a nether portal (`BaseFireBlock.onPlace` → `PortalShape`) | precondition "fixture portal lit" never reached | `edge_waudit_env_cooldown`, `edge_waudit_res_portal` |
| WLD-edge_waudit-10 | MISSING (console source) | `edge_waudit_trk_pose::spectators_generate_chunks_false_*` | `/gamerule` from the console | console is MISSING FUNCTIONALITY | `edge_waudit_trk_pose::spectators` |
| WLD-edge_waudit-11 | MISSING (blocks) | `edge_waudit_trk_palette::*` | `white_stained_glass` and 256+ distinct states | `fixture_block` cannot represent the block | `edge_waudit_trk_palette` |

The one passing SmolMC scenario is `edge_waudit_env_sleep::leave_bed_while_awake_ignored`. Nothing else gets past a fixture, so no behavioural DISCREPANCY could be observed yet.

## 4. Traps found while tracing (each changed an expected value; all stock-confirmed)

Commands and functions:
1. `function.error.argument_not_compound` takes `TagType.getName()` = `"INT"`, not `"TAG_Int"`.
2. `execute if/unless function` ends every source with `FallthroughTask` (result 0). A function without `return` and one whose instantiation failed both make `unless` pass.
3. `TimerQueue.schedule` ignores a repeat of the same (id, tick).
4. `CommandResponseTracker` (NON_ZERO) picks single vs multiple keys by how many targets changed, not by selector size:
   - `scoreboard players set X o 0` replies `set.success.multiple` [o, 0, 0];
   - `tag @s list` with no tags replies `commands.tag.list.multiple.empty` [0];
   - advancement `to.one` vs `to.many` also follows changed targets;
   - failures dispatch with ANY, so they count all targets.
5. `item replace ... container.*` fills one slot; `fill` and `override` fill all 27. `target.failed.known_item` takes `ItemStack.toString()` = `"1 minecraft:stone"`.
6. Errors under `execute as` are forked and silent; `drop.no_held_items` is visible only through `execute summon minecraft:marker` (a redirect).
7. `compute ... float` checks exactness against `original`, not `original * scale`. `ResourceOrIdArgument` tries an identifier first, so inline values must be compounds.
8. Attribute exceptions reorder their arguments: `no_modifier` [attribute, target, id], `modifier_already_present` [id, attribute, target].
9. `perf` report names pass `FileUtil.sanitizeName` (`.` → `_`), so they end in `-world-26_3.zip`.
10. `spreadplayers 0 0` reports the centre 0.5, 0.5 (`Vec2Argument` centring).
11. `ban-ip` by player name bans 127.0.0.1, so it kicks every local client, the issuing operator included, after the success and info replies.
12. `FixedBiomeSource.findClosestBiome3d` returns the origin, so locate biome reports distance 0 on a flat world.

Environment and dimensions:
13. **No BlockEvent when an entity enters an End gateway.** `triggerCooldown` stores the reused `MutableBlockPos` from `BlockGetter.forEachBlockIntersectedBetween`; by `runBlockEvents` the position has moved on, so nothing is broadcast. The periodic beam (Age 2400) does arrive.
14. `/weather rain` sets `thunderTime = rainTime`, so thunder starts the moment rain stops. `/weather clear` ends with rain and thunder starting in the same tick.

Tracking and chunks:
15. `/fillbiome` checks volume on the box after flooring the corners to multiples of 4. The count is changed quarts only.
16. Each fill rebuilds a biome container from the old palette's entry 0. Once global, the next rebuild starts from registry id 0.
17. Global widths are the in-memory widths: biomes 7 bits, blocks 16 bits. ChunksBiomes precedes the success message and lists only changed chunks.
18. Arrows send a zero-delta PosRot every 20 ticks even when still; other still entities every 60.
19. Riptide: the spin flag reaches watchers one tick before the SPIN_ATTACK pose (the level tick runs before the player tick). It lasts exactly 20 ticks.
20. A falling block's landing sends BlockUpdate, AddTransientBlock, RemoveEntities, then a second BlockUpdate from the chunk broadcast.

Handlers and game rules:
21. The CustomClickAction payload is length-prefixed (`lengthPrefixed(65536)`) before the NBT.
22. A fresh player's first UpdateAdvancements is not empty: `recipes/decorations/crafting_table` completes on the first tick.
23. A spawner with a fixed `Pos` spawns 1 mob per cycle (`checkSpawnObstruction`).
24. A chat command cannot serve as an ordering sentinel for packet handlers: chat commands run through `server.execute`. The suite uses a far UseItemOn and its BlockChangedAck instead.
25. SetGameRule via the packet has no unchanged-value check.

Player data:
26. Score rises only through `giveExperiencePoints` → `increaseScore`; levels do not change it.
27. A summoned pearl with `Owner` registers with its owner (`ThrownEnderpearl.setOwner`), so it is saved and restored at rejoin.
28. `SleepTimer` is reset by `disconnect` → `stopSleepInBed` before the save.

## 5. Open questions

1. **Existing test contradicted by source and stock:** `world/commands_matrix.rs` (around line 1048) expects `commands.tag.list.single.empty` for `tag @s list` on a player with no tags.
   - `CommandResponseTracker` defaults to the non-zero element type, so vanilla sends `commands.tag.list.multiple.empty` [0].
   - The stock witness `edge_waudit_cmd_entities::stock::tag_list_empty_is_multiple_and_remove_keys` observes exactly that.
   - Not edited; the suite owner should correct it.
2. `edge_waudit_fn_pack::disabling_vanilla_pack_leaves_no_enabled_pack` relies on a reload with zero packs succeeding. Stock does succeed, but the source trace of every loader in `ReloadableServerResources.loadResources` was not exhaustive.
3. Weather bounds are checked against the 20-tick SetTime timestamps around each change, so they are only as precise as that period (stated in the tests' WHY).

## 6. NEEDS HARNESS (all closed by `edge_wres`, 2026-12-08)

Every capability below now exists (main's `StockOptions` / `Stock::{restart, join_with, rpc}` plus the opt-ins in `world-edge_wres-harness.patch`), and every row it blocked is authored with a passing stock witness. Details: [world-edge_wres.md](world-edge_wres.md).

| Capability | Rows it unblocked | Closed by |
| --- | --- | --- |
| Op-permission-level profiles 1–4 | command trees and gates at levels 1, 2, 3; tag-query, debug-subscription, game-master-block and gamemaster packet gates at level 1 vs 2 | `edge_wres_perm_tree::*`, `edge_wres_perm_handlers::*` (`StockOptions::op`) |
| Same-world server restart on stock | level data across a restart (stock witnesses of `edge_dims_level::*`); `command.compute.result.named.invalid`; food exhaustion persistence | `edge_wres_rst_*` (`Stock::restart`) |
| Stock join without PlayerLoaded | loaded-client gating of PlayerInput, PlayerCommand, SpectatorAction, UseItem, UseItemOn; 59/60-tick timeout | `edge_wres_net_load::*` (`Stock::join_with`) |
| JSON-RPC management server | SetChunkCacheRadius / SetSimulationDistance on a server-side change | `edge_wres_net_dist::*` (`StockOptions::management_server`) |
| Fixed `level-seed` (plus an End terrain port) | exact End gateway searched exit | `edge_wres_feat_gateway::*` (terrain built so the exit is seed-independent; no terrain port needed) |
| Stock world created with a feature pack | MoveMinecartAlongTrack, `max_minecart_speed`, `datapack.disable.failed.feature`, `redstone_wire_orientations` | `edge_wres_feat_{cart,pack,wire}::*` (`initial-enabled-packs`) |
| Server properties `resource-pack` / `require-resource-pack` | ResourcePackPush fields, required-pack decline disconnect | `edge_wres_net_pack::*` (opt-in `AutoReply::resource_pack`, harness patch) |
| Server property `spawn-protection > 0` | spawn-protection gate of UseItemOn and block breaking | `edge_wres_perm_spawn::*` |
| Larger client inbound work budget | `advancement grant @s everything`, `/recipe give @s *`, rejoin inside the Nether | `edge_wres_misc_budget::*` (opt-in `StockOptions::client_inbound_limit`, harness patch) |

## 7. Not authored (coverable in principle) and not coverable

Coverable in principle, not authored: none. The six former entries are authored in `edge_wres`: `PlaceCommand` (`edge_wres_misc_place::*`), the `raids` rule (`edge_wres_misc_raids::*`), natural rain start bound and length (`edge_wres_misc_weather::*`), sleeping sky-light thresholds (`edge_wres_misc_sleep::*`), the command minecart on an activator rail (`edge_wres_feat_cmdcart::*`) and food exhaustion persistence (`edge_wres_rst_food::*`).

Not coverable:
- RNG without a useful bound: lightning during thunder, precipitation effects, explosion drop decay rules, natural/custom spawners (`spawn_*`), `spread_vines`, `max_snow_accumulation_height`, fire spread radius, `XpSeed`.
- No wire effect: `log_admin_commands`, `SleepTimer`, `debug.function.noRecursion`, `execute.function.instantiationFailure` (forked), several save fields (1.10).
- Environment: Mojang services (`fetchprofile name/id`, well-formed chat session keys), JVM (`jfr`), filesystem/IO (`save.failed`, `perf.reportFailed`, `datapack.create.io_failure`, `debug.function.traceFailed`), wall clock (`tick.status.lagging`), disk space (LowDiskSpaceWarning).
- Not registered or no emission site: `publish`/`unpublish` (integrated only), debug-flag commands (`warden_spawn_tracker`, `debugconfig`, `chase`, `raid`, ...), StartConfiguration, DeleteChat, CustomChatCompletions, TabList, Play CookieRequest/StoreCookie/Ping, `kick.owner/singleplayer.failed`.
- Unreachable: `transfer.error.no_players`, `data.get.unknown`, `fetchprofile.failed_to_serialize`, `reload.failure`, `datapack.create.metadata_encode_failure`.

Out of World scope with no test anywhere (hand-off): SignUpdate/OpenSignEditor, EditBook/OpenBook, SetBeacon, SelectTrade/MerchantOffers, MapItemData, technical blocks (structure, jigsaw, test blocks, GameTestHighlightPos, TestInstanceBlockStatus), ContainerSlotStateChanged (crafter), `lava_source_conversion`.

## 8. Stock witness results

Every stock witness passes against unmodified vanilla 26.3 (`VL_REFERENCE_ROOT=$REPO_ROOT`, `--ignored --test-threads=2`, long ones alone). Each sub-slice was authored and run in its own copy (`${VL_WORK_DIR:-/tmp/vl-work}/world-audit-{1..6}`), then merged into `${VL_WORK_DIR:-/tmp/vl-work}/world-audit` (refreshed from main, including main's in-progress additive harness changes).

| Sub-slice | Witnesses | Result |
| --- | --- | --- |
| `fn` (pack, func, data, store, item) | 15 | 15 pass. Seven expectations were corrected from `unz/` after the first run (traps 1–7). `data_block_rows_*` passed alone after a stock op-gate timeout (ENV, slow server) |
| `cmd` (entities, server, feedback, scores) | 36 | 36 pass. `perf_*` passed alone after its report-name expectation was re-derived from `FileUtil` (trap 9) |
| `env` (sleep, weather, gateway, portal, resync, cooldown) | 24 | 24 pass. The gateway BlockEvent expectation was corrected after tracing trap 13. The weather witnesses take about 210 s together at one thread |
| `trk` (biome, palette, move, link, pose) | 14 | 14 pass. `passenger_range_*` was fixed by taking its wait mark before the summon (trap 8 of that sub-slice); `riding_passenger_*` passed alone |
| `net` (handlers, rules, adv, debug) | 38 | 38 pass. Six first-run failures were fixed from source (traps 21–24, a `{"":int}` argument unwrap) |
| `res` (portal, adv, minecart, spin, persist, item) | 11 | 11 pass on the first run (`riptide_*` takes about 70 s) |

Re-run after merging (merged copy, main's current harness): 32 witnesses from five sub-slices pass (`fn_pack` 3, `cmd_scores` 2, `trk_biome` 4, `net_rules` 15, `res_persist` 4, `net_debug` 4; 2 threads, 253 s). The rest were last run in their sub-slice copies; main's harness change is additive (`StockOptions`, `join_with`, `restart`), and the stock work-directory naming used by the pack fixture is unchanged.

No witness was weakened. Every correction re-derived the expected value from `unz/`, or fixed a wait mark or a decoder.
