# World edge cases: multiplayer social surface (`edge_social`)

Module: `crates/sessions/src/vanilla_likeness/world/edge_social_*.rs`
Run (SmolMC): `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_social_ -- --test-threads=4`
Run (stock witnesses): `VL_REFERENCE_ROOT=$REPO_ROOT CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_social_ -- --ignored --test-threads=2`
Status of every test: **awaiting independent validation**.

Slice: player list (PlayerInfoUpdate action sets and fields), teams
(`/team` and `ClientboundSetPlayerTeamPacket`, collision rules),
scoreboard (`/scoreboard`, `/trigger`, criteria, packets), boss bars,
titles, experience, and the game-mode surface (abilities, flight, previous
mode). Expected values come only from `unz/net/minecraft/**`; every
scenario has a stock witness that ran the same body against unmodified
vanilla 26.3.

Every scenario is one `async fn(&Backend, ...)`; `edge_social_support::social_cases!`
generates a SmolMC test `edge_social_<file>::<case>` and a stock witness
`edge_social_<file>::stock::<case>` with the same body. Commands run as a
real `ServerboundChatCommandPacket` from an operator player (`SocialOp`):
stock console `op`, SmolMC `Server::grant_operator`. Game-mode changes that
are not themselves under test go through the server (stock console
`gamemode`, SmolMC `Service::set_game_mode`), so the game-mode and tab-list
scenarios do not need the operator gate on SmolMC.

| File | Content | SmolMC tests | Stock witnesses |
| --- | --- | --- | --- |
| `edge_social_support.rs` | operator join, command/feedback helpers (`cmd`, `cmd_any`, `silent` with an `/xp query` sentinel), console/fixture game mode, decoders: PlayerInfoUpdate (all 8 actions), PlayerInfoRemove, SetPlayerTeam (full parameters), SetObjective and SetScore with number formats, Play `ClientInformation` and `ChangeGameMode` encoders, `social_cases!` | – | – |
| `edge_social_tablist.rs` | join initialising packets (empty + self, field values, ORDER before HAT), UPDATE_GAME_MODE-only broadcasts per mode and none for unchanged modes, UPDATE_HAT only on a hat change, F3+F4 packet with/without permission, rejoin keeps mode and previous mode, 601-tick latency refresh | 7 | 6 |
| `edge_social_gamemode.rs` | spectator→creative flight kept/cleared at 0, 0.5, 0.99, 1.0, 1.01, 5 blocks; creative flight not restored after survival, kept mid-air through spectator; both abilities packets per change with default speeds; Respawn previous mode (absent / creative / survival); `/gamemode` self, other, unchanged | 11 | 11 |
| `edge_social_teams.rs` | add = method 0 + method 2, duplicate; every nametag, collision and death-message value and unchanged error; option bits; 16 colour ids + reset; prefix/suffix/display name; join/rejoin/move/fake/leave; empty/remove; list; late-joiner sync; 9-row collision-rule push matrix | 20 | 20 |
| `edge_social_scoreboard.rs` | 19 display slots, clear/replace/remove tracking, modify displayname/rendertype/displayautoupdate/numberformat, health (hearts, ceil, read-only), level/xp, armor, food, air criteria, trigger cycle with a non-operator, set/add/remove zero and unchanged, reset paths, score display names, per-score number formats, display auto-update, lists, late-joiner sync | 19 | 19 |
| `edge_social_bossbar.rs` | defaults and errors, every colour/style ordinal, value/max clamp and no-op progress, rename, hidden bar suppresses updates and re-adds, player-set diff, lists, re-add on reconnect | 8 | 8 |
| `edge_social_titles.rs` | time units and rounding, tick-count and unit errors, per-target selector resolution and styles, multiple/missing targets, one packet kind per subcommand | 4 | 4 |
| `edge_social_xp.rs` | 2147483647-point float runaway then total wraps to 0, level saturation and MIN reset, multi-level borrow and total clamp, no SetExperience for no-op commands, level-up sound (multiples of 5, cooldown, volume) | 5 (+1 port unit test) | 5 |

Totals: **74 SmolMC scenario tests (+1 unit test), 73 stock witnesses.**
(`latency_broadcast_every_601_ticks` is SmolMC-only; see "Not yet covered".)

## STATUS (2026-12-08)

- Authoring complete; the world shard compiles in the copy with no
  warnings; files are `rustfmt`-clean.
- SmolMC: 1 pass (port unit test), 74 fail. 58 stop at the operator gate
  (PRM-01, MISSING). 16 reach vanilla assertions or fixtures without the gate and fail
  on real discrepancies (defects below).
