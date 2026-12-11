# World: Play-session lifecycle, validation and chat (`edge_session`)

Module: `crates/sessions/src/vanilla_likeness/world/edge_session_*.rs`
Run: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_session -- --test-threads=4`
Stock witnesses: `VL_REFERENCE_ROOT=$REPO_ROOT CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_session -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

Snapshot: isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/world-session`, 2026-12-08.

## STATUS (final, 2026-12-08)

Complete. The `world::edge_session` shard compiles in the isolated copy
with no warnings. SmolMC side: 45 tests (38 dual scenarios, 6 SmolMC-only
tick-exact tests, 1 self-check): 3 pass
(`edge_session_support::edge_session_support_self_check`,
`edge_session_misc::respawn_request_while_alive_is_ignored`,
`edge_session_misc::move_at_load_timeout_is_applied`), 42 fail (see
Defects). Stock: 38 witnesses, all 38 pass in the final full run. No
existing test or shared harness file was changed.

Files:

| File | Content |
| --- | --- |
| `edge_session_support.rs` | `dual!` (SmolMC test + ignored stock witness), backend-neutral waits (`wait_for`, `pass`, `settle`), operator grant on both backends, decoders written from the 26.3 codecs (PlayerChat, DisguisedChat, PlayerInfoUpdate/Remove, CommandSuggestions), serverbound encoders (full ServerboundChat, ChatAck, CommandSuggestion, ClientInformation, PickItemFromBlock/Entity, SelectBundleItem, ChatSessionUpdate), display-name decoration checker, self-check |
| `edge_session_keepalive.rs` | keep-alive wrong id / duplicate reply / reply on the last legal tick; UPDATE_LATENCY broadcast shape; latency smoothing and 601-tick period |
| `edge_session_chat.rs` | chat length (UTF-16 count, byte cap), illegal-character boundaries for chat and commands, empty chat, unsigned PlayerChat wire format, timestamp ordering, last-seen / ChatAck validation, chat visibility, chat/command spam thresholds, operator exemption, spam decay, chat before PlayerLoaded, malformed chat-session keys |
| `edge_session_msg.rs` | `/msg` to self, `/msg` `/tell` `/w` chat-type bindings, `/msg` and `/me` error paths, `/me` 256/257 cap and selector handling (non-op literal, op resolved), `/teammsg` `/tm` |
| `edge_session_playerlist.rs` | join and leave announcements (style, decorated name, ordering), PlayerInfo initialising rosters and entry defaults, ServerData MOTD/icon and Login max players, `/list` and `/list uuids` exact text, UPDATE_HAT |
| `edge_session_suggest.rs` | suggestion id echo, leading slash, player-name suggestions, 256-char skip for survival players, newest-request coalescing, 1000 cap and the creative-only long codec |
| `edge_session_misc.rs` | ClientCommand respawn-while-alive, game rule values permission, unknown action; bundle selection bounds; pick item from block (hotbar, inventory, absent, exact range) and from entity; view-distance lower clamp; client-loaded timeout boundary; idle kick |

## How expectations were derived

All values come from `unz/net/minecraft` (cited per test). The stock
profile `smolmc-flat` runs `enforce-secure-profile=false`,
`online-mode=false` and default `server.properties`; the SmolMC
expectations assume the same configuration (the user's slice scopes chat
to `enforce-secure-profile=false`).

Stock vanilla ticks connections (`tickConnection`), `PlayerList.tick`,
players and the keep-alive/idle clocks in real time even under
`tick freeze`, and measures them with `Util.getMillis()`. Values that
depend on that clock (keep-alive deadline, latency values and the 601-tick
broadcast period, spam decay, the 60-tick load timeout, the idle-kick tick)
are tick-exact only in the SmolMC-only tests; their dual scenarios assert
the clock-independent structure on both backends.

### Traps found while tracing (each changes an expected value)

- **Decoder failures have an exact, predictable reason.**
  `IdDispatchCodec.decode` wraps a body failure in
  `DecoderException("Failed to decode packet 'serverbound/minecraft:<id>'")`
  (`PacketType.toString`), netty rethrows it unchanged, and
  `Connection.exceptionCaught` sends
  `disconnect.genericReason["Internal Exception: " + cause]`. The tests
  assert that whole string, not just "some close".
- **The chat length limit counts UTF-16 chars, after a byte cap.**
  `Utf8String.read` first rejects more than `utf8MaxBytes(256)` = 768 bytes,
  then more than 256 `String.length()` chars. 128 emoji (256 chars, 512
  bytes) pass; 129 (258 chars, 516 bytes) fail on the char count; 256 x
  U+20AC (exactly 768 bytes) pass.
- **`isAllowedChatCharacter` allows everything >= U+0020 except U+007F and
  U+00A7.** Tab and newline are illegal in chat; U+0080..U+00A6 and
  U+00A8 are legal. Empty and whitespace-only chat is legal and broadcast.
- **Unsigned chat is a `ClientboundPlayerChatPacket`, not system chat.**
  With `enforce-secure-profile=false` the unsigned decoder ignores the
  client's signature, timestamp and salt: salt 0, server `Instant.now()`,
  link index 0, empty last seen, no unsigned content. `globalIndex` is a
  per-receiver counter. Unsigned *commands* (`/me`, `/msg`) are instead
  `PlayerChatMessage.system` -> `ClientboundDisguisedChatPacket`.
- **Last-seen validation still runs for unsigned chat.** With no tracked
  signatures the only legal update is offset 0, no acknowledged bits, and
  checksum 0 or 1 (`LastSeenMessages.EMPTY.computeChecksum()` is
  `(byte) 1`, because a 0 result is mapped to 1). A bit beyond index 19
  fails through `BitSet.length() > 20`.
- **The 10th chat in one tick is still broadcast before the spam kick**
  (`broadcastChatMessage` calls `detectChatRateSpam` after broadcasting),
  and failed/unknown commands count against the command throttler.
  Chat and command throttlers are independent.
- **Suggestion requests longer than 256 chars are skipped, not kicked,
  for anyone who cannot use command blocks** — including survival
  operators: `canUseGameMasterBlocks` needs `instabuild` as well as
  GAMEMASTERS (`CHAT_ONLY_STREAM_CODEC` -> `SkipPacketDecoderException`).
- **Only the newest pending suggestion request is answered**
  (`ServerCommandSuggestionsProvider.request`); replaced requests never get
  a response, and at most one request is processed per tick.
- **The first player's initialising roster is an empty packet**:
  `placeNewPlayer` sends `createPlayerInitializing(this.players)` before
  adding the joiner, then broadcasts the joiner's own entry to everyone.
- **ServerData precedes the PlayerInfo rosters**; the join announcement
  precedes the joiner's PlayerInfoUpdate on other clients; on leave the
  entity removal precedes PlayerInfoRemove.
- **`/msg` to yourself delivers two copies** (outgoing with you as target,
  then incoming).
- **Pick item in survival always resends the held slot**
  (`ClientboundSetHeldSlotPacket`) when the target is in range, even if
  nothing matched; the block range is strict (`<`), so exactly 5.5 blocks
  from the eye is out of range.
- **`/me` caps the message at 256 chars of the remaining input**
  (`argument.message.too_long[257,256]`); a non-operator's `@a` in a
  message is literal text.
- **Idle kicks apply to operators too**; keep-alive replies are not
  activity.
- **Renamed join message is unreachable offline**: offline UUIDs derive
  from the name and the old-name check is `equalsIgnoreCase` (see Not yet
  covered).

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`) | Tests (`world::edge_session_*`) | Boundaries / paths covered |
| --- | --- | --- | --- |
| Keep-alive reply validation | `server/network/ServerCommonPacketListenerImpl.java` `handleKeepAlive`, `keepConnectionAlive` | `keepalive::keep_alive_wrong_id_while_pending_disconnects_immediately`, `keepalive::keep_alive_duplicate_reply_after_acceptance_disconnects`, `keepalive::keep_alive_reply_on_last_tick_before_deadline_keeps_connection` (SmolMC only) | wrong id while pending (immediate `disconnect.timeout`), replayed id after acceptance, reply at challenge+299 survives and the next challenge is at +300 (pairs with `world::session::unanswered_keep_alive_times_out_after_second_period` at +300) |
| Tab-list latency | `handleKeepAlive` smoothing, `server/players/PlayerList.java` `tick`, `ClientboundPlayerInfoUpdatePacket.Entry` | `keepalive::latency_broadcast_is_update_latency_only_for_every_player_in_join_order`, `keepalive::latency_is_smoothed_quarter_weight_and_broadcast_every_601_ticks` (SmolMC only) | initial latency 0; action set exactly {UPDATE_LATENCY}; every player, join order, both receivers; `(l*3+ms)/4` sequence 87, 65, 48...; 601-tick period |
| Chat length | `ServerboundChatPacket`, `network/Utf8String.java` `read` | `chat::chat_length_256_utf16_chars_accepted_257_rejected` | 256 / 257 ASCII; 128 / 129 surrogate pairs (UTF-16 count); 256 x 3-byte = 768-byte cap; exact `disconnect.genericReason` text |
| Illegal characters | `ServerGamePacketListenerImpl.tryHandleChat`, `util/StringUtil.java` `isAllowedChatCharacter` | `chat::chat_illegal_character_boundaries_disconnect_and_neighbours_broadcast`, `chat::command_control_and_delete_characters_disconnect_before_dispatch`, `chat::empty_and_whitespace_chat_is_broadcast` | U+0000, U+0009, U+000A, U+001F, U+007F rejected; U+0020, U+007E, U+0080, U+00A6, U+00A8 accepted; commands with U+0000/U+001F/U+007F rejected before dispatch; empty and blank chat broadcast (U+00A7 already in `world::commands`/`world::session`) |
| Unsigned chat delivery | `SignedMessageChain.Decoder.unsigned`, `PlayerChatMessage.unsigned`, `SignedMessageBody.unsigned`, `PlayerList.broadcastChatMessage`, `OutgoingChatMessage`, `sendPlayerChatMessage`, `ClientboundPlayerChatPacket` | `chat::unsigned_chat_is_player_chat_with_server_body_and_per_receiver_index`, `chat::unsigned_chat_with_decreasing_timestamps_is_accepted_in_order`, `chat::chat_is_not_gated_by_client_loaded` (SmolMC only) | client signature/timestamp/salt dropped; per-receiver globalIndex 0,1; link index 0; chat type `minecraft:chat`; decorated sender name; no ordering check; chat allowed before PlayerLoaded |
| Last-seen validation | `network/chat/LastSeenMessagesValidator.java`, `LastSeenMessages.Update.verifyChecksum`, `handleChatAck` | `chat::last_seen_update_and_chat_ack_validation_for_unsigned_chat` | checksum 1 accepted / 2 rejected; offset 0 accepted / 1 rejected; ack bit 0 and bit 23 rejected; ChatAck 0 accepted, 1 and -1 rejected |
| Chat visibility | `tryHandleChat`, `ServerPlayer.acceptsChatMessages/acceptsSystemMessages`, `ClientInformation` | `chat::chat_visibility_hidden_and_system_filter_chat_and_system_messages` | HIDDEN sender (`chat.disabled.options`, red), HIDDEN sender's `/me`, SYSTEM receiver of player chat and of the join message, HIDDEN receiver of system chat |
| Spam throttles | `util/TickThrottler.java`, `detectRateSpam`, `broadcastChatMessage`, `handleChatCommand` | `chat::chat_and_command_spam_kick_on_tenth_in_one_tick`, `chat::operator_chat_burst_is_not_kicked_for_spam`, `chat::chat_spam_counter_decays_one_per_tick` (SmolMC only) | 9 / 10 chats; 9 / 10 unknown commands; 9+9 mixed (independent); 10th still broadcast; operator 12 not kicked; decay 199 kept / 219 kicked |
| Chat session update decoding | `handleChatSessionUpdate`, `ByteBufCodecs.PUBLIC_KEY`, `byteArray(512)` | `chat::chat_session_update_with_malformed_public_key_disconnects` | malformed 16-byte key; 513-byte key |
| `/msg` `/tell` `/w` | `server/commands/MsgCommand.java`, `MessageArgument.resolveChatMessage`, `ChatType` | `msg::msg_to_self_sends_outgoing_then_incoming_to_sender`, `msg::msg_tell_w_bind_outgoing_with_target_and_incoming_without`, `msg::msg_unknown_player_selector_and_incomplete_commands_fail` | self target (two copies, order), every alias, outgoing/incoming registry ids, target name only on outgoing, decorated names, DisguisedChat not PlayerChat, unknown player, non-op selector, missing message |
| `/me` | `EmoteCommands`, `MessageArgument.Message.parseText/toComponent` | `msg::me_action_256_accepted_257_too_long_and_selectors_literal_for_non_op`, `msg::me_operator_selector_resolves_to_player_names`, (`/me` alone in `msg_unknown_...`) | 256 / 257 (`argument.message.too_long[257,256]`); non-op literal `@a`; op resolved names |
| `/teammsg` `/tm` | `TeamMsgCommand`, `PlayerTeam.getFormattedDisplayName` | `msg::teammsg_requires_team_and_reaches_only_members` | no team (both aliases); outgoing/incoming types; team target name, hover, click; outsider excluded; team-formatted sender name |
| Join / leave announcements | `PlayerList.placeNewPlayer`, `ServerGamePacketListenerImpl.removePlayerFromWorld`, `PlayerList.remove`, `Player.getDisplayName` | `playerlist::join_announcement_is_yellow_translatable_with_decorated_name_before_tab_add`, `playerlist::leave_announcement_then_entity_removal_then_tab_removal` | yellow, decorated name (click/hover/insertion), announcement before PlayerInfoUpdate; left < RemoveEntities < PlayerInfoRemove |
| PlayerInfo initialisation | `PlayerList.placeNewPlayer`, `ClientboundPlayerInfoUpdatePacket.createPlayerInitializing/Entry` | `playerlist::player_info_initializing_rosters_exclude_joiner_and_default_fields` | first player's empty roster; joiner excluded from its roster; self entry; every entry field default; PlayerPosition < ServerData < PlayerInfoUpdate |
| Server data, max players | `ServerPlayer.sendServerStatus`, `MinecraftServer.buildServerStatus`, `DedicatedServerProperties` | `playerlist::server_data_default_motd_without_icon_and_max_players_twenty` | default MOTD, no icon, exactly one ServerData; Login max players 20 |
| `/list` | `ListPlayersCommand`, `ComponentUtils.formatList` | `playerlist::list_and_list_uuids_exact_format` | 1 and 2 players, join order, gray separator, `uuids` variant |
| Hat updates | `handleClientInformation`, `PlayerModelPart.HAT` | `playerlist::hat_visibility_change_broadcasts_update_hat_only_on_change` | hat off (UPDATE_HAT only), unrelated part change (none), hat on |
| Command suggestions | `GameProtocols` codec choice, `handleCustomCommandSuggestions`, `ServerCommandSuggestionsProvider`, `EntityArgument.listSuggestions` | `suggest::suggestions_echo_id_skip_slash_and_offer_matching_names`, `suggest::suggestion_request_over_256_chars_is_skipped_for_survival_player`, `suggest::suggestion_burst_answers_only_newest_request`, `suggest::operator_suggestions_capped_at_1000_and_long_codec_needs_creative` | id echo; with/without `/` ranges; names only for non-op; 256 answered / 257 skipped / next answered; burst coalescing; 1000 cap; `@a` for op; survival op skipped vs creative op answered |
| ClientCommand | `handleClientCommand`, `sendGameRuleValues`, `ServerboundClientCommandPacket` | `misc::respawn_request_while_alive_is_ignored`, `misc::gamerule_values_request_requires_gamemaster`, `misc::client_command_unknown_action_disconnects_with_decode_failure` | PERFORM_RESPAWN alive; REQUEST_GAMERULE_VALUES non-op / op; ordinal 3 |
| Bundle selection | `ServerboundSelectBundleItemPacket`, `AbstractContainerMenu.setSelectedBundleItemIndex` | `misc::bundle_selection_index_below_minus_one_disconnects_out_of_range_slot_ignored` | index -1 ok, -2 decode failure; slot 9999 ignored |
| Pick item | `handlePickItemFromBlock/Entity`, `tryPickItem`, `Inventory.pickSlot/getSuitableHotbarSlot`, `Player.isWithinBlock/EntityInteractionRange`, `Mob.getPickResult` | `misc::pick_item_from_block_hotbar_inventory_absent_and_range_boundary`, `misc::pick_item_from_entity_selects_spawn_egg_within_range_only` | hotbar match, main-inventory swap into first empty hotbar slot, no match, distance exactly 5.5 (out) vs 5.25 (in); entity in range, out of range, unknown id |
| View-distance clamp | `ChunkMap.getPlayerViewDistance`, `ChunkTrackingView` | `misc::client_view_distance_below_two_is_clamped_to_two` | requested -1, 0, 1 -> exactly radius 2 (7x7); 3 -> 9x9 |
| Client-loaded timeout | `ServerGamePacketListenerImpl` constructor, `tickClientLoadTimeout`, `handleMovePlayer` | `misc::move_one_tick_before_load_timeout_is_ignored`, `misc::move_at_load_timeout_is_applied` (SmolMC only) | move at Login+59 ignored, +60 applied (existing tests cover "gated" and "after 61 ticks") |
| Idle kick | `ServerGamePacketListenerImpl.tick`, `SetPlayerIdleTimeoutCommand` | `misc::idle_timeout_kicks_idle_operator_and_spares_active_player` | `multiplayer.disconnect.idling`, operator not exempt, keep-alive not activity, active player spared, SmolMC tick = command + 1201 |

