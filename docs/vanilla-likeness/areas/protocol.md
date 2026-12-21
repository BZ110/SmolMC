# Handshake, status, and join protocol

Run `scripts/vanilla_likeness/test.sh vanilla_likeness::protocol::`.
The inherited join run had 29 tests, 12 passes, and 17 failures. The
validation ledger describes later source reviews. The six pre-login tests
were run independently of the latest full snapshot, with two passes and
four failures. Their independent source review is pending. See
[VALIDATION.md](../VALIDATION.md).

| Mechanic | Vanilla source | Scope |
| --- | --- | --- |
| Status | `ServerHandshakePacketListenerImpl`, `ServerStatusPacketListenerImpl`, `StatusProtocols`, `MinecraftServer.buildServerStatus` | Older client gets actual version from `version.json`, pong echoes a signed long, ping can arrive first, second status request closes |
| Login and transfer rejection | `ClientIntentionPacket`, `ClientIntent`, `ServerHandshakePacketListenerImpl.beginLogin`, `DedicatedServerProperties`, `ClientboundLoginDisconnectPacket` | Exact translated rejection at the 753/754 cutoff and for disabled transfer, with EOF after the response |
| Play bootstrap | `server/players/PlayerList.java` `placeNewPlayer`, `sendLevelInfo` | Login identity, game mode/rules, abilities, initial slot and permissions, teleport, dimensions, spawn, server data, initial time and world border |
| Initial synchronization | `ServerPlayer.initInventoryMenu`, `AbstractContainerMenu.sendAllDataToRemote`, `ServerRecipeBook.sendInitialRecipeBook` | Initial inventory shape/state, recipe book order, initial ticking state and effects |
| Joining a peer | `PlayerList.placeNewPlayer`, `ClientboundPlayerInfoUpdatePacket.createPlayerInitializing` | Join announcement recipient and player info actions |
| Hurt animation | `ServerPlayer.indicateDamage`, `LivingEntity.indicateDamage` (no-op), `Mth.atan2` fast table, `dealDefaultKnockback`, `hurtServer` cooldown, `no_knockback.json` | Victim-only packet with vanilla yaw formula; 15-row geometry matrix incl. unwrapped west, third-party recipient rule, mob non-emission rule, shield/cooldown/crit gates (`protocol::packet_hurt`, 9 tests) |
| Cursor sync | `ServerPlayer.sendCarriedChange`, `AbstractContainerMenu.synchronizeCarriedToRemote`, `handleContainerClick` prediction seeding, `doClick` branches, `removed()`/`placeItemBackInInventory` | Pickup/swap/merge/outside-click/wrong-prediction/close/quick-move cursor contracts; diff-gated `SetCursorItem` + `ContainerSetSlot` (`protocol::packet_cursor`, 16 tests, 8 stock-verified) |
| Configuration lifecycle | `ServerConfigurationPacketListenerImpl.startConfiguration`, `SynchronizeRegistriesTask`, `RegistrySynchronization`, `TagNetworkSerialization`, `RegistryDataLoader`, `Connection.exceptionCaught` | Brand-first start sequence, known-pack mismatch continuation, registry/tag payload shape (passing), out-of-order rejection with `genericReason` disconnects (`protocol::lifecycle_configuration`, 5 tests, 1 passing) |
| Play-state entry | `ServerGamePacketListenerImpl.handleAcceptTeleportPacket`, `containsInvalidValues`, `tickPlayer` fly-kick (`getMaximumFlyingTicks`), `IdDispatchCodec` → `Connection.exceptionCaught` | Accept-teleport id gate / duplicate / invalid-values rows, fly-kick 80/81 threshold with packet-before-tick ordering, fault-reason `genericReason` disconnects (`protocol::lifecycle_play_entry`, 7 tests, 2 defect-reds) |
| Sign editor pair | `SignBlock.useWithoutItem`/`openTextEdit`, `SignBlockEntity.getSlotPlayerIsFacing`/`updateSignText`, `ServerboundSignUpdatePacket` handler, `ChatFormatting` strip | OpenSignEditor actor-only recipient rule, FRONT/BACK slot matrix (90° inclusive), sign_update handling + BED sync, formatting strip, non-editor silence (`protocol::packet_sign_editor`, 11 tests, all defect-reds) |

## Campaign wave 1 (2026-12-20, protocol expansion)