- Stock: see "Stock witness results".

## Traps found while tracing (each changes an expected value)

- `PlayerList.placeNewPlayer` sends the joiner `createPlayerInitializing(this.players)`
  **before** adding it, so the very first player gets a PlayerInfoUpdate
  with action set 0xFF and **zero entries**, then a second one with itself.
- PlayerInfoUpdate actions are written in ordinal order: UPDATE_LIST_ORDER
  (6) comes **before** UPDATE_HAT (7) although `createPlayerInitializing`
  lists HAT first.
- A game-mode change sends **two identical PlayerAbilities** packets
  (`changeGameModeForPlayer` and `setGameMode` both call
  `onUpdateAbilities`), in the order Abilities, PlayerInfoUpdate(0x04),
  GameEvent(3), Abilities. An unchanged mode sends nothing at all.
- CREATIVE does not touch `flying`; leaving spectator for creative clears it
  only when `isInRangeOfGround`, i.e. `getAvailableSpaceBelow(1.0) < 1.0`.
  Exactly 1.0 block of air below the feet keeps flying (flags 15); 0.99
  lands (13). Survival clears flying, so creative after survival never
  restores it.
- The periodic latency refresh is every **601** ticks (`++counter > 600`)
  and runs while `tick freeze` is active (`MinecraftServer.tickChildren`
  calls `playerList.tick()` unconditionally).
- `/team add` sends method 0 **and then method 2** (`createTeam` calls
  `setDisplayName` after `addPlayerTeam`), even without a display name; the
  add packet always carries the literal team name as display.
- Joining the team one is already in removes and re-adds: method 4 then
  method 3, with success feedback. `/team leave` for a player in no team is
  not an error: `commands.team.leave.success.multiple` with 0.
- Prefix and suffix have no "unchanged" check: repeating one re-sends
  method 2. `deathMessageVisibility` is not on the wire; changing it still
  sends a method-2 packet with unchanged parameters.
- `EntitySelector.pushableBy` as written makes **PUSH_OTHER_TEAMS push only
  teammates** and PUSH_OWN_TEAM push everyone except teammates (confirmed
  on stock).
- `Scoreboard.resetSinglePlayerScore`: removing a holder's **last** score
  removes the holder and sends `ResetScore(owner, null)`, not the
  objective name; and that holder-removal reset is sent whenever *any*
  objective is tracked, even if the reset objective is not displayed.
- A tracked objective's new score always syncs once (also value 0 and a
  display-name-only score); later `set` to the same value, `add 0`,
  `remove 0` and an equal display name send nothing, while per-score
  number formats always re-send.
- Health criterion: `Mth.ceil(health + absorption)`, so 17.0 → 16.5 sends
  no SetScore and 16.0 does; no score exists until the value first changes
  after the objective is created.
- `scoreboard objectives modify ... displayname/rendertype/displayautoupdate`
  with an equal value is silent (no message, no packet); `numberformat`
  always applies.
- `trigger`: `enable` on a new score sends SetScore 0 (new score sync), but
  re-enabling an existing locked score sends nothing.
- Boss bars: while hidden, colour/value/name changes send nothing and
  `visible true` re-adds with the current state; `set value` that leaves the
  clamped progress equal (200 after 150 with max 100) replies success but
  sends no UPDATE_PROGRESS; removing a hidden bar sends no REMOVE.
- `TimeArgument` rounds (`Math.round(value × unit)`), e.g. `0.024s` → 0.
- `/xp add 2147483647 points` from level 0 does not stop near level 21 000:
  the float progress (~3.07e8) absorbs `- 1.0F`, so the carry loop runs
  until `getXpNeededForNextLevel` exceeds it (hundreds of millions of
  levels; the scenario uses a bit-exact port). One more point wraps the
  int total to MIN_VALUE, which `Mth.clamp` turns into 0.
- `/xp add 0 ...`, `set levels` to the current level and `set points` to the
  same progress reply success but send no SetExperience;
  `giveExperienceLevels(+1)` at the saturated maximum still sends one.

## Coverage

