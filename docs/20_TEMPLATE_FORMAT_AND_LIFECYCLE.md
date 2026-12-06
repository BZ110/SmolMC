# 20 — Template file design, migrations, snapshots and world lifecycle

## Imported world block checkpoint

The opt-in `--world-save` directory stores one imported world's committed sparse
block overrides. Startup loads the selected immutable crop, checks the checkpoint
and builds the restored overlay and derived skylight before opening the listener.
The fingerprint covers crop bounds and the immutable protocol-777 chunk packets,
including their coordinates, states, biomes and lighting. Paths and Anvil
timestamps are irrelevant to that fingerprint. A changed crop or imported chunk
payload requires a separate checkpoint. The directory belongs outside the
read-only source world and the resolved region path.

Version 1 uses eight bytes `SMOLWS01`, a big-endian i32 protocol number, a 32-byte
SHA-256 crop fingerprint and a big-endian u32 edit count. Each record is four
big-endian i32s for x, y, z and the supported block state. Records have strictly
increasing coordinates. SHA-256 of the header and records occupies the final
32 bytes and detects damaged data. The file cap is 1,048,656 bytes and 65,536
edits. The normal world and shared overlay limits still apply. Startup rejects
unknown versions, truncated or corrupt files, mismatched crops, duplicate or
out-of-bounds coordinates and unsupported states. Derived lighting, inventory,
drops, entity state and player state live in memory.

The server holds an exclusive writer lock on `.writer.lock`. `SIGUSR1` takes one
snapshot of the startup arena's current committed generation. It pins the
existing COW data while a blocking worker writes and syncs `.world.next`,
atomically renames it to `world.smol`, and syncs the directory. Success is logged
after the directory sync. Restart after interruption accepts only the installed
file. A skipped or unfinished block interaction is absent from the snapshot.
Additional signals can coalesce during a save. Shutdown waits for a running save.
World resets apply in memory and a later explicit save replaces the checkpoint.
A clone creates no additional save target. Removing `--world-save` starts an
ephemeral arena and keeps the checkpoint available for future restores.

## Shared chest and item section

`--storage-chest X,Y,Z` places one protected single chest in the startup arena.
Use a build-enabled import, `--world-save` and an item policy. The anchor must be
inside the selected crop and in air or at an existing supported single chest.
The base save remains read-only. The fixed chest arena stays online across match
rotation and rejects requests to reset, clone or destroy that instance.

The chest has 27 slots and one viewer at a time. Closing, moving out of reach,
leaving the world, disconnecting and death release its lease. Clients that have
the chest chunk loaded receive lid events and sounds. Checked menu
packets support left/right pickup, split and merging and shift-transfer. The
server resynchronizes on stale revisions or unsupported click modes.

With this option, the next explicit save upgrades a block-only checkpoint to
version 2 (`SMOLWS02`). The same SHA-256 footer covers both the original block
section and the new sections. After the block records come three i32 chest
coordinates, 27 stacks, a u16 account count, then that many UUID-sorted account
records. Each account stores the UUID bytes, a u8 hotbar index, 46 stacks and
one cursor stack. Each stack stores a big-endian i32 item ID, u8 count and
big-endian u16 damage. Existing item and armor slot rules are applied during
restore. At most 1,024 accounts fit, matching the in-process identity budget.
The combined version 2 file cap is 1,403,163 bytes. Version 2 requires the
same chest coordinates at startup. Preserve a version 1 backup to roll back to
an older binary with durable blocks, or run the server in its ephemeral mode.

A save captures live and disconnected inventories, the chest and the committed
block overlay in one in-memory snapshot. A pending terrain receipt causes a
bounded retry during the explicit save. Serialization and file installation run
after the snapshot has been captured. World drops, active menu leases and combat
state remain runtime data. The production network and Java APIs keep their
existing defaults. The new menu reuses the protocol-777 container packets and
requires neither a mod nor a JVM.

## Crafting inputs

Each player owns nine crafting input slots independently of other players and
the world. The personal grid uses the upper-left four slots, and a table uses
all nine. The result is derived from the visible grid. Craft consumption and
delivery update the Rust inventory in one authority operation. A close returns
as many inputs as the player can fit and leaves the rest in the player's grid.
The normal item death policy applies.

When any grid is nonempty, `SMOLWS03` appends nine seven-byte input stacks to
each V2 account record inside the same checksum. The maximum file size rises
by 63 bytes per account to 1,467,675 bytes. Input stacks use the existing item
ID, count and damage validation. A result, recipe choice, menu identity and
table session are derived runtime data. Both crafting screens resolve the
result from the loaded inputs. Readers still accept V1 and V2. An item
checkpoint writes V2 again once all players' grids are empty.

