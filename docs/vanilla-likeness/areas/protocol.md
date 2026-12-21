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

## Cursor sync defects (wave 1, 2026-12-20)

| ID | Class | Vanilla expectation and source | Observed | Tests |
| --- | --- | --- | --- | --- |
| CUR-01 | MISSING + DISCREPANCY | Diff-gated `ClientboundSetCursorItemPacket` (sole send site `ServerPlayer.sendCarriedChange`; `AbstractContainerMenu.synchronizeCarriedToRemote`) paired with diff `ClientboundContainerSetSlotPacket` after valid-stateId clicks | No standalone 0x62 encoder exists; cursor state travels only inside full `ContainerContent` resync (`protocol-777/src/pvp.rs:342-353`), and clicks resend full content instead of diffs | all 8 `protocol::packet_cursor::*::smolmc` (stock 8/8 passes) |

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