| Mechanic | Vanilla source | Tests | Boundaries / variants |
| --- | --- | --- | --- |
| Join PlayerInfoUpdate packets and fields | `PlayerList.placeNewPlayer` 194-198, `ClientboundPlayerInfoUpdatePacket` | `tablist::join_sends_empty_then_self_initializing_entries` | first joiner, second joiner, existing player's view; all 8 fields |
| UPDATE_GAME_MODE | `ServerPlayerGameMode.changeGameModeForPlayer` | `tablist::game_mode_change_broadcasts_update_game_mode_only` | modes 1,2,3,1,0; unchanged mode |
| UPDATE_HAT | `handleClientInformation` 2408-2417 | `tablist::hat_toggle_broadcasts_update_hat_only_on_change` | off, same, other part, on |
| UPDATE_LATENCY period | `PlayerList.tick` 505-510 | `tablist::latency_broadcast_every_601_ticks` (SmolMC only) | none in 600, one at 601 |
| ChangeGameMode packet permission | `handleChangeGameMode` 2430-2437 | `tablist::{non_,}operator_change_game_mode_packet_*` | non-op ignored, op applied |
| Mode persistence | `ServerPlayer.storeGameTypes`, `createCommonSpawnInfo` | `tablist::rejoin_login_keeps_game_mode_and_previous` | Login mode/previous, abilities, tab entry |
| Abilities per mode, flight | `GameType.updatePlayerAbilities`, `isInRangeOfGround`, `getAvailableSpaceBelow` | `gamemode::spectator_to_creative_*`, `creative_flight_not_restored_and_kept_midair` | h = 0, 0.5, 0.99, 1.0, 1.01, 5; flags 0/7/13/15; speeds |
| Previous mode in Respawn | `PlayerList.respawn`, `restoreFrom` | `gamemode::respawn_previous_mode_*` | none, creative, survival |
| `/gamemode` feedback | `GameModeCommand` | `gamemode::gamemode_command_self_other_unchanged_feedback` | self, other + target notice, unchanged, `@a` partial |
| Team packets and options | `TeamCommand`, `PlayerTeam`, `ServerScoreboard`, `ClientboundSetPlayerTeamPacket` | `teams::team_*` | every option value, unchanged errors, 16 colours, methods 0–4 |
| Collision rules | `EntitySelector.pushableBy`, `LivingEntity.pushEntities` | `teams::push_*` (9) | no team, never (either side), always, pushOwnTeam ×2, pushOtherTeams ×3 |
| Objectives and display slots | `ServerScoreboard.setDisplayObjective`, `getStart/StopTrackingPackets`, `DisplaySlot` | `scoreboard::scoreboard_every_display_slot_*`, `_clear_slot_*`, `_replace_slot_*`, `_remove_displayed_*` | all 19 slot ids, clear keep/stop, replace order, remove in 2 slots |
| Objective modify | `ScoreboardCommand.setDisplayName/setRenderType/setDisplayAutoUpdate/setObjectiveFormat` | `scoreboard::scoreboard_modify_*` | changed vs unchanged, hearts/integer, blank/fixed/styled/clear |
| Criteria (non-combat) | `ServerPlayer.doTick` 773-810, `ObjectiveCriteria` | `scoreboard::scoreboard_health_*`, `_level_and_xp_*`, `_armor_*`, `_food_*`, `_air_*` | ceil 16.5/16.0, read-only, no score before change |
| Trigger | `ScoreboardCommand.enableTrigger`, `TriggerCommand` | `scoreboard::scoreboard_trigger_enable_and_lock_cycle` | unprimed, enable new/existing, simple/add/set, same value, invalid objective |
| Score values / resets / display / formats | `Scoreboard.getOrCreatePlayerScore`, `resetSinglePlayerScore`, `resetAllPlayerScores` | `scoreboard::scoreboard_set_add_remove_*`, `_reset_*`, `_score_display_name_*`, `_score_number_format_*`, `_display_auto_update_*` | 0 / unchanged / negative add, last-score reset, untracked reset |
| Lists and late joiners | `ScoreboardCommand.list*`, `PlayerList.updateEntireScoreboard` | `scoreboard::scoreboard_players_and_objectives_lists`, `_state_synced_to_late_joiner`, `teams::team_state_synced_to_late_joiner` | empty/non-empty, entries |
| Boss bars | `BossBarCommands`, `CustomBossEvent`, `ServerBossEvent`, `BossEvent` | `bossbar::*` (8) | 7 colours, 5 styles, clamp, hidden, player diff, reconnect |
| Titles | `TitleCommand`, `TimeArgument` | `titles::*` (4) | units s/t/d, rounding, < 0, bad unit, @a, no target |
| Experience | `Player.giveExperiencePoints/Levels`, `ServerPlayer` overrides, `ExperienceCommand` | `xp::*` (5) | MAX points, wrap, MAX/MIN levels, multi-level borrow, 0 adds, cooldown sound |