## Furnace and player inventories

`--furnace X,Y,Z` installs one furnace in the saved build world's crop. The
configured coordinate remains its startup identity after a player mines or
moves the block. Its contents, position and player inventories share the
existing atomic checkpoint. A mining receipt drops the furnace and its
contents at the block using the existing dropped-item limits. The block
placement receipt consumes the furnace item. Floor drops remain runtime state
and expire after five minutes. Control edits protect an active furnace and
its in-flight placement. Source saves stay read-only.

`SMOLWS04` keeps the original block records followed by a flags byte. Bits 0
and 1 indicate a chest section and per-account crafting inputs. Bit 2 indicates
that the furnace left its original coordinate. Bit 3 adds the current furnace
coordinates when it was placed elsewhere. The optional V2 chest data precedes
the furnace's original coordinates, three stacks, and three u16 timers for
fuel remaining, fuel total and cooking progress. A moved, present furnace
stores its current coordinates next. The account count and records follow the
container data. The maximum file size is 1,467,727 bytes. Restoring verifies
the current coordinate against the block overlay. The server resumes timers
from the checkpoint with the original `--furnace` argument.

V1 through V3 remain readable. Copy a pre-furnace checkpoint to roll back
with an older binary. Keep the V4 checkpoint to resume on a furnace-capable
build.

## Independent craftable furnaces and derived block light (SMOLWS05)

With `--crafting` and an `items-keep` or `items-clear` inventory policy on a
build-profile imported world, players can craft furnaces (3×3 cobblestone,
blackstone or cobbled deepslate ring) and place up to 64 independent furnaces per
world. Each furnace owns its own exclusive viewer lease, fuel/cooking timers and
drop budget reservation on break. While fuel burns, the server's bounded shared
lighting worker propagates block light (emission level 13 around lit furnaces)
using incremental section-aligned BFS, keeps base imported light immutable,
recomputes nearby block light on neighbor wall edits, and releases overlay light
sections (`empty_block` wire masks) once extinguished or broken.

`SMOLWS05` extends the container section with a flags byte (`bit 0` chest,
`bit 1` crafting inputs, `bit 2` optional `--furnace` origin, remaining bits
zero), optional V2 chest data, optional 12-byte origin, a `u16` furnace count
(`<= 64`) and strictly coordinate-sorted 39-byte furnace records (position, three
item stacks, three `u16` timers), followed by the UUID-sorted player inventory
records. The maximum file size is 1,470,186 bytes. V1 through V4 checkpoints
remain readable; a V4 setup (`--furnace` with at most one active furnace)
continues writing `SMOLWS04` until a second furnace is placed. Startup
restores burning-furnace block light from saved timers before opening the
listener, and refuses to open a `SMOLWS05` (or non-empty furnace) checkpoint
without `--crafting` and an items policy. Keep a pre-upgrade V1–V4 backup to
roll back to an earlier build, or omit `--world-save` for ephemeral runs.

## Craftable independent chests, torches, and tools (SMOLWS06)

With `--crafting` and an `items-keep` or `items-clear` inventory policy on a
build-profile imported world, players can also craft chests (eight planks ring →
1 chest, `404`), floor/wall torches (coal or charcoal over stick → 4 torches,
`395`), and wooden/stone/iron axes, shovels, and swords (matching `mining_tags.json`
plus horizontal mirror matching in `crafting`). Each world permits up to 64
independent 27-slot chests (`Chests`), each with its own exclusive viewer lease,
chunk-visible lid animation/sound, and atomic break/drop-budget reservation for
the chest and up to 27 stored stacks. When `--storage-chest` is also configured,
that legacy anchor remains protected against mining or non-client overwrites.
Placed floor and wall torches (`Material::Torch` `4926` and `WallTorch*` `4927..=4930`)
emit static level-14 block light, intersect no player AABB (`boxes = &[]`),
instant-break cleanly with zero durability cost, pop into collectible drops
atomically with neighboring solid-block breaks, clear block-light overlay
sections cleanly (`empty_block`), and recompute derived block light on startup
from saved terrain overrides.

