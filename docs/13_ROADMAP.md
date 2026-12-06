# 13 — Practical roadmap: defer the ambitious parts

M4B is the latest accepted milestone. See the [public roadmap](../ROADMAP.md) and
[testing record](TESTED.md) for the current overview. Checkpoint labels refer to
the same source milestones in the public history. Historical hashes in reports
identify the original validation archive.

**Historical revised M3 authorization (2026-10-29): M1A–M2C and replication optimization are complete (`m2c-validated`, `08fef9a`). The user explicitly replaces the original M3 with M3 — PvP Gameplay Foundation. Checkpoint `m3-pvp-before` preserves M2C. Implement this one vertical slice and stop.**

## R0 — Research, architecture, constraints (current deliverable)
Artifacts: source inventory, protocol guide, decisions, feature model, Java SDK contract, benchmarks, risk register. **Gate:** agree on what defines M1 connectivity and version target.

## M1A — Skeleton and status endpoint (Stage 1, implemented and validated)
Concepts: program lifecycle, bounded TCP framing, VarInt/length discipline, protocol state handler, status ping. **Gate:** stock 26.3 client server-list status works and malformed packets do not panic. No worlds.

**Evidence:** user confirmed the stock-client status/ping display and readable login rejection; 19 automated tests pass. See [Stage 1 report](STAGE1_REPORT.md). The historical M1A implementation stops at status; M1B/M1C completion is recorded below.

## M1B — Legitimate login and registry configuration (implemented and validated)
Concepts: online mode session, encryption/compression, configuration registry & tags, known packs, play transition. **Gate:** real client joins play (even if empty) without invalid registry errors. This often takes longer than expected; don't skip it.

**Evidence:** signed-in stock 26.3 client completed auth/configuration and sent valid Play traffic; 42 tests, Clippy and release builds pass on macOS and Alpine Linux. See [M1B engineering report](M1B_ENGINEERING_REPORT.md). The historical M1B empty probe closes after 20 seconds; M1C below replaces it with persistent terrain/flight.

## M1C — Minimal stone world and movement (implemented and validated)
Concepts: virtual stone world, light/heightmap/biome, chunk+light, chunk batches, spawn, teleport confirmation, creative abilities, keepalive, flying and chunk boundary. **Gate:** client can fly over stone without void or hanging.

**Evidence:** signed-in stock 26.3 client rendered stone, flew 50+ blocks across chunks and remained connected; server recorded eight center changes and ten keepalive replies with zero protocol errors/timeouts. 53 automated tests, formatting, Clippy and release build pass on macOS. See [M1C engineering report](M1C_ENGINEERING_REPORT.md) and [protocol ledger](M1C_PROTOCOL_EVIDENCE.md). M1D was subsequently authorized and is recorded below; this remains historical M1C evidence.

## M1D — Multiplayer and messaging (implemented and validated)
Concepts: second player entity, visibility, pose/rotation/movement replication, readable system chat, join/leave cleanup. **Gate:** two clients can see each other and converse, no false secure chat indication.

**Evidence:** two legitimate signed-in stock 26.3 clients confirmed visibility, movement/rotation/crouch, labeled system relay, world/Tab cleanup and reconnect. Final clean trace: four messages/eight deliveries, 17 keepalive replies, zero protocol errors/timeouts. 65 tests, formatting, Clippy, release and listener fault recovery pass on macOS and Alpine Linux. Active post-auth fixture loads and their limits are documented in [M1D engineering report](M1D_ENGINEERING_REPORT.md), with [M1C review](M1D_M1C_REVIEW.md), [protocol ledger](M1D_PROTOCOL_EVIDENCE.md) and ADR-004. This is historical M1D acceptance evidence; current M2A authorization is recorded above.

## M2A — Explicit worlds and isolated instances (accepted following stock-client verification)
Concepts: WorldId and TemplateId, load/reset/destroy, world changes, viewer subscriptions, no cross-instance replication. **Gate:** two identical arenas diverge safely with edits.