`protocol::packet_hurt` integrated from gate-1 ACCEPT (automated non-author review):
SmolMC 8 passed / 0 failed / 1 ignored exit 0; stock witness 1/1 against live
vanilla 26.3; mutation killed (rotation-sign flip, control green, source restored).
Gate evidence: `shard-06_x59u0`, `shard-yntkw4gn`, `mutation-f6jy67r5`; accepted
bytes `packet_hurt.rs` sha256 `359aa2b9…`, `mod.rs` `f2b0b804…`. Non-blocking
review findings F1–F6 tracked in `.agent-state/PROTOCOL_CAMPAIGN.md` (doc-block on
the self-check anchor test, LIMITS blocks, cooldown comment 17→19, untested margin
claim, and a coverage-gap group: projectile −deltaMovement direction, partial-damage
path, partially-blocked hit — deferred as a follow-up slice).

`protocol::packet_cursor` integrated after gate-1 REJECT (docs only) → targeted
re-audit ACCEPT: 16 tests (8 scenarios × smolmc/stock); SmolMC 0 passed / 8 failed
exit 101 — all reds defect reports; stock 8/8 against live vanilla 26.3
(`shard-9sgy8enf`, exit 0). Accepted bytes: `packet_cursor.rs` sha256 `6b858b49…`,
registration between `join` and `packet_hurt`. Mutation deferred to the
implementation slice (red baseline + absent encoder cannot establish a kill).
Dedup overlap recorded: `items::sync::sync_wrong_carried_prediction_corrected_by_set_cursor`
(`items/sync.rs:185-199`, registered live red) already asserts a positive
`Cb::CursorItem` on the same `synchronizeCarriedToRemote` branch; the pickup
scenario is not a pure duplicate (`changedSlots=&[]` ⇒ same-batch slot-36
`SetSlot` + mirror asserts), but the positive-cursor branch is doubly covered.
Per-row classification: quick_move red is the ContainerContent-vs-diff-pair
DISCREPANCY (not missing quick-move functionality); closing's close→`CursorItem(EMPTY)`
contract is evidenced only by stock. See CUR-01 below.

`protocol::lifecycle_configuration` integrated after gate-1 REJECT (F1 false red:
`villager_trade` required key — vanilla can never emit it: WORLD-layer only, not
SYNCHRONIZED, not in `BuiltInRegistries`, datapack-empty tags filtered by
`TagLoader.java:148-153`) → targeted re-audit ACCEPT. The corrected assertion is a
strictly stronger two-sided equality against the 15 network-safe tag registries
derived from `unz/` alone: 7 `BuiltInRegistries` STATIC holders (block, item, fluid,
entity_type, game_event, potion, point_of_interest_type) + 8 SYNCHRONIZED tag-file
holders (banner_pattern, damage_type, dialog, enchantment, instrument,
painting_variant, timeline, worldgen/biome); `worldgen/feature|structure|world_preset|
flat_level_generator_preset` and `villager_trade` excluded by the same rule
(`RegistryDataLoader.java:98/:101`, `RegistrySynchronization.java:63-78`). Test 3
(registry/tag payload shape) is therefore a PASSING parity test — SmolMC's payload
matches the vanilla shape exactly (32 SYNCHRONIZED keys in order, contents skipped,
`fluid/water.json` == 2 members). Final count 1 passed / 4 failed exit 101
(`lifecycle_configuration-gate1fix.log`); negcontrols: M1 brand-block removal → PASS
isolates the brand gap; corrected M4 (16-key mutant incl villager_trade) → FAIL at
the equality (non-vacuity). Accepted bytes: `lifecycle_configuration.rs` sha256
`bc08ddb0…`, registration between `join` and `packet_cursor`. Stock gate N/A (no
stock configuration-capture path). The original villager_trade defect claim is
WITHDRAWN (invalid expectation); see CFG-01–04 below.

## Cursor sync defects (wave 1, 2026-12-20)

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| CUR-01 | MISSING + DISCREPANCY | Diff-gated `ClientboundSetCursorItemPacket` (sole send site `ServerPlayer.sendCarriedChange`; `AbstractContainerMenu.synchronizeCarriedToRemote`) paired with diff `ClientboundContainerSetSlotPacket` after valid-stateId clicks | No standalone 0x62 encoder exists; cursor state travels only inside full `ContainerContent` resync (`protocol-777/src/pvp.rs:342-353`), and clicks resend full content instead of diffs | all 8 `protocol::packet_cursor::*::smolmc` (stock 8/8 passes) |

