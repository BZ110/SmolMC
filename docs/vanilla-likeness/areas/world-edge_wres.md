# World residual pass (slice `edge_wres`, last World pass)

Module files: `crates/sessions/src/vanilla_likeness/world/edge_wres_*.rs` (31 files: the shared
`edge_wres_support.rs` plus six sub-slices `perm`, `rst`, `net`, `feat`, `misc`, `dbg`, each with
its own `_support.rs`).
Harness patch: [`world-edge_wres-harness.patch`](world-edge_wres-harness.patch) (two opt-ins,
defaults unchanged; required by `edge_wres_net_pack` and `edge_wres_misc_budget`, which do not
compile without it).
Run: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_wres -- --test-threads=4`
(stock witnesses: `VL_REFERENCE_ROOT=$REPO_ROOT ... -- --ignored --test-threads=2`).
Status of every new test: **Awaiting independent validation**.

This slice closes every row that the World completeness audit
([world-edge_waudit.md](world-edge_waudit.md)) left as NEEDS HARNESS or "not authored
(coverable)", plus the wave-1 leftovers that the new stock harness API unblocked. The audit
matrix is the completion record and is updated in place.

## STATUS (2026-12-08, final)

Complete.
- **59 dual scenarios** (59 SmolMC tests plus 59 stock witnesses) and **9 SmolMC-only unit
  anchors / self-checks**, in 31 new files.
- **SmolMC:** 68 tests; 10 pass, 58 fail. The passes are the 9 anchors plus
  `edge_wres_net_load::move_and_use_item_on_after_60_player_ticks_are_applied`. 49 failures stop at
  a fixture or option gate (no operator levels, no `server.properties`, no management server); the
  others are behaviour defects (section 3).
- **Stock:** all 59 witnesses pass against unmodified vanilla 26.3 in the merged copy
  `${VL_WORK_DIR:-/tmp/vl-work}/world-residual` with the harness patch applied (section 8).
- **Matrix:** no row of world-edge_waudit.md is NEEDS HARNESS or NOT AUTHORED any more. Every
  former such row is AUTHORED or NOT COVERABLE with an exact reason (section 6).
- Wave-1 leftovers closed: edge_dims restart witnesses, edge_cmds level 1–3 trees, edge_move
  PlayerLoaded gating, edge_chunks server-side distance change. The stale "not possible" notes in
  world-edge_{dims,chunks,cmds,move}.md are corrected (doc edits only).
- No production file, no existing test file and no other slice's `.rs` file was edited. The only
  shared-file change is the harness patch, delivered as a patch file.

## 1. Harness patch (`world-edge_wres-harness.patch`)

Touches `harness/mod.rs` and `harness/stock.rs` only; `git apply --check` passes on main. Every
existing caller is byte-identical by default (harness self-tests: `vanilla_likeness::harness` 41
pass, `harness_selftest` 30 pass, including the 2 new ones).

1. **Server resource pack in configuration** (`AutoReply::resource_pack: Option<i32>`, default
   `None`). `configure_client` records every configuration-phase `ClientboundResourcePackPush` in
   `ClientState::resource_pack_pushes` (raw bytes) and, only when `resource_pack` is `Some(action)`,
   answers it with `ServerboundResourcePackPacket(id, action)`. Without it the join hangs, because
   `ServerResourcePackConfigurationTask` is finished only by a terminal response
   (`ServerConfigurationPacketListenerImpl.handleResourcePackResponse`). Every `AutoReply {`
   literal in the tree uses `..AutoReply::default()`.
2. **Larger client inbound limit** (`StockOptions::client_inbound_limit(bytes)`, 1..=8388608 =
   vanilla `CompressionDecoder.MAXIMUM_UNCOMPRESSED_LENGTH`, default unset). What closed the stock
   client was not a byte budget: the `/recipe give *` RecipeBookAdd (~395 KB) and the one sent by
   `advancement grant everything` (~463 KB, rewards) exceed the network crate's 256 KiB client
   frame limit (`transport::OUTPUT_LIMIT`, "compressed packet exceeds budget"), which its public
   API cannot raise; a Nether rejoin exceeds the 8 MiB/s per-connection work budget. With the
   option set, `Stock::join_with` → `connect_stock` reads with a harness-side `WideInbound`
   (vanilla framing: 21-bit frame length, threshold check, zlib length check; no work budget).
   `configure_client` and `pump` take a small `ClientConn`/`ClientInbound` wrapper so both readers
   share them. There is no SmolMC equivalent (its client path is separate, and the scenarios stop
   at the operator gate first).

## 2. Tests authored

Every scenario is a dual pair. `edge_wres_support::dual_with!` starts the stock witness with
`StockOptions` (`ops.json` levels, `server.properties` keys, management server); its SmolMC side
first calls `smolmc_options`, which panics with `MISSING FUNCTIONALITY` naming every option SmolMC
cannot represent (a valid fixture failure; the full vanilla assertions follow). `rst` uses its own
restart rig (`edge_wres_rst_support::{Rr, dual_rst!}`: `Stock::restart` + re-freeze on stock,
checkpoint + restart on the same save on SmolMC).

| Sub-slice | Files | Scenarios | Closes |
| --- | --- | --- | --- |
| `perm` | `edge_wres_perm_{support,tree,handlers,spawn}` | 6 | command trees and execution gates at levels 1/2/3; level 1 vs 2 handler gates (tag queries, GameRuleValues, SetGameRule, Change/LockDifficulty, ChangeGameMode, SetCommandBlock, SetCommandMinecart); debug-subscription gate; `spawn-protection` |
| `rst` | `edge_wres_rst_{support,level,weather,entity,food,compute}` | 6 | level data across a stock restart (clocks, game rules, difficulty + lock, border, weather timers, entity UUID/position/NBT), food exhaustion persistence, `command.compute.result.named.invalid` |
| `net` | `edge_wres_net_{support,load,dist,pack}` | 12 | loaded-client gating of UseItemOn, UseItem, PlayerCommand, PlayerInput, SpectatorAction, 59/60-tick timeout; server-side SetChunkCacheRadius / SetSimulationDistance via RPC; ResourcePackPush fields and the required-pack decline disconnect |
| `feat` | `edge_wres_feat_{support,cart,pack,wire,cmdcart,gateway}` | 10 | MoveMinecartAlongTrack and `max_minecart_speed` (feature-pack world), `datapack.disable.failed.feature`, `redstone_wire_orientations`, exact End gateway searched exit, command minecart on an activator rail |
| `misc` | `edge_wres_misc_{support,budget,place,raids,weather,sleep}` | 16 | `advancement grant everything` with `show_advancement_messages`, `/recipe give/take *`, rejoin inside the Nether, PlaceCommand (all 10 keys), `raids`, natural rain start bound and length, sleeping sky-light thresholds |
| `dbg` | `edge_wres_dbg_{support,mobs,events,village}` | 9 | debug subscriptions `bees`, `breezes`, `bee_hives`, `entity_block_intersections`, `game_event_listeners`, `game_events`, `village_sections`, `structures` (the audit's "not authored per subscription" leftover) |

Per-mechanic coverage tables (vanilla source, exact boundaries) are in the appendix.

## 3. Defects (SmolMC, first failure per test)

| ID | Class | Tests | Vanilla expectation (source) | Observed SmolMC | Repro filter |
| --- | --- | --- | --- | --- | --- |
| WLD-edge_wres-01 | MISSING (operator levels / gate) | `edge_wres_perm_{tree,handlers}::*` (5, at `smolmc_options` with `.op(name, level)`); `grant_operator` in `edge_wres_rst_*` (5), `edge_wres_feat_cmdcart::*` (3), `edge_wres_feat_wire::edge_wres_feat_wire_default_world_sends_no_orientations`, `edge_wres_misc_{budget,place,raids,sleep}::*` (14), `edge_wres_dbg_*` (9) | `ops.json` entries at levels 0–4 and `/op` (`ServerOpListEntry`, `PlayerList.op`, `sendPlayerPermissionLevel` EntityEvent 24+level then Commands) | no operator list or permission level: `MISSING FUNCTIONALITY` | `vanilla_likeness::world::edge_wres` |
| WLD-edge_wres-02 | MISSING (server properties) | `edge_wres_perm_spawn::*` (`spawn-protection`), `edge_wres_feat_{cart,pack}::*`, `edge_wres_feat_wire::edge_wres_feat_wire_experimental_*` (`initial-enabled-packs`), `edge_wres_feat_gateway::*` (`level-seed`), `edge_wres_net_pack::*` (`resource-pack*`) | `DedicatedServerProperties` keys applied at start | `smolmc_options`: no `server.properties`. Since the max-players commit, production honours `spawn-protection` (docs/SERVER_PROPERTIES.md), but `smolmc_options` still panics on every property and `edge_wres_support_self_check` asserts that panic for `spawn-protection=4`; applying options needs a reviewer-approved harness change | `edge_wres_perm_spawn`, `edge_wres_feat_`, `edge_wres_net_pack` |
| WLD-edge_wres-03 | MISSING (management server) | `edge_wres_net_dist::*` (3) | `serversettings/view_distance/set`, `serversettings/simulation_distance/set` (`server/jsonrpc`, `PlayerList.setViewDistance`/`setSimulationDistance`) | no JSON-RPC management server | `edge_wres_net_dist` |
| WLD-edge_wres-04 | DISCREPANCY | `edge_wres_net_load::{use_item_on_is_ignored_and_unacked_until_player_loaded, use_item_is_unacked_until_player_loaded}` | before PlayerLoaded: no BlockChangedAck and no placement (`ServerGamePacketListenerImpl.handleUseItemOn` 1557, `handleUseItem` 1636: the ack is inside the `hasClientLoaded` gate) | ack 501 / 601 sent and the stone placed before PlayerLoaded | `edge_wres_net_load::use_item` |
| WLD-edge_wres-05 | DISCREPANCY | `edge_wres_net_load::move_and_use_item_on_after_59_player_ticks_are_ignored` | a move handled after 59 player ticks is still ignored (`CLIENT_LOADED_TIMEOUT_TIME` 60, `tickClientLoadTimeout`) | move applied (watcher sees x + 1); same root as the failing `edge_session_misc::move_one_tick_before_load_timeout_is_ignored` | `edge_wres_net_load::move_and_use_item_on_after_59` |
| WLD-edge_wres-06 | MISSING | `edge_wres_net_load::{player_command_sprint_is_ignored_until_player_loaded_and_not_replayed, player_input_shift_is_ignored_until_player_loaded_and_not_replayed}` | after load, START_SPRINTING sets own shared flag 0x08; PlayerInput shift sets flag 0x02 and pose CROUCHING (`ServerEntity.sendDirtyEntityData`) | own flags stay 0, pose STANDING (the unloaded halves pass only because nothing is ever sent) | `edge_wres_net_load::player_` |
| WLD-edge_wres-07 | MISSING (fixture) | `edge_wres_net_load::spectator_action_is_ignored_until_player_loaded` | spectator mode (`ServerPlayer.setGameMode`) | `fixture_game_mode(3)` → `InvalidRequest` (same gap as WLD-edge_waudit-08) | `edge_wres_net_load::spectator` |
| WLD-edge_wres-08 | MISSING | `edge_wres_rst_food::food_exhaustion_persists_across_restart` | sprinting on-ground moves add `0.1F * round(cm) * 0.01F` exhaustion (`ServerPlayer.checkMovementStatistics`); 41 sprinting 5-block steps drain saturation 5 → 0 and send SetHealth (20, 20, 0.0) (`FoodData.tick`, `ServerPlayer.doTick`) | no SetHealth after step 41 (no sprint exhaustion; persistence never reached) | `edge_wres_rst_food` |
| WLD-edge_wres-09 | MISSING (time sync) | `edge_wres_misc_weather::*` | SetTime every 20 server ticks (`MinecraftServer.tickChildren` → `forceGameTimeSynchronization`) | no SetTime in 41 ticks (same gap as WLD-edge_waudit-06) | `edge_wres_misc_weather` |

## 4. Traps found while tracing (each stock-confirmed; full lists per sub-slice in the appendix)

1. **Level 1 equals level 0.** `Commands.LEVEL_MODERATORS` is used by no command, so the level-1 tree is node-for-node the level-0 tree, and `@` selectors need level 2.
2. **Any `ops.json` entry counts as an operator**, even at level 0 (`PlayerList.isOp`): it gets debug subscriptions, the SetGameRule echo, and bypasses spawn protection.
3. **Spawn protection** is off while the operator list is empty, is a Chebyshev square (`max(|dx|, |dz|) <= radius`), and checks only the clicked block (clicking the face of a block just outside places a block inside).
4. **A gated child node** parses as `command.unknown.argument` with the cursor after the root and its space, not `command.unknown.command`.
5. **Difficulty does not survive a dedicated-server restart; its lock does** (`MinecraftServer.loadLevel` → `DedicatedServer.forceDifficulty`, `ignoreLock = true`). See open question 1.
6. Clocks save `paused` and `rate`; weather levels are not saved (`prepareWeather` restarts them at 1.0); a border lerp restarts from the saved size with the saved remaining ticks.
7. `datapack create` does not select the pack, so the next start auto-selects it: that is how a pack is "present at start" for `named.invalid`.
8. UseItemOn and UseItem ack their sequence **inside** the loaded gate, so the usual UseItemOn ordering sentinel does not work for an unloaded client.
9. The view-distance property has no validator: the RPC reply, SetChunkCacheRadius and a later joiner's Login carry the raw value (1, 40); only `ChunkMap` clamps to [2, 32], and an unchanged clamped value does not re-track. The radius packet precedes every forget.
10. `handleResourcePackResponse` ignores the packet's id; only DECLINED with a required pack disconnects, FAILED_DOWNLOAD does not.
11. **`HasTicked`** (absent → `firstTick` false) makes a summoned minecart skip the instant rail snap; the snap happens in `moveAlongTrack` after gravity. `tick freeze` does not freeze entity tracking, which sends synthetic weight-1 MoveMinecart steps.
12. `advancement grant ... everything` replies with `advancements.size()` (1866), not the number changed; `/recipe` counts RecipeBookAdd entries and skips special recipes.
13. `/place structure` ignores biomes (`validBiome = b -> true`); 26.3 block states in templates and features use `id`/`properties`.
14. Raids need an **occupied** village POI; the raid can start before the command replies arrive.
15. The sleep boundaries are **12522/12523** (evening) and **23477/23478** (morning), not the 23460 of `day.json`'s boolean track; `skyDarken` is recomputed while frozen.
16. `structures` debug values for already-tracked chunks arrive at subscription wake-up; `entity_block_intersections` is re-sent every tick; `game_events` exist only with a listener in range (inclusive radius²).

## 5. Open questions

1. **Existing test contradicted by source and stock:** `world/edge_dims_level.rs::difficulty_persists_across_restart` expects ChangeDifficulty 3 (HARD) after `/difficulty hard` and a restart. `MinecraftServer.loadLevel` (line 423) calls `DedicatedServer.forceDifficulty` → `setDifficulty(properties.difficulty, true)`, which resets it to the `difficulty` property (EASY = 1); only `DifficultyLocked` persists. The stock witness `edge_wres_rst_level::stock::level_data_persists_across_restart` observes (1, true), and changing its expectation to (3, true) makes it fail with `[(1, true)]` (reverted). Not edited; the suite owner should correct that expectation to 1. The module comment of `edge_dims_level.rs` ("the stock harness cannot restart a server on the same world") is also stale; not edited (owner's file).
2. **INFRA hand-off:** the shared harness cannot decode the `VILLAGER_DATA` entity-data serializer (naturally generated villagers). `edge_wres_dbg_village::debug_structures_values_for_a_generated_village` therefore ends with "connection open, no decode error other than that exact message" instead of `assert_healthy`.

## 6. Matrix closure (world-edge_waudit.md)

Updated rows (exact new text is in the audit file):
- 1.1: `handleResourcePackResponse`, `handleAcceptPlayerLoad`, `handleSetCommandBlock`, `handleSetCommandMinecart`, `handleSetGameRule`, `handleEntityTagQuery`/`handleBlockEntityTagQuery`, `handleUseItemOn` (spawn protection), `handleClientCommand`, `handleChangeDifficulty`/`handleLockDifficulty`, `handleChangeGameMode`, `handleDebugSubscriptionRequest`.
- 1.2: `MoveMinecartAlongTrack`, `DebugBlockValue`/`DebugChunkValue`/`DebugEntityValue`/`DebugEvent` (`redstone_wire_orientations` and the 8 subscriptions without a test), `SetChunkCacheRadius`/`SetSimulationDistance`, `ResourcePackPush`/`ResourcePackPop`.
- 1.3: `sendPlayerPermissionLevel` levels 1–3, `setViewDistance`/`setSimulationDistance`.
- 1.5: natural rain bounds, sleeping sky-light thresholds.
- 1.6: `ComputeCommand` (`named.invalid`), `DataPackCommand` (`disable.failed.feature`), `PlaceCommand`, `RecipeCommand` (`*`), permission gates at levels 1–3.
- 1.7: `max_minecart_speed`, `raids`, `show_advancement_messages` (`grant everything`).
- 1.9: End gateway exact searched exit, level data across a restart.
- 1.10: food exhaustion, restart of the same stock world (and rejoin inside the Nether).
- Section 6 (NEEDS HARNESS): all 9 capabilities closed. Section 7: no coverable row left unauthored.

Reclassified NOT COVERABLE, with the exact reason:
- **ResourcePackPop and a Play-phase ResourcePackPush:** no emission site on a dedicated server; the only emitter outside the configuration task is `server/commands/ServerPackCommand.java`, registered only with `SharedConstants` debug flags.
- **`foodTickTimer` persistence:** no deterministic wire effect; it only times regeneration and starvation, which run in real time on stock.
- **Placed pieces of `place structure`/`place jigsaw`, and `place template` with integrity < 1.0:** world-generation RNG (`WorldgenRandom`, `StructureBlockEntity.createRandom(seed)`); the replies and the integrity-1.0 placement are asserted.
- **Exact natural rain delay/duration samples:** RNG; the bounds guaranteed for every seed are asserted.
- **Front of the first powered experimental wire:** `Orientation.random(level.getRandom())`; asserted as the guaranteed set {8, 10, 12, 14}.
- **Non-zero bee travel ticks/blacklist, breeze targets, generated village piece layouts:** AI goals / pathfinding / worldgen RNG with no useful bound; the deterministic NoAI values and every-seed invariants are asserted.

Not authored, outside every matrix row, recorded for completeness:
- **End gateway exit on natural outer-island terrain for a given seed:** the searched-exit mechanic is covered exactly by a scenario that clears the searched chunks and builds the landing terrain, so the result is seed-independent. Natural terrain would add only End world generation, whose expected values would need a bit-exact port of the End noise generator (`NoiseBasedChunkGenerator`, `EndIslandDensityFunction`, surface rules, features); expectations may not come from stock output.
- **Configuration-phase decline of a required pack:** pre-Play (Protocol category); the Play-phase witness exercises the same `ServerCommonPacketListenerImpl.handleResourcePackResponse`.
- **Effect of the view-distance upper clamp (32) on tracking:** only visible to a client requesting more than 32 chunks (about 3300 tracked chunks on stock); the raw value 40 on the wire and the lower clamp are asserted.
- **Exact game time / End clock total / border lerp remainder after a restart:** the restarted stock server runs an environment-dependent number of real-time ticks before `tick freeze`; asserted as lower bounds plus the exact lerp relation.

## 7. Stale notes corrected in other docs (doc edits only)

- world-edge_cmds.md "Not yet covered": level 1–3 trees, `/stop`/`/transfer`/`/perf`/`/debug`, `datapack` feature packs.
- world-edge_chunks.md open question 3 and the first "Not yet covered" bullet (server-side distance change).
- world-edge_move.md "Load gating of PlayerInput / PlayerCommand".
- world-edge_dims.md section 5 (food exhaustion, level data across a restart, PortalCooldown, End gateways, overworld 128 search) and section 8 (the RecipeBookAdd INFRA note, now explained and resolved by the patch).

## 8. Stock witness results

Each sub-slice was authored in its own copy (`${VL_WORK_DIR:-/tmp/vl-work}/world-residual-{1..6}`) and witnessed
there, then merged into `${VL_WORK_DIR:-/tmp/vl-work}/world-residual` (main of 2026-12-08 plus both harness
opt-ins) and re-run there.

| Sub-slice | Witnesses | Result in its copy | Merged copy |
| --- | --- | --- | --- |
| `perm` | 6 | 6 pass; the minecart expectation was corrected from `handleSetCommandMinecart` 722-724 (it replies `advMode.setCommand.success`) | pass |
| `rst` | 6 | 6 pass on the first run (97 s) | pass |
| `net` | 12 | 12 pass on the first run (84 s) | pass |
| `feat` | 10 | 10 pass; 5 first-run failures fixed by tracing `HasTicked`, frozen-tracker synthetic steps and the batched wire update | pass |
| `misc` | 16 | 16 pass; 5 first-run failures fixed from `unz/` (advancement reply argument, `minecraft:monument`, raid event mark) | pass |
| `dbg` | 9 | 9 pass; the village witness first took its mark too late (trap 16), then hit the VILLAGER_DATA decode gap (open question 2) | pass |

Merged runs: `perm`, `rst`, `net`, `feat`, `misc` **50 passed, 0 failed** (`--ignored
--test-threads=2`, 431 s, weather witnesses included); `dbg` **9 passed, 0 failed** (80 s).
**59 / 59 pass.**

No witness was weakened. Every correction re-derived the expected value from `unz/` or fixed a
wait mark.

## 9. Negative / mutation validation

- Every gate scenario pairs the refused case with the accepted one on the same server (level 1 vs
  2, radius 4 vs 5, 59 vs 60 player ticks, listener range 8 vs 9, rule 19 vs 20, evening 12522 vs
  12523, morning 23477 vs 23478, powered vs unpowered rail, `raids` true vs false), so each
  "nothing happens" assertion has a positive sibling proving the observation channel works.
- `rst`: changing the difficulty expectation to the `edge_dims_level` value (3) makes the stock
  witness fail with `[(1, true)]` (reverted).
- The first-draft expectations rejected by stock (section 8) show the witnesses discriminate.
- On SmolMC the load-gating tests fail with the exact wrong behaviour (ack and placement before
  PlayerLoaded, a move applied after 59 ticks) while the 60-tick neighbour passes.

## Appendix: sub-slice coverage and traps

### `perm`

#### Coverage

| Mechanic | Vanilla source | Tests | Boundaries / negatives |
| --- | --- | --- | --- |
| Command tree per level 0 (plain and `ops.json` level 0), 1, 2, 3, 4 | `Commands.sendCommands`/`fillUsableCommands` (445-477), `COMMAND_NODE_INSPECTOR.isRestricted`, every `requires(...)` in `server/commands/**` and `gametest/framework/TestCommand.java:348`, `LevelBasedPermissionSet.hasPermission`, `PlayerList.sendPlayerPermissionLevel` | `edge_wres_perm_tree::command_trees_at_levels_1_2_3_match_their_requirements` | EntityEvent 24/24/25/26/27/28; root sets per level; level-1 and level-0-entry trees equal the plain level-0 tree node for node; level 3 = level 4 minus OWNERS roots and `datapack create`; level 2 = level 4 minus ADMINS+OWNERS roots and `datapack create`; sub-nodes `random reset`, `random value range sequence` (from 2, always restricted), `datapack create` (4 only), `debug function` (from 3) |
| Command execution gates at every boundary | brigadier parse via `canUse`; `Commands.finishParsing`; `EntitySelectorParser` + `COMMANDS_ENTITY_SELECTORS` | `edge_wres_perm_tree::command_execution_gates_at_each_level_boundary` | 1/2: `seed`, `random reset *`, `msg @a` (selector not allowed vs notfound.player); 2/3: `banlist`; 3/4: `save-on`, `datapack create` (unknown argument, cursor 9) |
| Tag queries, GameRuleValues, SetGameRule (+ echo), ChangeDifficulty, LockDifficulty, ChangeGameMode | `ServerGamePacketListenerImpl` 861, 1160, 1212, 2220, 2420-2445; `broadcastGameRuleChangeToOperators`; `MinecraftServer.setDifficulty`/`setDifficultyLocked` | `edge_wres_perm_handlers::gamemaster_packet_gates_at_level_1_versus_2` | level 1 ignored vs level 2 applied; echo reaches every `ops.json` entry (levels 0 and 1 too) but not the plain player |
| `canUseGameMasterBlocks` (SetCommandBlock, SetCommandMinecart) | `Player.canUseGameMasterBlocks` (1838), handlers 630/700 | `edge_wres_perm_handlers::command_block_and_minecart_edits_need_level_2_and_creative` | creative level 1 refused (`advMode.notAllowed`, cart `Command` unchanged) vs creative level 2 stored |
| Debug subscriptions | `ServerPlayer.debugSubscriptions` (2469), `ServerDebugSubscribers.hasRequiredPermissions` (`PlayerList.isOp`) | `edge_wres_perm_handlers::debug_subscriptions_reach_every_ops_entry_including_level_0` | `ops.json` level 0, 1, 2 all receive DebugSample; plain player none |
| Spawn protection | `DedicatedServer.isUnderSpawnProtection` (566-584), `handleUseItemOn` (1586), `ServerPlayerGameMode.handleBlockBreakAction` (190), `ServerPlayer.sendSpawnProtectionMessage` | `edge_wres_perm_spawn::spawn_protection_radius_4_chebyshev_op_bypass_and_empty_op_list` | radius 4: x 4 vs 5; Chebyshev (4,4) protected vs (4,5) free; clicked-position trap; break 4 vs 5; level-0 op bypass; empty op list disables protection |

#### Traps

1. `Commands.LEVEL_MODERATORS` (level 1) is declared but used by no command: the level-1 tree is
   node-for-node the level-0 tree, and level 1 cannot use any `@` selector
   (`COMMANDS_ENTITY_SELECTORS` needs GAMEMASTERS).
2. An `ops.json` entry at level 0 still makes `PlayerList.isOp` true. It joins with EntityEvent 24 and
   the level-0 tree, but it receives debug subscriptions (`ServerDebugSubscribers.hasRequiredPermissions`
   = `isOp`), the SetGameRule echo (`broadcastGameRuleChangeToOperators` filters on `isOp`) and it
   bypasses spawn protection (`isUnderSpawnProtection` checks `isOp`, no level).
3. Spawn protection is OFF while the operator list is empty (`getOps().isEmpty()` → false), whatever the
   radius. `deop` of the last operator turns it off at runtime.
4. Spawn protection is a Chebyshev square on x/z (`max(|dx|, |dz|) <= radius`), inclusive.
5. `handleUseItemOn` checks the CLICKED block, not the placement position: clicking the WEST face of a
   block at x = 5 places a block at x = 4 inside a radius-4 area, with no message.
6. A level-2 `/random reset *` / `/datapack create` gate is a child-node `requires`: a usable root with
   an unusable child parses as `command.unknown.argument` with the cursor after the root and its space
   (7 for `random `, 9 for `datapack `), not `command.unknown.command`.
7. `handleSetCommandMinecart` replies `advMode.setCommand.success` [command] for a non-empty command
   (`ServerGamePacketListenerImpl` 722-724), like SetCommandBlock. My first draft expected no message;
   the stock witness failed it and the expectation was re-derived from the handler.
8. Restricted flags (`FLAG_RESTRICTED`) are computed against `noPermissionSource`, so a level-2 tree is
   exactly the level-4 tree with the ADMINS/OWNERS roots and `datapack create` pruned.

### `rst`

#### Coverage

| Mechanic | Vanilla source | Test | Boundaries / exactness |
| --- | --- | --- | --- |
| Game time, overworld clock (paused), End clock (rate 0.5) | `world/clock/ServerClockManager` (`PackedClockStates`, `loadFrom`, `packNetworkState`), `PrimaryLevelData` `Time`, `PlayerList.sendLevelInfo` | `edge_wres_rst_level::level_data_persists_across_restart` (row 1) | overworld (1234, 0.0, rate 0.0) exact; `time pause` → `already_paused`; `rate 0.5` → `already_same`; `query time` 1234; game time and End total ≥ pre-stop |
| Game rules (bool and int) | `GameRules` in level data, `GameRuleCommand` query | same test (row 2) | `fall_damage` false, `max_entity_cramming` 7, `players_sleeping_percentage` 37 |
| Difficulty and lock | `PrimaryLevelData` `Difficulty`/`DifficultyLocked`; `DedicatedServer.forceDifficulty` from `MinecraftServer.loadLevel` (`setDifficulty(property, ignoreLock=true)`) | same test (row 3) | join ChangeDifficulty (1 EASY, locked true) after `/difficulty hard` + lock |
| World border: center, size, lerp in progress, warnings, damage | `WorldBorder` (`Settings`, `applyInitialSettings`, `MovingBorderExtent`), `ClientboundInitializeBorderPacket`, `WorldBorderCommand` `*.failed` | same test (row 4) | center (10.5, −20.5); target 50; remaining lerp in `[18000, 20000]`; current size exactly `Mth.lerp((20000 − lt)/20000, 100, 50)`; max 29999984; warning 7 / 33; damage buffer 3 and amount 0.5 via `damage.*.failed` (their only wire witness) |
| Rain + thunder, rain/thunder timers | `WeatherData` (SavedData), `ServerLevel.prepareWeather`, `advanceWeatherCycle` (port `edge_env_support::Wx`) | `edge_wres_rst_weather::thunder_and_rain_timers_persist_across_restart` | join (1,0)(7,1.0)(8,1.0); timers frozen by `advance_weather false` across the restart; ticks 1–36 nothing, tick 37 (7,0.99)(8,0.99), tick 38 (7,0.98)(8,0.98) |
| Clear-weather timer | same | `edge_wres_rst_weather::clear_weather_timer_persists_across_restart` | no weather packet at join; ticks 1–23 nothing; tick 24 rain and thunder start together (7,0.01)(8,0.01) |
| Entity UUID, position, rotation, saved NBT | `EntityStorage`, `Entity.saveWithoutId`/`load`, `SummonCommand` (no `finalizeSpawn` with NBT), `ServerEntity` pairing | `edge_wres_rst_entity::named_cow_persists_with_uuid_position_and_nbt_across_restart` | exactly one cow, UUID `[I;11,22,33,44]`, (3.5, 64.0, 2.5) exact, packed yaw 64, CustomName "Bessie", CustomNameVisible true |
| Food exhaustion (`foodExhaustionLevel`) and saturation | `FoodData` (`addExhaustion`, `tick` strict `> 4.0F`, save/load), `ServerPlayer.checkMovementStatistics` (sprint 0.1F·cm·0.01F), `ServerPlayer.doTick` SetHealth | `edge_wres_rst_food::food_exhaustion_persists_across_restart` (+ unit `edge_wres_rst_food_model_anchor`) | per-step SetHealth for 47 sprinting 5-block steps (only step 41: (20,20,0.0)); after restart join (20,20,0.0); saved 3.5: step 1 → 4.0 nothing (strict `>`), step 2 → 4.5 food 19 |
| `command.compute.result.named.invalid` | `ComputeCommand.throwInvalidValue` (`INVALID_NAMED_VALUE`), `RegistryDataLoader.RELOADABLE_REGISTRIES`, `DataPackCommand.createPack`, `MinecraftServer.configurePackRepository` (new pack auto-selected at start) | `edge_wres_rst_compute::compute_named_invalid_with_pack_loaded_at_start` | positive control `named.exact` [wres:five, 5]; int `/ by zero`, float `Infinity`, float `NaN` |

Stock witnesses of the SmolMC-only rows of `edge_dims_level.rs`:
- `game_time_persists_across_restart` → `edge_wres_rst_level::stock::level_data_persists_across_restart` (row 1);
- `rain_persists_across_restart` → `edge_wres_rst_weather::stock::thunder_and_rain_timers_persist_across_restart`;
- `world_border_size_persists_across_restart` → `level_data_persists_across_restart` (row 4: the size 100 is the saved lerp start);
- `gamerule_value_persists_across_restart` → `level_data_persists_across_restart` (row 2, `fall_damage false`);
- `cow_persists_with_uuid_across_restart` → `edge_wres_rst_entity::stock::named_cow_persists_with_uuid_position_and_nbt_across_restart`;
- `difficulty_persists_across_restart` is **contradicted** (row 3; open question 1).

#### Traps

1. **Difficulty does not survive a dedicated-server restart; its lock does.** `MinecraftServer.loadLevel` (line 423) calls `DedicatedServer.forceDifficulty` → `setDifficulty(properties.difficulty, ignoreLock = true)` on every start. `/difficulty` (`MinecraftServer.setDifficulty(d, true)`) changes only the level data, so the value returns to the `difficulty` property (EASY), while `DifficultyLocked` stays. Stock: join ChangeDifficulty (1, true) after `/difficulty hard` + lock.
2. The difficulty that would persist is the one set through `DedicatedServer.setDifficulty(Difficulty)` (writes `server.properties`; JSON-RPC path). The harness restart rewrites `server.properties` (`reference_server.py prepare`), so that path cannot be witnessed through `Stock::restart`; not asserted.
3. Clocks save `paused` and `rate`, not only the total: a paused clock comes back paused (wire rate 0.0), a 0.5-rate clock with rate 0.5.
4. A saved border lerp restarts from the saved current size with the saved remaining ticks (`applyInitialSettings`); under `tick freeze` the lerp does not progress (`ServerLevel.tick` ticks the border only when the tick rate runs normally), so the saved values are exact and only the ticks between the new server's "Done" and `tick freeze` move it.
5. Weather levels are not saved: `prepareWeather` sets rain (and thunder) level to 1 for a raining world, so the rejoin gets (7, 1.0) (8, 1.0) even if the levels were still ramping at the stop.
6. `datapack create` does not select the pack, and the stop does not mark it disabled, so the next start auto-selects it (`configurePackRepository`: "Found new data pack ..."), which is how a pack is "present at start" without `/reload`.
7. Sprint exhaustion for a 5-block step is exactly 0.5F (`0.1F * 500 * 0.01F` rounds to 0.5), so the exhaustion sums are exact; the strict `> 4.0F` makes 4.0 a no-op boundary.

### `net`

#### Coverage

| Mechanic | Vanilla source | Tests (`edge_wres_net_*::`) | Boundaries / negatives |
| --- | --- | --- | --- |
| UseItemOn gated by `hasClientLoaded` (ack inside the gate) | `ServerGamePacketListenerImpl.handleUseItemOn` 1555-1631 | `load::use_item_on_is_ignored_and_unacked_until_player_loaded` | unloaded: no ack, no block; loaded: ack = new sequence only, stone placed |
| UseItem gated (ack inside the gate, before the empty-hand check) | `handleUseItem` 1634-1664 | `load::use_item_is_unacked_until_player_loaded` | unloaded no ack vs loaded ack |
| PlayerCommand gated | `handlePlayerCommand` 1980-1985 | `load::player_command_sprint_is_ignored_until_player_loaded_and_not_replayed` | unloaded; loaded without resend (not replayed); loaded resend sets flag 0x08 |
| PlayerInput split gate (`setLastClientInput` always, `setShiftKeyDown` only loaded) | `handlePlayerInput` 435-442, `Player.getDesiredPose` | `load::player_input_shift_is_ignored_until_player_loaded_and_not_replayed` | stored input not applied on load; resend gives flag 0x02 + CROUCHING |
| SpectatorAction gated | `handleSpectatorAction` 2165-2182 | `load::spectator_action_is_ignored_until_player_loaded` | unloaded no SetCamera; loaded SetCamera(target) |
| 60-player-tick load timeout (move + UseItemOn) | `tickClientLoadTimeout` 2548, constructor 294, `ServerPlayer.tick` 666 | `load::move_and_use_item_on_after_{59_player_ticks_are_ignored,60_player_ticks_are_applied}` | 59 vs 60 player ticks, counted on stock from the join SetTime game time with the 4-TPS boundary driver |
| Server view distance change (RPC) | `PlayerList.setViewDistance` 888-899, `ChunkMap.setServerViewDistance` 898-913, `DedicatedServer.setViewDistance` 376-381 | `dist::server_view_distance_change_sends_radius_then_forgets_and_resends_the_ring` | 10 → 5: radius packet before forgets, forgets in `difference` order, both players; 5 → 10: ring 6..8 re-sent (player request 8) |
| View distance clamp vs raw value | same + `DedicatedServerProperties` 153 (`getMutable`, no validator) | `dist::server_view_distance_packet_keeps_raw_value_tracking_clamps_to_2_and_32` | set 1 → packet 1, tracking 2; set 2 → packet 2, no re-tracking; set 40 → packet 40, tracking 8; late joiner Login view 40 |
| Server simulation distance change | `PlayerList.setSimulationDistance` 901-912 | `dist::server_simulation_distance_change_broadcasts_packet_only` | 5 and 12 to every player, no chunk packets; late joiner Login sim 12 |
| Server resource pack push (configuration) and Play responses | `DedicatedServerProperties.getServerPackInfo` 218-258, `ServerResourcePackConfigurationTask`, `ServerConfigurationPacketListenerImpl` 130-146, `ServerCommonPacketListenerImpl.handleResourcePackResponse` 109-116 | `pack::required_pack_push_fields_and_play_decline_disconnects`, `pack::optional_pack_push_fields_and_play_decline_is_ignored` | id/url/hash/required/prompt exact; required: FAILED_DOWNLOAD ignored, DECLINED (unrelated id) → `multiplayer.requiredTexturePrompt.disconnect`; optional: DECLINED ignored, no prompt |

#### Traps

1. UseItemOn and UseItem ack their sequence INSIDE the loaded gate, so the usual out-of-range UseItemOn ordering sentinel (`edge_waudit_net_support::sync`) does not work for an unloaded client; the scenarios use the exact-tick driver instead.
2. PlayerInput while unloaded still stores `lastClientInput`, but shift is never re-applied from it on load: a new PlayerInput is needed.
3. The view-distance property has no validator: the RPC reply, SetChunkCacheRadius and a later joiner's Login all carry the raw value (1, 40); only `ChunkMap` clamps to [2, 32], and an unchanged clamped value (1 → 2) does not re-track.
4. The harness client requests view 8, so raising the server view above 8 changes no tracking; the ring re-sent after 5 → 10 is radius 6..8.
5. `PlayerList.setViewDistance` broadcasts SetChunkCacheRadius before re-tracking, so it precedes every forget and chunk.
6. The load timer counts player ticks from the tick in which the join is handled (stock: from the join SetTime game time G0, the first decrement happens in the tick that ends with G0 + 1); 59 ticks → still unloaded, 60 → loaded.
7. `handleResourcePackResponse` ignores the packet's id; only DECLINED with a required pack disconnects, FAILED_DOWNLOAD does not.

### `feat`

#### Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/`) | Tests (`edge_wres_feat_*`) | Boundaries / negatives |
| --- | --- | --- | --- |
| Feature-pack world via `initial-enabled-packs` | `DedicatedServerProperties` 190; `ServerPacksSource`/`BuiltInPackSource` (pack ids = directory names `minecart_improvements`, `redstone_experiments`, `trade_rebalance`) | all `cart`, `pack`, `wire` witnesses | default world (`wire_default_world_sends_no_orientations`; default minecart negative is `edge_waudit_trk_move`) |
| `ClientboundMoveMinecartPacket` (MoveMinecartAlongTrack) | `ServerEntity.sendChanges` → `handleMinecartPosRot`; `NewMinecartBehavior.{tick,adjustToRails,moveAlongTrack,calculateTrackSpeed,stepAlongTrack}`; `MinecartStep.STREAM_CODEC` | `cart::*` (3) | no MoveEntity/EntityPositionSync for the cart; exact rail-snap step (3.5, 64.1, 5.5), movement (1, -0.04, 0), weight (float)0.1; every on-rail step y 64.1, z 5.5, x non-decreasing; synthetic weight-1 step rule |
| `max_minecart_speed` | `GameRules.MAX_MINECART_SPEED` (feature-gated, default 8); `NewMinecartBehavior.getMaxSpeed` = rule/20; slowdown 0.975 (`getSlowdownFactor`) | `cart_default_rule_caps_first_step_at_0_4`, `cart_rule_19_caps_at_0_95`, `cart_rule_20_leaves_slowed_speed_0_975` | cap 0.4 (default) / 0.95 (19, capped) vs 1.0 (20, not capped: 0.975 = slowed launch speed) |
| `commands.datapack.disable.failed.feature` | `DataPackCommand.getPack` (FEATURE source check before flag check) | `pack_feature_packs_cannot_be_disabled` | all three feature packs; `enable.failed` for a selected feature pack; `list enabled` count 4; `list available` none |
| `redstone_wire_orientations` debug values | `ExperimentalRedstoneWireEvaluator.{updatePowerStrength,causeNeighborUpdates,propagateChangeToNeighbors,setPower}`, `Orientation.{generateIndex,withFront,STREAM_CODEC}`, `LevelDebugSynchronizers.sendBlockValue`, `RedstoneWireBlock.neighborChanged` | `wire_experimental_orientations_up_left_front_east`, `wire_default_world_sends_no_orientations` | exactly one value per powered wire; x4/x5 index 12 (up UP, front EAST, LEFT), x3 in {8,10,12,14}; default world: none |
| End gateway searched exit, exact | `TheEndGatewayBlockEntity.{getPortalPosition,findOrCreateValidTeleportPos,findExitPortalXZPosTentative,isChunkEmpty,findValidSpawnInChunk,findTallestBlock,findExitPosition}`, `EndGatewayFeature.place` | `gateway_exact_searched_exit_1030_61_3` | closest-to-origin candidate E vs F; tallest with centre + bedrock (allowBedrock) vs exit search without centre/bedrock; +10 height; gateway + bedrock column at (1032, 69..73, 3) |
| Command minecart on an activator rail | `OldMinecartBehavior.tick`, `MinecartCommandBlock.activateMinecart` (ACTIVATION_DELAY 4), `ServerLevel.tickNonPassenger` (`commonTick` before `tick`), `BaseCommandBlock.performCommand` | `cmdcart_powered_activator_runs_ticks_4_8_12`, `cmdcart_unpowered_activator_never_runs`, `cmdcart_command_blocks_work_false_never_runs` | executions exactly at ticks 4, 8, 12 of 1..13; unpowered rail none; `command_blocks_work false` none |

10 dual scenarios (10 SmolMC tests + 10 stock witnesses) and 1 SmolMC-only self-check (`edge_wres_feat_support_self_check`, decoder anchor).

#### Traps

1. **`HasTicked` inverts the first-tick snap.** `AbstractMinecart.readAdditionalSaveData` sets `firstTick = getBooleanOr("HasTicked", false)`, so a minecart summoned with any NBT skips the instant (weight 0) `adjustToRails` of `NewMinecartBehavior.tick`. The snap happens in `moveAlongTrack` instead (`isOnRails()` false → `adjustToRails(.., instant = false)`), after gravity: movement (1, -0.04, 0), weight = (float)(64.1 - 64.0).
2. **Synthetic minecart steps from a frozen tracker.** `tick freeze` stops entity ticks, not `ChunkMap` tracking. With no collected `lerpSteps`, `handleMinecartPosRot` sends `MinecartStep(position, movement, .., 1.0F)`; it fires before the cart's first tick (summon position) and, because it never updates `lastSentMovement`, on every later update interval once the cart has moved. Assertions accept at most one pre-snap synthetic step of exact shape and exclude weight-1 steps from weight bounds only.
3. A powered wire line's block changes arrive as one `SectionBlocksUpdate`, not single `BlockUpdate`s (positive control accepts both).
4. In experimental redstone, `neighborChanged` from another wire is ignored, so one evaluator call yields exactly one orientation value per changed wire; only the first wire's front is random.

### `misc`

#### Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/`) | Tests | Boundaries / negatives |
| --- | --- | --- | --- |
| `/recipe give @s *` / `take @s *` | `server/commands/RecipeCommand.java`, `stats/ServerRecipeBook.addRecipes/removeRecipes` | `edge_wres_misc_budget::recipe_give_all_counts_the_single_book_add` | count = entry count of the single RecipeBookAdd; second give → `give.failed` with no packet; take count = given + previously known |
| `show_advancement_messages` with `advancement grant @s everything` | `server/commands/AdvancementCommands.perform` (`advancements.size()`), `server/PlayerAdvancements.award` | `…::advancement_everything_announces_121_with_rule_true`, `…_announces_nothing_with_rule_false` | 121 announcements (86 task, 25 challenge, 10 goal) to both players vs none; reply [1866, player] |
| Rejoin inside the Nether | `server/level/ServerPlayer.addAdditionalSaveData` (`Dimension`), `SavedPosition` | `…::rejoin_inside_the_nether_restores_dimension_and_position` | Login dimension, exact first position, platform chunk, connection survives |
| `/place feature` | `server/commands/PlaceCommand.placeFeature`, `levelgen/feature/SimpleBlockFeature` | `edge_wres_misc_place::place_feature_registered_inline_and_failed` | registered (`pumpkin`) vs inline (`simple_block` stone) vs failed (`spore_blossom` under open sky); placed blocks checked |
| `/place structure` | `PlaceCommand.placeStructure`, `ResourceKeyArgument.getStructure`, `OceanMonumentStructure.findGenerationPoint`, `IglooStructure` | `…::place_structure_invalid_failed_and_success` | unknown id → `structure.invalid`; `monument` on plains → `structure.failed`; `igloo` → success |
| `/place jigsaw` | `PlaceCommand.placeJigsaw`, `JigsawPlacement.addPieces`, `ResourceKeyArgument.getStructureTemplatePool` | `…::place_jigsaw_invalid_failed_and_success` | unknown pool → `jigsaw.invalid`; missing start jigsaw → `jigsaw.failed`; `trial_chambers/decor/disposal` + `minecraft:disposal` → success |
| `/place template` | `PlaceCommand.placeTemplate`, `StructureTemplate.placeInWorld/transform`, `RotatedPillarBlock.rotate`, `StructureTemplateManager` (generated dir) | `…::place_template_invalid_failed_and_rotated_mirrored_success` | unknown → `template.invalid`; template with no blocks → `template.failed`; `nether_fossils/fossil_1 clockwise_90 front_back` → all 80 positions and rotated axes |
| `raids` rule | `world/effect/BadOmenMobEffect`, `RaidOmenMobEffect`, `world/entity/raid/Raids.createOrExtendRaid/tick`, `Raid` boss bar | `edge_wres_misc_raids::raids_true_starts_a_raid_and_switching_off_stops_it`, `raids_false_starts_no_raid` | true: one ADD (`event.minecraft.raid`, progress 0, RED, NOTCHED_10, flags 0), switching off → REMOVE of the same bar; false: omen ends, no bar |
| Natural rain start bound | `server/level/ServerLevel.advanceWeatherCycle`, `RAIN_DELAY` | `edge_wres_misc_weather::natural_rain_starts_by_game_time_180000` | rain starts in a tick beginning at game time ≤ 180000 |
| Natural rain length | `RAIN_DURATION` | `…::natural_rain_lasts_12001_to_24001_ticks` | first rise to first drop in [12001, 24001] ticks (SetTime-bracketed) |
| Sleeping sky-light boundary | `ServerPlayer.startSleepInBed`, `world/attribute/BedRule`, `Level.updateSkyBrightness`, `util/KeyframeTrackSampler`, `data/minecraft/timeline/day.json` | `edge_wres_misc_sleep::sleep_{refused_at_12522_evening, allowed_at_12523_evening, allowed_at_23477_morning, refused_at_23478_morning}`, anchor `edge_wres_misc_sleep_anchor` | exact boundary pairs from a bit-exact f32 port of the timeline sampler |

#### Traps

1. `advancement grant ... everything` replies `many.to.one.success` with `advancements.size()` (1866, every loaded
   advancement), not the number changed: `recipes/decorations/crafting_table` is already done and is still counted
   in the argument.
2. What closed the stock client was not a byte budget but the network crate's client frame limit: a decoded packet
   above `transport::OUTPUT_LIMIT` (256 KiB) fails with "compressed packet exceeds budget". The `/recipe give *`
   RecipeBookAdd is ~395 KB; `advancement grant everything` sends a ~463 KB RecipeBookAdd (the rewards), not a
   large UpdateAdvancements. A Nether rejoin instead hits the 8 MiB/s per-connection work budget ("connection
   inbound work budget exceeded").
3. `/recipe` counts RecipeBookAdd *entries* (displays), not recipes (`addRecipes` returns `recipesToAdd.size()`),
   and skips special recipes (`CustomRecipe` subclasses and the 279 `minecraft:brewing` recipes).
4. The structure id of the ocean monument is `minecraft:monument`; an unknown structure or pool id fails at
   execution with `commands.place.structure.invalid` / `commands.place.jigsaw.invalid` (`ResourceKeyArgument`),
   two `place` keys that do not live in `PlaceCommand`.
5. `/place structure` passes `validBiome = b -> true`: biome tags do not decide; the structure's own generation
   check does (`monument` fails because plains surround the chunk, `igloo` succeeds on any biome).
6. 26.3 block states in features and templates use `id` / `properties` (`StateHolder.codec`), not
   `Name` / `Properties`.
7. `fossil_1` has 10 bone blocks (9 axis y, 1 axis x) and 70 air entries; placed air counts as placement.
8. Raids need an OCCUPIED village POI (`PoiManager.isVillageCenter`): a bed alone is not a village; an adult
   villager with AI claims it within about 21 ticks and broadcasts EntityEvent 14, which the fixture waits for.
9. The raid starts as soon as the 1-tick-remaining Raid Omen applies; the boss bar ADD can arrive before the
   commands' replies, so the event mark must be taken before shortening the omen.
10. The sleep boundary is 12523 (dark from) and 23478 (bright from), not the 23460 of `day.json`'s boolean
    track; sky light is 11.003882 at 12522, 10.997781 at 12523 and 23477, 11.003883 at 23478.
11. `skyDarken` is recomputed every server tick even while frozen (`ServerLevel.tick` →
    `updateSkyBrightness` before the `runs` check), so `/time set T` under `tick freeze` takes effect for the bed
    click without stepping (stepping would advance the clock first).

### `dbg`

#### Coverage

| Subscription (id) | Vanilla source (`unz/net/minecraft/`) | Test (`edge_wres_dbg_*::`) | Exact values / boundaries |
| --- | --- | --- | --- |
| `bees` (1) | `Bee.registerDebugValues` 694-699, `readAdditionalSaveData` 220-230, `aiStep` 487-489; `DebugBeeInfo` | `mobs::debug_bees_values_for_noai_bees_with_and_without_hive` | NoAI bee with a real hive: (hive (3,64,8), flower (7,64,8), 0, []); plain NoAI bee: (none, none, 0, []); one value each over 30+ ticks (hive check keeps a valid hive) |
| `breezes` (3) | `Breeze.registerDebugValues` 291-296; `DebugBreezeInfo` | `mobs::debug_breezes_value_for_noai_breeze_has_no_targets` | one value (none, none) |
| `bee_hives` (7) | `BeehiveBlockEntity.registerDebugValues` 315-319, `loadAdditional` 276-281; `DebugHiveInfo.pack`; `CampfireBlock.isSmokeyPos` 217-233 | `mobs::debug_bee_hives_values_occupants_honey_and_smoke` | (beehive, 1 occupant, honey 3, false); (bee_nest, 0, 0, false); beehive above a lit campfire (beehive, 0, 0, true); one value each |
| `entity_block_intersections` (6) | `Entity.checkInsideBlocks` 1410-1484, `debugBlockIntersection` 1491-1504, `applyEffectsFromBlocks` 984-995; `LivingEntity.aiStep` 3322-3324 | `mobs::debug_entity_block_intersections_air_block_fluid` | NoAI pigs in air / `short_grass` / enclosed water source → exactly (3,64,6) IN_AIR 2, (6,64,6) IN_BLOCK 0, (9,64,6) IN_FLUID 1; no other position in the box around them (deflated box: floor and neighbours not reported) |
| `game_event_listeners` (13) | `EuclideanGameEventListenerRegistry.register`/`sendDebugInfo` 40-70; sensor radii; `Allay.updateDynamicGameEventListener` 366-373; `DynamicGameEventListener.move` 34-47; `ServerLevel.EntityCallbacks` 2061-2137 | `events::debug_game_event_listeners_sensor_radii_and_allay_section_moves` | sculk sensor 8, calibrated 16 (block values); NoAI allay entity values 16 then 10 at summon, again after a section change, none after a same-section move |
| `game_events` (15) | `GameEventDispatcher.post` 24-63; `getPostableListenerPosition` 124-135; `BlockItem.place` 96; `LevelAccessor.gameEvent` 93-95 | `events::debug_game_events_only_with_a_listener_in_range_8_vs_9` | real stone placement 9 blocks from the only listener (radius 8): no event; 8 blocks: first event block_place (8) at (2.5, 64.5, 2.5), exactly one block_place |
| `village_sections` (10) | `TrackingDebugSynchronizer.VillageSectionSynchronizer` 128-184; `ServerLevel.isVillage` 1600-1610; `PoiManager.isVillageCenter`/`DistanceTracker` 195-303; `SectionTracker` | `village::debug_village_sections_follow_occupied_village_poi_distance` | 27 updates per POI add in z/x/y order at section centres: unoccupied bed → all empty; after a villager claims it, bell → all Unit; lodestone 2 sections east → Unit for the 9 sections at Chebyshev distance 1, empty for 18 |
| `structures` (12) | `LevelChunk.registerDebugValues` 734-763; `StructureStart.getBoundingBox` 74-83; `Structure.adjustBoundingBox` 86-88; `FlatLevelGeneratorSettings.getDefault` 214-223 | `village::debug_structures_values_for_a_generated_village` (`vanilla-flat`), `village::debug_structures_none_without_structure_starts` | value for the `locate`d village start chunk; every entry: first piece `isStart`, no other; structure box = encapsulating piece box inflated by 12 (beard_thin / bury); no structures value at all without starts (raids value as positive control) |

8 subscriptions, 9 dual scenarios (9 SmolMC tests + 9 stock witnesses) and 1 SmolMC-only unit anchor (`edge_wres_dbg_support_self_check`: game event registry ids).

#### Traps

1. A chunk already tracked when the subscription arrives gets its `structures` value at wake-up (`LevelDebugSynchronizers.wakeUp` registers every ready chunk; first poll), not when the player later walks to it. The first draft took its mark after `locate`/`tp`, saw nothing and timed out on stock; the scenario now reads from the join on.
2. `entity_block_intersections` has no change filter: the value is re-sent every tick, even for a NoAI mob that never moves (its movement list is `Movement(oldPosition, position)`), so only the set of (position, value) pairs is asserted.
3. The default `getEntityInsideCollisionShape` is `Shapes.block()` and counts as a hit by identity, so any non-air block (here `short_grass`) is IN_BLOCK; fluid wins over block.
4. A summoned allay's listener values are visible: `onTrackingStart` pairs the entity with nearby players (`ChunkMap.addEntity`) before it adds the dynamic listeners. The allay sends two values (vibration 16, jukebox 10) per (re-)registration.
5. `game_events` debug events exist only when some listener is in range; the range test is on block positions (`distSqr` of `BlockPos.containing`), inclusive at radius².
6. `village_sections` is not refreshed when a villager occupies a POI; only POI adds/removals send updates, computed at that moment.