**Evidence/status:** [M2A engineering report](M2A_ENGINEERING_REPORT.md),
[protocol evidence](M2A_PROTOCOL_EVIDENCE.md) and
[ADR-005](../decisions/ADR-005-m2a-explicit-instance-ownership.md). All 76 regression
tests, formatting, Clippy and macOS release builds pass; the opt-in resource probe
was run explicitly. Four post-authentication protocol clients verify scoped
visibility/chat/edits and switching. Empty-instance measurements through 4096,
30,000 lifecycle cycles and M1D active-load regression are recorded. Edits are
limited to buried Air/Stone overrides; no surface or arbitrary-template editing.
Manual stock-client testing verified all requested real 26.3 tests and two-world isolation/relog behavior, supporting M2A acceptance.
This records historical M2A acceptance; current M2C authorization is above.

## M2B — Shared templates and resource profiles (implemented and validated)
Concepts: immutable chunks + sparse overlays, clone/reset, parked idle state, world budgets, feature resolver and metrics. **Gate:** tracked incremental RAM/timer work and correctness under high churn; publish real measurements.


**Evidence:** [M2B engineering report](M2B_ENGINEERING_REPORT.md),
[protocol regression evidence](M2B_PROTOCOL_EVIDENCE.md) and
[ADR-006](../decisions/ADR-006-m2b-shared-cow-overlays-and-budgets.md). All 84 tests,
fmt, Clippy, release/examples and listener recovery pass on macOS and fresh Alpine
Linux with matching source hashes. Empty/modified instances through 4096/1000,
COW clone sharing/divergence, creation/reset latency, retained charges, RSS/CPU/
threads and 34,000 lifecycle cycles are measured. Four protocol clients verify
cloned-world edit isolation; the opt-in dense active/churn probe passes separately.
No world-owned worker/timer, Java, plugin, survival or persistence system is added.
This is historical M2B completion; current M2C authorization is recorded above.

## M2C — Java SDK bridge (implemented and validated)
Concepts: sidecar launch/attach, API semantic version, world/player/command APIs, batched edits, event bus. **Gate:** developer writes a tiny Java minigame without Rust changes; bridge-off uses no JVM.

**Evidence:** [M2C report](M2C_ENGINEERING_REPORT.md), [bridge/SDK contract](M2C_BRIDGE_CONTRACT.md),
[ADR-008](../decisions/ADR-008-m2c-optional-java-ipc.md) and the compiling
[Java minigame](../java/examples/TinyArena.java). Optional authenticated local IPC,
launch/attach, semantic SDK version, typed lifecycle/player/command controls,
transactional edits, read-only events and bounded failure isolation. Rust-only,
real Java, encrypted Play and Linux evidence are recorded in the report. No M3
plugin loading/permissions framework or later gameplay capabilities. Stop here.

## M3 — PvP Gameplay Foundation (implemented and user-accepted)

Server-authoritative player combat for two authenticated unmodified 26.3 clients:
swings, supported inventory/hotbar/main/off-hand/equipment, swords, validated reach,
cooldowns, health/damage/hurt/knockback, invulnerability, death interface and respawn.
Configurable PvP/spawn and deterministic kit. Minimal nonblocking optional Java
snapshots/events/control extension. No extra 50ms combat buffering; no idle-world
simulation or per-player/world worker. Preserve all M1A–M2C guarantees.

**Gate:** two real vanilla clients equip, swing, fight, take damage/knockback, die,
respawn, continue, remain isolated across worlds and reconnect cleanly. Automated
unit/encrypted Play/failure/bridge regressions and short comparable movement/combat
resource/latency measurements supplement, not replace, that required real-client
acceptance. Document deliberate unsupported vanilla mechanics honestly.