## Configuration lifecycle defects (wave 1, 2026-12-20)

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| CFG-01 | MISSING | `BrandPayload("vanilla")` sent FIRST in configuration (`ServerConfigurationPacketListenerImpl.startConfiguration:85`, `MinecraftServer.getServerModName:1332-1334`) | First config id seen is 13 (UPDATE_ENABLED_FEATURES); brand payload never emitted (`lib.rs configure()` sends features+packs only) | `config_start_sequence_brand_features_then_known_packs` |
| CFG-02 | DISCREPANCY | Known-pack mismatch → continue with EMPTY negotiated set + full contents (`SynchronizeRegistriesTask.handleResponse:45-52`, `RegistrySynchronization.packRegistry:44-55`) | Exact-match reject + error close (`protocol-777/src/login.rs:159-177`); connection closes without registries | `known_pack_mismatch_still_syncs_registries_and_continues` |
| CFG-03 | MISSING | Second SELECT_KNOWN_PACKS → task-field resend + ISE → `Connection.exceptionCaught:110-153` → `ClientboundDisconnect(genericReason)` (id 2) | Connection closes with bare EOF; no DISCONNECT packet | `out_of_order_double_select_known_packs_rejected_with_generic_reason` |
| CFG-04 | MISSING | Early FINISH_CONFIGURATION while synchronize_registries is current → same ISE → `genericReason` DISCONNECT packet | Connection closes with bare EOF; no DISCONNECT packet | `out_of_order_early_finish_configuration_rejected_with_generic_reason` |

## Play-state entry defects (wave 1, 2026-12-20)

`protocol::lifecycle_play_entry` integrated from gate-1 ACCEPT (automated
non-author review; all claims re-derived from unz/, mutation kill genuine —
`movecheck.rs` `MAX_FLYING_TICKS` 80→79, control green, restored `eb5d2154…`).
Final: 5 passed / 2 failed exit 101 (shard-zxsotvlu); stock witness N/A per
task (Track B/C synthetic transport; vanilla behavior source-confirmed, not
stock-witnessed). Accepted bytes: `lifecycle_play_entry.rs` sha256 `628c7e26…`.
Gate-1 LOW/INFO findings recorded (no correction required before integration):
(1) NaN/Inf rejection shares `containsInvalidValues` with the move path
(`handleMovePlayer:1225`), partly covered by `world/session.rs` — incremental
value is the accept-teleport entry wiring; (2) the large-finite valid boundary
is described, not asserted; (3) test 4 WHY conflates the two `movedDist`
computations (conclusion correct); (4) gate-1 claim prose cited
`Connection.java:455` (client site) — the candidate doc-block is correct, the
server construction site is `ServerConnectionListener:88/109`; (5) test 7 row 2
(invalid-UTF-8 chat) masked by row-1 abort — honestly documented. Cross-area
DISCREPANCY candidate flagged (not tested here): SmolMC hides entity visibility
while a teleport is pending vs vanilla `placeNewPlayer`→`addNewPlayer` exposes
before ack — join/replication area owner.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| PLY-01 | MISSING | Unknown serverbound play packet id → `IdDispatchCodec:43` DecoderException → `Connection.exceptionCaught:110-153` with `getSending()==CLIENTBOUND` (server: `ServerConnectionListener:88/109`) → `ClientboundDisconnect(disconnect.genericReason)` before close | Silent close (EOF, zero Disconnect events); no disconnect packet | `connection_fault_unknown_play_packet_id_sends_generic_reason` |
| PLY-02 | MISSING | Malformed codec (overlong varint id) → same fault path → `genericReason` DISCONNECT packet | Silent close; row 2 (invalid-UTF-8 chat) masked by row-1 abort | `connection_fault_malformed_packet_sends_generic_reason` |

## Sign-editor defects (wave 1, 2026-12-20)

