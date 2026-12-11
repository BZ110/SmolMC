# World: command system and world-management commands (`edge_cmds`)

Module: `crates/sessions/src/vanilla_likeness/world/edge_cmds_*.rs`
Run: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_cmds -- --test-threads=4`
Stock witnesses: `VL_REFERENCE_ROOT=$REPO_ROOT CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_cmds -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

Snapshot: isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/world-cmds`, 2026-12-08. Slice brief:
`docs/vanilla-likeness/WORLD_EDGE_BRIEF.md` (COPY=world-cmds, PREFIX=edge_cmds).
Deduplicated against `world/commands.rs`, `commands_deep.rs`,
`commands_matrix.rs`, `gamerules_catalog.rs`, `gamerules_modes.rs`,
`score_arithmetic.rs`, `feedback.rs`.

## STATUS (final, 2026-12-08)

Complete. The world shard compiles in the isolated copy with no warnings.

- SmolMC side: 44 tests (43 scenarios + 1 support self-check). 1 passes
  (`edge_cmds_support_self_check`), 43 fail: 34 at the operator gate
  (`grant_operator` / `console` MISSING FUNCTIONALITY), 9 non-operator
  scenarios fail on real behaviour (see Defects).
- Stock: 43 witnesses (one per scenario, `stock::<same name>`), **43/43
  pass** on unmodified vanilla 26.3 (see Stock witness results).
- No shared harness file and no existing test was edited. Every dual pair
  runs the identical scenario function on both backends (`dual!` in
  `edge_cmds_support.rs`).

Files:

| File | Scenarios |
| --- | --- |
| `edge_cmds_support.rs` | helpers: bounded waits (virtual ticks / stock quiet periods), parse-error and execution-error checkers, full `ClientboundCommandsPacket` decoder (all `ArgumentTypeInfos` serializers), level-0 and owner root sets, `dual!` |
| `edge_cmds_tree.rs` | 3: level-0 tree, owner tree, deop resend |
| `edge_cmds_parse.rs` | 8: dispatcher errors + context line, `/random`, roll broadcast, non-op selector/name/UUID errors, `/help`, `/trigger` unknown, coordinate errors, selector option errors |
| `edge_cmds_selectors.rs` | 2: 45 count rows (every option, boundaries), sort/limit/@n order |
| `edge_cmds_world.rs` | 9: setworldspawn, spawnpoint, defaultgamemode, difficulty, gamemode feedback routing, seed, forceload, kill, list uuids |
| `edge_cmds_tp.rs` | 3: centring/relative flags/rotation wrap/bounds, facing, cross-dimension |
| `edge_cmds_admin.rs` | 6: op/deop, ban/pardon/banlist, whitelist, kick, save-*, tick |
| `edge_cmds_blocks.rs` | 3: fill/setblock limits and counting, strict placement, clone |
| `edge_cmds_exec.rs` | 6: execute conditions, execute store/modifiers/fork, gamerule bounds, datapack/function, trigger, tellraw/title resolution |
| `edge_cmds_suggest.rs` | 3: non-op suggestions, trigger suggestions, console feedback routing |

## How expectations were derived

Only from `unz/net/minecraft/**`, `unz/data/minecraft/**` and
`unz/assets/minecraft/lang/en_us.json` (console-line matching for stock
setup only). Brigadier (`com.mojang.brigadier`) is NOT in `unz/`; the few
expectations that depend on brigadier reader positions or usage formatting
say so in their `WHY`/`LIMITS`, and the stock witness is the evidence.
Context-line assertions are written as invariants derived from
`Commands.finishParsing` (≤ 10 characters before the cursor, ELLIPSIS iff
cursor > 10, remainder RED+UNDERLINED, `command.context.here` RED+ITALIC,
GRAY parent with `suggest_command "/<input>"`), so they hold for any cursor.

### Traps found while tracing (each changes an expected value)

1. Parse errors vs execution errors (`Commands.finishParsing` vs
   `CommandSourceStack.handleError`): parse errors send TWO red messages
   (error + context line, the context also wrapped in `sendFailure`'s red
   `Component.empty()` parent); errors thrown by a command body send ONE.
   E.g. `/random value 5` (span 0) is one message, `/random value 7..3`
   (swapped range) two.
2. `EntityArgument.parse` resets the reader to 0 before throwing
   `argument.player.entities` / `argument.*.toomany`: the context line then
   shows the whole command (including `msg `) in red.
3. Entity selectors require `Permissions.COMMANDS_ENTITY_SELECTORS`, which
   `LevelBasedPermissionSet` grants only at level >= 2; a non-op's `@s`
   fails just like `@a`.
4. `RandomCommand`: missing bounds become `Integer.MIN/MAX`; `0..` and
   `-2147483648..-1` are "too large" (span 2147483647), `1..` is fine.
   `reset` and `sequence` are gamemaster-gated sub-nodes: for a non-op they
   yield `command.unknown.argument`, not a permission message.
5. `MinecraftServer.setRespawnData` broadcasts the SetDefaultSpawnPosition
   packet only when the `RespawnData` changed; `/setworldspawn` still
   reports success on an identical repeat. `RespawnData.of` wraps yaw
   (`Mth.wrapDegrees(180) = -180`) and clamps pitch.
6. `/teleport` puts the computed values on the wire unclamped: an absolute
   pitch of 100 is sent as 100 (only `wrapDegrees`); a move without a
   rotation argument is sent with Relative.ROTATION and zero deltas
   (mask 24); `~` axes add both Relative.X/Y/Z and DELTA_* (mask 255).
7. Centring (`Vec3Argument` centerCorrect): `3.` and `3.0` are not centred,
   y never is, `~` never is.
8. `AABB.intersects` is strict, and markers are 0×0: a `dy=0` box whose
   lower face is exactly at the marker's y does NOT select it.
9. `x_rotation`/`y_rotation` wrap both bounds; `y_rotation=1..359` becomes
   1..-1 (min > max → `rot >= 1 || rot <= -1`) and excludes yaw 0, while
   `359..1` includes it.
10. `GameRuleCommand.setRule` changes the rule before its own
    `sendSuccess`: `send_command_feedback false` is reported to nobody,
    `send_command_feedback true` is reported (and echoed to other ops).
11. `ForceLoadCommand` uses NON_ZERO counting: re-adding an already forced
    chunk in a range reports `added.single` for the one new chunk; a
    256-chunk removal over 2 forced chunks reports `removed.multiple` [2].
12. `fill` counts only changed blocks (re-fill → `commands.fill.failed`),
    `clone` counts every matching block (it first writes barriers), so an
    identical re-clone still succeeds with the full count.
13. `fill` checks only the two corners for loaded chunks
    (`getLoadedBlockPos`) before the volume check.
14. `strict` placement uses flags `2|816`, which include
    `UPDATE_SKIP_ON_PLACE`: strict sand never schedules its fall tick.
15. An unknown function TAG is not `arguments.function.tag.unknown`:
    `ServerFunctionLibrary.getTag` returns `List.of()`, so `/function #x:y`
    fails with `commands.function.scheduled.no_functions` (found by the
    stock witness, then traced in unz; expectation corrected).
16. 26.3 loot conditions dispatch on `type` (not `condition`) and
    `EntityPredicate` is a map keyed by sub-predicate id
    (`"minecraft:entity_type": ...`), as in `data/minecraft/loot_table/**`
    (found by the stock witness, then traced; expectation corrected).
17. `/help` usage text is brigadier `getSmartUsage` (`/list [uuids]`); only
    the `HelpCommand` prefix is asserted (stock showed the brackets).
18. Tellraw/title resolution: source = executor, entity override =
    recipient. `{"selector":"@s"}` names the EXECUTOR; a `*` score holder is
    the RECIPIENT.
19. `/deop` and `/kick` of yourself: dedicated servers are always
    "published" and never have a singleplayer owner, so self-kick works.
20. Console commands echo to ops as `chat.type.admin` ["Server", message];
    the console source never receives `log_admin_commands` echoes.
21. Suggestion ranges are brigadier's: an empty suggestion result carries
    range 0..0 on stock (not the cursor position), so only the id echo and
    the suggestion texts are asserted (my first draft asserted start 9;
    narrowed after the stock run). Brigadier also suggests child literals
    of a usable node without a `canUse` check: stock offers `reset` to a
    non-op typing `/random ` even though `reset` itself is GAMEMASTERS and
    absent from that player's tree; this row was dropped (brigadier-only).

## Coverage

| Mechanic | Vanilla source | Tests (`world::edge_cmds_*`) | Boundaries / rows |
| --- | --- | --- | --- |
| Command tree per permission level | `Commands.sendCommands/fillUsableCommands`, `ClientboundCommandsPacket`, `ArgumentTypeInfos`, `SuggestionProviders` | `tree::level0_join_tree_is_exact_and_unrestricted`, `tree::owner_tree_has_dedicated_roots_flags_redirects_and_bounds`, `tree::deop_resends_tree_equal_to_level0_tree` | exact level-0 root set (10), exact owner set (91, jfr excluded), FLAG_RESTRICTED (none at level 0; gamemode/random reset/sequence at 4), redirects tell/w→msg, tm→teammsg, tp→teleport, xp→experience, execute run→root, execute as→execute (fork), argument properties (entity flags, int/float bounds, time min, registry keys, greedy string), suggestion ids ask_server/summonable_entities/available_sounds, feature-gated gamerule absent |
| Dispatcher errors | `Commands.performCommand/finishParsing/getParseException`, `BrigadierExceptions` | `parse::dispatcher_unknown_command_argument_separator_contexts` | unknown command (short, long, empty), unknown argument (`list foo`, trailing space), expected separator (`random roll 5x`), ellipsis on/off, cursor |
| `/random` | `RandomCommand`, `MinMaxBounds`, `RangeArgument` | `parse::random_command_span_limits_and_parse_errors`, `parse::random_roll_broadcasts_to_every_player` | span 0 / 2147483646 / 2147483647, open ranges, swapped, empty, decimal, int overflow, gated reset/sequence, broadcast of roll vs private sample |
| Non-op target parsing | `EntitySelectorParser.parse/parseNameOrUUID`, `EntityArgument.parse/getPlayers` | `parse::nonop_selector_name_uuid_and_notfound_errors` | `@a/@s/@p[...]` not allowed, 16 vs 17 char names, UUID for players-only (cursor 0), offline name |
| `/help` | `HelpCommand` | `parse::nonop_help_lists_exactly_level0_commands` | one line per usable root, unusable target fails, sub-usage prefix |
| Coordinates | `WorldCoordinate(s)`, `LocalCoordinates`, `RotationArgument`, `ColumnPosArgument`, `BlockPosArgument.getSpawnablePos` | `parse::coordinate_mixing_incomplete_and_bounds_errors` | `~`/`^` mixing both ways, incomplete 3d/2d/rotation, decimal block pos, spawnable bounds ±30000000 / [-20000000, 20000000) |
| Selector option errors | `EntitySelectorParser`, `EntitySelectorOptions`, `InvertableSetOptionState`, `EntityArgument` | `parse::selector_option_errors_and_entity_argument_limits` | 27 rows: unknown/missing type, unterminated, unknown/valueless option, limit 0, duplicate limit/distance/gamemode/type/name, limit/sort on @s, sort name, negative distance/level, bad gamemode/type, negated-then-positive, 17-char name, single entity/player, players-only incl. `type=!cow`; `type=player` accepted |
| Selector semantics | `EntitySelector.findEntities/findPlayers/getPredicate/sortAndLimit`, `MinMaxBounds`, `AABB.intersects` | `selectors::selector_options_counts_and_boundaries`, `selectors::selector_sort_limit_and_nearest_entity_order` | distance inclusive both ends (2.0, 1.99, 0.71/0.70), dx/dy/dz incl. negative and zero-height face, tag/name/type negation sets, scores present/absent, limit, level/gamemode players-only, rotation wrap, @a/@p/@r/@s/@n, nearest/furthest from x/y/z origin, limit=2 multiple, re-tag failure |
| setworldspawn | `SetWorldSpawnCommand`, `LevelData.RespawnData.of`, `MinecraftServer.setRespawnData` | `world::setworldspawn_wraps_yaw_clamps_pitch_and_broadcasts_changes_only` | 370/100 → 10/90, 180/-90.5 → -180/-90, unchanged repeat (no packet), relative `~10 ~`, no-arg |
| spawnpoint | `SetSpawnCommand` | `world::spawnpoint_single_multiple_angles_and_bounds` | single/multiple, 400/-100 → 40/-90, out of bounds, no target |
| defaultgamemode | `DefaultGameModeCommands`, `DedicatedServer.getForcedGameType` | `world::defaultgamemode_always_succeeds_without_forcing_players` | repeat succeeds, no online change |
| difficulty | `DifficultyCommand`, `MinecraftServer.setDifficulty` | `world::difficulty_query_same_value_failure_and_broadcast` | query, same-value failure, broadcast to non-op |
| gamemode feedback | `GameModeCommand`, `CommandSourceStack.sendSuccess/broadcastToAdmins`, `ServerPlayer.acceptsSuccess` | `world::gamemode_feedback_routing_and_send_command_feedback` | self/other, unchanged mode silent, admin echo, non-op silence, `send_command_feedback` off/on |
| seed | `SeedCommand`, `ComponentUtils.copyOnClickText` | `world::seed_reply_is_copyable_component` | full component structure, stability |
| forceload | `ForceLoadCommand`, `CommandResponseTracker` | `world::forceload_lifecycle_limits_and_feedback` | 256 vs 272 chunks (both axes), NON_ZERO single/multiple, list order, query failure, ±30000000 bounds, negative chunk floor, remove all, none |
| kill | `KillCommand`, `EntityArgument.getEntities` | `world::kill_notfound_single_multiple_and_self` | no target, single, multiple, self |
| list uuids | `ListPlayersCommand`, `ComponentUtils.formatList` | `world::list_uuids_nonop_formats_name_and_uuid` | 1 vs 2 players, separator style, max players |
| teleport | `TeleportCommand`, `Relative`, `ServerPlayer.teleport`, `LookAt`, `ClientboundPlayerLookAtPacket` | `tp::teleport_centering_relative_flags_rotation_wrap_and_bounds`, `tp::teleport_facing_position_entity_and_anchor`, `tp::teleport_cross_dimension_packet_sequence` | centring matrix, relative masks 24/255/0, wrap 370/540, relative rotation, invalidPosition ×4, facing pos/entity/anchors, nether and back with packet order |
| op/deop/ban/pardon/banlist/whitelist/kick | `OpCommand`, `DeOpCommands`, `BanPlayerCommands`, `BanListCommands`, `PardonCommand`, `WhitelistCommand`, `KickCommand` | `admin::*` (5) | already-op/not-op failures, reason vs default reason, disconnect keys, banlist entries, whitelist on/off/add/remove/list/none twice each, default kick reason, self-kick |
| save-* | `SaveOnCommand`, `SaveOffCommand`, `SaveAllCommand` | `admin::save_on_off_already_and_save_all_order` | already on/off, save-all two messages in order |
| tick | `TickCommand`, `TimeArgument`, `ServerTickRateManager` | `admin::tick_rate_bounds_units_and_step_failures` | rate 0.5/1/10000/10000.5, step/stop/sprint-stop failures, freeze twice, 0.024s vs 0.025s, unit error, 2s = 40, broadcast packets |
| fill/setblock | `FillCommand`, `SetBlockCommand`, `BlockPosArgument.getLoadedBlockPos` | `blocks::fill_setblock_volume_limit_counting_and_bounds`, `blocks::strict_placement_skips_on_place_updates` | 32768 vs 33792, gamerule 8 vs 9, partial counting, unloaded/outofworld corners, y 319/320, -64/-65, keep, strict vs normal sand |
| clone | `CloneCommands` | `blocks::clone_overlap_limit_counting_and_modes` | overlap normal vs force, overlap-before-toobig, 8 vs 9, identical re-clone, masked all-air, filtered match/no match, move |
| execute | `ExecuteCommand` | `exec::execute_if_unless_conditions_and_counts`, `exec::execute_store_positioning_and_fork_feedback` | block/tag, score matches/operators, entity counts, dimension with `in`, loaded, blocks all/masked, inline predicate; store result/success incl. failure → 0; positioned/align/rotated/anchored; `as` fork feedback ×3 |
| gamerule | `GameRules.registerInteger/registerBoolean`, `GameRuleCommand` | `exec::gamerule_integer_bounds_bool_parse_and_not_set` | min-1/min/max/max+1 on four int rules, int overflow, bool parse, not_set, qualified literal, feature-gated rule |
| datapack/function | `DataPackCommand.getPack`, `FunctionArgument`, `FunctionCommand` | `exec::datapack_and_function_builtin_failures` | already enabled/disabled, unknown, no_flags, enabled list count, unknown function, unknown tag |
| trigger | `TriggerCommand`, `ScoreboardCommand` enable | `parse::nonop_trigger_unknown_objective_is_execution_error`, `exec::trigger_enable_lock_set_add_and_operator_echo`, `suggest::trigger_suggestions_follow_enable_and_lock` | unprimed/invalid/notFound, lock after use, set/add, enable failed/invalid, admin echo, suggestion filtering |
| tellraw/title | `TellRawCommand`, `TitleCommand.showTitle`, `SelectorContents`, `ScoreContents`, `ResolutionContext` | `exec::tellraw_and_title_resolve_against_executor_and_recipient` | executor vs recipient resolution, empty selector, styles, no feedback, actionbar |
| suggestions | `ServerCommandSuggestionsProvider`, `ClientboundCommandSuggestionsPacket` | `suggest::nonop_suggestions_echo_id_and_filter_by_permission` | id echo, trigger provider empty, unusable root empty |
| console routing | `MinecraftServer.createCommandSourceStack`, `broadcastToAdmins` | `suggest::console_command_feedback_reaches_ops_as_server` | op echo "Server", non-op target only its own message |

## Defects

Repro for every row: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_cmds_<file>::<test>` in an isolated copy.

| ID | Class | Tests | Vanilla expectation (source) | Observed on SmolMC |
| --- | --- | --- | --- | --- |
| WLD-edge_cmds-01 | DISCREPANCY | `tree::level0_join_tree_is_exact_and_unrestricted` | Level-0 tree roots exactly {help, list, me, msg, random, teammsg, tell, tm, trigger, w} with redirects and argument nodes (`Commands.fillUsableCommands`, `MsgCommand`, `TeamMsgCommand`, `RandomCommand`, `TriggerCommand`) | Roots {bossbar, clear, effect, gamemode, give, kill, scoreboard, summon, time, title, tp, world}: 12 gamemaster/non-vanilla literals leaked (extends WLD-13), and none of the 10 level-0 commands exist (no msg/tell/w/tm redirects, no random/trigger nodes) |
| WLD-edge_cmds-02 | MISSING | `parse::dispatcher_unknown_command_argument_separator_contexts`, `parse::nonop_selector_name_uuid_and_notfound_errors` | Brigadier parse errors: red `command.unknown.command` / `command.unknown.argument` / `command.expected.separator` / `argument.entity.*` + GRAY context line (`Commands.finishParsing`) | One plain `"[System] Command unavailable."` string; no translatable key, no context line (see also WLD-07/WLD-11) |
| WLD-edge_cmds-03 | MISSING | `parse::random_command_span_limits_and_parse_errors`, `parse::random_roll_broadcasts_to_every_player` | `/random value|roll` available at level 0 (`RandomCommand`) | `"[System] Command unavailable."`; no `commands.random.*` |
| WLD-edge_cmds-04 | MISSING | `parse::nonop_help_lists_exactly_level0_commands` | `/help` lists one `/usage` line per usable root (`HelpCommand`) | No reply lines (timeout waiting for 10 lines) |
| WLD-edge_cmds-05 | MISSING | `parse::nonop_trigger_unknown_objective_is_execution_error` (+ op-gated trigger tests) | `/trigger` at level 0 (`TriggerCommand`), `arguments.objective.notFound` | `"[System] Command unavailable."` |
| WLD-edge_cmds-06 | MISSING | `world::list_uuids_nonop_formats_name_and_uuid` | `/list uuids` (level 0) → `commands.list.players` [n, 20, `commands.list.nameAndId`…] | No `commands.list.players` (cf. WLD-07: `/list` unavailable) |
| WLD-edge_cmds-07 | MISSING | `suggest::nonop_suggestions_echo_id_and_filter_by_permission` | `ServerboundCommandSuggestionPacket` answered by `ClientboundCommandSuggestionsPacket` with the same id | No suggestions packet within 10 ticks |
| WLD-edge_cmds-08 | MISSING | the 34 operator-gated scenarios in `tree`, `parse` (coordinates, selector options), `selectors`, `world` (except list uuids), `tp`, `admin`, `blocks`, `exec` (except none), `suggest` (trigger, console) | Operator permission via `/op` (`PlayerList.op`, EntityEvent 28 + Commands) and a console source (`MinecraftServer.createCommandSourceStack`) | Fixture panic: `MISSING FUNCTIONALITY: cannot grant operator status ... no operator list, ops.json, permission level or console command source`. The full vanilla assertions follow the fixture and become meaningful once an operator path exists |

## Open questions

- None about expectations: every expectation has a passing stock witness.
  Two expectations were wrong at first and were corrected only after
  tracing the reason in `unz/` (traps 15, 16); traps 17 and 21 narrowed
  assertions to the part `unz/` determines (brigadier output).
- `commands.rs::non_operator_command_tree_excludes_gamemaster_commands`
  uses a hand-written decoder that skips unknown argument properties
  (`_ => {}`); it is correct for the current tree but would mis-decode
  argument types with properties it does not list. Not changed (not my
  file); `edge_cmds_support::Tree::decode` covers every serializer in
  `ArgumentTypeInfos`.

## Not yet covered (with reason)

- ~~Tree shapes at permission levels 1, 2 and 3~~: now covered (2026-12-08)
  by `edge_wres_perm_tree::{command_trees_at_levels_1_2_3_match_their_requirements,
  command_execution_gates_at_each_level_boundary}`, using
  `StockOptions::op(name, level)` (`ops.json` levels). Level 1 equals level
  0 (no vanilla command uses MODERATORS). See world-edge_wres.md.
- `/stop`, `/transfer`, `/perf`, `/debug`: since covered by the audit
  (`edge_waudit_cmd_server::*`, `edge_waudit_fn_func::*`). `/publish` and
  `/jfr` are not registered on a dedicated server / depend on the JVM
  (world-edge_waudit.md 1.6).
- `datapack disable vanilla` / `datapack enable <feature pack>`: the
  disable/enable paths are covered by `edge_waudit_fn_pack::*`; feature
  packs in a world created with them (`disable.failed.feature`,
  `enable.failed`) by `edge_wres_feat_pack::*`.
- Superseded suggestion requests (`ServerCommandSuggestionsProvider`
  drops older unanswered requests): depends on netty vs server-thread
  timing on stock, not deterministic.
- Brigadier-only behaviours (literal suggestion lists beyond the permission
  filter, smart-usage formatting): not in `unz/`.
- `execute store ... storage/block/entity/bossbar`, `execute summon`,
  `execute on`, `return`, macros: beyond this slice's world-management
  scope.

## Negative / mutation validation

- The SmolMC failures are themselves negative evidence: the level-0 tree
  test reports the exact leaked and missing literals; the dispatcher test
  rejects a single plain-text reply; every op-gated test stops at the
  fixture with the full assertion still pending.
- Two stock runs failed against my first expectations (function tag,
  inline predicate syntax) and two (help usage, suggestion range) against
  over-specified brigadier-dependent assertions, showing the witnesses do
  discriminate; each was corrected only after locating the cause in `unz/`
  or recognising it as brigadier-only (traps 15–17, 21).
- `edge_cmds_support_self_check` pins the UUID formatter and the sortedness
  and containment of the root sets.

## Stock witness results

All on unmodified vanilla 26.3 (`smolmc-flat`), 2026-12-08. Final full run
(`--test-threads=2`, 634 s, `${VL_WORK_DIR:-/tmp/vl-work}/world-cmds/stock-final.log`):
39/43 pass. Of the 4 failures, 3 were `ENV`: the stock operator gate
(EntityEvent 28 + Commands) arrived after the 40-quiet-period budget on a
host shared with other agents' stock servers (the dump at panic time
already contains EntityEvent 28); 1 was the brigadier-only `/random `
suggestion row (trap 21), removed. Rerun of those 4 alone
(`--test-threads=1`, `stock-rerun.log`): 4/4 pass. Every one of the 43
witnesses has therefore passed on the final code.

| File | Witnesses | Result |
| --- | --- | --- |
| tree | 3 | 3 pass |
| parse | 8 | 8 pass |
| selectors | 2 | 2 pass |
| world | 9 | 9 pass |
| tp | 3 | 3 pass |
| admin | 6 | 6 pass |
| blocks | 3 | 3 pass |
| exec | 6 | 6 pass |
| suggest | 3 | 3 pass |

If a witness fails with `stock: operator gate ... not observed`, rerun it
alone (`--test-threads=1`); it is the same `ENV` load symptom.