**Evidence (2026-10-30):** [M3 engineering report](M3_ENGINEERING_REPORT.md),
[protocol/gameplay ledger](M3_PROTOCOL_EVIDENCE.md), [security review](M3_SECURITY_REVIEW.md)
and [ADR-009](../decisions/ADR-009-m3-authoritative-arena-pvp.md). The user verified
both stock 26.3 clients and accepted the final 1.19.4-based knockback profile,
including timed consecutive hits. Its deliberate flat-arena contact policy is
recorded explicitly; no Purpur or Paper compatibility framework was introduced.
Short matched movement/combat, full Rust/Java checks and Linux evidence accompany
the final checkpoint `m3-pvp-validated`. Stop here; later milestones remain deferred.

## Deferred original M3 — plugin/dev ecosystem

The old M3 (polished commands/permissions, plugin JAR lifecycle, config/scheduling,
debugger/telemetry and three independently written plugins) is deferred by explicit
user instruction until basic gameplay works. M2C literal commands/SDK remain.

## M4A — Real Worlds, Block Interactions & Terrain Physics (implemented and user-accepted)

2026-10-30 user authorization; checkpoint `m4a-before` preserves accepted M3
`3f83f7d`. Import a bounded, explicitly supported modern Java Anvil/NBT terrain
subset into immutable templates. Preserve sparse COW clone/reset/isolation. Extend
palette/heightmap/biome/light streaming, authoritative opt-in creative-style
placement/breaking and local full-block collision/step foundations. Retain M3's
accepted 1.19.4-based knockback/contact policy and existing flat compatibility path.
Java remains optional and outside movement/combat decisions.

**Gate:** two actual unmodified 26.3 clients render an imported non-flat world,
walk/jump/collide/cross chunks, place/break and observe supported blocks, reset and
isolate COW instances, fight/die/respawn with accepted combat. Automated adversarial
import/protocol/movement/world/Java tests supplement mandatory user acceptance.
Short M3-matched workloads and import/clone/edit/stream/collision measurements,
strict full checks, feasible Linux, source/security/engineering reports and final
commit/tag/rollback required. No unsupported feature may silently corrupt a map.

**Evidence:** [M4A report](M4A_ENGINEERING_REPORT.md),
[terrain/collision contract](M4A_TERRAIN_CONTRACT.md),
[protocol evidence](M4A_PROTOCOL_EVIDENCE.md), [security review](M4A_SECURITY_REVIEW.md)
and [ADR-010](../decisions/ADR-010-m4a-imported-arena-terrain.md). The user accepted
the corrected full-height imported map and held mining; actual runtime oracles,
Rust/Java checks, short measurements and clean Linux evidence accompany the final
checkpoint `m4a-validated`. Subsequent user clarification added narrow sword/tool
mining duration; drops/durability remain deferred. Stop after M4A.

## M4B — Items, Drops, Durability & Armor (complete, user-accepted and validated)

2026-10-30 explicit user authorization, after accepted M4A was committed/tagged.
Checkpoint `m4b-before` preserves `d6371cc` (`m4a-validated`), with a clean tree.
Rust owns bounded world-local dropped items, authoritative counted/component
stacks, supported deterministic block loot, tool/weapon durability, armor slots
and mitigation. Preserve the accepted M3 knockback equations and landing policy,
M4A terrain/mining reconciliation, COW/isolation, bounded queues and optional Java.
Keep the default arena kit/reset policy; item gameplay is explicitly configured.

**Gate:** two actual unmodified 26.3 clients mine/see/collect/drop/merge items,
experience durability/breakage, equip visible armor and fight with mitigation;
isolation/reset/death policies and accepted knockback remain correct. Automated
adversarial/lifecycle/combat/terrain tests, independent actual vanilla codecs and
mechanics, Rust/Java/Linux checks, short M4A-matched resource measurements and an
engineering/security report supplement mandatory real-client acceptance.
These gates passed and manual stock-client verification accepted the final interaction fixes.
See the [engineering report](M4B_ENGINEERING_REPORT.md) and platform/source manifests
for exact scope. Final checkpoint: `m4b-validated`.

