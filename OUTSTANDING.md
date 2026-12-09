# Outstanding work

What is known to be unfinished, in priority order. [ROADMAP.md](ROADMAP.md)
lists completed milestones and direction. The vanilla-likeness
[defect inventory](docs/vanilla-likeness/DEFECTS.md) holds per-test evidence.
This page holds the decisions and the order of work. Update it when an item
lands or a priority changes.

The latest December 8 snapshot is `production-families` (`4439b60`). The
[test-status page](docs/vanilla-likeness/test-status/README.md) has the
per-category grid.

| Measure | Value |
| --- | --- |
| Vanilla-likeness registrations | 14,019. The run skipped 6: three 180,000-tick weather tests and their stock witnesses. 12,325 executed and 1,688 were opt-in stock witnesses |
| Passing | 4,786 (38.8% of executed). No test that passed in the previous snapshot fails now |
| Possibly missing functionality (gray) | 310 |
| Re-implementation required (red) | 7,229 |

Status words: **Blocked** means it needs a maintainer decision.
**Ready** means it can start once authorized. **Open** means it needs
research first. **Landed** means the scoped change is on main.

## 1. Maintainer decisions

`AGENTS.md` says no new milestone starts without explicit authorization.
Every item in section 2 is milestone work.

| # | Decision | Why it matters | Status |
| --- | --- | --- | --- |
| D1 | Set the scope of the next vanilla-parity milestone | Item components, recipes, command handlers, and gameplay behavior still account for many failures | Blocked |
| D2 | POLICY defects: keep or drop the arena starter kit, the "You were defeated in the arena." death message, and `ItemsKeep` death drops | Each is a deliberate difference from vanilla, and tests flag every one (CMB-06, CMB-10, CMB-edge_death-02/06) | Blocked |
| D3 | Existing tests the stock witnesses suggest are wrong. Combat: about ten, listed in [combat.md](docs/vanilla-likeness/areas/combat.md#existing-tests-the-slices-believe-are-wrong-not-edited). World: about nine, listed in [world.md](docs/vanilla-likeness/areas/world.md#existing-tests-the-slices-believe-are-wrong-not-edited). Examples: zero-motion knockback, `clocks[0]` readers, interior LightUpdate, the speed-limit boundary, difficulty after restart, `gamerule_roundtrip_send_command_feedback`, `weather::weather_cycle_and_command_exist_in_server_protocol`, `weather_deep::weather_{rain,thunder,clear}_ramps` | AUTHORING.md forbids silent edits. An independent reviewer must decide. | Blocked |
| D4 | Project license | Needed before claiming reuse rights or shipping release artifacts (ROADMAP open work) | Blocked |
| D5 | Signed chat: the harness runs `enforce-secure-profile=false`, while vanilla's dedicated default is `true`. Decide which mode SmolMC targets | Unsigned-chat World tests assume `false` | Blocked |
| D6 | The `edge_wres_*` dual scenarios set `server.properties` and `ops.json` options. The SmolMC harness check `smolmc_options` still panics on any option, and `edge_wres_support_self_check` asserts that panic, so `edge_wres_perm_spawn` cannot pass even though production honours `spawn-protection`. Decide whether the harness may apply options | It blocks the edge_wres option tests (WLD-edge_wres-02) | Blocked |
| D7 | Accepted M3/M4B movement behaviour replaced by vanilla 26.3 `handleMovePlayer` rules (`da5b8b3`): a move above the speed limit is corrected instead of disconnecting at 32 blocks of travel credit, a blocked move reverts to its start instead of snapping to the collision point, and a mismatched teleport acknowledgement is a movement instead of a disconnect | Changes user-accepted milestone behaviour. Approved on 2026-12-09 to match vanilla behavior. | Landed |
| D8 | Library and test-harness view and simulation distance stay at 2 chunks (`properties::LIBRARY_VIEW_DISTANCE`); the server binary uses vanilla's 10 from `server.properties` (`c47cbc7`) | Two World tests assume a harness at view distance 10 (`edge_chunks_view::login_advertises_dedicated_default_view_and_simulation_distance`, `edge_session_misc::client_view_distance_below_two_is_clamped_to_two`) and stay red. Decision (2026-12-09): keep the test harness and library view distance at 2 chunks. | Landed |

## 2. SmolMC parity blockers

Counts come from the [snapshot](docs/vanilla-likeness/test-status/README.md)
and its first-failure index in `target/vl-status/production-families/`.
A test unblocked here can still fail on a later assertion.

| # | Work | First-failure tests | Notes | Status |
| --- | --- | ---: | --- | --- |
| P1 | **Represent the full item registry.** | — | `a3f6b09` adds all 1,658 item IDs and generated profiles. Item behavior and components have their own gaps. | Landed |
| P2 | **Represent all block states.** | — | `a3f6b09` adds 35,723 states across 1,286 blocks. Placement, updates, and interactions still need per-block validation. | Landed |
| P3 | **Expand vanilla command handlers.** | — | `719b1ed` adds operators, console, permission-filtered command trees, and harness hooks. `d99f024` adds `/gamerule`, `/difficulty`, and `/defaultgamemode`. Five families landed on 2026-12-08: scoreboard/team/tag/trigger (`790fc34`), setblock/fill/clone/execute/data/function/datapack (`d557265`), chat/messaging/admin (`e47a87e`), xp/gamemode/spawnpoint/kill (`08f2e8f`), and weather/worldborder/tick/seed/forceload (`e862496`). Still missing: `/damage`, `/enchant`, `/item`, `/ride` and others. [Command core](docs/COMMAND_CORE.md) | Open |
| P4 | **Crafting results.** Recipes produce an empty result slot. | 1,900 | Recheck pending recipes against the expanded item registry. | Open |
| P5 | **Item data components:** enchantments, custom names, potion contents, `weapon`, `blocks_attacks`, `death_protection` and others. The current `Item` stores only id, count and damage. | — | The creative-slot decoder drops any stack with an unsupported component (CMB-edge_enchant-01). | Open |
| P6 | **Mobs, effects and game modes:** spectator mode landed in `08f2e8f`; still missing are effects such as haste, mining fatigue, slow falling, levitation, darkness, health boost, oozing, wind charged and weaving; mobs such as husk, wither skeleton, guardians, iron golem, wolf, bee and warden | — | CMB-26, CMB-05, CMB-edge_effects-01, CMB-edge_mobcfg-04 | Ready |
| P8 | **`server.properties` keys not honoured yet.** `4439b60` honours 15 keys ([SERVER_PROPERTIES.md](docs/SERVER_PROPERTIES.md)). Missing: `view-distance`/`simulation-distance` (the view radius is fixed at 2), `hardcore`, `force-gamemode`, `function-permission-level`, `entity-broadcast-range-percentage`, `allow-flight`, `accepts-transfers`, resource packs, RCON/query/management. `whitelist.json` (and the banned lists) are not persisted, which is why `white-list` defaults to `false` | — | Each key's row in the doc | Open |
| P9 | **Login refusals after Login Finished.** Bans, the whitelist and `server_full` are checked after the Login Finished acknowledgement, and the refusal uses the login-state disconnect packet. Vanilla `canPlayerLogin` runs before Login Finished | — | `Service::handle` | Ready |
| P10 | **Time and weather gaps after the env merge:** `/time rate`, an independent End clock, the `advance_time` full sync (`edge_env_time`), `edge_social_tablist::rejoin_login_keeps_game_mode_and_previous`. The three 180,000-tick weather tests exceed the 600 s watchdog and are skipped in shard and full runs | — | SESSION_STATE Numbers log | Open |
| P7 | **Protocol join and respawn sequence:** dimension key `smolmc:bootstrap`; SetHeldSlot, ServerData and other join packets; respawn packet order and the last death location | 75 red in Protocol | JOIN-01–05, CMB-11, CMB-edge_death-07/09 | Ready |

## 3. Combat behaviour discrepancies (already reachable)

These fail on vanilla assertions today. Each row links its evidence.

- Knockback goes out before the victim's travel step: mob, arrow and player
  hits send (−0.4, 0.35) instead of (−0.2184, 0.27516). CMB-20,
  CMB-edge_mobcfg-01, CMB-edge_proj2-05.
- Absorption: melee does not consume it (CMB-edge_audit-07), and the index 17
  sync is one tick early (CMB-edge_effects-08).
- Easy difficulty does not scale mob damage (CMB-edge_mobs-01). The damage
  window is not shared between mobs and players (CMB-edge_mobs-03).
- DamageEvent attribution is wrong for zombie, TNT and arrow damage
  (CMB-31, CMB-edge_mobs-02, CMB-edge_defense-03).
- Same-gap item switch and the attack-charge reset order (CMB-03,
  CMB-edge_melee-01/02/03). Charge survives a reconnect (CMB-edge_audit-06).
- Sweep movement limit and inclusive 6.0 reach (CMB-edge_melee-05/06/08).
- Effect tick phase, Poison arithmetic and the hidden-effect chain
  (CMB-edge_effects-03/04/05/09/10).
- Arrows: shooter named as the direct entity, no rebound or keep on a block
  or the damage window, no stuck count, pitch ignored, and no crit flag
  (CMB-edge_proj-01…08).
- A player can be damaged before loading, both on join and after respawn
  (CMB-12, CMB-edge_audit-05).
- PlayerCombatEnter and PlayerCombatEnd are never sent
  (CMB-edge_death-03). ContainerClose is sent to a dead player
  (CMB-edge_death2-05).
- Sounds: lava plays `generic.burn` (CMB-edge_audit-04), inline sound holders
  are used (CMB-16), and no nodamage sound plays where vanilla plays one
  (CMB-09).

Other areas (blocks, crafting, items, survival, world) keep their discrepancy
lists in their area documents under `docs/vanilla-likeness/areas/`.

## 4. Test suite and harness

| # | Work | Status |
| --- | --- | --- |
| T1 | Independent review of every case marked "Awaiting independent validation", combat waves 1–3 first (`docs/vanilla-likeness/areas/combat-edge_*.md`) | Ready |
| T2 | Switch `assert_healthy_except_dimension_chunks` (edge_death2) and `healthy_except_vibration_particles` (edge_audit_events) to plain `assert_healthy`. The harness now decodes both. | Ready |
| T3 | Make `fixture_vitals` send SetHealth to the client. It currently changes state silently, and several slices work around it. | Open |
| T4 | Add a `fight_with`/`duel` option that calls `enable_control` before the first join, so `fixture_effect` works without the copied `fight_ctl` helpers | Ready |
| T5 | Run the combat shard and the full suite with `--test-threads=8` or lower. The default thread count produced 46 load-induced ENV failures. | Ready |
| T6 | Stock reference disk use: `target/vl-reference` is about 14 GB and grows by one fresh world per stock start (intentional since the port-lease change). Add a cleanup command. | Ready |
| T7 | Extend the same edge-case method (slices, stock witnesses, completeness audit) to the remaining categories. Combat and World are complete. Next: Protocol, then Items, Survival, Blocks, Entities, Crafting. The World audit hands off signs, books, beacons, trades, maps, technical blocks, the crafter slot-state packet and `lava_source_conversion` | Open |

## 5. Operations and documentation

The broader verification work (repeatable stock-client checks, long mixed
workloads, reconnect and churn measurements) and the operator documentation
are tracked in [ROADMAP.md](ROADMAP.md#open-work) and
[docs/12_VALIDATION.md](docs/12_VALIDATION.md).
