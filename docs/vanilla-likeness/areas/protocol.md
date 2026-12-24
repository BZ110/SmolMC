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
| Hurt animation | `ServerPlayer.indicateDamage`, `LivingEntity.indicateDamage` (no-op), `Mth.atan2` fast table, `dealDefaultKnockback`, `hurtServer` cooldown, `no_knockback.json` | Victim-only packet with vanilla yaw formula; 15-row geometry matrix incl. unwrapped west, third-party recipient rule, mob non-emission rule, shield/cooldown/crit gates + F6 extension (arrow −deltaMovement yaw attribution, partial-damage no-feedback path) (`protocol::packet_hurt`, 13 tests) |
| Cursor sync | `ServerPlayer.sendCarriedChange`, `AbstractContainerMenu.synchronizeCarriedToRemote`, `handleContainerClick` prediction seeding, `doClick` branches, `removed()`/`placeItemBackInInventory` | Pickup/swap/merge/outside-click/wrong-prediction/close/quick-move cursor contracts; diff-gated `SetCursorItem` + `ContainerSetSlot` (`protocol::packet_cursor`, 16 tests, 8 stock-verified) |
| Configuration lifecycle | `ServerConfigurationPacketListenerImpl.startConfiguration`, `SynchronizeRegistriesTask`, `RegistrySynchronization`, `TagNetworkSerialization`, `RegistryDataLoader`, `Connection.exceptionCaught` | Brand-first start sequence, known-pack mismatch continuation, registry/tag payload shape (passing), out-of-order rejection with `genericReason` disconnects (`protocol::lifecycle_configuration`, 5 tests, 1 passing) |
| Play-state entry | `ServerGamePacketListenerImpl.handleAcceptTeleportPacket`, `containsInvalidValues`, `tickPlayer` fly-kick (`getMaximumFlyingTicks`), `IdDispatchCodec` → `Connection.exceptionCaught` | Accept-teleport id gate / duplicate / invalid-values rows, fly-kick 80/81 threshold with packet-before-tick ordering, fault-reason `genericReason` disconnects (`protocol::lifecycle_play_entry`, 7 tests, 2 defect-reds) |
| Sign editor pair | `SignBlock.useWithoutItem`/`openTextEdit`, `SignBlockEntity.getSlotPlayerIsFacing`/`updateSignText`, `ServerboundSignUpdatePacket` handler, `ChatFormatting` strip | OpenSignEditor actor-only recipient rule, FRONT/BACK slot matrix (90° inclusive), sign_update handling + BED sync, formatting strip, non-editor silence (`protocol::packet_sign_editor`, 11 tests, all defect-reds) |
| Login-phase lifecycle | `ServerLoginPacketListenerImpl.handleHello`, `StringUtil.isValidPlayerName`, `ClientIntent.byId`, `ServerStatus`/`buildServerStatus`, `DedicatedServer.enforceSecureProfile`, `Connection.exceptionCaught` + INITIAL_PROTOCOL encoder fault | Hello-name boundaries, unexpected query/cookie, second hello, status shape, `enforcesSecureChat` default, unknown-intent silent close (stock-pinned) (`protocol::lifecycle_preplay`, 9 tests incl. stock witness) |
| Change game mode | `ServerboundChangeGameModePacket` (id 0x05, `Require(COMMANDS_GAMEMASTER)` warn-only), `ServerPlayerGameMode.changeGameModeForPlayer`, `broadcastAll(UPDATE_GAME_MODE)`, `GameEvent(3)` | Raw-SB 4-mode chain A/I/G/A, watcher-I-only, no-op, out-of-range→SURVIVAL, malformed rows, VarInt wrap + trailing-bytes reasons (`protocol::packet_gamemode`, 14 tests, 7 stock-verified) |
| Book pair | `ServerPlayer.openItemGui` (sole OpenBook send), `WrittenBookItem.use`, `ServerGamePacketListenerImpl.handleEditBook`/`signBook`, `Inventory.isHotbarSlot` | OpenBook actor-only + hand echo + written-book gate, EditBook signing + hotbar-slot silent ignore (`protocol::packet_book_chat`, 5 tests, all defect-reds) |
| Map data + tab-list latency | `ServerPlayer.synchronizeSpecialItemUpdates` (holder-only 0x34), `MapItemSavedData` dirty/decoration gating, `EmptyMapItem.use`, `PlayerList.tick` 601-grid latency broadcast | Empty-map use → filled map + map_id, holder-only MapItemData, convergence invariant (stock-validated), latency entries in login order with exact 0x10 mask (`protocol::packet_map_tablist`, 5 tests + 4 stock witnesses) |
| Bundle wire + selection | `BundlerInfo.unbundlePacket`, `PacketBundleUnpacker` (outbound-only), `ServerEntity.addPairing`, `BundleItem.onUseTick`/`Mutable.removeOne`/`toggleSelectedItem` | Delimiter-framed pairing (exactly two per bundle, server-side-only bundle packet), SB-select → throw order chain (selected-first / default / toggle-off) (`protocol::packet_bundle`, 8 tests, 4 stock-verified) |
| Player abilities SB | `ServerboundPlayerAbilitiesPacket` (id 0x28, 1-byte bitfield, `isFlying = bit & 2`, other bits ignored), `ServerGamePacketListenerImpl.handlePlayerAbilities` (`flying = isFlying && mayfly`, no reply, no permission) | 10-row bitfield matrix (survival fly-kick liveness by REASON not tick index — frozen-stock artifact), truncated → genericReason Disconnect (`protocol::packet_sb_abilities`, 4 tests, 2 stock-verified) |
| SB ignore paths | `ServerboundSetBeaconPacket` (0x35, menu-gated no-op / invalid-effect disconnect), `ServerboundContainerSlotStateChangedPacket` (0x14, slotId-FIRST wire, crafter-only + spectator gate) | Menu-closed silent no-op ×2 payloads, id-mismatch, inventory-menu-id, spectator, invalid-effect decode throw, truncated-body fault; menu-open no-payment → generic disconnect (stock-only) (`protocol::packet_sb_ignore_paths`, 15 tests, 8 stock-verified) |
| Intention hostname + trailing bytes | `ClientIntentionPacket.readUtf(255)`, `Utf8String.read` reject order (bytes > 765 → negative → available > UTF-16 units > 255), `PacketDecoder:41-44` trailing | 6 fault rows (both limits pinned from both sides, negative, truncated-declared) + 3 boundary-accept rows (STATUS → StatusResponse id 0) + trailing-bytes rows + open control; INTENTION-stage faults close silently on BOTH backends (NON-DIVERGENCE: genericReason never reaches the wire pre-config) (`protocol::lifecycle_preplay` extension, 3 tests, 1 stock-verified) |
| Saved-position restore on rejoin | `PrepareSpawnTask` fallback chain (saved→respawnData→findSpawn), `PlayerList.java:188` first teleport exact doubles/floats | Client-driven walk + watcher AddEntity proof + restart + rejoin → first teleport carries saved pose/rotation; DUPLICATES `WLD-edge_dims-01` root cause (cross-linked); incremental = no-op-free walk + latest-pose ordering + exact-float rotation (`protocol::saved_position`, 4 tests, 2 stock-verified) |
| Play ping echo | `ServerboundPingRequestPacket` (id 0x26, BE i64 body), `ServerGamePacketListenerImpl:2074-2077` unconditional `ClientboundPongResponsePacket` echo (SOLE play-side pong send site) | Interleaved ordering + i64::MIN/MAX extremes + bounded-window durability; CB 0x3f zero-server-send-site absence recorded (§6) (`protocol::packet_sb_ping`, 4 tests, 2 stock-verified) |
| ItemFrame map data (CB 0x34 frame path) | `ServerEntity.java:111-137` frame gate `tickCount % 10`, dimension-wide `level.players()` recipients (no tracking filter), `MapItemSavedData.tickCarriedBy` FRAME decoration (registry id 1), no-patch-on-resend invariant (no repaint source once framed) | Watcher first-packet full contract (mapId 0, full 128×128 patch, exactly [FRAME] geometry), outside-area drop branch, resend invariants (NO periodicity asserted — frozen-world wall-clock emission, see wave note); 3 smolmc reds = setup masks behind MAP-01 (`protocol::packet_map_itemframe`, 6 tests, 3 stock-verified) |
| SB ignore-path extension (SBI-02 group) | 12 registered SB ids whose vanilla handlers silently no-op on gate failure (0x44 log-only debug, 0x33 CLOSED_SCREEN/unknown-tab, 0x17 store-only, 0x3f/0x40 spectator-gated, 0x11 menu-button gate, 0x31 AnvilMenu gate, 0x34 MerchantMenu gate, 0x32 DECLINED w/o required pack, 0x02/0x19 non-op tag-query gate, 0x23 not-in-boat) + truncated-fault liveness | Per-id transport-class liveness (must NOT close) ×16 + exact per-id truncated-fault reason ×1; scout corrections re-verified from unz (0x3f absent = `[0x3f][0x00]`, 0x44 NO payload flag byte, 0x02 pos = ONE packed long); H2 resolved cross-area (world proves SetCamera CB) (`protocol::packet_sb_ignore_paths_ext`, 34 tests, 17 stock-verified) |
| SB cookie response (play) | `ServerboundCookieResponsePacket` (0x15; identifier + nullable `byteArray(5120)` payload), `ServerCommonPacketListenerImpl.handleCookieResponse:118-121` UNCONDITIONAL disconnect `multiplayer.disconnect.unexpected_query_response` (`:40`; SGPLI has no override) | Empty-key identifier boundary, tick_end ordering/liveness, truncated-body + invalid-key decode faults (wrapped `genericReason`), payload threshold 5120 accepted / 5121 rejected (wire VarInt `0x81 0x28`), trailing-bytes PacketDecoder reason, sender-only disconnect with healthy watcher; ZERO server-side cookie REQUEST send sites recorded (`protocol::packet_sb_cookie`, 16 tests, 8 stock-verified) |
| Adv-mode SB decode faults (0x37/0x38) | `ServerboundSetCommandBlockPacket` (pos = SINGLE BE i64 `BlockPos.asLong`, Y at offset 0 — scout's three-varint gloss falsified), `readEnum` no-bounds-check AIOOBE branch (Mode max 2), `ServerboundSetCommandMinecartPacket` (varint + utf + bool); gate `canUseGameMasterBlocks()` = instabuild && permission≥2 (covered-by-world, both conjuncts × both ids pinned) | Truncated-body + enum-bounds decode faults → exact `genericReason[Internal Exception: …Failed to decode packet 'serverbound/minecraft:set_command_block'|'set_command_minecart']`; encoder self-check (caught a real BlockPos.asLong Y-offset error in authoring); gate matrix/silent paths declared covered-by-world (`protocol::packet_sb_adv_mode`, 7 tests, 3 stock-verified) |
| Signed chat command SB (0x08) | `ServerboundChatCommandSignedPacket` composite (STRING_UTF8 command | INSTANT 8B BE | salt LONG | ArgumentSignatures list(8) | LastSeenMessages.Update = VarInt offset + fixedBitSet(20) 3 raw bytes + BYTE checksum); `LastSeenMessagesValidator` branch order (offset/window/ack-on-null/checksum); H3 DETERMINABLE — valid path executes on the reference profile (`enforceSecureProfile` gate only on the 0x07 path; `/list` zero SignedArgument nodes) | 4 isolated validator-branch disconnects (`chat_validation_failed`), truncated genericReason, checksum-1 equality-branch valid execution (checksum-0 + signature-mismatch covered-by-world); stock 6/6 live-verified incl. `/list` execution (`protocol::packet_sb_signed_command`, 12 tests, 6 stock-verified) |
| Non-arena action packets (D6) | SGPLI `@Override` handlers 0x12/0x1a/0x22/0x42/0x43 with NO mode gate (0x12 mismatch → full container resync via `sendAllDataToRemote`, NOT silent; 0x1a/0x22/0x43 gates silent; 0x42 in-range → consecutive BlockUpdate pair); SmolMC non-arena = `arena = config.enabled ‖ imported.is_some()` FALSE (lib.rs:2582) — shipped default binary reaches it (H1 PROVEN); act-list asymmetry: 0x22 absent from lib.rs:4218-4221 act-only list | Per-id bare-close rows: valid frame on non-arena server → expect unconditional handling + KEPT connection; SmolMC bare-EOF close, no Disconnect (`protocol::packet_sb_nonarena_action_bare_close`, 10 tests, 5 stock-verified; authorized additive harness path `Server::start_nonarena`) |
| 0x42 face/hand field wrap (DIR) | `BlockHitResult.face` decodes `Direction.STREAM_CODEC` = `ByIdMap` WRAP → `sortedValues[floorMod(idx,6)]` (any signed VarInt accepts); `InteractionHand.STREAM_CODEC` = ZERO strategy (out-of-range → MAIN_HAND); handler sends the BlockUpdate pair unconditionally (`SGPLI:1622-1623`) | Out-of-range face/hand rows: vanilla accepts+wraps+proceeds vs SmolMC `bounded(5)`/`bounded(1)` reject → bare close (`protocol::packet_sb_direction_wrap`, 26 tests, 13 stock-verified; mutation KILLED + 1:1 repair-control family mapping) |
| 0x29 player_action FACE wrap (PAF) | `ServerboundPlayerActionPacket.java:29-34` (face = ONE unsigned byte → `Direction.from3DDataValue`, `core/Direction.java:431-432` `BY_3D_DATA[abs(data % 6)]`, identity order DOWN=0…EAST=5 per enum :34 + ctor :75-84 → residue map 6→DOWN, 7→UP, 8→NORTH, 9→SOUTH, 10→WEST, 11→EAST, 128→NORTH, 255→SOUTH; `readUnsignedByte` never throws); SGPLI `handlePlayerAction:1458-1520` has NO face gate on ANY branch; TWO recipient paths (gate-1 F-1): `destroyBlockProgress` EXCLUDES the actor (`ServerLevel:1097-1111`) BUT `ServerPlayerGameMode.tick():134-152` sends `levelEvent(null, 2019/2020, destroyPos, destroyDirection.ordinal())` EVERY tick while destroying (:151) → `ServerLevel.levelEvent:1173-1183` (source=null) → `PlayerList.broadcast:670-685` (except=null INCLUDES the actor) → `ClientboundLevelEventPacket`; first event kind 2019 (START processed by tickConnection AFTER level.tick — `MinecraftServer.tickChildren:1185+`; `ticksSpent%4` at `:144-147`); action-sweep branches never set `isDestroyingBlock` → liveness-only THERE (SBI-02); SmolMC arena path `pvp.rs:276-279` REJECTS `face > 5` BEFORE the action match → `malformed` (lib.rs:4231-4237, 84-86) → bare close, NO Disconnect (send sites lib.rs:4288-4294+4312 belong to `play::decode`) | Residue sweep ×8 faces on START_DESTROY_BLOCK (all six residues + 128 high-bit + 255 max) + five other handler branches (STOP/DROP/RELEASE/SWAP/STAB) × faces {7, 255}: connection KEPT both backends; the 8 START stock rows ALSO prove the wrapped VALUE positively via `LevelEvent{2019, target, data: residue ordinal, global: false}` (existence — count timing-dependent 1-2); SmolMC 18/18 red = PAF-01 defect reports (liveness predicate only — they bare-close before any event), stock 18/18 green (`protocol::packet_sb_player_action_face`, 36 registered tests, 18 stock-verified) |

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

CUR-01 delta (coordinator, s122): fixed in production — family 8/8 green
(baseline 8 red at `87a946f`). New window-0 remote-view mirror
(`inventory.rs` `RemoteView`: PLACEHOLDER/Synced/Predicted, faithful to
`RemoteSlot.java:10-67` incl. the match-time hash promotion); client
predictions are now captured from `changedSlots`/`carriedItem`
(`handleContainerClick:2264-2272`) instead of being discarded. A click
with a valid echoed stateId emits the `broadcastChanges` diffs (SetSlot
in index order, each incrementing the stateId per
`ServerPlayer.java:345-348`, then the stateId-less CursorItem,
`:350-353`); a stale echoed stateId forces the full resend
(`:2260,2274-2278`). The diff view is grid-aware when the personal
crafting grid is active (result + 2×2 overlay, `crafting.rs
personal_view`). Side effect: four registered-red `items::sync`
container-diff rows flip green (`sync_correct_prediction_sends_no_
container_packets`, `sync_set_slot_state_ids_increment_per_packet`,
`sync_wrong_carried_prediction_corrected_by_set_cursor`,
`sync_wrong_slot_prediction_corrected_by_single_set_slot`). LIMITS:
the mirror is window-0 only — open-menu windows keep full resends and
per-menu stateIds remain the deferred backlog row; diffs are
click-triggered rather than the per-tick `broadcastChanges`
(`ServerPlayer.java:665-677`); the close path returns the cursor via
`insert_range` and emits the slot+cursor diffs synchronously, with no
`0x6e` PlayerInventory emitter (vanilla sends one per placed slot,
`Inventory.java:325`; the oracle asserts mirror state, not packet
kind).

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

Sign deltas (coordinator, s120): SGN-01..03 fixed in production — family
11/11 green (baseline 11 red at `3adfe7c`). New `crates/sessions/src/signs.rs`
holds session-state sign text: hub-level `signs: HashMap<[i32;3], SignState>`
(LIMIT: SmolMC has no block-entity store, so sign text is per-hub session
state, not persisted world data); `ChatFormatting` strip reproduces
`§[0-9A-FK-OR]` (K-O is a RANGE) with '§z'-style codes surviving;
`Mth.atan2` is a faithful replica of the vanilla 257-entry polynomial
approximation (`asin(i/256)`/`cos` tables from `Mth` static init, measured
max deviation from libm 7.5e-6 rad, axis cases exact) used for the
FRONT/BACK slot derivation with the inclusive `degreesDifferenceAbs ≤ 90`
boundary. Sign use (`block_action`): actor-only CB 0x3d `OpenSignEditor`,
single-editor uuid gate (second use while first edits opens nothing),
non-sign positions untouched. SB 0x3e (`process_action`): editor uuid gate
stores stripped text and broadcasts BlockUpdate + nameless-root BED NBT
(`minecraft:sign` id 7, `SignBlockEntity.java:266-268` shape; harness reads
entries directly after the root tag byte); non-editor valid updates are
warn-only no-ops (SGN-03). LIMITS recorded: adventure gating is
`game.mode != 2` (no abilities mirror; mayBuild=false for adventure,
spectators already refused); waxed signs and `hasEditableText` are
unreachable in the current catalog (no waxed rows); sign-placement BED sync
(`world::edge_chunks_blocks::sign_placement_sends_block_entity_data_after_block_update`)
remains a separate registered-red world-area row, out of SGN scope.

SGN wall-sign delta (coordinator, s122, review finding S-1): wall-sign
slot derivation fixed — `WallSignBlock.java:77-84` derives the sign
y-rotation from `FACING.toYRot()` (`(data2d&3)·90`: north 180 / south
0 / west 90 / east 270) and the centre from the wall-shape bounds
(`SHAPES = Shapes.rotateHorizontal(Block.boxZ(16, 4.5, 12.5, 14, 16))`
→ panel on the side opposite the facing: north z=15/16, south z=1/16,
east x=1/16, west x=15/16), not the absent `rotation` property plus
(0.5, 0.5, 0.5). New row
`wall_sign_facing_north_used_from_north_opens_editor_front_slot`
(authored in isolated copy `sgn-wall-01` at `87a946f`; red there —
BACK 0 emitted — green with `signs.rs wall_sign_slot`; standing-sign
path unchanged, family 12/12).

s122 review residuals (fresh validator re-audit, 2026-12-24;
both rows ACCEPT): F-C1 (LOW, CUR-01) —
componentised predictions: `hashed()` flattens predictions to
(id, count) and `Predicted` matching requires damage==0 with no
patches, while vanilla `ActualItem.matches` compares the components
hash (`HashedStack.java:49-51`); a same-components client prediction
makes SmolMC emit a redundant corrective 0x14 where vanilla stays
silent — conservative/self-correcting, no state divergence. F-C2
(LOW, CUR-01) — menu arms `mark_synced` from the raw slot view while
the paired full send is grid-aware when `game.crafting`; if the
crafting∧menu-open combination is reachable the mirror is dishonest
for slots 0..4, next window-0 diff emits redundant SetSlots,
self-correcting. F-C3 (INFO) — `packet_cursor.rs` module header and
row NOTEs still describe the pre-fix expected-RED state (stale doc
comments only). Wall-sign test doc-block
(`packet_sign_editor.rs:441-443`) carries the reviewer's own box
misderivation (box (0, 4.5, 12.5)–(16, 14, 16), centre z=0.890625);
correct vanilla geometry is z 14..16, centre 0.9375, per the
`Block.java:200-210` overload delegation proof — the row's assertion
is centre-insensitive for its player position, so it is valid and
non-gating. All four are doc/conservatism nits deferred to the
suite-owner documentation pass; no nit corrections are included in
this wave.

## Login-phase lifecycle defects (wave 1, 2026-12-20)

`protocol::lifecycle_preplay` integrated after gate-1 ACCEPT → stock witness →
AUTHORIZED reclassification → targeted re-audit ACCEPT. Final: 9 tests
(8 smolmc-registered + 1 ignored stock witness); shard-hjot3q5t 2 passed /
6 failed / 1 ignored exit 101; stock witness shard-7qgbk2y_ 1/1 exit 0.
RECLASSIFICATION (the campaign's second gate-caught false red, at gate-3):
the unknown-intent row's `genericReason` expectation was WITHDRAWN — vanilla
closes SILENTLY for handshake intents 0/4/-1 because the fault fires while the
outbound pipeline is still INITIAL_PROTOCOL (`ServerConnectionListener:86` →
`Connection:509` configures inbound only; `UnconfiguredPipelineHandler.Outbound.write:70-73`
EncoderException → double-fault `Connection:145-148` closes without a packet).
Hello-phase faults DO deliver encodable LoginDisconnects (`beginLogin:61`
switches outbound to `LoginProtocols.CLIENTBOUND` before any hello) — live-pinned.
SmolMC ≡ vanilla on the wire for intents → the corrected test is green parity.
PROFILE MASK: `enforcesSecureChat` is unobservable on the reference profile
(`reference_server.py:164-165` sets `online-mode=false` +
`enforce-secure-profile=false`) — Track A-only contract; the unz default chain
(true) stays asserted SmolMC-side. ENV rerun policy for the second-hello row is
documented in the witness. One-line throw-site citation nit fixed at integration
per the re-audit recommendation (three doc/comment sites; assertions untouched).
Mutation kill preserved (`mutation-lfc9nib6`). Accepted bytes:
`lifecycle_preplay.rs` sha256 `d515eb5f…` + the doc nit fix.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| LGO-01 | DISCREPANCY | Hello-name boundaries: `StringUtil.isValidPlayerName:76-80` (empty VALID; chars ≤32/≥127 rejected; >16 rejected at decode `ServerboundHelloPacket:14`) + LoginDisconnect genericReason for invalid names (`handleHello:125` ISE) | Stricter charset (non-empty `[A-Za-z0-9_]`, `protocol-777/src/login.rs:58-71`) + silent close; 16-char positive control green | `hello_name_boundaries` |
| LGO-02 | DISCREPANCY | Unexpected custom query in login state → `unexpected_query_response` (`ServerLoginPacketListenerImpl:256-258`; `ServerCommonPacketListenerImpl:40`) | Silent EOF close | `unexpected_custom_query_in_login_state` |
| LGO-03 | DISCREPANCY | Unexpected cookie response in login state → `unexpected_query_response` (`:280-282`) | Silent EOF close | `unexpected_cookie_in_login_state` |
| LGO-04 | DISCREPANCY | Second hello → ISE "Unexpected hello packet" genericReason (`handleHello:124` validState) | Silent EOF close | `second_hello_in_login_state` |
| LGO-05 | DISCREPANCY | Status description = BARE JSON string (`ServerStatus.CODEC:19-21`; `buildServerStatus:1157-1161`; `Component.tryCollapseToString:60-70`) — stock-pinned `"A Minecraft Server"` | Sends `{"text": …}` object | `status_response_field_shape` |
| LGO-06 | DISCREPANCY | `enforcesSecureChat` default TRUE (`enforceSecureProfile:685-689` ∧ `DedicatedServerProperties:175/:59` ∧ `Services.canValidateProfileKeys:32-34`) — profile-masked on reference; Track A-only | Hardcoded `Bool(false)` | `status_enforces_secure_chat_default_is_true` |

## Change-game-mode defects (wave 2, 2026-12-20)

`protocol::packet_gamemode` integrated from gate-1 ACCEPT (automated non-author
review; all nine areas; the slice CORRECTED the coordinator brief from unz —
`ServerboundChangeGameModePacket` exists in 26.3, id 0x05,
`Require(COMMANDS_GAMEMASTER)`, warn-only failure; independently re-derived).
Final: 14 tests (7 scenarios × {smolmc, stock}); smolmc shard-5qa3xajp 5 passed /
2 failed / 7 ignored exit 101; stock shard-fiqiogat 7/7 exit 0; mutation KILLED
(`protocol-777/src/play.rs` GameEvent type byte 3→2, control green, restored
byte-exact `06501001aa…`, post-restore re-run reproduced). Both reds are
message-level DISCREPANCYs, stock-green on the vanilla side. Dedup:
console-triggered equivalents exist in `world/edge_social_tablist.rs` (gate-1 F1:
the brief's novelty phrasing slightly overstated; the candidate doc-block is
accurate); genuinely new: raw-SB trigger, out-of-range/negative ids, >i32 wrap,
both malformed rows — "bytes extra" is asserted nowhere else in the suite.
Accepted bytes: `packet_gamemode.rs` sha256 `59a2311f…`, registration between
`packet_cursor` and `packet_hurt`.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| GMD-01 | DISCREPANCY | VarInt 5th byte high nibble UNCHECKED (`network/VarInt.java:28-43`): `[FF FF FF FF 10]` → `0x10<<28` Java-int wrap → 268435455 → `util/ByIdMap.java:92-94` ZERO → SURVIVAL + full A/I/G/A + `gameMode.survival` feedback | `decode_varint` (`protocol-777/src/lib.rs:47-49`) rejects → VarIntOverflow → `lib.rs:3568-3572` "Failed to decode packet" Disconnect; trace `[]` | `varint_above_i32_wraps_to_survival` (stock passes) |
| GMD-02 | DISCREPANCY | Trailing bytes → `network/PacketDecoder.java:41-44` IOException "…was larger than I expected, found N bytes extra…" → netty `DecoderException(cause)` → `Connection.java:110-139` Internal-Exception kick | Answers with the body-decode reason (`social.rs:285-295`) | `trailing_bytes_disconnect_with_packet_decoder_reason` (stock passes) |

P2 deltas (coordinator, s121): LGO-01..06 + GMD-01/02 fixed in production —
`lifecycle_preplay` 10/10 (6 reds flipped, 4 green parity rows intact),
`packet_gamemode` 7/7 smolmc (both reds flipped). LGO-01: `login_start`
charset is now `StringUtil.isValidPlayerName` (printable 33..=126, EMPTY
valid; >16 still fails at the `readUtf(16)` decode bound) and login faults
deliver a LoginDisconnect before the close (`Connection.exceptionCaught` →
`sendLoginDisconnect`): hello body faults render the DecoderException
packet name, charset faults the handler's ISE reason. LGO-02/03/04: the
login head is an id-dispatching state machine (HELLO → KEY) — custom query
(2)/cookie (4) in any login state → bare `unexpected_query_response`
translation; a second hello → ISE "Unexpected hello packet" genericReason.
LGO-05/06: the server status path collapses the MOTD to a bare JSON string
(`Component.tryCollapseToString` — SmolMC MOTDs are plain text, so the
collapse is total) and `enforcesSecureChat` is the `enforce-secure-profile`
∧ `online-mode` conjunction (new typed properties, default true; LIMIT:
vanilla's third conjunct `canValidateProfileKeys` has no SmolMC
counterpart). The Stage-1 `status_response()` path keeps its pinned object
shape/`false` (network project test). GMD-01: `decode_varint` no longer
rejects a TERMINATED 5th-byte high nibble — it wraps like the Java int
(`[FF FF FF FF 10]` → 268435455 → `ByIdMap` ZERO → SURVIVAL);
unterminated 5-byte varints still overflow (vanilla reads a 6th byte).
The project unit pins are re-pinned to the wrap contract (strengthening,
not weakening); `decode_frame_length` is unaffected (≤3-byte prefix).
GMD-02: the 0x05 arm splits body-decode faults from trailing bytes —
the latter renders the `PacketDecoder` IOException reason via
`social::trailing_bytes` (the SBC-02 cookie precedent). Unledgered
adjacent rows recorded by the P2 scout for a later wave: LOGIN_SECONDS 15s
vs vanilla `MAX_TICKS_BEFORE_LOGIN` 600 ticks ≈ 30s; HANDSHAKE_SECONDS 5s;
trailing-reason class for the other six wired play ids (0x09/0x06/0x0a/
0x0c/0x24/0x26).

## Book-pair defects (wave 2, 2026-12-20)

`protocol::packet_book_chat` integrated from gate-1 ACCEPT (automated non-author
review; all nine areas; wire id 0x3b independently re-derived through the
`GameProtocols` registration order; delete-chat absence confirmed by the
validator's own exhaustive grep). Final: 5 tests, 0 passed / 5 failed exit 101
(shard-uvp1mpcl). Stock DEFERRED with valid rationale: the written_book default
-component definition lives in the JAR datapack, not in `unz/`
(no `unz/data/minecraft/items/`), so the stock precondition cannot be pinned from
`unz/` alone (AUTHORING §1 firewall); the CB contract remains fully unz-cited.
Mutation: author-provided positive control in a throwaway copy (deliberately
wrong always-hand=0 emitter → test 2 KILLED on the hand assertion, tests 1/3
green-able, tests 4/5 unchanged RED; copy removed, main copy hashes verified
unchanged). DELETE-CHAT ABSENCE FINDING: `ClientboundDeleteChatPacket` (0x1f) is
registered in 26.3 but NO server code in unz constructs or sends it → no
server→client wire contract exists; no test authored (a "no 0x1f arrives" assert
would be a forbidden empty-event exclusion, AUTHORING §6). Accepted bytes:
`packet_book_chat.rs` sha256 `5e81c959…` (byte-preserved through the d22c83b
reconcile), registration before `packet_cursor`.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| BOK-01 | MISSING | CB 0x3b `OpenBook(hand)` to the actor only, sole send site `ServerPlayer.openItemGui:1582-1590` gated `has(WRITTEN_BOOK_CONTENT)`; off-hand echoes `hand=1` (`InteractionHand.java:13-20`) | No emitter anywhere (`replication/combat.rs` Action::Use has zero book branches); writable-book control row non-vacuous (fails at its own positive control) | `open_book_written_book_use_sends_open_book_to_actor`, `open_book_off_hand_use_echoes_off_hand`, `open_book_is_not_sent_for_writable_book` |

BOK-01..03 delta (coordinator, s124): fixed in production — packet_book_chat
5/5 red->green (`c4eeab9`). SB 0x18 decode (VAR_INT slot, stringUtf8 pages/
title per `ServerboundEditBookPacket.java:12-26`); `handleEditBook:1108-1127`
hotbar gate (`Inventory.java:118-120`), out-of-gate slot = silent no-op
(BOK-03); titled edit transmutes writable->written in place (`signBook:
1140-1153`; BOK-02); written-book use emits CB 0x3b `OpenBook(hand)` to the
ACTING connection only (`openItemGui:1582-1590`; BOK-01). items:: family
exactly at the s122 baseline (288 fails, zero new/fixed); protocol-777
units 37/37; sign_editor 12/12. LIMIT: the `WRITTEN_BOOK_CONTENT` gate is
represented by the item id.
| BOK-02 | MISSING + DISCREPANCY | SB 0x18 `handleEditBook:1109-1127` → `signBook:1139-1153` transmute to WRITTEN_BOOK + setItem | signBook handler absent AND SmolMC closes the connection on a valid in-gate 0x18 (`play.rs:243` UnexpectedPacket → `lib.rs:3723-3743` malformed close) | `edit_book_with_title_signs_writable_book` |
| BOK-03 | DISCREPANCY | Out-of-gate slot (not `isHotbarSlot` and ≠40) → SILENT no-op (`Inventory.java:118-120` = 0..=8) | SmolMC disconnects on ANY 0x18 regardless of slot | `edit_book_at_non_hotbar_slot_is_silently_ignored` |

## Map-data + tab-list latency defects (wave 2, 2026-12-20)

`protocol::packet_map_tablist` integrated from gate-1 ACCEPT (automated
non-author review; all claims re-derived; convergence invariant verified
NOT-weakened vs the stock-falsified original — the falsification's len-138@t86
tail decodes exactly as the 1×128 column patch from on-demand chunk generation
+ the 16-phase step gate). Final: 5 smolmc tests + 4 stock witnesses;
shard-0bnwr55m 2 passed / 3 failed / 4 ignored exit 101; stock shard-bkt1nrw0
4/4 exit 0 (threads=1). Mutations: M1 `.rev()` order kill (order-blind control),
M2 UPDATE_LISTED mask kill on retry (mask-independent control after the first
attempt's control proved mask-sensitive — honestly recorded). Accepted bytes:
`packet_map_tablist.rs` sha256 `6e839811…`, registration between `packet_hurt`
and `packet_sign_editor`. Dedup precision (gate-1 F3): the explicit `actions ==
0x10` assert largely duplicates the existing period witness's de-facto mask pin;
the real novelty is unsorted login order + late-joiner inclusion + full-frame
consumption. OPEN POLICY QUESTION (needs product decision, AUTHORING §6):
vanilla latency broadcast is GLOBAL (`PlayerList.java:121,513-522`, no dimension
filter) vs SmolMC per-instance fanout (`replication/social.rs:1-7,121-140`) —
cross-dimension recipients are a POLICY/DISCREPANCY candidate; the dimension rig
is `pub(super)`-unreachable from this module. ABSENCE FINDING:
`ClientboundTabListPacket` (0x7d) is registered with ZERO server construction
sites in unz — not authorable as a server-sender test in 26.3.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| MAP-01 | MISSING | Empty-map use transforms the held stack to filled_map with map_id (`EmptyMapItem.use:19-41` → `heldItemTransformedTo` → `ServerPlayerGameMode.useItem:342,356,367`); holder-only 0x34 MapItemData stream per held map (`ServerPlayer.synchronizeSpecialItemUpdates:829-841`, `MapItemSavedData.nextUpdatePacket:526-546`) | Map subsystem wholly absent: SB 0x43 → `link.act` only (`lib.rs:3678-3681`), no map_id producer, no 0x34 emitter (stock witnesses prove the vanilla side exists) | `empty_map_use_transforms_held_stack_to_filled_map_with_map_id`, `map_data_packet_after_empty_map_use_goes_to_holder_only`, `map_fill_stream_converges_to_silence_when_stationary` (all three `::smolmc`; repro filter `vanilla_likeness::protocol::packet_map_tablist::`) |

MAP-01 delta (coordinator, s126): fixed in production — packet_map 9/9
smolmc green at every commit (`e527aec`/`f689f29`/`e8f7fca`; latest
shard-r1676zic) and the itemframe stock witnesses 3/3 ×3 at `e8f7fca`
(shard-omtlds7f / shard-64mmqz7h / shard-sib1hfpp, threads=1) after the
bounded former-holder window fix (f689f29, validator N1: 60-tick window
from the source-derived ≤ ~50-tick bound — arbitrary HoldingPlayer tick
residue survive framing, ServerEntity.java:112 phase + ≤ 4 more fires;
mutation-79hk_6wq holder-only delivery KILLED at the window, sensitivity
preserved). The map subsystem is implemented: empty-map use → filled_map +
map_id (`EmptyMapItem.use:19-41`); holder-self 0x34
(`synchronizeSpecialItemUpdates:829-841`); frame path level-wide broadcast
(`ServerEntity.sendChanges:109-137`) + 50-tick decorations-only resends
(%10 fire × %5 phase, `MapItemSavedData.java:538`); `/summon` Facing NBT
parity (`ItemFrame.java:378`, Direction data2d). Critical-consumer fix:
deliveries > BATCH_BYTES (16384) previously errored in `queue_batch`
(`transport.rs:683-684`) and killed the connection task — the first
full-patch map packet is 16402 B; the critical Packets arm now mirrors the
presence batcher (bounded chunks, oversized sent in place). Mutations 5/5
KILLED at e527aec (map-id start, data2d identity, isInsideMap gate, resend
disable, 49/50 period — xbgw9or7/rir8sufb/nt9okaye/5kpgyuyp/l9raog1x).
New rows: `fixed_frame_rejects_map_insertion` (`ItemFrame.java:389-390`
PASS gate) + the SmolMC-only 50-tick period assertion. Open notes
(validator, documented not fixed): D6 boundary/rotation coverage, D8
`send_packets` duplication, D9 count>1 branch, D10 data2d out-of-range
conflation, D11 prune latency. Final-review residuals (validator ACCEPT,
non-blocking): the fixed-frame scenario's `Backend::Stock` arm is
unreachable dead code and will rot; per-player `HoldingPlayer.tick` phase
is unmodelled (SmolMC aligns members on one counter, so the 50-tick period
is asserted SmolMC-only — stock cadence stays structure-only by design);
a fixed *occupied* frame can still rotate on SmolMC outside the map
branch (pre-existing). Campaign tally: **44/44** protocol defect IDs
closed (s107–s122: 37; s123–s126: 7).

## Bundle wire + selection defects (wave 2, 2026-12-20)

`protocol::packet_bundle` integrated from gate-1 ACCEPT (automated non-author
review; all nine areas). LIVE-VS-LEGACY RESOLVED from unz: the bundle packet
itself is SERVER-SIDE-ONLY (`PacketBundleUnpacker` outbound-only,
`Connection.java:244-249`); the wire contract is delimiter-framed pairing
(`BundlerInfo.unbundlePacket` = exactly two delimiters per bundle; datagen has
no `minecraft:bundle` id, `derive.py:55-56`). Final: 8 tests (4 scenarios ×
{smolmc, stock}); smolmc shard-olukn9kc 0 passed / 4 failed / 4 ignored exit
101; stock 4/4 exit 0 (threads=1) — the ENTIRE expectation chain (component
fixture syntax, SB-select → drop order) live-validated: SmolMC red on all four,
vanilla green on all four (discriminating). Mutations: throwaway copy, both
KILLED (expected-order flip rejected by live vanilla itself; `pairs.len()` 2→3
rejected), sources restored byte-exact `ff85aaa5…`. Gate-1 findings non-
blocking: F1 citation line-drift (every method-level cite real, behavior
re-derives correctly), F2 `randomly=false` note (conclusion holds), F3 overlay
captured the concurrent lane's uncommitted `combat.rs` — explicit-path staging
excludes it from this slice. Accepted bytes: `packet_bundle.rs` sha256
`ff85aaa5…`, registration between `packet_book_chat` and `packet_cursor`.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| BUN-01 | MISSING | Delimiter-framed pairing: exactly two `ClientboundBundleDelimiterPacket` (id 0x00, zero payload) per bundle around the sub-packets (`BundlerInfo.unbundlePacket:18-29`, `ServerEntity.addPairing:322-329`); inherited red root cause | Zero delimiter send sites in `replication/` — AddEntity+EntityData sent with no framing; same root cause as inherited `state_transitions` pairing red (test-gtewu1av) | `bundle_wire_form_is_delimiter_framing_pairing` |
| BUN-02 | MISSING (setup mask) | SB-select → throw chain: `handleBundleItemSelectedPacket:594-598` → `setSelectedBundleItemIndex:371-378` → `Mutable.toggleSelectedItem:287-289`/`removeOne:295-306` → `BundleItem.onUseTick:260-271` (drop at remaining==200, then <190 && even → 188); selected-first / default stone-first / toggle-off stone-first | `bundle_contents` unrepresentable: `components::validate` has no arm (ty 52 → default `Err(UnexpectedPacket)`, `components.rs:799`) — documented setup mask, red by design; stock carries the real chain (4/4 green) | `bundle_throw_drops_selected_item_first`, `bundle_throw_without_selection_drops_template_order`, `bundle_reselect_same_index_toggles_selection_off` (all three `::smolmc`; stock twins `::stock`) |

BUN-01..02 delta (coordinator, s125): fixed in production — packet_bundle
4/4 red->green + bundle_selection_bounds red->green + BONUS FLIP
state_transitions::entity_pairing_wraps_add_entity_and_metadata_in_bundle_
delimiter red->green (`d58556c`). Delimiter framing (0x00 zero-payload)
around pairing bundles (`BundlerInfo.unbundlePacket:18-29`,
`ServerEntity.addPairing:322-329` + `sendPairingData:331-379`; the
player-pairing pump mirrors at mount — LIMIT: not rebuilt fresh per
pairing); bundle_contents component arm (ty 52, `BundleContents.java:
39-44`); SB select (0x03) bounds (-1 → decode-failure disconnect; slot
outside the 46 menu slots = silent no-op) + toggle semantics
(`Mutable.toggleSelectedItem:277-279`); use arms a 200-tick use
(`BundleItem.use:166-170`) dropping one template per `onUseTick:260-271`
(selected-first, 40-tick pickup delay). edge_chunks_track /
edge_session_misc zero new failures; the three pairing CONTENT tests stay
red — JOIN-04 starter-kit POLICY (documented, not weakened).

## Player-abilities SB defects (wave 2, 2026-12-20)

`protocol::packet_sb_abilities` integrated from gate-1 ACCEPT (automated
non-author review; all areas; wire contract independently re-derived through
the `GameProtocols` chain — 0x28, 1-byte payload, `isFlying = bit & 2`, other
bits ignored). Final: 4 tests (2 scenarios × {smolmc, stock}); smolmc
shard-gqo3x_li 0 passed / 2 failed / 2 ignored exit 101; stock shard-dfmdvcqq
2/2 exit 0 (threads=1). Negative control (throwaway): permissive `play.rs`
0x28 decode flips the matrix red GREEN (test-7vd7ud13) while the truncated red
STAYS RED (test-ds04ai6i) → the two reds are independent faults. Post-acceptance
delta: gate-1 F1 comment-only correction at the pre-freeze ordering comment
(refuted mechanism claim replaced; no assertion depends on it) — original
bytes `92edec0d…`. HARNESS FINDING (reusable): on frozen stock servers
`tickConnection` runs UNGATED (`MinecraftServer.tickChildren:1234`; only the
world tick is `runsNormally()`-gated), so real-time counters (fly-kick
`aboveGroundTickCount`, threshold exactly 80) keep advancing during freeze —
hover-liveness witnesses must assert kick REASON, not tick index. Accepted
bytes: registration after `packet_map_tablist` (alphabetical at 4e56c0e).

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| SBA-01 | DISCREPANCY | `ServerboundPlayerAbilitiesPacket.java:12,19-23`: one byte, `isFlying = (bitfield & 2) != 0`, bits 0/2-7 IGNORED (no validation); handler `ServerGamePacketListenerImpl.java:2402-2405` `flying = isFlying && mayfly`, no reply | `play.rs:152-158` rejects non-FLAG bits (`flags & !2 != 0` → `UnexpectedPacket`) → row S01 `[0x28,0x01]` closes the connection; row S00 (0x00) passes → non-vacuous | `sb_abilities_bitfield_other_bits_are_ignored::smolmc` |
| SBA-02 | MISSING | Truncated 0x28 (0-byte payload) → bare `readByte` fails → `IdDispatchCodec.decode:27-45` wraps DecoderException → `Connection.exceptionCaught:110-153` sends `ClientboundDisconnectPacket` with `genericReason("Internal Exception: …Failed to decode packet 'serverbound/minecraft:player_abilities'")` (stock-witnessed live) | Bare EOF close, NO Disconnect packet (PLY-01/CFG-03 class) | `sb_abilities_truncated_disconnects_with_decode_failure::smolmc` |

## SB ignore-path defects (wave 2, 2026-12-20)

`protocol::packet_sb_ignore_paths` integrated from gate-1 ACCEPT (automated
non-author review; all claims re-derived — 0x14/0x35 ids recounted through the
registration chain, wire layouts, crafter-only + spectator handler gate, gap
sites; scout hypotheses (a) containerId = plain VarInt and (b) `UnexpectedPacket`
→ bare close CONFIRMED; furnace hypothesis stays falsified). Final: 15 tests
(7 scenarios × {smolmc, stock} + 1 stock-only); smolmc shard-as3iwall 0 passed /
7 failed / 8 ignored exit 101; stock probe-ns9cw3xf 8/8 then shard-9qwb7gra 8/8
exit 0 (threads=2) — beacon-menu-open no-payment fixture live-validated with an
asserted positive precondition. Negative controls author-provided (throwaway
deleted; reasoning source-verified sound): production `Ignored`-arm mutation
isolates the missing-arm defect from the independent no-reason-packet divergence;
test-byte mutation kills the stock greens vs live 26.3. Post-acceptance deltas:
gate-1 F1–F3 doc fixes (MOB_EFFECTS 41→40 entries; BeaconMenu 155-172→155-173;
lib.rs 3875→3876) — original bytes `dd2d0cf3…`. Accepted bytes: registration
after `packet_sb_abilities` (alphabetical).

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| SBI-01 | MISSING | Registered SB ids whose handlers silently no-op on menu-gate failure keep the connection: `handleSetBeaconPacket:841-858` (BeaconMenu closed → no-op; open + no payment → `multiplayer.disconnect.generic`), `handleContainerSlotStateChanged:1191-1209` (crafter-only + spectator gate, never disconnects); decode faults → `genericReason(…Failed to decode packet…)` Disconnect | No arms for 0x35/0x14 → `play::decode` error → `lib.rs:3876-3898` `UnexpectedPacket` → bare CLOSE, no reason packet (5 ignore rows + 2 fault rows red; stock 8/8 green proves the vanilla side) | `set_beacon_menu_closed_absent_effects`, `set_beacon_menu_closed_valid_effects`, `set_beacon_invalid_effect_id_fails_decode`, `slot_state_wrong_container_id`, `slot_state_inventory_menu_id`, `slot_state_spectator`, `slot_state_truncated_body` (all `_smolmc`; `_stock` twins + stock-only `set_beacon_menu_open_without_payment_disconnects_generic_stock`) |

## Intention hostname boundaries + trailing bytes (residual R2, wave 2, 2026-12-21)

`protocol::lifecycle_preplay` PURELY ADDITIVE extension (first 1076 lines
byte-identical; gate-1 ACCEPT areas 1–8, area-9 REJECT resolved by the F3
declaration added below). Track A raw bytes via `Service::handle`, pre-auth.
Final: 3 tests (hostname boundary 6 fault + 3 accept rows; trailing bytes;
stock witness); smolmc shard-9qb46x66 4 passed / 6 failed / 2 ignored exit
101 — BOTH NEW TESTS PASS (green parity; the 6 reds are the inherited
LGO-01–06 group, reproduced on the pristine base by name+message, shard-
jza4sg1p); stock shard-c4snx7x7 1/1 exit 0 pins silent-close faults,
boundary-accept StatusResponse (id 0), and the open control on live vanilla.
Mutation KILLED (mutation-t8puhyvd): `protocol-777/src/lib.rs:107`
`string(255)→string(256)` off-by-one → exactly the three unit-limit rows flip
to open connections; control passes; source restored (`b2cd36e9…`).
NON-DIVERGENCE: vanilla's `disconnect.genericReason` never reaches the wire at
INTENTION stage (outbound is still `UnconfiguredPipelineHandler.Outbound` →
EncoderException → double-fault → silent close); SmolMC's silent close agrees.
Post-acceptance deltas: gate-1 F2 wording fix (the 256-unit parenthetical
belongs to the 256×界 row) — original bytes `c9fb1d74…`, amended (re-audit
ACCEPT) `dbb2185d…`. Accepted bytes:
`lifecycle_preplay.rs` (additive, no mod-line change).

Source contract (validator re-derived): `ClientIntentionPacket.java:13-15`
varint protocol + `readUtf(255)` host + ushort port + varint intent;
`Utf8String.read(source,255)` reject order (:17-18 bytes > 765 → :19-20
negative → :24-25 declared > available → :30-33 UTF-16 units > 255);
`IdDispatchCodec.decode:33-41` + `PacketDecoder.decode:28-36` pre-dispatch
(no protocol swap, no login setup); trailing `PacketDecoder.java:41-44`.
SmolMC: `protocol-777/src/lib.rs:106-119,140-146,162-179` (`string(255)`:
bytes limit 765, UTF-8 validation, UTF-16 unit limit; `finish()` TrailingBytes)
→ `sessions/src/lib.rs:83-85,1999-2007` malformed → `network/src/lib.rs:320-336`
task drop → silent close.

Open questions / uncovered:
- Vanilla's fault reason text is server-log-only at this stage; not
  wire-observable, not asserted.
- Invalid-UTF-8 host rows: vanilla lenient `toString` vs SmolMC strict
  `from_utf8` — needs a `ByteBuf.toString` semantics trace first; left
  uncovered.
- Host-content effects unobservable by design (fault precedes `handleIntention`;
  both backends discard the host).
- Netty autoRead / terminal-swap internals: not wire-visible pre-auth (no
  observable surface on either backend); declared uncovered (gate-1 F3).

## Saved-position restore defects (wave 3, 2026-12-21)

`protocol::saved_position` integrated from gate-1 with doc-only correction
(automated non-author review; contract claims 1–5/7/9/10 ACCEPT; dedup record
F1 corrected — the slice DUPLICATES `WLD-edge_dims-01` root cause and is
cross-linked below; incremental coverage = client-driven walk + watcher
AddEntity proof + latest-pose ordering + exact-float rotation; F2 vestigial
asserts marked). Final: 4 tests (2 scenarios × {smolmc, stock}); smolmc
shard-i7r1ba9x 0 passed / 2 failed / 2 ignored exit 101; stock shard-g4ckseuz
2/2 exit 0 (real `Stock::restart` saves on live vanilla, `--ignored
--test-threads=1`). Negative control (throwaway, removed): probe restore
turned both SmolMC tests GREEN (test-lbeelpjj, test-y4jk8ab_) on unmodified
test bytes. Post-acceptance deltas: gate-1 F1 dedup cross-reference + F2
vestigial-assert marks — original bytes `c490f764…`, corrected (re-audit
ACCEPT) `fef5a540…`; registration `mod.rs` `5b12ae38…` byte-identical at
commit. Harness traps found
while tracing (fixed in-slice, recorded for reuse): vanilla accepts ONE
position packet per client tick (second pre-`ClientboundClientTickEnd`
disconnects, SGPLI:1229-1234 cleared :2509-2518 — multi-hop walks pair each
move with `out::client_tick_end()`); player-player AddEntity pairing is
world-tick driven (ChunkMap.tick ← ServerLevel.tick:387 — frozen stock needs
`step`, not quiet). Accepted bytes: registration after `packet_sign_editor`.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| SP-01 | MISSING | Rejoin after restart delivers the saved pose as the first `ClientboundPlayerPositionPacket` (`PrepareSpawnTask.java:55-71,241` + `PlayerList.java:188`); DUPLICATES `WLD-edge_dims-01` (same root cause, `/tp`-setup variant, recorded in `areas/world-edge_dims.md`) | Rejoin teleport is `([0.5, 64.0, 0.5], 0.0, 0.0)` — the arena spawn; the world save has no live-position field (`PlayerSave`, `SavedPlayerState`), and join assigns `spawn_at(config.spawn)` (`lib.rs:2357,2462`) | `saved_position_and_rotation_restore_on_rejoin_smolmc`, `latest_position_before_restart_is_the_restored_one_smolmc`; repro filter `vanilla_likeness::protocol::saved_position::` |

SP-01 delta (coordinator, s123): fixed in production — saved_position 2/2
red->green (`80537b9`). SavedPlayerState gains live_pose (pos/yaw/pitch)
captured from the server-authoritative PlayerCell pose at checkpoint/
disconnect; world save V10 (SMOLWS10); join resolves the saved pose before
the join head (snapTo-equivalent + MoveCheck first_good) and the first
teleport carries it (`PrepareSpawnTask:55-71,235-242`). Bonus flip:
WLD-edge_dims-01 position_and_rotation_persist_across_rejoin red->green
(same root cause). check_world_save.py passes; world_save units 2/2.
LIMIT: the saved-Dimension branch is unmodelled (single-world save).

## Play-ping echo defects (wave 3, 2026-12-21)

`protocol::packet_sb_ping` integrated from gate-1 ACCEPT (automated non-author
review; all 8 areas; validator INDEPENDENTLY reproduced execution on the exact
bytes — shard-tpeqzcm3 smolmc 0p/2f/2i + shard-fu3fst7w stock 2/2 exit 0;
sole play-side pong send site AND zero `ClientboundPingPacket` server send
sites verified by exhaustive grep). Final: 4 tests (2 scenarios × {smolmc,
stock}); smolmc shard-xxnh_8bj 0 passed / 2 failed / 2 ignored exit 101; stock
shard-9qzc9ka5 2/2 exit 0. Negative controls author-provided (throwaway N1:
minimal correct handler → both GREEN = genuine MISSING; N2: +1 mutant → both
RED = value sensitivity; records deleted, reasoning source-audited + stock-
green corroborated — formal mutation kill DEFERRED with no production arm to
mutate, rerun trigger = a 0x26 implementation slice; cursor/sign precedent).
ABSENCE RECORD: CB `ClientboundPingPacket` (0x3e) has zero server construction
sites in unz → the optional "no pong arrives" negative row is a forbidden
empty-event exclusion (§6) and was skipped with evidence. Three no-severity
nits logged (doc line-cite 75-82→76-83; incomplete pre-dispatch arm
enumeration; hand-rolled frame vs existing `out::ping_request`). Accepted
bytes: `packet_sb_ping.rs` sha256 `4cdf90e5…`, registration between
`packet_sb_ignore_paths` and `packet_sign_editor`.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| SBP-01 | MISSING | SB 0x26 `[0x26][BE i64]` → unconditional `ClientboundPongResponsePacket(time)` echo to the same connection (SGPLI:2074-2077, sole play-side pong site); connection kept | No 0x26 arm in any SB layer (pre-dispatch lib.rs:3974-4204, pvp.rs:104-295, play.rs:243) → bare close with NO disconnect packet (lib.rs:4252-4274); no CB 0x3f encoder in protocol-777 (only STATUS pong() lib.rs:232); stock witnesses green prove the vanilla side | `ping_interleaved_with_status_moves_keeps_exact_pong_order`, `ping_echoes_across_bounded_idle_window` (both `_smolmc`; `_stock` twins) |

## ItemFrame map-data defects (wave 3, 2026-12-21)

`protocol::packet_map_itemframe` integrated from gate-1 ACCEPT (automated
non-author review; all 9 areas; source-first reconstruction from unz/ before
candidate; every cite re-derived — ChunkMap call site 1366-1368, Direction
enum :34, values confirmed). Final: 6 tests (3 scenarios × {smolmc,
stock}); smolmc shard-2kh9cq0d 0 passed / 3 failed / 3 ignored exit 101 —
ALL reds at the predicted setup mask ("holder-self MapItemData after the use
not reached within 10 ticks", harness/backend.rs:276) = EXPECTED-MISSING
behind `MAP-01` (map subsystem wholly absent: SB 0x1a/0x43 act-only, no 0x34
emitter, hang_flags never parses map_id) — NO new defect id. Stock
shard-igh7ig7m 3/3 exit 0 threads=1 92.4s (live vanilla; non-vacuous named
ok lines). Negative control (throwaway, deleted): helper mutation
`kind: 1→0` → stock broadcast RED (:482) + resend RED (:805, tick-84 resend
fired) + outside-area GREEN (specificity), shard-mlicl93f. Cadence mechanism
PROVEN and recorded as HARNESS FINDING in the module header: frozen stock
servers emit map decorations PER MAIN-LOOP ITERATION (wall clock) —
`ServerLevel.tick:387` calls `chunkSource.tick(haveTime, true)` OUTSIDE the
`runs` gate and `MinecraftServer.runServer`'s 20 Hz loop runs ungated, so the
`% 10` gate (ServerEntity.java:112) counts wall-clock iterations; the
source-derived 10×5 = 50-tick decoration period is a normally-ticking-world
claim, recorded as OPEN QUESTION, no periodicity asserted. The falsified
cadence-name test was renamed to `…_resend_invariants` (removed assertions
are precisely the falsified ones — verified against diag copy + pre-rename
stock run shard-0cg1219e). D5 "len=24" resolved as a diag display artifact
(`.min(24)` clamp). Post-acceptance deltas (gate-1 F1/F2 citation nits,
comment/message-label only — no assertion-text change, no re-audit):
lib.rs act-arm cite → snapshot :3831-3834 / main :4219-4222; setColor
caller cite corrected (`MapItem.update:192` updateColor repaint; setColor
callers = loot-only renderBiomePreviewMap:287 + client-side
MapPatch.applyToMap:610). Accepted bytes: original `bd386785…` → corrected
`8ce0063e…`; registration before `packet_map_tablist`; diag copy KEPT as
evidence (/tmp/vl-work/prot-itemframe-diag, source-only).

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| (behind MAP-01) | MISSING (setup masks) | Framed map → dimension-wide 0x34 stream with full first patch + decorations-only resends (ServerEntity.java:111-137, MapItemSavedData tickCarriedBy/nextUpdatePacket) | Fixture unreachable on SmolMC transport (map subsystem absent — MAP-01); stock witnesses carry the vanilla proof | `framed_map_broadcast_reaches_every_player_in_the_level`, `framed_map_outside_map_area_sends_no_decoration`, `framed_map_decoration_stream_resend_invariants` (both `_smolmc`/`_stock`); repro filter `vanilla_likeness::protocol::packet_map_itemframe::` |

ItemFrame delta (coordinator, s126): the three rows behind MAP-01 are
GREEN on SmolMC (see the MAP-01 delta in the wave-2 section) — the setup
masks recorded at integration are retired. Stock: 3/3 in wave-3; the s126
re-run exposed the immediate former-holder check (simultaneity vanilla
does not guarantee) — fixed with bounded 60-tick `until` windows in both
scenarios plus strengthened outside-area A-side asserts (whole-frame
decode, mapId/scale/locked; f689f29 + e8f7fca), 3/3 ×3 at e8f7fca. The
fixed-frame PASS gate gained its mutant (mutation-5iu4wxn9, `hang_fixed`
disabled → KILLED) and a committed non-vacuous row
(`fixed_frame_rejects_map_insertion`). Mutation battery 7/7 KILLED
(xbgw9or7, rir8sufb, nt9okaye, 5kpgyuyp, l9raog1x, 79hk_6wq,
5iu4wxn9). Validator final: production ACCEPT; automated review, not
human review.

## SB ignore-path extension defects (wave 3, 2026-12-21)

`protocol::packet_sb_ignore_paths_ext` integrated from gate-1 ACCEPT (automated
non-author review; all 8 areas; source-first unz reconstruction; all 12 handler
cites re-derived; all three SCOUT corrections CONFIRMED from unz — 0x3f absent
= `[0x3f][0x00]` (OPTIONAL_VAR_INT ix==0→empty), 0x44 NO payload flag byte
(optionalTagCodec = readNbt direct), 0x02 pos = ONE packed long; H2 resolved
cross-area — world `spectator_action_camera` proves SetCamera CB). Final: 34
tests (17 scenarios × {smolmc, stock}); smolmc shard-gt50hbn1 0 passed / 17
failed / 17 ignored exit 101 — ALL reds at intended assertions (16× :233
"must NOT close the connection", 1× :467 truncated-fault reason equality),
ZERO setup masks; stock shard-onu1of_k 17/17 exit 0 threads=2 152.6s
(non-vacuous named ok lines). Controls: B = test-byte mutation KILLED
(mutation-e52caony — target failed at :467 with mutated expectation visible;
record-keeping note F-2: tool status "incomplete" because the plan's marker
literal differs from the actual assert message; kill semantics unambiguous);
A = production Ignored-arm throwaway (all 17 pass assertions 1–2, every failure
moves to the liveness step → baseline red is precisely the missing-arm defect;
residual = independent no-reason-packet divergence, implementation-slice
territory; reverted byte-exact, throwaway deleted). Post-acceptance delta
(gate-1 F-1, doc-cite only): DedicatedServer DOES override
`getServerResourcePack` (DedicatedServer.java:861-863 →
serverResourcePackInfo:189 from resource-pack* props) — conclusion unaffected
(reference profile sets no property → DECLINED no-op); original `19ff2dd3…` →
corrected `e5a603a9…`. Accepted bytes: registration strictly alphabetical
between `packet_sb_ignore_paths` and `packet_sb_ping`.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| SBI-02 | MISSING ×17 | 12 registered SB ids silently no-op on gate failure, connection kept (handlers per coverage row); truncated body → `disconnect.genericReason[Internal Exception: …Failed to decode packet 'serverbound/minecraft:<id>']` (IdDispatchCodec.java:27-45 + Connection.java:110-122) | No arm for any of the 12 ids in the three SB layers → bare close with NO disconnect packet (16 ignore rows); fault row: no reason packet at all (1 row) | 17 `_smolmc` rows (e.g. `custom_click_action_no_payload_ignored`, `seen_advancements_closed_screen_ignored`, `custom_click_action_truncated_body_smolmc`); repro filter `vanilla_likeness::protocol::packet_sb_ignore_paths_ext::` |

## SB cookie response defects (wave 3, 2026-12-21)

`protocol::packet_sb_cookie` integrated from gate-1 REJECT (conditional) →
fix → re-audit ACCEPT (automated non-author review; F1 MODERATE-HIGH row-level
REJECT: over-5120 row VarInt mis-encoded `[0xC1,0x28]`=5185 ≠ declared 5121,
corrected `[0x81,0x28]`=5121 — threshold pair now pins exactly 5120/5121 and
the DETECTS off-by-one claim is byte-true; witness re-run shard-v0j_id0z:
stock 1/1 exit 0 on the TRUE boundary, smolmc red unchanged; F2 SBC-02 wording
refined; F3 config-stage relabel; F4 VarInt-wrap reword; F5 unused import
removed; diff = exactly five fix regions, verified by full-content comparison).
Final: 16 tests (8 scenarios × {smolmc, stock}); smolmc shard-88fpy4b8 0
passed / 8 failed / 8 ignored exit 101 — every red `left: []` vs the exact
vanilla reason; stock shard-x8zekfcc 8/8 exit 0 threads=2 (probe-mpltapiz
screened empty-key first). Negative control (throwaway `prot-cookie-negctl`,
KEPT as audit evidence — mut-run.log + hash files; mutant production absent
from both copies): 4 handler rows FLIPPED to pass; 4 fault rows stay red
(mutant emits the handler reason where they demand the decode-fault class —
honest unmutated gap, fault-class rendering); reverted byte-exact. Dedup: the
plain handler row (key `vl:cookie`, null + `[1,2,3]`) already exists as
`world::edge_waudit_net_handlers::unexpected_cookie_response_disconnects`
(sender-only reason; the new only-sender row adds a healthy watcher); login-
stage cookie is LGO-03; 0x14/0x35 ignore class is `packet_sb_ignore_paths`.
Zero server-side `ClientboundCookieRequestPacket` send sites in this build —
rows are raw-byte contract tests (handler purely defensive), recorded.
Accepted bytes: original `fcf949e2…` → corrected (re-audit ACCEPT)
`14c644ef…`; registration after `packet_sb_abilities`.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| SBC-01 | MISSING | Unconditional Disconnect `multiplayer.disconnect.unexpected_query_response` + close for ANY valid play-stage cookie_response (`SCPLI:118-121`, `:40`, `:186-199`), including empty key (`Identifier.isValidPath("")` true, `Identifier.java:243-251`), 5120-byte payload, and after a benign `client_tick_end` (`SGPLI:2510-2516`) | Connection closes BARE — no Disconnect packet at all (`left: []` in every red) | `cookie_empty_key_disconnects_smolmc`, `cookie_after_tick_end_ordering_smolmc`, `cookie_payload_at_5120_disconnects_smolmc`, `cookie_disconnects_only_sender_smolmc`; repro filter `vanilla_likeness::protocol::packet_sb_cookie::` |
| SBC-02 | MISSING | Body-decode faults on 0x15 (truncated frame; identifier with invalid path char `Identifier.java:283-289`; payload size > 5120) render `disconnect.genericReason[Internal Exception: io.netty.handler.codec.DecoderException: Failed to decode packet 'serverbound/minecraft:cookie_response']` (`IdDispatchCodec.java:33-40` + `Connection.java:122`); trailing bytes render the `PacketDecoder.java:44` IOException text | Bare close with NO reason packet. Refinement (gate-1 F2): `protocol-777` has zero fault rendering (grep-confirmed), but the SESSION layer does wire `social::decode_failure` (`social.rs:285-295`) for six NON-cookie ids (`lib.rs:3978, 4039, 4048, 4094, 4125, 4159` — chat, chat_ack, chat_session_update, change_game_mode, client_command, pick_item_from_block); 0x15's path is UNWIRED → MISSING class holds (empirically all 4 fault reds `left: []`) | `cookie_truncated_body_fails_decode_smolmc`, `cookie_invalid_key_fails_decode_smolmc`, `cookie_payload_over_5120_fails_decode_smolmc`, `cookie_trailing_bytes_fails_packet_decoder_smolmc` |

## Hurt-animation F6 extension defects (wave 3, 2026-12-21)

`protocol::packet_hurt` F6 extension integrated from gate-1 ACCEPT (automated
non-author review; all 9 areas; source-first unz reconstruction — yaw window
re-derived by hand from `dealDefaultKnockback` :1380-1400 + `indicateDamage`
:2312-2315 + `getMovementToShoot` spread, atan2 ∈ [−95.0705°, −92.9632°],
constants widened 2e-4° in the correct directions). Final: 13 tests (8 existing
byte-identical + 2 F6 scenarios × {smolmc, stock}); smolmc shard-qfc5biih 9
passed / 1 failed / 3 ignored exit 101 — sole red = projectile yaw :678
"vanilla yaw window [-95.0707, -92.963] … got 0" = **HRT-01 DISCREPANCY**
(`replication/combat.rs` unattributed branch hardcodes `hurt_yaw = 0.` vs
vanilla `indicateDamage(−dx,−dz)`; s71 fixed knockback direction only —
committed-tree shard settles any s74 impact; production's own arrow velocity
(0.2093, 0, 2.9927) ⇒ vanilla yaw ≈ −93.96 INSIDE the window); stock
shard-pvcdc8tb 3/3 exit 0 threads=1 (derivation independently confirmed;
regen-flake did NOT reproduce). Controls: non-vacuity flip PASS (widened window
admits 0 — red is solely the yaw value) + PRODUCTION-GATE MUTATION KILLED
(mutation-b7csupsc, gameplay.rs `>= 10` → `< 10`, matched behavioral assertion,
control passes, source restored). TEST-BUG fixes (never weakenings): Equipment
self-exclusion re-target (ChunkMap.updatePlayer:1605-1606; witness = presence at
tracker V, self-exclusion pinned by existing items/hands.rs — not duplicated) +
E2 attribute lag (modifiers register per ENTITY tick, detectEquipmentUpdates
:2943/:3139-3146 → v3 detect-tick witness gate; FIFO-batch reliance replaced).
HARNESS FINDINGS: quiet() free-runs PLAYER ticks via ungated tickConnection
(MinecraftServer:1234/:1274-1276 → ServerPlayer.tick:669-671 cooldown decrement)
while receipt stamps = WORLD ticks — second mechanism of the frozen-stock
ungated family; per-step ≥150 ms ≈ 3 player ticks. Motion-sign NON-DIVERGENCE
cited (.agent-state/SCOUT_PROTOCOL_RESIDUAL.md §3). Post-acceptance delta
(gate-1 F-1, doc-only — WHY band arithmetic: partial sync = base − damage_2 +
1.0; regen bases need ticker ≥ 3/≥ 4, unreachable in-window): original
`2a709b86…` → corrected `a9bd3826…`; registration unchanged (pre-existing).

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| HRT-01 | DISCREPANCY | Arrow-hit HurtAnimation yaw = `Mth.atan2(−dz,−dx)`-derived from the projectile's launch deltaMovement (`LivingEntity.dealDefaultKnockback:1385-1389` + `ServerPlayer.indicateDamage:2312-2315`; window [−95.0707, −92.963] for the fixture geometry) | Unattributed-branch `hurt_yaw = 0.` hardcoded (`replication/combat.rs` `finish_damage(…, None)` path; s71 fixed knockback direction, not the attribution) — red at the yaw-window assertion | `hurt_animation_projectile_arrow_minus_delta_movement` (`_smolmc` + `_stock` twin green); repro filter `vanilla_likeness::protocol::packet_hurt::` |

## Adv-mode decode-fault defects (wave 3, 2026-12-21)

`protocol::packet_sb_adv_mode` integrated from gate-1 ACCEPT (automated
non-author review; all 10 claims re-derived from unz/ — wire contracts incl.
the SINGLE BE i64 pos correction (BlockPos.asLong, Y at offset 0; the scout's
three-varint gloss falsified), readEnum no-bounds AIOOBE branch, fault
rendering chain, gate conjuncts; covered-by-world honesty verified across the
three world files pinning both gate conjuncts for both ids). Final: 7 tests
(3 fault scenarios × {smolmc, stock} + 1 encoder self-check); smolmc
shard-a2ulvy9u 1 passed / 3 failed / 3 ignored exit 101 — 3 reds MISSING
bare-close `left: []` at :173 (ADV-01, same root class as PLY-01/SBI-01);
stock shard-e08jwnte 3/3 exit 0 threads=1 (exact genericReason strings
live-verified). Self-check non-vacuity EMPIRICALLY proven: shard-7evwfql_
(self-check FAILED at :327 on the author's wrong Y-offset constant; passes on
final bytes). Controls N1/N2 (throwaway, deleted; logs retained): N1 minimal
correct handler → all 3 flip GREEN (genuine MISSING, satisfiable); N2
permissive arm → all 3 stay RED with a DIFFERENT failure mode (until-timeout —
the permissive arm accepts faulted frames without decoding) = the rows demand
the fault-disconnect CONTRACT, not mere arm presence. Formal mutation DEFERRED
(no production arm; precedent sb-ping/cursor/sign; rerun trigger = a 0x37/0x38
implementation slice). Gate matrix / silent paths / success+data-sync
declared covered-by-world (edge_waudit_net_rules, edge_waudit_res_minecart,
edge_wres_perm_handlers). F-3 cosmetic nit recorded, NOT fixed (integration
reproduces the reviewed bytes exactly): candidate :189/:249 say
"ReaderIndexOutOfBounds"; netty's actual throw is the IndexOutOfBounds…
subclass — immaterial (cause class not rendered; exact string stock-verified).
Accepted bytes: `packet_sb_adv_mode.rs` sha256 `ba90752c…` (unchanged at
integration), registration between `packet_sb_abilities` and
`packet_sb_cookie`.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| ADV-01 | MISSING | Decode faults on 0x37/0x38 (truncated body; mode ordinal > 2 → readEnum AIOOBE) render `disconnect.genericReason[Internal Exception: …DecoderException: Failed to decode packet 'serverbound/minecraft:set_command_block'|'set_command_minecart']` (IdDispatchCodec.java:27-45 → Connection.java:110-122) + close | No arm for 0x37/0x38 in any SB layer → bare close with NO Disconnect packet (`left: []`) | `set_command_block_truncated_body_fails_decode`, `set_command_minecart_truncated_body_fails_decode`, `set_command_block_mode_ordinal_above_range_fails_decode` (all `_smolmc`; `_stock` twins green); repro filter `vanilla_likeness::protocol::packet_sb_adv_mode::` |

## Signed-chat-command defects (wave 3, 2026-12-21)

`protocol::packet_sb_signed_command` integrated from gate-1 ACCEPT — all four
gates (automated non-author review; source-first unz reconstruction; H3
DETERMINABLE — the valid path executes on the reference profile because the
`enforceSecureProfile` gate exists only on the 0x07 path and `/list` has zero
SignedArgument-typed nodes, verified doubly via MessageArgument/ListPlayersCommand).
Final: 12 tests (6 scenarios × {smolmc, stock}); smolmc shard-g2xzyhtu 0
passed / 6 failed / 6 ignored exit 101 — ALL reds ONE root cause (0x08 entry
absent → bare close, no reason packet); stock shard-h_g_uwv_ 6/6 exit 0
threads=2 41.58s (all six named ok — incl. the checksum-1 equality-branch
valid row proving `/list` execution + `commands.list.players` on the wire, and
the exact genericReason rendering for the truncated row). Negative control
(throwaway, deleted; logs retained mut-negative-control.log/mut-pre-hashes.txt):
minimal arm-addition (ChatValidationFailed + 0x08 arm + Disconnect key +
lib.rs mapping) → 4 negative rows flip GREEN; valid + truncated stay RED on
DIFFERENT observables (class-specific specificity audited — the mutant
implements only the validation-disconnect observable). Validator's gates 2-3
were PENDING on a missed log search; coordinator located the intact run dirs
and the validator re-verified them in full (counts, first-messages, panic
lines, overlay bytes, lib.rs pre-hash corroboration). Dedup: checksum-0
IGNORE_CHECKSUM + signature-mismatch covered-by-world (edge_waudit_net_handlers
:723-764, pre-existing red same root); 0x09 validator path disjoint; truncated
row mirrors the 0x14/0x35 convention with a distinct reason string. H3-adjacent
uncovered (declared): re-ack throw (needs server-sent signed chat — unreachable
offline), signature-material depth, 0x0a reset interaction, keepalive mask.
Cosmetic nits recorded NOT fixed (integration reproduces reviewed bytes):
:161 unused import `Client`; cite drift IdDispatchCodec :27-45 (cited 26-43),
readCount :459-467 (cited 456-467); pre-existing mod.rs tail disorder out of
slice. Accepted bytes: `packet_sb_signed_command.rs` sha256 `b10edab8…`
(unchanged at integration), registration between `packet_sb_ping` and
`packet_sign_editor`. Fixing the reds requires a separately authorized
IMPLEMENT slice.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| SGC-01 | MISSING (×6, one root) | 0x08 chat_command_signed: validator-branch faults (offset/window/ack-on-null/checksum) → Disconnect `multiplayer.disconnect.chat_validation_failed` (LastSeenMessagesValidator:40/51/59/76 → SGPLI:1907-1909, key :244); truncated body → genericReason wrap; valid checksum-0/1 → command executes (H3 chain) | No 0x08 arm in any SB layer → bare close, NO reason packet (4 negatives + truncated `left: []`); valid row: no execution, no output | `signed_command_{bad_checksum,offset_overflow,ack_unknown,window_overflow,valid_checksum_runs_command,truncated_body_fails_decode}` (both `_smolmc`/`_stock`); repro filter `vanilla_likeness::protocol::packet_sb_signed_command::` |

## D6 non-arena action-packet bare-close defects (wave 4, 2026-12-21)

`protocol::packet_sb_nonarena_action_bare_close` integrated from gate-1
REJECT(conditional) → F-1 fix round → targeted re-audit ACCEPT (automated
non-author review; 0x12 recorded expectation corrected to the container-resync
contract, 0x12 row renamed `..._resync_and_keeps_connection`; ASSERTIONS
UNCHANGED, resync emission RECORDED not asserted — packet-level contract is
packet_cursor/items territory). ONE authorized additive shared-harness change
(suite-owner decision; re-reviewed as a first-class area both rounds):
`harness::Server::start_nonarena()` — opt-in non-arena start mirroring the
shipped default (`crates/server/src/main.rs:563-574,584`:
`with_profiled_instances` imported=None + default items +
`configure_pvp(Config{enabled:false})` → `arena = config.enabled ||
imported.is_some()` (sessions lib.rs:2582) FALSE). The former `start_inner`
tail is a PURE code move into `start_tail` (diff vs main = single
pure-insertion hunk `552a553,622`; regression guards reproduce the recorded
baselines exactly). No existing preset/Spec/start path altered; every
existing launch stays arena-via-imported. Harness delta sha256 `57799b8a…`
(= overlay capture; accepted unchanged at integration).

Vanilla contract (re-verified cite-by-cite from unz): all five ids are
`@Override` handlers on the single per-connection SGPLI with NO mode gate —
0x12 `handleContainerClick:2247-2250` (resetLastActionTime + containerId-match
gate at :2250; default menu = InventoryMenu id 0, `InventoryMenu.java:19,45`,
`Player.java:186-187`; opened menus 1..=100, `ServerPlayer.java:1517`).
MISMATCH → ELSE branch :2282-2284 `containerMenu.sendAllDataToRemote()`
(`AbstractContainerMenu.java:180-206`) → `synchronizer.sendInitialData`
(:202-204): FULL CONTAINER RESYNC is sent, connection kept — NOT silent
(synchronizer non-null at join: `PlayerList.java:204` → `initInventoryMenu:
638-640` → `initMenu:633-636`; built `ServerPlayer.java:312`),
0x1a `handleInteract:2126-2133` (null target → silent), 0x22
`handleMoveVehicle:458-468` (invalid → disconnect :463-464; not-riding →
both inner predicates require `vehicle != player` (:468,:542) → silent),
0x42 `handleUseItemOn:1555-1631` (EMPTY hand passes `ItemStack.isItemEnabled:
317-319`; in-range + center-cursor → UNCONDITIONAL `send(BlockUpdate pos)` +
`send(BlockUpdate pos.relative(face))` pair, consecutive, sender-only,
sends at :1622-1623), 0x43 `handleUseItem:1634-1644` (empty hand → silent).
Vanilla has no arena concept → the divergence is SmolMC-config-dependent (H1
PROVEN: shipped default binary reaches non-arena play; NO harness preset did
before this slice).

SmolMC side: non-arena → arena gate (lib.rs:4224) skipped → `play::decode`
has no arm for any of the five (play.rs:243 `UnexpectedPacket`) →
`reason = None` (lib.rs:4282-4290) → BARE close, NO Disconnect packet
(PLY-01/CFG-03/SBI-01 no-reason class). **0x22 ACT-LIST ASYMMETRY (LIMITS):
the act-only list (lib.rs:4218-4221) contains 0x12/0x1a/0x42/0x43 but NOT
0x22 → in non-arena, 0x22 gets no act update either.**

Results (post gate-1 F-1 fix round): smolmc shard-g20p4uog 0 passed / 5
failed / 5 ignored exit 101 — ALL five reds at the intended liveness
assertions (:217 ×4 with the corrected first message, :383 ×1), every red
`closed=Some("read: unexpected end of file (UnexpectedEof)")` +
`disconnects=[]` (bare close observed; join succeeded — zero setup masks).
stock shard-bmy3y6_9 5/5 exit 0 threads=2 66.5s (live vanilla; the 0x42
twin asserts the CONSECUTIVE BlockUpdate pair [pos, pos+UP] — non-vacuous
positive effect). Harness-delta regression guards: packet_sb_ping
shard-23pxt_yj 0p/2f/2i/101 (= recorded baseline, same first messages) +
saved_position (start_with_save tail branch) shard-pixxq4vr 0p/2f/2i/101 (=
recorded baseline). Negative control (SBI-02 control-A precedent, throwaway
`prot-nonarena-mutctl`, REMOVED; run on pre-fix bytes, unaffected by the
doc/rename fix — re-audit confirmed control continuity): production
arm-addition (five ids joined to the `0x0c|0x27|0x39` parse-and-ignore arm,
play.rs) → 4 rows FLIP GREEN (liveness+healthy; the baseline red IS the
missing-arm defect) + the 0x42 row STAYS RED at the pair assertion (current
file :399; expected [8,64,8]/[8,65,8] — residual = independent MISSING
BlockUpdate emitter, implementation-slice territory); log shard-_a5u2s0b;
mutant play.rs sha `e3bdfd09…`; reverted byte-exact `11eebcc2…`; main-copy
hashes re-verified.

Dedup: arena-side coverage exists for all five ids (0x22
`entities/edge_ride_support.rs:676` builder + edge_ride_* tests,
`combat/pvp_kinetic_motion.rs:80`; 0x12 `protocol/packet_cursor.rs` +
items/*; 0x42/0x43 `combat/pvp_crossbow.rs:369`, `combat/validation.rs:244-
247` (arena with pvp:false — still arena), `combat/edge_proj_throwables.rs:
263` (scout cite said `entities/`; file is `combat/`), items/*, blocks/*;
0x1a entities/* interact tests) — ALL arena-mode; this slice's increment =
the NON-ARENA transport class. mod.rs placement: strictly alphabetical
between `packet_sb_ignore_paths_ext` and `packet_sb_ping`; PRE-EXISTING
inconsistency flagged (not followed/fixed): the file tail
(`stock_reference`/`stock_diagnostics`/`statistics`) is not alphabetical.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| D6-01 | MISSING ×5 | Non-arena play handles 0x12/0x1a/0x22/0x42/0x43 unconditionally (SGPLI @Overrides, no mode gate; 0x12 mismatch emits full container resync SGPLI:2282-2284 → ACM:180-206 → synchronizer.sendInitialData; 0x1a/0x22/0x43 gates silent; 0x42 in-range emits the BlockUpdate pair) and KEEPS the connection | Arena gate skips the five ids; `play::decode` default `UnexpectedPacket` → `reason=None` → bare close, NO Disconnect packet (0x22 additionally gets no act update — act-list asymmetry lib.rs:4218-4221) | 5 `_smolmc` rows (e.g. `container_click_window_mismatch_resync_and_keeps_connection_smolmc`); repro filter `vanilla_likeness::protocol::packet_sb_nonarena_action_bare_close::` |

Uncovered (declared in the module doc): per-handler positive effects on the
TRULY-silent branches (0x1a/0x22/0x43) do not exist (no send site —
source-verified); the 0x12 mismatch branch is NOT silent — it emits the full
container resync (recorded above; packet-level assertion out of this
slice's transport-class scope); 0x22
invalid-values disconnect + window-match doClick + non-empty-hand use effects
= other slices' territory; Direction VarInt WRAP (vanilla `Direction.java:38`)
vs SmolMC `bounded(..,5)` reject (`pvp.rs:243`) divergence recorded for
the fault-class owner (sliced: author 23, packet_sb_direction_wrap);
BlockUpdate `state` values not asserted (no same-build blockstate-id table
in unz).

## Use-item-on Direction WRAP defects (wave 5, 2026-12-21)

`protocol::packet_sb_direction_wrap` integrated from gate-1 ACCEPT (automated
non-author review; all claims re-derived from unz/ — WRAP chain, arm/field/
handler, reject→bare-close, hand ZERO strategy, 0x43-no-Direction). PURELY
ADDITIVE (new file + one alphabetical `mod` registration between
`packet_sb_cookie` and `packet_sb_ignore_paths`; no harness delta —
`out::use_item_on` already takes `hand`/`face` as raw VarInts). 0x42 =
`ServerboundUseItemOnPacket` (67th SB registration, `GameProtocols.java:62-63`;
cross-checked `generated/ids.rs:289`). Final: 13 paired rows (26 tests);
smolmc shard-7w_crtgc 2 passed / 11 failed / 13 ignored exit 101; stock
shard-bb2jd92y 13/13 exit 0 (threads=2) — the floorMod wrap (incl. -1 → EAST)
is live-validated against unmodified 26.3. Mutation gate: `bounded(5)` →
`bounded(4)` in pvp.rs KILLED (mutation-0mfdws14: baseline target+control
pass, mutant target fails the exact assertion, mutant control passes, source
restored `c60c9cc4…`). Repair-direction controls (throwaway copies, deleted;
hashes re-verified after) prove the 1:1 family mapping: face mutant
`r.varint()?.rem_euclid(6) as u8` flips 9 of 11 reds green (11/2,
shard-gwsbycuk) — the 2 survivors are the HAND rows; hand ZERO-strategy
mutant at pvp.rs:240 flips EXACTLY the 2 hand rows (4/9, shard-qzzwz3h4) —
9 face reds + 2 controls unaffected (one perl-slip during mutant application
disclosed by the author, restored from pristine; the copy's pvp.rs verified
pristine post-slip and the slip is logically incapable of affecting the
0x42-only evidence). Harness note: the harness join path calls
`service.play(...)` directly (`harness/mod.rs:1241-1249`), bypassing
`handle()`'s `disconnect_common(0x20)` (`lib.rs:2389-2403`), so the observed
SmolMC reject is a BARE EOF close, not the production disconnect packet;
recorded in the test file header. Dedup: no prior out-of-range direction-face
coverage; `protocol.md` GMD-01 is the 0x05 gamemode ZERO-strategy mechanism
(different packet/field); D6 slice declared this family uncovered. Adjacent
0x29 `player_action` face (`pvp.rs:276-279` rejects >5; vanilla
`ServerboundPlayerActionPacket.java:32` `Direction.from3DDataValue` =
`BY_3D_DATA[abs(data % 6)]` wraps and proceeds, `Direction.java:431-433`) —
the wrapped value is not observably used by the mining handler (destruction
packets go to OTHER players only, `ServerLevel.java:1097-1111`) →
single-client honest observable = LIVENESS; SLICED SEPARATELY as
`protocol::packet_sb_player_action_face` (PAF-01, author 24). Post-acceptance
delta (coordinator, doc/message cites only per gate-1 F-1): `:1625-1626` →
`:1622-1623`, `PlayerActionPacket.java:33` → `:32`, `BlockHitResult.java:
12-15` → `:13`; test-file sha256 `899bc992…` → `fb4636ee…` (predicates
unchanged). Accepted bytes at integration: `fb4636ee…`.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| DIR-01 | DISCREPANCY | Any signed VarInt face ACCEPTS and wraps: `BlockHitResult.java:13` decodes `Direction.STREAM_CODEC` (`Direction.java:38-39` = `ByIdMap` WRAP → `sortedValues[floorMod(idx, 6)]`, `Mth.java:160-162`; `BY_3D_DATA` = [DOWN 0, UP 1, NORTH 2, SOUTH 3, WEST 4, EAST 5], `Direction.java:34,62-66`); handler proceeds and sends `ClientboundBlockUpdatePacket(pos)` + `(pos.relative(direction))` unconditionally (`ServerGamePacketListenerImpl.java:1622-1623`), connection open | `bounded(&mut r, 5)` at `protocol-777/src/pvp.rs:243` → `Err(InvalidLength)` → `lib.rs:4229-4241` malformed play error → bare close (harness path), zero block updates; face-0 control and face-5 in-range max green | `use_item_on_face_{0_control_accepted,5_in_range_max_accepted,6_wraps_to_down,7_wraps_to_up,8_wraps_to_north,9_wraps_to_south,10_wraps_to_west,11_wraps_to_east,minus_1_wraps_to_east,255_wraps_to_south,sequential_rows_wrap_per_packet}_smolmc` (11 red; stock twins 11/11 green) |
| DIR-02 | DISCREPANCY | Out-of-range hand ACCEPTS via ZERO strategy: `InteractionHand.STREAM_CODEC` BY_ID `OutOfBoundsStrategy.ZERO` (`world/InteractionHand.java:15-17` + `util/ByIdMap.java:89-94` → `sortedValues[0]` = MAIN_HAND); handler proceeds identically (two updates at face-3 geometry, connection open) | `bounded(&mut r, 1)` at `protocol-777/src/pvp.rs:240` rejects hand ∉ 0..=1 → bare close; hand-mutant repair control flips exactly these 2 (independent of DIR-01) | `use_item_on_hand_{2,minus_1}_out_of_range_accepted_smolmc` (2 red; stock twins 2/2 green) |

## 0x29 player_action face wrap (PAF, slice prot-actionface, 2026-12-21)

`protocol::packet_sb_player_action_face` integrated from gate-1 REJECT (F-1
MEDIUM observability claim falsified) → F-1 fix round → targeted re-audit
ACCEPT (automated non-author review; fix chain re-traced link-by-link from
unz; all 8 strengthened stock twins landed on predicted kind/data, zero
misses; smolmc red predicates provably unchanged). Base revision
`ec5dacd08480fc9b260d0530e9b6ff8a7cb552ba`. EXPAND mode, test-only;
production untouched (`crates/protocol-777/src/pvp.rs` sha256 `c60c9cc4…`
verified unchanged before/after every run).

Contract: the 0x29 face field is ONE unsigned byte decoded by
`Direction.from3DDataValue` (`ServerboundPlayerActionPacket.java:32`;
`core/Direction.java:431-432` `BY_3D_DATA[abs(data % 6)]`, BY_3D_DATA
identity order DOWN=0/UP=1/NORTH=2/SOUTH=3/WEST=4/EAST=5 — enum :34,
constructor :75, `get3DDataValue` :179), so every byte 0..255 wraps into a
valid direction and `handlePlayerAction` (`ServerGamePacketListenerImpl.java:
1458-1520`) has NO face gate on ANY branch → connection KEPT. SmolMC's arena
action decoder rejects `face > 5` BEFORE the action match
(`crates/protocol-777/src/pvp.rs:276-279`) → `malformed` (`lib.rs:4231-
4237`, `lib.rs:84-86`) → BARE close with NO Disconnect packet (Disconnect
send sites `lib.rs:4288-4294` + `:4312` belong to the `play::decode`
branch 0x29 never reaches in arena). WRAPPED-VALUE OBSERVABILITY (gate-1
F-1 correction — TWO recipient paths): `ServerLevel.destroyBlockProgress:
1097-1111` EXCLUDES the actor (`player.getId() != id`), BUT while
`isDestroyingBlock` and the block is not air, EVERY
`ServerPlayerGameMode.tick():134-152` sends
`levelEvent(null, event, destroyPos, destroyDirection.ordinal())` (:151,
UNCONDITIONAL in the non-air branch); `ServerLevel.levelEvent:1173-1183`
(source≠Player → null) → `PlayerList.broadcast:670-685` (`except = null`
INCLUDES the actor, distance ≈1.6 ≪ 64) → `ClientboundLevelEventPacket(
type, pos, data, false)` (wire: BE i32 + packed long + BE i32 + bool —
`ClientboundLevelEventPacket.java` decoder :25-30, writer :32-37; harness
decodes `Cb::LevelEvent`, `harness/packets.rs:1282-1287`, `:1811-1816`).
Kind: `ticksSpentDestroying % 4 == 0 → 2020 else 2019`
(`ServerPlayerGameMode.java:144-147`); ORDERING:
`MinecraftServer.tickChildren:1185+` runs `level.tick` (→ `ServerPlayer.
tick:667` → `gameMode.tick:118-119`) BEFORE `tickConnection` (:1234-1235 →
packet flush → `handlePlayerAction` → START sets `destroyProgressStart =
gameTicks` :213), so the FIRST event lands on the NEXT tick with
`ticksSpent = 1` → kind **2019** (2020 needs ≥4 ticks — outside the
bounded window); `data` = wrapped-direction ordinal (= residue in this
build). ⇒ The 8 START_DESTROY stock rows assert a positive
`LevelEvent{2019, target, data: residue, global: false}` (existence — the
count is timing-dependent 1-2); the five action-sweep branches never set
`isDestroyingBlock` → genuinely NO tick path → liveness-only is honest
THERE (SBI-02 precedent). Spawn-protection chat (START rows; stock profile
`spawn-protection=0`, REFERENCE.md) cannot flip the exact kind/pos/data/
global assertions.

Matrix (18 rows × smolmc/stock = 36 registered): residue sweep on
START_DESTROY_BLOCK × faces {6,7,8,9,10,11,128,255} (all six residues,
128 = high-bit/value%6 proof, 255 = max unsigned) + STOP_DESTROY_BLOCK /
DROP_ITEM / RELEASE_USE_ITEM / SWAP_ITEM_WITH_OFFHAND / STAB × faces {7,
255}. Arena path only (`Spec::survival()` → `wire::pvp::decode`,
`lib.rs:4231`; NO harness delta, NO `start_nonarena`). Encoder: existing
`harness/packets.rs:2250-2254` `out::player_action` (matches the vanilla
writer :36-41 exactly); no local codec needed.

Runs — each labeled with the ACTUAL run bytes (F-2):
- Pre-fix bytes `fc4f1187…` (initial authoring): SmolMC shard 18 selected,
  0p/18f/18i exit 101 (`shard-165xf85i`); stock probe 18/18
  (`probe-_i7m9fkf`, exploratory); stock shard threads=2 18/18 exit 0,
  287 s (`shard-zhginemd`).
- Doc-cite fix bytes `6941da7f…`: SmolMC shard 0p/18f/18i exit 101, reds
  at the liveness assertion line 205 (`shard-rt_h4uxs`); stock shard
  threads=2 18/18 exit 0, 287 s (`shard-zhginemd` evidence reused — the
  `6941da7f` delta over `fc4f1187` is comment-only, line-neutral; F-2
  labeling corrected here).
- FINAL (gate-1 F-1 fix) bytes `b00a0b27…`, `mod.rs` `1a6100d1…`:
  rustfmt exit 0 (reproduced by coordinator); SmolMC shard 18 selected,
  0 passed / 18 failed / 18 ignored, exit 101, 2.46 s — reds UNCHANGED at
  the liveness predicate (assertion moved to line 266 by the inserted
  LevelEvent block; first messages identical, `shard-s0tm9t60`, log
  `shard-smolmc.log`; no red reaches the new assertion — smolmc
  bare-closes first); stock shard threads=2 (all witnesses short) 18
  selected, 18 passed / 0 failed, exit 0, 113.4 s (`shard-3fxyrggj`, log
  `shard-stock.log`) — INCLUDING the 8 strengthened START rows: every one
  ran (log `running 18 tests`) and passed the positive
  `LevelEvent{2019, target, data: residue, global: false}` assertion
  against live vanilla 26.3 → all 8 rows' wrapped value landed on the
  predicted kind/data; NO row failed to land (honest report: zero misses).
  This run also closes F-2 (stock evidence now on final bytes).
- Negative control (throwaway copy `/tmp/vl-work/prot-actionface-mut`,
  deleted after; run on `fc4f1187…` bytes — DOC-1 corrected per re-audit:
  the overlay records of shard-bq4bsnto and the three mutation attempts
  ALL record `fc4f1187…`, predating the cite-fix edit; the fix is
  stock-assertion-only and does not touch the smolmc liveness predicate):
  vanilla wrap arm added to `pvp.rs` (`let face = r.byte()? % 6;`) flips
  ALL 18 reds → 18 passed exit 0 (`shard-bq4bsnto`) — the reds are caused
  SOLELY by the face gate.
- Mutation narrative (throwaway, F-3 — ALL attempts, in order):
  1. `mutation-zf6osk79` — PLAN-REJECTED: control
     `blocks::generated::snow_block__iron_shovel::start_destroys_instantly`
     is not the registered name; zero checks executed (no baseline run).
  2. `mutation-ao7lqh_y` — INCOMPLETE: baseline target+control passed,
     mutant target failed with the exact assertion, but the chosen control
     (`player_action_face_255_stab_smolmc`) is another family row and fails
     under ANY mutant of this all-red family → kill condition (control
     must pass) unreachable; source restored.
  3. `mutation-5ijp3eo4` — KILLED: control replaced with the registered
     valid-face witness `blocks::mining_matrix::dandelion__hand::start_
     destroys_instantly` (WEST ≤ 5 → identical decode under both arms);
     baseline target+control pass; mutant (reject arm restored) target
     `player_action_face_7_start_destroy_smolmc` FAILS with the exact
     assertion `WRAPS via Direction.from3DDataValue`, control passes;
     `mutation_source_restored: true`. (Mutation evidence ran on
     `fc4f1187…` bytes per DOC-1; the KILL transfers — the fix is
     stock-assertion-only after a predicate the smolmc twins never pass,
     and shard-s0tm9t60 confirms the mutant's failure mode is
     content-identical on `b00a0b27`.)
- Author copy hashes re-verified after cleanup and after the F-1 fix:
  pvp.rs `c60c9cc4…` (base, production untouched), test file `b00a0b27…`
  (final — unchanged at integration), mod.rs `1a6100d1…`.

mod.rs placement: strictly alphabetical between `packet_sb_ping` and
`packet_sb_signed_command`; PRE-EXISTING inconsistency flagged (not
followed/fixed): the file tail (`stock_reference`/`stock_diagnostics`/
`statistics`) is not alphabetical.

Dedup (read-only): valid-face 0x29 coverage is arena-existing
(`blocks/util.rs:104-110` START/STOP/ABORT WEST; `blocks/mining_matrix.rs`,
`families_catalog.rs`, `placement_matrix.rs`, `mechanics_deep.rs`,
`fluids.rs:375`, `redstone.rs:410,422` DROP DOWN; `combat/pvp_spear.rs:37`
STAB 0; RELEASE_USE 0 in `pvp_riptide.rs:90`, `edge_proj2_team.rs:211`,
`edge_targets_stands.rs:284`, `pvp_scoreboard.rs:263`; SWAP 0 in
`edge_melee_charge.rs:308`) — NONE sends an out-of-range face; suite grep
for 0x29 face > 5 found nothing. D6 (`packet_sb_nonarena_action_bare_close`)
covers the NON-ARENA bare-close class for 0x12/0x1a/0x22/0x42/0x43 — 0x29
not among them. The 0x42 face/hand WRAP is the dir-wrap slice
(`packet_sb_direction_wrap`, author 23) — different file/copy, no overlap.

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| PAF-01 | DISCREPANCY | Any 0x29 face byte 0..255 wraps (`Direction.java:431-432`) and the handler proceeds with no face gate (`ServerGamePacketListenerImpl.java:1458-1520`) → connection KEPT (stock 18/18 witnessed live; the 8 START rows also prove the wrapped value via `LevelEvent{2019, data: residue ordinal}`) | Arena `pvp::decode` rejects `face > 5` before the action match (`pvp.rs:276-279`) → `malformed` → bare close, NO Disconnect packet (`lib.rs:4231-4237`) | all 18 `_smolmc` rows; repro filter `vanilla_likeness::protocol::packet_sb_player_action_face::` |

Uncovered (declared in the module doc): CHANGE_DESTROY_DIRECTION (1) /
ABORT_DESTROY_BLOCK (2) / DROP_ALL_ITEMS (4) — same decode arm + face gate,
vanilla variants of covered branches; wrapped-value positive effect on the
five action-sweep branches (genuinely no tick path — no
`isDestroyingBlock`) and the `destroyBlockProgress` broadcast (actor
excluded, `ServerLevel.java:1097-1111`); the 2020 kind variant (needs
`ticksSpent % 4 == 0` → ≥4-tick window); valid faces 0..5
(arena-existing); action VarInt out-of-range (decode-fault class,
`packet_sb_ignore_paths` pattern); sequence bounds and position packing
(outside the face field).

Post-acceptance deltas (coordinator, doc-only, at port): DOC-1 mutation/
control byte-label corrected `6941da7f…` → `fc4f1187…` (re-audit-verified
against the overlay records); `ClientboundLevelEventPacket.java:23-34`
→ decoder :25-30 / writer :32-37 (re-audit cosmetic nit). Area-doc sha256
`4d05407c…` → post-port (test file `b00a0b27…` byte-exact at integration,
unchanged). Status: gate-1 REJECT → F-1 fix round → re-audit ACCEPT
(automated non-author review; not independent human review).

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

Join deltas (coordinator, s119): JOIN-01..03/05 fixed in production — Login and
`SetDefaultSpawnPosition` name `minecraft:overworld` with the three vanilla level
keys; the `placeNewPlayer` head now emits SetHeldSlot, UpdateRecipes,
RecipeBookSettings + Add and a synchronous `createPlayerInitializing`
PlayerInfoUpdate (action mask `0xFF`) in vanilla relative order, then
`sendLevelInfo` (border, SetTime, default spawn, weather, LEVEL_CHUNKS_LOAD_START,
TickingState/Step), then active effects, PostEffects (empty list) and
`initInventoryMenu`. JOIN-04 splits: the container stateId half is fixed
(`Inventory` revision starts at 1, first sync carries state 1); the
empty-inventory half stays red by decision — SmolMC's accepted M3 combat starter
kit (`Inventory::default` swords + `build_kit` armor/blocks, load-bearing for
m1d_probe) is a POLICY divergence from a vanilla empty inventory, as the oracle
docblock states. `state_transitions::container_set_content_and_slot_increment_state_id`
remains an inherited unledgered red: a chest window shares the player revision
(it reaches 4 after `fixture_inventory` + placement), so matching vanilla needs
per-menu stateIds — outside the 44-ID join scope.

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