**Deferred:** enchanting/Fortune/Silk Touch/Unbreaking/Mending, crafting/furnaces,
containers, shields, effects, custom attributes, mobs, hunger/regen, persistence,
general physics/fluids/redstone, full survival, Bukkit/Paper and M5. Deterministic
supported loot and static-terrain item physics form a documented bounded subset.
No new external dependency or lockfile change. Roll back in an isolated checkout at
`m4b-before`; ephemeral state needs no persistence migration. Stop after M4B.

## Arena command permissions — first developer ecosystem slice

Authorized 2026-12-05 alongside sustained M4B verification. Deliver one Java SDK
operation to register a literal for one authenticated UUID in one world generation.
Rust owns command visibility and admission. The registering peer receives the
existing asynchronous command event. Use the existing 64-command budget and name
ownership rules, with lifecycle cleanup on reset, destroy and peer disconnect.
Protocol 777, existing global literals, and schema 1.0–1.3 operation subsets
remain compatible. The rollback checkpoint is `m4b-validated` in a separate
checkout, with its matching Java SDK. No durable state requires migration.

The acceptance gate covers an encrypted Play client receiving and invoking the
literal in the arena, denial for another UUID in the same arena and for the same
UUID after transfer, owner cleanup, stale handles, and observe and old-schema
IPC rejection for the new operation. Resource budget is the existing optional
IPC path and registry, with filtered command tree work at join, world transfer,
and registration change events. Java and world-owned timers are unnecessary for
command admission. Future permission groups and a plugin runtime need separate
design and measurement. [Bridge contract](M2C_BRIDGE_CONTRACT.md)

## Imported world block checkpoint

Authorized 2026-12-05. Save one imported arena's committed block overrides on an
explicit operator request and restore them at startup. Use a versioned sparse
checkpoint with a SHA-256 fingerprint of the immutable imported crop and rebuild
skylight with the existing world budgets. Ephemeral remains the default. The
checkpoint is independent of the read-only source and of Java or protocol changes.