## Defects

Repro: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_session_<module>::<test> -- --nocapture` in an isolated copy. First failure only; later assertions of the same test are masked.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed (SmolMC) |
| --- | --- | --- | --- | --- |
| WLD-edge_session-01 | DISCREPANCY | `chat::unsigned_chat_is_player_chat_with_server_body_and_per_receiver_index`, `chat::unsigned_chat_with_decreasing_timestamps_is_accepted_in_order`, `chat::chat_length_256_utf16_chars_accepted_257_rejected`, `chat::chat_illegal_character_boundaries_disconnect_and_neighbours_broadcast`, `chat::empty_and_whitespace_chat_is_broadcast`, `chat::last_seen_update_and_chat_ack_validation_for_unsigned_chat`, `chat::chat_is_not_gated_by_client_loaded` (7) | unsigned player chat is `ClientboundPlayerChatPacket` bound to `minecraft:chat` (`PlayerList.broadcastChatMessage`, `OutgoingChatMessage.Player`) | chat is relayed as SystemChat literal `[System relay] <name> text`; no PlayerChat ever arrives (all later assertions masked, including the 257/astral/illegal-character/last-seen rejections) |
| WLD-edge_session-02 | DISCREPANCY | `chat::command_control_and_delete_characters_disconnect_before_dispatch`, `chat::chat_session_update_with_malformed_public_key_disconnects`, `misc::client_command_unknown_action_disconnects_with_decode_failure` (3) | `illegal_characters` Disconnect for `/me a<U+0000>`; decoder-failure Disconnect (`disconnect.genericReason[...]`) for malformed chat-session keys and ClientCommand ordinal 3 | connection stays open, no Disconnect within 10 ticks |
| WLD-edge_session-03 | DISCREPANCY | `misc::bundle_selection_index_below_minus_one_disconnects_out_of_range_slot_ignored` | (slot 36, -1) and (slot 9999, 0) accepted silently | connection closed (`UnexpectedEof`, no Disconnect) on the valid selections |
| WLD-edge_session-04 | MISSING / DISCREPANCY | `keepalive::keep_alive_wrong_id_while_pending_disconnects_immediately`, `keepalive::keep_alive_duplicate_reply_after_acceptance_disconnects`, `keepalive::keep_alive_reply_on_last_tick_before_deadline_keeps_connection` (3) | mismatched or replayed reply -> immediate `disconnect.timeout`; next challenge 300 ticks after the previous send (`keepConnectionAlive`) | no Disconnect for wrong/duplicate ids; first challenge at tick 240 (WLD-01) and no second challenge at 540 after a reply at 539 |
| WLD-edge_session-05 | MISSING | `keepalive::latency_broadcast_is_update_latency_only_for_every_player_in_join_order`, `keepalive::latency_is_smoothed_quarter_weight_and_broadcast_every_601_ticks` (2) | initializing entries carry UPDATE_LATENCY (0); periodic UPDATE_LATENCY every 601 ticks with smoothed latency | own entry has no latency field (action set lacks UPDATE_LATENCY); no UPDATE_LATENCY broadcast by tick 1400 |
| WLD-edge_session-06 | DISCREPANCY | `chat::chat_and_command_spam_kick_on_tenth_in_one_tick`, `chat::chat_spam_counter_decays_one_per_tick` (2) | 9 chats in a tick are fine; the 10th is broadcast, then `disconnect.spam` (`TickThrottler(20, 200)`) | the 9-message burst already closes the connection without a Play Disconnect (`UnexpectedEof`) |
| WLD-edge_session-07 | MISSING | `chat::chat_visibility_hidden_and_system_filter_chat_and_system_messages` | HIDDEN sender gets `chat.disabled.options` (red) and nothing is broadcast | no `chat.disabled.options` within 10 ticks (ClientInformation chat visibility not honoured) |
| WLD-edge_session-08 | MISSING | `msg::msg_to_self_sends_outgoing_then_incoming_to_sender`, `msg::msg_tell_w_bind_outgoing_with_target_and_incoming_without`, `msg::msg_unknown_player_selector_and_incomplete_commands_fail`, `msg::teammsg_requires_team_and_reaches_only_members`, `msg::me_action_256_accepted_257_too_long_and_selectors_literal_for_non_op` (5) | `/msg` `/tell` `/w` DisguisedChat outgoing/incoming, vanilla error keys, `/teammsg` `/tm`, `/me` emote DisguisedChat | `[System] Command unavailable.` for `/msg`, `/teammsg`; no DisguisedChat for `/msg` or `/me` |
| WLD-edge_session-09 | MISSING / DISCREPANCY | `playerlist::join_announcement_is_yellow_translatable_with_decorated_name_before_tab_add`, `playerlist::leave_announcement_then_entity_removal_then_tab_removal`, `playerlist::player_info_initializing_rosters_exclude_joiner_and_default_fields`, `playerlist::server_data_default_motd_without_icon_and_max_players_twenty`, `playerlist::list_and_list_uuids_exact_format`, `playerlist::hat_visibility_change_broadcasts_update_hat_only_on_change` (6) | join/left yellow announcements with decorated names; empty + self rosters; one ServerData; `/list` translations; UPDATE_HAT on change | no SystemChat to the existing player on join; no `multiplayer.player.left` before RemoveEntities; the first player never receives the 3 initializing PlayerInfoUpdates; no ServerData; no `commands.list.` reply; no UPDATE_HAT |
| WLD-edge_session-10 | MISSING | `suggest::suggestions_echo_id_skip_slash_and_offer_matching_names`, `suggest::suggestion_request_over_256_chars_is_skipped_for_survival_player`, `suggest::suggestion_burst_answers_only_newest_request` (3) | `ClientboundCommandSuggestionsPacket` echoing the request id | no CommandSuggestions packet within 10 ticks |
| WLD-edge_session-11 | MISSING | `misc::pick_item_from_block_hotbar_inventory_absent_and_range_boundary`, `misc::pick_item_from_entity_selects_spawn_egg_within_range_only` (2) | in-range pick sends `SetHeldSlot` (4 / 3) | nothing sent |
| WLD-edge_session-12 | DISCREPANCY | `misc::move_one_tick_before_load_timeout_is_ignored` | a move handled before tick Login+60 is still gated (`clientLoadedTimeoutTimer` 60, decremented by `ServerPlayer.tick`) | the move sent at Login+59 is applied (gate at least one tick short); the +60 pair passes |
| WLD-edge_session-13 | DISCREPANCY (precondition) | `misc::client_view_distance_below_two_is_clamped_to_two` | with view distance 8 requested (server default 10) the 7x7 square around the neighbouring chunk is delivered before the clamp is tested | that square is never fully delivered within 200 ticks (smaller server view radius); the clamp itself is masked |
| WLD-edge_session-14 | MISSING (operator gate) | `chat::operator_chat_burst_is_not_kicked_for_spam`, `misc::gamerule_values_request_requires_gamemaster`, `misc::idle_timeout_kicks_idle_operator_and_spares_active_player`, `msg::me_operator_selector_resolves_to_player_names`, `suggest::operator_suggestions_capped_at_1000_and_long_codec_needs_creative` (5) | `/op` (`PlayerList.op`) | `MISSING FUNCTIONALITY: cannot grant operator status` (`gamerule_values` first asserts the non-op negative, which passes) |

Passing on SmolMC: `misc::respawn_request_while_alive_is_ignored`, `misc::move_at_load_timeout_is_applied`, `support::edge_session_support_self_check`.

Observation for the record: the existing `world::commands::chat_message_exceeding_256_chars_is_rejected_by_disconnect` accepts any close; `chat::chat_length_256_utf16_chars_accepted_257_rejected` asserts the exact vanilla reason (stock-witnessed) and the accepted 256-char side.

## Open questions

- None on vanilla behaviour that stock contradicts. Tick-exact claims that
  stock cannot witness (it runs these clocks in real time) rest on source
  reading only and are marked SmolMC-only: the keep-alive last-tick reply,
  latency values and the 601-tick period, spam decay, the Login+59/+60
  load boundary, and the idle kick at command+1201. The Login+59/+60
  boundary assumes the Login packet is stamped in the same harness tick in
  which `placeNewPlayer` created the listener (the convention also used by
  `world::session::unconfirmed_teleport_resends_on_movement_after_tick_twenty`).
- Configuration: vanilla's own default is `enforce-secure-profile=true`,
  but `DedicatedServer.enforceSecureProfile` also needs `online-mode` and
  a services key set; the slice and the stock profile use `false`. A
  product decision is needed on which mode SmolMC's offline-style harness
  represents; the unsigned-chat tests assume `false`.

## Not yet covered (with reason)

- `multiplayer.player.joined.renamed`: unreachable on both backends. It
  needs the profile cache to hold a different name for the joining UUID;
  offline-mode UUIDs derive from the name and the check is
  `equalsIgnoreCase`, the stock work directory starts with an empty
  `usercache.json`, and the SmolMC harness assigns a fresh UUID per
  connection.
- `multiplayer.disconnect.server_full` (21st login): Login phase
  (`PlayerList.canPlayerLogin` from `ServerLoginPacketListenerImpl`),
  Protocol category; the Play-side max players value (Login packet,
  `/list`) is covered.
- Chat session with a well-formed key: the outcome depends on the Mojang
  services key set fetched at stock start-up (`Services.profileKeySignatureValidator`
  null -> ignored, otherwise `invalid_public_key_signature`), i.e. on the
  network environment (ENV). Signed chat, `too_many_pending_chats` and
  `chat.disabled.*` decode exceptions need a valid signed session (not
  constructible offline).
- HIDDEN receiver of *overlay* system messages: no overlay SystemChat is
  produced by any command available here; the non-overlay case is covered.
- Text filtering (`textFilteringEnabled`, `FilterMask`): dedicated servers
  use no text filter service by default, so filtering never changes a
  message; no protocol-visible effect.
- Bundle selection effect on later bundle extraction: needs a bundle with
  contents (stock `/give` component works, but the selection is not on the
  wire; covered only as decode/slot bounds here).
- `/say`: covered by `world::commands_matrix::me_and_say_broadcast_with_emote_and_announcement_chat_types`
  and the non-op rejection by `world::commands_matrix::non_op_rejected_for_all_privileged_commands_without_side_effects`.
- `/tick` query packets: already covered by `world::commands_matrix` (`tick_query_and_rate_broadcast_ticking_state`, `tick_freeze_step_and_unfreeze_...`) and `protocol::join::join_sends_ticking_state_twenty_unfrozen_and_step_zero`.
- Root-literal command suggestions (e.g. `/tel`): the candidate filtering is
  in brigadier (`com.mojang.brigadier`), which is not in `unz/`; only
  suggestions produced by `net/minecraft` argument types are asserted.
- View distance above the server maximum (e.g. 127 -> 10): needs the full
  radius-10 view delivered (~500 chunks per client); the lower clamp is the
  edge tested.

## Stock witness results

38 witnesses (`VL_REFERENCE_ROOT=$REPO_ROOT ... -- --ignored --test-threads=2`).

- Run 1 (2026-12-08, 415 s): 34 passed, 4 failed, all test or harness-use
  errors, fixed without changing a vanilla expectation:
  - `stock_pick_item_from_block_...`, `stock_pick_item_from_entity_...`:
    `Backend::move_player` / `summon_mob` use `tick step`, which needs
    `tick freeze` (ENV panic "no console line for tick step 1"). The
    scenarios now call `b.freeze()` first (no-op on SmolMC).
  - `stock_teammsg_...`: with a team, `Player.getDisplayName` is
    `formatNameForTeam` = `empty().append(name)`; the display-name checker
    now compares the flattened text (decoration still on the outer
    component).
  - `stock_list_and_list_uuids_exact_format`: integer translation
    arguments next to a component argument are wrapped as `{"": value}`
    compounds (NBT lists are homogeneous), which `codec::Text::plain` does
    not render; `edge_session_support::plain` unwraps them.
- Run 2 (all 38): 37 passed; `stock_client_view_distance_below_two_is_clamped_to_two`
  panicked "no position yet": `Stock::join` can return before the first
  PlayerPosition. The scenarios now wait for it
  (`edge_session_support::position`). (It had passed in run 1.)
- Run 3, final (all 38, 504 s): **38 passed**.

Witness-specific notes: time-dependent witnesses run in real time
(keep-alive about 15 s, latency broadcast about 30 s, idle kick about 60
s). `stock_chat_and_command_spam_kick_on_tenth_in_one_tick` assumes the
10-message burst is handled between two real ticks; a tick boundary inside
the burst would decrement the counter once (ENV, rerun). The suggestion
coalescing witness passed in all runs; on stock the network thread races
the server thread for the first request of the burst, which the assertion
tolerates (id 12 never answered, id 13 exactly once).