Existing coverage deliberately not repeated: `commands_matrix.rs` (basic
objective/score/bossbar/title/team lifecycles, team colour red),
`score_arithmetic.rs` (every `players operation`), `experience_boundaries.rs`
(per-level limits, single-step carry/borrow), `gamerules_modes.rs`
(spectator flags 7 and action rejection), `protocol/join.rs` (join action
byte 0xFF, survival abilities), `multiplayer.rs` (PlayerInfoRemove on quit,
`/list`), `combat/pvp_scoreboard.rs` (kill/death/team-kill criteria),
`combat/pvp_teams.rs` and `pvp_death_visibility.rs` (friendly fire and
death-message routing).

## Stock witness results

All 73 witnesses pass (`--test-threads=2`, run per file in the copy on
2026-12-08): tablist 6/6 and gamemode 11/11 (97 s together), teams 20/20
(159 s), scoreboard 19/19 (257 s), bossbar 8/8 (106 s), titles 4/4 (60 s),
xp 5/5 (97 s). No retries were needed and no witness was weakened; every
scenario passed on its first stock run. This includes the source quirks
listed under "Traps" (PUSH_OTHER_TEAMS pushing only teammates, the
0xFF/zero-entry join packet, the doubled abilities packet, ResetScore with
a null objective for a holder's last score, the 2147483647-point float
runaway).

## Defects (SmolMC, first failure per test)

Repro: `scripts/vanilla_likeness/test.sh vanilla_likeness::world::edge_social_<file>::<test> -- --nocapture`.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro filter |
| --- | --- | --- | --- | --- | --- |
| PRM-01 (extended) | MISSING | 58 tests: all of `teams`, `scoreboard`, `bossbar`, `titles`, `xp`, plus `gamemode::gamemode_command_self_other_unchanged_feedback`, `tablist::operator_change_game_mode_packet_switches_mode` | `/team`, `/scoreboard`, `/bossbar`, `/title`, `/xp`, `/gamemode` need gamemaster permission (`Commands.LEVEL_GAMEMASTERS`) | `MISSING FUNCTIONALITY: cannot grant operator status to SocialOp` | `edge_social_teams::team_add_sends_add_then_change_and_rejects_duplicate` |
| WLD-edge_social-01 | DISCREPANCY | `tablist::join_sends_empty_then_self_initializing_entries` | first joiner gets two PlayerInfoUpdate(0xFF): `[]` then `[self]`; entries carry latency, null display name, order 0 (`PlayerList.placeNewPlayer` 194-198, `Entry(ServerPlayer)`) | one packet, action set 0x8F (no UPDATE_LATENCY, UPDATE_DISPLAY_NAME, UPDATE_LIST_ORDER), no empty pre-packet | `edge_social_tablist::join_sends_empty_then_self_initializing_entries` |
| WLD-edge_social-02 | MISSING | `tablist::game_mode_change_broadcasts_update_game_mode_only` | each change: Abilities, PlayerInfoUpdate(0x04) to every player, GameEvent(3), Abilities (`changeGameModeForPlayer`, `setGameMode`) | only GameEvent(3) then one Abilities; no UPDATE_GAME_MODE broadcast | `edge_social_tablist::game_mode_change` |
| WLD-edge_social-03 | DISCREPANCY | `gamemode::creative_flight_not_restored_and_kept_midair`, `respawn_previous_mode_creative_after_switch_back`, `respawn_previous_mode_survival_in_adventure` | two identical Abilities packets per mode change | one Abilities packet (GameEvent first) | `edge_social_gamemode::creative_flight` |
| WLD-edge_social-04 | MISSING | `tablist::hat_toggle_broadcasts_update_hat_only_on_change` | Play `ClientInformation` hat change → PlayerInfoUpdate(UPDATE_HAT) to all (`handleClientInformation` 2408-2417) | no PlayerInfoUpdate | `edge_social_tablist::hat_toggle` |
| WLD-edge_social-05 | DISCREPANCY | `tablist::non_operator_change_game_mode_packet_ignored` | `ServerboundChangeGameModePacket` without permission is only logged (`handleChangeGameMode` 2430-2437) | connection closed (`UnexpectedEof`) | `edge_social_tablist::non_operator_change` |
| WLD-edge_social-06 | MISSING | `tablist::rejoin_login_keeps_game_mode_and_previous` | creative player rejoins with Login (1, previous 0) (`storeGameTypes`, `createCommonSpawnInfo`) | Login (0, -1): mode not kept across reconnect | `edge_social_tablist::rejoin_login` |
| WLD-edge_social-07 | MISSING | `tablist::latency_broadcast_every_601_ticks` | UPDATE_LATENCY-only broadcast every 601 ticks (`PlayerList.tick`) | none within 601 ticks | `edge_social_tablist::latency_broadcast` |
| WLD-edge_social-08 | MISSING | 6 `gamemode::spectator_to_creative_*` | spectator via `ServerPlayer.setGameMode(SPECTATOR)` | `Service::set_game_mode(.., 3)` → `InvalidRequest` (fixture refused) | `edge_social_gamemode::spectator_to_creative_on_ground_lands` |
| WLD-edge_social-09 | DISCREPANCY | `gamemode::respawn_previous_mode_absent_on_first_death` | Respawn copies the mode (`restoreFrom`); no CHANGE_GAME_MODE GameEvent on respawn | a GameEvent(3) is sent with the respawn | `edge_social_gamemode::respawn_previous_mode_absent` |