Acceptance covers a 26.3 client seeing edits after server restart, a staged write
interrupted before install, wrong-template and corrupt-file rejection, one writer,
and clean fallback to ephemeral operation. Record file size, save latency, RSS,
and the scope of each measurement. Use the same build without `--world-save` for
ephemeral operation or `m4b-validated` for the accepted release checkpoint.
Persistent items, containers, players and automatic save policy are future
decisions. The stock-client block restore and process-level recovery checks
passed. [Storage contract](20_TEMPLATE_FORMAT_AND_LIFECYCLE.md) ·
[Testing record](TESTED.md#imported-block-checkpoint-checks-2026-12-05)

## Shared chest and player inventory checkpoints

Authorized 2026-12-05 after stock-client acceptance of block restore. Provide one
operator-placed, world-local chest and a stock 26.3 menu with ordinary pickup,
split, merge and shift transfer. Its exclusive viewer lease prevents concurrent
slot ownership. Rust validates the active window, revision, reach and stacks.
The existing explicit checkpoint captures block overrides, chest and UUID-keyed
inventories as one installation. Cursor stacks and durability are included.

Gate on stock-client open, transfer and reconnect after save, the official codec
cross-check, automated competing viewers and stale clicks, and startup upgrade
from the block-only format. Keep default ephemeral behavior and wire 777. Use a
backup of the version 1 checkpoint for a pre-chest binary or omit checkpointing
to run an ephemeral arena. The opt-in cost is a single 27-slot chest, event-driven
lid and sound delivery and a bounded save of up to 1,024 account inventories.
Additional containers, offline data retention and autosaves are later decisions.
The stock client verified the saved items, lid animation and sounds.
[Storage contract](20_TEMPLATE_FORMAT_AND_LIFECYCLE.md) ·
[Testing record](TESTED.md#shared-chest-and-inventory-checks-2026-12-05)

## Manual crafting tables

Authorized 2026-12-05 after the shared chest stock-client check. Add a
placeable 3×3 crafting table to opted-in build-profile imports. Rust owns each
player's nine input slots and derives the preview and output. Validate the
active window, revision, recipe, reach, table and destination capacity before
consuming ingredients. Closing returns ingredients to the inventory as space
permits. The same item checkpoint can retain unfinished input across restarts.

Gate on stock-client placement, opening and crafting, encrypted Play tests
for stale output clicks and private grids, V3 input restore and V2 compatibility,
and independent protocol-777 menu verification. The resource budget is one
optional nine-slot grid per account and at most 64 crafts per shift-click.
There is no crafting scheduler or new runtime dependency. Removing `--crafting`
disables opening a table. A fresh explicit checkpoint with every crafting grid
cleared uses V2 for an older chest-capable build. The stock client placed a
table and reopened the saved grid after restart. The checkpoint contained the
four crafted planks and the second log.
[Testing record](TESTED.md#manual-crafting-table-checks-2026-12-05)

## Inventory crafting and recipe book

Authorized together on 2026-12-05. A player can craft planks, sticks and their
first table in the inventory's 2×2 grid. The stock recipe book lists the four
supported recipes and can place ingredients into the active grid. Rust owns the
ingredient transfer and result. A recipe click with insufficient ingredients
shows a guide in the grid without changing item counts. The existing opt-in and
catalog apply to both screens.

The installed 26.3 codec establishes the recipe packet layouts. Verify the
personal grid and book with a fresh signed-in client, a table crafted and
placed in-world, and encrypted Play coverage for stale outputs, ghost recipes,
window isolation and restart. The 2×2 grid uses four slots of the existing
nine-slot checkpoint, preserving V2 and V3 compatibility. Recipe placement
tries at most seven candidate counts, uses fixed-size temporary inventory
copies and adds no dependency or tick loop. Removing `--crafting` disables both
menus and recipe publication. The prior table build can read the same item
checkpoint and access the stored inputs. The stock client verified the first-table progression and the stone
pickaxe recipe's ingredient alternatives.
[Testing record](TESTED.md#inventory-crafting-and-recipe-book-checks-2026-12-05)

## Tool progression and a shared furnace

Authorized together on 2026-12-05. Extend the table book with wooden and iron
pickaxes, using the verified tool tiers for harvest eligibility. A single
optional furnace in a saved build world smelts oak wood, sand and raw iron.
Rust validates the three furnace slots and commits fuel, inputs and results.
Mining creates a furnace item and drops its contents at the broken block. The
same receipt applies tool wear, and the existing drop budget reserves every
stack before the block commits. The player can pick up and place the furnace
again in the crop.

The installed 26.3 codec establishes the furnace screen, properties and mining
level events. Held mining schedules hit particles on the existing action
deadline queue. Every fourth update includes the material's hit sound. The
queue entry ends on abort, finish, loss of reach or target invalidation. The
furnace advances from elapsed time on access or save, and refreshes a viewing
client at most four times per second while active. Clients watching its chunk
receive the lit model during fuel burn. Ground drops survive a player leaving
and share the existing expiry queue. The one shared furnace has no permanent
task. No new dependency or Java API is required.

Gate on stock-client recipes, smelting, effects and relocation, a resumed
partially cooked batch in encrypted Play, and V2/V3 compatibility with V4
container checkpoints. Retain a pre-furnace checkpoint to roll back to an
older build. Propagated block light for an active furnace, additional furnaces and
datapacks are future work. The stock-client checks passed after the mining and
drop corrections. [Testing record](TESTED.md#tool-progression-and-furnace-checks-2026-12-05)

## Craftable independent furnaces, block light and soak reliability

Next batch prepared on 2026-12-05:

- **Reliability (`slow_viewers` fix & Linux soak)**: Fixed closed-channel
  misattribution in `InstanceDir::deliver` and `InstanceDir::critical` plus
  join-lease drop ordering so disconnecting clients during active chat/combat no
  longer increment `slow_viewers`. Focused baseline reproduction (`c17f822`)
  dropped from `64` `slow_viewers` (5 rounds) to `0` (10 rounds); an 8-hour
  fixed-baseline Alpine arm64 soak is actively running (70 clean rounds elapsed,
  all cleanup counters zero).
- **Craftable independent furnaces (V5)**: Added 3×3 furnace recipe to crafting
  tables and `ClientboundRecipeBookAddPacket`, replaced single-furnace state
  with `Furnaces` (`MAX_FURNACES = 64` per world, atomic `placing` / `editing`
  reservations and exclusive per-furnace menu leases), and added `SMOLWS05`
  checkpoints (`MAX_BYTES = 1,470,186`) while preserving V1–V4 restores and
  single-furnace V4 writes.
- **Derived burning-furnace block light**: Added incremental block-light
  propagation (level 13 from burning furnaces) in `world::lighting`,
  overlay budget accounting in `world::overlay`, ordered sky+block chunk light
  packets (`light_update_layers`) in `chunks`, and event-driven lazy worker
  reconciliation (`reconcile_furnace_lights`) with zero idle timers.
- **Rollback**: Omit `--world-save` for ephemeral arenas, keep a pre-upgrade
  V1–V4 checkpoint copy, or check out `m4b-validated`. Signed-in stock 26.3
  acceptance passed on `127.0.0.1:25577`; full 8-hour
  soak completion remains in progress cleanly (200 rounds elapsed).

## Craftable chests, torches, and core tool/weapon progression

Authorized 2026-12-05 after user acceptance of furnace block lighting:

- **Craftable independent chests (`SMOLWS06`)**: Replaced single-chest server
  state with `Chests` (`MAX_CHESTS = 64` per world, exclusive viewer locks,
  chunk-visible lid animation/sounds, atomic break + drop-budget reservation, and
  legacy `--storage-chest` anchor protection), while reading V1–V5 and preserving
  V2–V5 writes unless crafted chests are present (`MAX_BYTES = 1,482,941`).
- **Craftable floor and wall torches + static block light**: Added coal/charcoal
  + stick recipe (×4), floor (`4926`) and 4-facing wall (`4927..=4930`) torch
  placement (`boxes = &[]`), instant zero-durability breaking, atomic neighbor
  support-pop (up to 5 faces with drop reservations), static level-14 block-light
  propagation in `world::lighting`, `empty_block` clear on break, and startup
  relight from restored terrain edits.
- **Core tool/weapon progression & mirrored crafting**: Added wooden/stone/iron
  axes, shovels, and swords to `item_catalog.rs`, `crafting.rs` (18 recipes with
  horizontal mirror matching), `mining_tags.json` (`mineable/axe`, `mineable/shovel`),
  and `gameplay::mining_progress`. User verified on `127.0.0.1:25578` ("1 and 2 have been tested and works").

## Directional containers, interactive oak doors, diamond gear, and extended smelting

Authorized 2026-12-05 alongside the completed 8-hour fixed-baseline Linux soak (`832` clean rounds, `status = "PASS"`, `slow_viewers = 0`):

- **Directional chests and furnaces**: Added 4-facing single non-waterlogged
  chest (`5544/5550/5556/5562`) and unlit/lit furnace (`6884..=6890` / `6883..=6889`)
  states oriented toward the placing player's horizontal yaw, preserved across
  burning state transitions and `SMOLWS06` checkpoints.
- **Craftable interactive `minecraft:oak_door`**: Added 3× `oak_door` (`889`)
  recipe (41 total crafting recipes), two-block vertical placement facing away
  from the player with 26.3 hinge selection (adjacent doors, adjacent solid wall
  score, fallback to click cursor), per-half AABB player collision & block-overlap
  checks, right-click open/close toggle on either half with `wooden_door.open` /
  `wooden_door.close` sound broadcast within 16 blocks, and atomic removal/1-item
  drop on breaking either half or mining the solid block beneath the lower half.
- **Full iron/diamond gear, armor, storage blocks & extended smelting**: Added
  diamond sword/shovel/pickaxe/axe, iron & diamond armor crafting sets,
  3×3 ↔ 1×1 compact/unpack recipes for `coal_block`, `iron_block`, `diamond_block`,
  `gold_block`, and `copper_block`, diamond-tier mining (`obsidian`,
  `netherite_block`), and furnace smelting of `cobblestone -> stone`,
  `raw_gold -> gold_ingot`, and `raw_copper -> copper_ingot` with `coal_block`
  (`16,000`-tick) fuel. Staged and verified on `127.0.0.1:25579`.

## Expanded survival, physics entities, shields/bows & 61-recipe building batch

Authorized 2026-12-05 for multi-feature stock 26.3 playtesting:

- **Building & functional blocks**: Added `oak_slab`, `cobblestone_slab`,
  `stone_slab` (top/bottom + double-slab merge with 2× drop), `oak_stairs`,
  `cobblestone_stairs`, `oak_trapdoor` (interactive toggle including while
  inside block), `ladder` (climbable/no fall damage, wall support-pop), `lantern`
  (floor + hanging, level-15 block light, support-pop), `oak_fence` (4-way
  auto-connecting + neighbor updates), `oak_fence_gate` (interactive toggle
  while inside block), `white_bed` (2-block placement/break, spawn set, night
  skip, half fall damage), `tnt`, `gravel` (shovel -> `flint`), `glass`, and
  `oak_leaves` (`apple` drop).
- **61-recipe crafting & food smelting**: Expanded `crafting.rs` from 41 to 61
  recipes (including slabs, stairs, trapdoors, ladders, lanterns, fences, gates,
  beds, TNT, bow, arrow, shield, flint & steel, bread, golden apple, iron
  nuggets) and added `potato -> baked_potato` and `beef -> cooked_beef` furnace
  smelting.
- **Survival fall damage, hunger/food & regeneration (`--crafting`, `mode == 0`)**:
  Fall damage bypassing armor (`pose_survival`), ladder fall reset, bed half-damage,
  sprint/attack/regen exhaustion, 1.6s hold-to-eat with burp sound and
  `finish_using_item`, fast/normal natural regeneration, and starvation to `>= 1 HP`.
- **Shield blocking & Bow/Arrow projectiles**: 250ms shield raise blocking
  frontal 180° melee/arrows/explosions with shield wear and 5s axe-hit disable
  (`ClientboundCooldownPacket` `0x16`); variable-power bow draw & release spawning
  `ENTITY_ARROW` (`6`) with player/terrain collision and stuck arrow pickup.
- **Gravity blocks, primed TNT & `/time`**: `Sand`, `RedSand`, and `Gravel`
  spawn `ENTITY_FALLING_BLOCK` (`52`) settling onto solid ground or dropping items
  on non-solid supports (`Torch`/slabs); `FlintAndSteel` on `TNT` spawns
  `ENTITY_TNT` (`136`, 80-tick fuse), triggers `ClientboundExplodePacket` (`0x24`),
  radius-3 crater sparing bedrock/obsidian/netherite/chests/furnaces, chain TNT
  ignition, blast knockback/damage, and standalone `/time [set] day|noon|night|midnight`.
  Staged on `127.0.0.1:25580`.

## Deferred broader M4 — optional heavy subsystems

Only the narrow inventory/player-combat/death dependencies above move into revised
M3. Full survival inventory/crafting/containers/enchanting, general block interactions beyond M4A,
entities/mobs, general physics, redstone/fluid/random ticks, weather, full
gameplay persistence and arbitrary import/export remain deferred.

## Deferred M5 — scaling and compatibility

Regionization/parallel heavy simulation, additional client versions and Bukkit/
Paper wrappers remain future scope.

## Why stage order matters

The revised order proves playable PvP before expanding the plugin ecosystem.
Protocol correctness, authoritative ownership and measured resource bounds remain
prerequisites; illustrative API sketches are not extra scope.
