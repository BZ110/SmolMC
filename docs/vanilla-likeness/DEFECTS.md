# Defect inventory

Use the area tables for source paths, observations and test filters. Classes
follow [the authoring contract](AUTHORING.md#6-classifying-failures-area-document-defects-table).
The tables group failures by the first observable failure. Separate failures
can share an upstream cause, such as a missing input item or a block that
never breaks. `INVESTIGATE` marks source or fixture questions that still need
resolution.

| Area | Groups | Evidence |
| --- | --- | --- |
| Protocol | JOIN-01–05, CONN-01–03, CUR-01, CFG-01–04, PLY-01–02, SGN-01–03, LGO-01–06, GMD-01–02, BOK-01–03, MAP-01, BUN-01–02, SBA-01–02, SBI-01, SBI-02, SP-01, SBP-01, SBC-01–02, HRT-01, ADV-01, SGC-01, D6-01, DIR-01, DIR-02, PAF-01 | [Protocol](areas/protocol.md#defects) |
| World and sessions | WLD-01–15, WLD-edge_{session,move,chunks,env,cmds,dims,social,waudit,wres}-NN | [World](areas/world.md#defects), [edge-case expansion](areas/world.md#edge-case-expansion-2026-12-08-world-complete) |
| Combat | CMB-01–32, CMB-edge_{melee,enchant,defense,death,mobs,proj,effects,components,death2,mobcfg,targets,proj2,audit,residual}-NN | [Combat](areas/combat.md#defects), [wave 1](areas/combat.md#edge-case-expansion-2026-12-07-seven-slices), [waves 2–3](areas/combat.md#edge-case-expansion-waves-2-and-3-2026-12-08-gap-closure) |
| Entities | ENT-01–08, LXM-01–05, ENT-edge_{drops,spawn,phys,sync}-NN | [Entities](areas/entities.md#defects), [edge slices](areas/entities-edge_drops.md), [loot/XP](areas/entities-loot_xp_matrix.md) |
| Survival | SUR-01–06 | [Survival](areas/survival.md#defects) |
| Items | ITM-01–06 | [Items](areas/items.md#defects) |
| Crafting | CRF-01–04 | [Crafting](areas/crafting.md#defects) |
| Blocks | BLK-01–08 | [Blocks](areas/blocks.md#defects) |
| Cross-area permissions | PRM-01 | [Below](#prm-01-operator-and-console-command-sources) |
| Network transport | NET-01 | [Below](#net-01-accepted-sockets-lack-tcp_nodelay) |
| Sound recipients | SND-01 | [Below](#snd-01-interaction-sounds-echoed-to-the-acting-player) |
| Projectile damage | ENT-08 | [Below](#ent-08-zero-damage-snowball-hit) |

`target/vl-recovered/logs/full2-failures.tsv` contains all 3,613 failures
from the inherited complete run. The full captured log is `full2.log.gz`
in the same directory. For a reproducer, pass the exact test name to
`scripts/vanilla_likeness/test.sh` and append `-- --exact`.

For executions after correcting the shared action encoder, consult
`resume-wire-corrected-failures.tsv` and `resume-expanded-failures.tsv` in
that directory. `drop-run-variance.tsv` records 72 drop tests that changed
outcome between these two runs at the mining stage. Treat their counts as
run-specific while investigating synchronization.

The Cycle 2 full run's 3,772 failures (across 5,602 total
tests) are indexed in `target/vl-recovered/logs/agent3-cycle2-full-failures.tsv`.
Cycle 1's 3,583-failure index (`agent3-full-failures.tsv`) and prior
4,023-failure index (`resume-final-failures.tsv`) remain preserved.

Cycle 3's `agent3-cycle3-full-failures.tsv` records 3,861 failure sites from
5,702 tests. A broad set of command-backed cases stopped on bridge lookup
for commands such as `op`, `gamerule`, `difficulty` and `recipe`.
`Service::invoke_command` dispatches bridge-registered callbacks. These
failures establish a setup limitation. Command execution, gameplay, and
packet assertions after that point need independent results.

The latest full failure index is
`target/vl-recovered/logs/antigravity-resume-rechecked-failures.tsv`, with
3,869 failures from 5,714 tests. The six later pre-login cases have a
separate index, `antigravity-resume-handshake-failures.tsv`.

## PRM-01: operator and console command sources

Class `MISSING`. Vanilla grants operator status through `PlayerList.op`
(`server/players/PlayerList.java:591-602`). The default
`op-permission-level` is OWNER (`DedicatedServerProperties.java:146`), so
the player receives `ClientboundEntityEventPacket(self, 28)` followed by a
fresh `Commands` packet (`PlayerList.java:616-645`). The console runs at
OWNER from `MinecraftServer.createCommandSourceStack` (1836-1840). Every
gamemaster command the suite uses requires level 2, including `gamerule`,
`difficulty`, `recipe`, `enchant`, `worldborder`, `weather`, `give`, `tp`
and `kill`.

Observed: SmolMC has no operator list, `ops.json`, permission level or
console source. `Service::invoke_command` emits a control event only for
bridge-registered names and returns `InvalidRequest` for anything else, so
tests that used it as a console stopped at setup. Its `is_err()` result was
also accepted as proof of vanilla command rejection in three
`world/commands_deep.rs` negatives. Those assertions passed for any server.

Since 2026-12-06 the suite uses `Server::grant_operator`, which requires
EntityEvent 28 and then Commands. Operator commands are sent as real chat
commands, and `Server::command_feedback` requires the vanilla success or
failure translation key. `Server::console` is used only where the console's
position matters. All three gates panic with `MISSING FUNCTIONALITY` and
name the absent source. 56 tests reach the operator gate and one reaches
the console gate. Wire an implementation into `operator_grant_path` or
`console_path` in `harness/mod.rs`; callers do not change.

Reproduce: `scripts/vanilla_likeness/test.sh vanilla_likeness::world::commands_deep -- --test-threads=1`.

## NET-01: accepted sockets lack TCP_NODELAY

Class `DISCREPANCY`. Vanilla sets `ChannelOption.TCP_NODELAY = true` on every
accepted connection (`server/network/ServerConnectionListener.java:75`).
A vanilla client sets it too (`network/Connection.java:471`).
`smolmc_network::serve_with` never calls `set_nodelay` on accepted sockets
(`crates/network/src/lib.rs`, accept loop). Nagle's algorithm then holds a
small clientbound packet while an earlier segment is unacknowledged. With
Linux delayed ACKs, that adds up to tens of milliseconds of latency per burst.

Evidence, 2026-12-06, x86_64 Linux, `vanilla_likeness::world::`:

| Harness client socket | Server socket | Passed / failed | Same failures as the macOS run |
| --- | --- | --- | --- |
| no NODELAY (old harness) | as shipped | 29 / 121 | no, 13 extra |
| NODELAY | as shipped | 33 / 117 | no, 8 extra |
| NODELAY | NODELAY, local experiment in an isolated copy | 41 / 109 | yes |
| NODELAY + Linux QUICKACK (current harness) | as shipped | 41 / 109 | yes, 3 repeats |

The production change was made only in a throwaway build copy and then
reverted. The harness now sets NODELAY like a vanilla client and, on Linux,
re-arms TCP_QUICKACK after each read. Tick-stamped observations therefore
no longer absorb this latency. The wire tests cannot see NET-01 itself; it
shows up as real-time latency, not as a protocol difference.

## SND-01: interaction sounds echoed to the acting player

Class `DISCREPANCY`. Vanilla passes the acting player as `except` for
interaction sounds: `DoorBlock.playSound` (217-218), `TrapDoorBlock.playSound`
(112-113), and `core/component/BlockTransformer.java:100` (hoe tilling).
`PlayerList.broadcast` (670-683) then skips that player. SmolMC also sends the
door, trapdoor and hoe sounds to the player who acted. Observers do receive
the sound. Reproduce with `blocks::doors_farming::oak_door_placement_creates_lower_and_upper_halves_and_right_click_toggles_both`,
`blocks::doors_farming::hoe_tills_dirt_and_grass_into_farmland_with_wear_and_sound`
and `blocks::placement_matrix::trapdoor_oak_right_click_toggles_open_and_plays_sound`.
Creeper ignition with flint and steel: an observer receives no
`item.flintandsteel.use` at all
(`entities::ai_deep::flint_and_steel_ignites_creeper_and_forces_30_tick_explosion`).

## ENT-08: zero-damage snowball hit

Class `DISCREPANCY`. `Snowball.onHitEntity` (58-64) hurts a non-blaze for 0.
`LivingEntity.hurtServer` (1254-1325) then broadcasts a `DamageEvent` and the
health is unchanged. SmolMC sends `HurtAnimation` for the cow and lowers its
health to 9.99. Reproduce with
`entities::projectiles_deep::snowball_hit_on_cow_registers_but_deals_zero_damage`.

## FLU-cand: water spread waits for lighting (candidate, INVESTIGATE)

Not yet a confirmed entry. `WaterFluid.getTickDelay` is a fixed 5 ticks.
SmolMC retries a fluid batch with `WorldError::Busy` while the world has a
lighting job in flight (`replication/fluids.rs`), so spread timing depends
on real-time lighting speed. Since 2026-12-06 the harness `settle()` waits
for `test_light_pending()` to be false, which hides this from the existing
tests. `blocks::fluids::water_spreads_one_level_every_five_ticks_through_distance_seven`
now checks exact 5-tick wave arrival (`5 * dist - 1` air, `5 * dist`
`water[level=dist]`, `dist = 1..=7`) and passes under `settle()`; a dedicated
unsettled concurrent-lighting stress check is still needed if we want to
expose the real-time `Busy` delay directly.

## Pointers to area-coded defects added 2026-12-06

- ITM-07 (`areas/items.md`): a dropped item sends no `SwingAnimation` to
  trackers (`LivingEntity.drop` → `swing`, sendToSwingingEntity =
  prediction != PREDICTED).
- CMB-08 (`areas/combat.md`): no `entity.player.hurt` to the attacker. Now
  also stops the strengthened `victim_does_not_receive_own_hurt_sound`.

## Offline execution investigations — 2026-12-07 UTC

See current HANDOFF and the returned `chatgpt-offline` evidence directory. These
are candidate investigations, not silently approved changes or established
causal explanations. `full-failures.tsv` indexes the 4992 named failures;
`parity-report.json` separates explicit outcomes from triage classification.

| Candidate | First observation | Classification / downstream |
| --- | --- | --- |
| AIR-CADENCE | Five new paired air scenarios: SmolMC ten underwater ticks emit only `[290]` | Observable metadata cadence discrepancy candidate; `replication/combat.rs:652-657` threshold >=10. Effect semantics masked. |
| FLU-LIGHT | Concurrent-lighting water test fails; settled controls pass | INVESTIGATE; fixture reach and accepted lighting work not established, no causal conclusion. |
| STOCK-PLATE | Stock pressure plate release +20 instead of expected +19 | INVESTIGATE reference timing; not SmolMC defect. |
| STOCK-FISH | Stock hook retrieval wear 0 instead of 2 | INVESTIGATE ground flag at retrieval vs cached observation; not SmolMC defect. |
| STOCK-OBSERVER | Stock observer false at +2 ticks | INVESTIGATE placement precondition and observation origin; bulb assertions masked. |
| DROP-SWING | Isolated authorized refresh test missing positive observer swing | Investigate packet behavior; self-exclusion negative assertion not established by failed run. |
| CRAMMING | Strict registry passes, no expected damage event in 50 ticks | Investigate first failure; typed damage branch unobserved. |
| PEARL-TYPE | Expected damage/HP transition observed, typed event not seen | Investigate event replication; strict registry lookup retained. |

No production gameplay fixes made. Existing approved expectations retained.

## Continuation investigation ledger (candidate, not independently approved)

Use exact named logs and first-failure records; these are grouped hypotheses,
not a claim of independent production defects per failing row.

| ID | Area / observation | Prerequisite or masked behavior |
|---|---|---|
| CONT-01 | cake fixture unavailable | consumption, hunger, bite boundaries all masked |
| CONT-02 | scoreboard operator grant unavailable | all arithmetic and score checks masked |
| CONT-03 | axe: 60 exact transition mismatches, 36 source fixture failures | later wear and sound masked |
| CONT-04 | soil: 22 transition mismatches, 2 source fixture failures | later wear masked |
| CONT-05 | candle: 255 unavailable block/item fixtures | transitions, inventory, sounds masked |
| CONT-06 | pickup-all occupied-click gate; 24 failures | traversal/capacity masked, independent positive cases added |
| CONT-07 | pickup-all partial-first and reverse traversal: 18 positive failures | consult exact layout; not equivalent to gate |
| CONT-08 | feeding: 30 fixture failures, 6 consumption mismatches | love event and repeat gate masked |
| CONT-09 | snow: 32 mismatch, 6 fixture failures | later checks depend on exact assertion location |
| CONT-10 | drop statistics: 32 missing request responses after inventory drop | stats IDs, cumulative counts, dirty reset masked |
| CONT-11 | cauldron: 136 fixture failures | dispatch, inventory exchange, sound masked |
| CONT-R1 | stock pressure plate authoritative +20 vs packet timing expectation +19 | inherited rerun passes; timestamp discrepancy unresolved |
| CONT-R2 | fishing client ground disagrees with authoritative OnGround | authoritative grounded wear=2; inherited rerun passes, intermittency unresolved |
| CONT-R3 | inherited observer fails +2; controlled stock diagnostic passes | placement/initial scheduling/packet labeling hypotheses; preserve contract |

No production behavior was changed.

CONT-12: equipment 275 unrepresentable fixture cases; 32 exact exchange and 32 positive control failures; 3 witness replication failures. The equipment source and raw assertion locations distinguish downstream masking. Stock 10/10.

CONT-13: note instruments 544/544 fixture blocked, all later behavior masked. First stock sound-filter issue is candidate-side (bare registry vs namespace), corrected awaiting rerun. CONT-R3 diagnostic now confirms original setup non-idle authoritatively before accepted placement. No inherited edit.

CONT-14: invalid selected hotbar slot disconnects in 8 candidate tests; actor
EOF masks later shield flags, inventory and release assertions. Valid/same
selection cases 10/10 pass; stock representatives 4/4.

CONT-15: XP 27/27 blocked at operator grant; all XP checks masked. Stock
sequential group passed all 27. Do not count as 27 proven XP defects.

CONT-16: 16 invalid-motion candidates fail to observe disconnect within 3
steps; exact reason and closure masked. Initial stock group failed because
new candidate omitted `freeze`; corrected setup and all 16 stock rows passed.

CONT-17: creative CLONE 15/15 tested signed button cases produce an empty
cursor rather than max-stack copy (source and unrelated slots preserved);
fresh authoritative cursor response and mode prerequisites passed. All 15
survival rows pass; four stock representatives pass. Grouped candidate
behavioral mismatch, not 15 independent production defects.

Accounting correction: candle matrix only asserts exact state, adjacency and
inventory/wear. Sound was not asserted in that matrix, hence not a masked
assertion there; this remains a coverage gap. See SOURCE_AUDIT_CONTINUATION.md.

## Continuation candidates, batches 12–16 (not approved)

| ID | First observed discrepancy or prerequisite | Evidence / masking |
|---|---|---|
| C12-POT-FIXTURE | unsupported plant/item or pot state | 44 item +70 state blocks; all interactions masked; stock4/4 |
| C13-TABLE-GATE | occupied ascending clicked slot collects | 3; positive collection masked |
| C13-TABLE-DESC | nonzero button does not descend | 24 table +4 result cases; cursor checks masked; table stock6/6 |
| C14-DYE-SOUND | positional instead of entity-bound sheep dye sound | 64; color/cost pass, actor exclusion and retry masked; stock4/4; separate rejection tests pass |
| C15-CREATIVE-GRID | raw writes slots1..4 rejected | 4; replace/clear masked; stock6/6 |
| C15-SPYGLASS-FIXTURE | unsupported item | 10; all lifecycle checks masked; stock3/3 |
| C16-COMPOST-FIXTURE | unsupported composter states | 138; all interaction assertions masked; stock7/7 |
| C16-WATERLOG-FIXTURE | unsupported dry block state | 12; all interaction assertions masked |
| C16-WATERLOG-STATE | four exact wet state mismatches | stairs (two), fence, lantern; later checks masked |
| C16-WATERLOG-SOUND | actor receives pour sound | two slabs; state, inventory and witness passed; drain masked; stock waterlog3/3 |

Logs `target/vl-recovered/logs/chatgpt-continuation/*batch{12..16}.log`.
These observations are candidate evidence, not independent adjudication.

## Batch 17 candidate / investigation

- C17-COUNT-CODEC: eight main shard cases count100/MAX across modes and
  slot paths remain connected; no reason or closure/peer check reached.
  One stock MAX creative case confirms disconnect, but count100 survival
  stock fails twice, therefore unresolved source/fixture discrepancy, not
  a confirmed eight-case gameplay defect. Cross mode/count/slot next.
- C17-BUILD-MEMORY: 4GiB cgroup full monolithic build OOM twice; registration
  shard only compiled/executed. No full count claim after batch16.
- C17-PING-MASK: initial candidate used unrelated peer pong; all26 failed
  (8 invalid count requests never sent). Revised new candidate uses fresh
  authoritative full inventory response, dedicated existing ping unchanged.

## PvP-priority continuation (candidate findings, not approved defect assignments)
See current HANDOFF and pvp-new-outcomes.tsv for exact first-failure and masked assertion accounting. Candidate discrepancy groups: PvP absorption replication, exact float mitigation, blocked attack weapon/shield wear, break notification, same-item selection component resets, invalid-slot disconnects, PvP-disabled arrow collision and direct ID, shield threshold and feedback. Item merge: larger-second stack ID not retained despite conserved count. Missing spear, copper/gold/netherite tools and armor, pumpkin block, honeycomb, and operator permissions are prerequisites; do not assign downstream defects. Stock unresolved candidate failures must remain separate.