`SMOLWS06` generalizes the chest slot into `flags` (`bit 0` optional legacy
`--storage-chest` anchor, `bit 1` crafting inputs, `bit 2` optional `--furnace`
origin, remaining bits zero), optional 12-byte chest anchor, a `u16` chest count
(`<= 64`) with strictly coordinate-sorted 201-byte chest records (`pos`, 27 stacks),
optional 12-byte furnace origin, `u16` furnace count and 39-byte furnace records,
and UUID-sorted player inventory records. The maximum file size is 1,482,941 bytes.
V1 through V5 remain readable; checkpoints with at most the single configured
`--storage-chest` anchor continue writing the earlier V2–V5 formats, upgrading to
`SMOLWS06` once crafted chests are placed. Startup refuses `SMOLWS06` or unanchored
container checkpoints without `--crafting` and an items policy. Directional
chest (`5544/5550/5556/5562`) and furnace (`6884/6886/6888/6890`, lit `n - 1`)
facings plus placed two-block `minecraft:oak_door` (`7244..=7306` even states)
open/hinge/facing metadata persist in the saved terrain overlay across
checkpoints, while `Furnaces` reconciles each burning furnace's lit face and
`Snapshot::valid` covers `coal_block` (`burn_total = 16000`) plus `stone`,
`gold_ingot`, and `copper_ingot` outputs. Keep a pre-upgrade
V1–V5 backup to roll back to an earlier build, or omit `--world-save` for ephemeral
runs.

## Template boundary
`Template` = immutable logical map + dimension/biome identifiers + spawn + generator recipe + optional asset/registry references. `WorldInstance` = independent players/entities/events, overlay mutations, time settings, module profile and lifecycle. `WorldStorage` = optional persistence of overlay or snapshot. Never alias their identities.

## Template flavors
- **VirtualFlat:** parametric stone floor, configured height/span, air above; nothing stored per unmodified chunk; ideal M1.
- **ImportedVanilla:** region/level dat/structures recognized by a future importer after security/path validation; not M1.
- **CompiledTemplate:** preprocessed index of block section palettes, light/biome/heightmap data, hash/digest, per-chunk stream cache; future.
- **DerivedTemplate:** immutable snapshot of an edited instance promoted after validation. It becomes a new revision, never mutates the original template.

## Proposed metadata manifest fields (schema discussion, not file format commitment)
`formatVersion`, `templateId`, `revision`, `humanName`, `dimensionType`, `minY`, `height`, `spawn`, `registryVersion`, `sourceMinecraftVersion`, `generatorKind`, `defaultCapabilityProfile`, `chunkIndex`, `contentDigests`, `sizeLimitHints`, `bounds`.

Always define: compression; path-traversal protection; trusted vs untrusted files; block state registry compatibility; missing optional fields; strict version migration; checksum policy; deterministic ordering; max file size and max section count; how imports are cancelled; what happens to already-running arenas after template update.

## World state machine
`Declared` → `LoadingTemplate` → `Ready` → `Active` ↔ `Parked` → `Resetting` → `Ready` OR `Destroying` → `Destroyed`.

Safety transitions:
- Create allocates metadata and immutable refs; never mutate shared template content.
- First player joins: subscribe chunks then network spawn. Handle async chunk delivery.
- Last player leaves: drain or retain scheduled tasks based on profile. Park only if no due work.
- Reset: increment generation, evict/redirect players according to policy, cancel pending jobs, discard overlays, rebind template, clear scoped plugin data and visibility, send world reload/resync as required.
- Destroy: reject new API work, handle connections/teleports, wait for authorized I/O, drop refs and emit final event; stale handles error explicitly.
- Template updated: new instance gets latest revision only by explicit policy; existing ones remain pinned to old immutable revision.

## COW design candidate
Read order: instance overlay section → template immutable section → procedural default. Writes to unchanged shared section should allocate independent mutable copy or sparse delta, with explicit version counter. On threshold of modifications, promote sparse delta to dense palette. On reset, discard overlay by ownership scope, not by iterating and reverting every changed block. **Editable template data itself must never be changed**.

## World identity vs dimension identity
The Minecraft client sees a dimension type/key and world/level identifier in protocol packets. These **must not** be confused with server-internal arena identity. Multiple isolated arenas can be in the same dimension type. Teleport between instances may require respawn/dimension transition or carefully orchestrated unload/re-subscribe even when dimension type is unchanged; test with real client, don't assume sending one position packet is sufficient.

## Isolation checklist
No cross-instance visibility (player list/entity spawn), chunk subscriptions, chat broadcast except explicitly shared channels, mutable state, weather/time, tasks, plugin metadata, permission scopes or storage namespace. Shared template **data** is fine; shared mutable simulation state is not. Changing a shared template manifest while 100 worlds run must never change existing world revisions without policy.

## Template source safety and legal
Do not bundle proprietary decompiled Minecraft code/assets in a public template format implementation. Imported world files belong to users; validate sizes, filenames, compression bombs, malformed NBT, out-of-range block IDs and integrity. Document whether a build-time proprietary data generator is needed or external data can be freely redistributable.