## Open questions

- **Existing test contradicted by vanilla and stock**:
  `world/commands_matrix.rs::scoreboard_players_set_add_remove_and_reset`
  expects `ResetScore { owner: "ScorePlayer", objective: Some("pts") }`
  after `scoreboard players reset ScorePlayer pts`, where `ScorePlayer` has
  no other score. `world/scores/Scoreboard.java` `resetSinglePlayerScore`
  218-235 removes the now empty holder and calls `onPlayerRemoved`, which
  `server/ServerScoreboard.java` 76-83 turns into `ResetScore(owner, null)`.
  The stock witness `scoreboard::stock::scoreboard_reset_specific_all_and_holder_removal`
  observes exactly that (Foo's last score, Bar, Und). The existing test was
  not edited; the suite owner should correct its expectation to
  `objective: None` (or give the holder a second score).
- `INITIALIZE_CHAT` after a `ServerboundChatSessionUpdatePacket` was not
  tested: it needs a profile key signed by the Mojang services key
  (`ProfilePublicKey.createValidated`); with no services key the stock
  server ignores the session, with one it disconnects for a bad signature,
  and which applies depends on the reference environment.

## Not yet covered (with reason)

- UPDATE_LISTED, UPDATE_DISPLAY_NAME and UPDATE_LIST_ORDER after join: no
  vanilla server path changes them (`getTabListDisplayName` null,
  `getTabListOrder` 0, `Entry` listed true); only the initial values are
  asserted. Tab-list header/footer: no vanilla command sets it.
- Exact UPDATE_LATENCY period on stock: `playerList.tick()` runs on every
  real tick even while frozen, so the stepped stock clock cannot measure it
  (SmolMC-only test). Latency values are wall-clock based; only `>= 0` is
  asserted.
- Name-tag visibility and see-friendly-invisibles effects: client rendering
  only (`Entity.isInvisibleTo` has no server caller in `unz/`); only the
  wire option values are asserted.
- Exact level-up sound cooldown edge (100 vs 101 ticks): stock players tick
  in real time while frozen.
- `/defaultgamemode` and `force-gamemode`: outside this slice's list.

## Negative / mutation validation evidence

- Expectation mutations run against stock in the copy, then reverted (all
  three witnesses failed as they should):
  - `teams::stock::push_other_teams_rule_spares_teamless` with
    `expect = true` → `cow pushed? left: false right: true`.
  - `scoreboard::stock::scoreboard_health_criterion_hearts_ceil_and_readonly`
    expecting SetScore 17 at health 16.5 → `left: [] right: [Score(.. 17 ..)]`.
  - `gamemode::stock::spectator_to_creative_exactly_1_up_keeps_flying`
    expecting 13 → `left: 15 right: 13`.
- Paired stock outcomes show the assertions discriminate: flight kept at
  1.0 vs cleared at 0.99; pushed vs not pushed across the 9 collision rows;
  SetScore at 16.0 vs none at 16.5; level-up sound at level 5 and 35 vs none
  at 10, 5 (loss) and 9.
- SmolMC's observed wrong values fail the non-gated tests (WLD-edge_social-01
  to -09), e.g. action set 0x8F instead of 0xFF, one abilities packet
  instead of two, Login (0, -1) instead of (1, 0).

## Harness notes

- No shared harness file was changed. `edge_social_support::set_mode`
  calls `Service::set_game_mode` itself (same call as
  `Server::fixture_game_mode`) only to report a refusal as `MISSING
  FUNCTIONALITY` instead of a bare `expect` panic.
- Stock PlayerInfoUpdate latency refreshes can arrive during any scenario;
  the tab-list assertions ignore latency-only (0x10) packets except in the
  latency test.