`protocol::packet_sign_editor` integrated from gate-1 ACCEPT (automated
non-author review; all nine areas accepted; slot matrix independently
recomputed; lib.rs mtime anomaly resolved — overlay hash `fb0c1c37…`
identical across both independent runs, no edit evidence). Final: 11 selected /
0 passed / 11 failed exit 101 (shard-8bo0vi7o); all reds at intended
assertions; the five earlier fixture-timeout masks resolved; six shared failure
messages byte-identical between runs (no weakening). Recorded: the
`setPlacedBy` test was REMOVED (coverage reduction — player-placed signs are
unsupported at base: `replication/combat.rs:5592-5599` + `STATE_SHAPE[6908]=0`;
re-test that branch if sign placement support lands). Stock gate: documented
skip (frozen-stock movement acceptance for the exact `move_to` offsets
unverified — module doc); mutation: nothing to kill while no production
emitter/handler exists — re-run after a sign-editor implementation lands.
Accepted bytes: `packet_sign_editor.rs` sha256 `0183807e…`, registration
between `packet_hurt` and `state_transitions`. Cross-area candidates recorded
for the world area: sign BlockEntityData sync absent at base (established
`world::edge_chunks_blocks` test registered-red) + player-placed-sign rejection.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| SGN-01 | MISSING | CB 0x3d `OpenSignEditor` to the interacting player only (`SignBlock.useWithoutItem:123-149` → `openTextEdit:178-181` → `ServerPlayer.java:1506-1509`), FRONT/BACK slot derivation (`SignBlockEntity.java:69-83`, `Mth.java:258` — `degreesDifferenceAbs ≤ 90` inclusive) | Editor packet never emitted for any of the 7 use/slot/gate rows | `sign_use_sends_open_sign_editor_to_actor_only`, `…from_{south,north,east,west}…`, `…reopened_by_same_player…`, `second_use_while_first_player_editing…` |
| SGN-02 | MISSING | SB 0x3e handler (`ServerGamePacketListenerImpl.java:2374-2399` → `SignBlockEntity.updateSignText:149-159` uuid gate → store + `sendBlockUpdated(pos,state,state,3)` → BlockEntityData to trackers, `SignBlockEntity.java:266-268`; formatting strip `ChatFormatting.java:12,26-28` — '§z' survives) | Handler and sign BlockEntityData sync absent | `sign_update_by_placer…`, `sign_update_strips_formatting…`, `sign_update_at_non_sign_position_is_noop` |
| SGN-03 | DISCREPANCY | Vanilla ACCEPTS a valid 0x3e from a non-editor silently (warn-only, `SignBlockEntity.java:156-157`) | SmolMC actively disconnects: `lib.rs:3651-3654` resetLastActionTime arm does not consume → `play.rs:235` UnexpectedPacket → malformed-packet disconnect | `sign_update_from_other_player_is_ignored` |

## Stock reference cross-check (setup-blocked, Awaiting validation)

`protocol::stock_reference` (`#[ignore]`) re-checks about 14 of the
`protocol::join` expectations (Login fields, ChangeDifficulty second,
abilities, held slot, permission event 24, first teleport, PlayerInfo action
mask 0xff, default border, `sendLevelInfo` order, TickingState, PostEffects)
on the stock 26.3 server through `harness::stock`. It has never run: the game
files are not imported. See [REFERENCE.md](../REFERENCE.md).

## Defects

| ID | Class | Vanilla expectation and source | Observed in inherited full run | Test under `protocol::join` |
| --- | --- | --- | --- | --- |
| JOIN-01 | POLICY | Default dimension identities and available dimension keys come from `PlayerList.placeNewPlayer` and `ServerPlayer.createCommonSpawnInfo`. | Login and spawn use `smolmc:bootstrap`, the three-level list is absent. | `join_login_dimension_is_overworld` |
| JOIN-02 | MISSING | `PlayerList.placeNewPlayer` sends ChangeDifficulty, initial held slot, permission EntityEvent, recipe settings and ServerData. | Those packets are absent or fail the relative-order checks. | `join_core_packet_relative_order` |
| JOIN-03 | MISSING | `PlayerList.sendLevelInfo` sends InitializeBorder and ticking state/step. The join path sends PostEffects. `WorldBorder.Settings.DEFAULT` supplies warning time 300. | Border, ticking state and PostEffects are absent. | `join_sends_default_world_border` |
| JOIN-04 | DISCREPANCY / POLICY | `AbstractContainerMenu.incrementStateId` yields first state ID 1. Fresh `Player` inventory is empty. | State ID 0 and a configured starter kit. | `join_inventory_sync_has_46_slots_and_state_id_one`, `join_new_player_inventory_is_empty` |
| JOIN-05 | MISSING / DISCREPANCY | `placeNewPlayer` broadcasts the translated join message to existing players. `createPlayerInitializing` selects all initialization actions. | Existing player receives no join notice, initial action mask is `0x8f`. | `join_existing_player_receives_translatable_join_message`, `join_player_info_initializing_action_set_is_complete` |

## Pre-login defects

| ID | Class | Expectation | Observed in `antigravity-resume-handshake.log` |
| --- | --- | --- | --- |
| CONN-01 | DISCREPANCY | Login at protocol 753 yields `multiplayer.disconnect.outdated_client` with version `26.3`. At 754 it yields `multiplayer.disconnect.incompatible`. | Both requests get the same literal message. |
| CONN-02 | DISCREPANCY | Disabled transfer returns `multiplayer.disconnect.transfers_disabled`. | The login packet contains a literal message. |
| CONN-03 | DISCREPANCY | A first-packet ping in Status returns a pong, then closes. | The socket closes without a reply. |

The pre-login tests use `Service::handle` and finish before online
authentication. Existing join tests use the synthetic authenticated
transport. Authenticated transfer and interaction with the online
authentication service remain untested here.
