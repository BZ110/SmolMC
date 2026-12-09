# Running SmolMC

## Build and run

Rust **1.99.1** is pinned in the repository. Install system OpenSSL development libraries and pkg-config.
On Debian or Ubuntu use `build-essential pkg-config libssl-dev`. On macOS
with Homebrew use `pkgconf openssl@3`.
On Alpine, prerequisites are `build-base pkgconf openssl-dev`; the tested musl
build uses `RUSTFLAGS='-C target-feature=-crt-static'` for system OpenSSL linking.

```sh
cargo build --release --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
target/release/smolmc
```

The existing project-local toolchain can be used with `scripts/cargo-local.sh`
in place of `cargo`; it does not modify shell profiles. `Cargo.lock` pins the
dependency graph. The Rust server never launches or requires a JVM. An explicitly started Java
application can launch/attach through the optional M2C local control bridge.

Add **127.0.0.1:25565** in the stock 26.3 client's Multiplayer list. Status and
ping work. Joining requires the client's legitimate signed-in account. There
is no offline mode, proxy identity forwarding, authentication fallback, or
credential/token input on the server command line.

```sh
target/release/smolmc --bind 127.0.0.1:25565 --trace-connections
target/release/smolmc --instances 2 --world-profile read-only --bind 127.0.0.1:25565
target/release/smolmc --pvp on --arena-spawn 8,64,8 --bind 127.0.0.1:25566
target/release/smolmc --import-world '/path/to/world' --import-bounds '-16,-64,-80,48,320,-16' --world-profile build --pvp on --bind 127.0.0.1:25567
target/release/smolmc --import-world '/path/to/world' --import-bounds '-16,-64,-80,48,320,-16' --world-profile build --pvp on --inventory-policy items-keep --bind 127.0.0.1:25568
target/release/smolmc --help
```

`--bind` accepts IP:port, including `[::1]:25565`; port `0` chooses a free port
printed in the ready log. Default binding is IPv4 loopback. Without `--bind`,
`server-ip` and `server-port` from `server.properties` apply (an empty
`server-ip` still means loopback). The server reads that file from the
working directory or `--properties PATH`, writes it back on start like
vanilla, and honours `max-players` (default 20), `motd`, `spawn-protection`,
`difficulty`, `gamemode`, the whitelist keys and others; see
[SERVER_PROPERTIES.md](SERVER_PROPERTIES.md). Ctrl-C/SIGTERM closes
and joins connection tasks, waits for bounded RSA work, checks resource leases,
and prints counters. Opt-in connection tracing logs IDs and phase/packet metadata,
never keys, tokens or payloads. Keep tracing off for ordinary load measurements.

## Save an imported arena's block edits

On Unix, add `--world-save /path/to/checkpoint-directory` to an imported server
with one initial instance and the `build` or `editable` profile. Use `build` for
in-game edits. The save directory must be outside the source world, with an
existing parent directory. Use a directory owned by the server operator.

```sh
target/release/smolmc --import-world '/path/to/world' \
  --import-bounds '0,48,0,16,96,16' --world-profile build \
  --world-save '/path/to/arena-checkpoint' --bind 127.0.0.1:25569 &
arena_pid=$!
# Wait for the server's ready line and make your block edits.
kill -USR1 "$arena_pid"
# Wait for world_save status=saved before stopping the server.
kill -TERM "$arena_pid"
wait "$arena_pid"
```

Restart with the same import and save arguments. The server loads the checkpoint
before accepting clients. `world_save status=loaded edits=N` reports the applied
edit count. Saves are explicit. Players, inventories and drops are session state.
Send `SIGUSR1` only to a ready process started with `--world-save`. A bad or
mismatched checkpoint stops startup with an error. To run an ephemeral copy,
omit `--world-save`. [Storage contract](20_TEMPLATE_FORMAT_AND_LIFECYCLE.md)

To add a shared chest, use `--storage-chest 10,64,8 --inventory-policy items-keep`
with the example above. Select an open position inside the import crop. Right-click
the chest in a stock 26.3 client and use left/right click or shift-click. Each
explicit save includes the chest and player inventories along with terrain edits.
Restart with the same chest coordinates, import and save directory. Keep a copy
of an existing block-only checkpoint before enabling the chest to preserve an
older-binary rollback point. [Storage format](20_TEMPLATE_FORMAT_AND_LIFECYCLE.md#shared-chest-and-item-section)

## Craft in your inventory or at a table

Add `--crafting` to a build-profile imported server with `--inventory-policy
items-keep` or `items-clear`. A new player's kit includes four oak logs. Use
the inventory's 2×2 grid to turn a log into four planks and make your first
table. Place the table and right-click it to open a private 3×3 grid. Put
ingredients in by hand or select a recipe in the recipe book to fill the grid.
Shift-click a recipe to fill with as many complete sets as fit. A recipe that
needs more materials shows a guide in the grid. Click the result to take one
craft or shift-click the result to craft as many as will fit.

| Inputs | Result |
| --- | --- |
| One oak log or oak wood, including stripped variants | Four oak planks |
| Two planks vertically | Four sticks |
| Four planks in a square | Crafting table |
| Three planks across the top, with two sticks down the center | Wooden pickaxe |
| Three cobblestone, blackstone or cobbled deepslate across the top, with two sticks down the center | Stone pickaxe |
| Three iron ingots across the top, with two sticks down the center | Iron pickaxe |
| Eight cobblestone, blackstone or cobbled deepslate in a 3×3 ring | Furnace |
| Coal or charcoal above a stick (2×2 or 3×3) | Four torches |
| Eight planks in a 3×3 ring | Chest |
| Two planks, cobblestone-group, or iron ingots above a stick | Wooden / stone / iron sword |
| Planks, cobblestone-group, or iron ingot above two sticks | Wooden / stone / iron shovel |
| Three planks, cobblestone-group, or iron ingots on two sticks (either handedness) | Wooden / stone / iron axe |
| Two diamonds above a stick; one diamond on two sticks; three diamonds on two sticks; three diamonds on two sticks (axe) | Diamond sword, shovel, pickaxe, axe |
| Standard helmet (5), chestplate (8), leggings (7), boots (4) from iron ingots or diamonds | Iron / diamond armor set |
| Six oak planks (2×3) | Three oak doors |
| Nine coal, iron ingots, diamonds, gold ingots, or copper ingots (3×3), or one storage block (1×1) | Compact storage block / unpack 9 items |

Up to 64 crafted directional chests per world persist independently alongside any
optional `--storage-chest` anchor and up to 64 directional furnaces in `SMOLWS06`
(V1–V5 formats remain compatible), orienting their fronts toward the placing
player (`facing=north/south/west/east`). Floor and wall torches emit level-14 block
light, persist via the saved block overlay, and pop cleanly as drops if their
supporting solid block is mined. Craftable `minecraft:oak_door` blocks orient away
from the placer with 26.3 hinge selection, block movement when closed, right-click
toggle both halves with wooden-door sounds, and pop cleanly as a single door item
when either half or its supporting lower floor block is mined. Diamond pickaxes
additionally mine `minecraft:obsidian` (`hardness = 50.0`) and `minecraft:netherite_block`.

Closing either crafting screen returns ingredients where inventory space
permits. Anything that cannot fit stays available in the player's crafting
grid. The inventory shows the upper-left four inputs, and a table shows all
nine. An active inventory checkpoint uses `--world-save` with `--crafting` and
an item policy, or with `--storage-chest` or `--furnace`. It includes the grid
and the player's cursor.
[Storage format](20_TEMPLATE_FORMAT_AND_LIFECYCLE.md#crafting-inputs)

## Smelt in independent or shared furnaces

Add `--crafting` with `--inventory-policy items-keep` or `items-clear` on a
build-profile import to craft and place up to 64 independent furnaces per world
(and optionally add `--world-save DIRECTORY` to persist them in `SMOLWS05`
without needing `--furnace`). You can still add `--furnace X,Y,Z` for an
initial pre-placed V4 furnace in an empty coordinate inside the crop. Right-click
any placed furnace, put an ingredient in the top slot, and put fuel in the
bottom slot. Each item takes about 10 seconds while the server is running. The
exterior shows a lit front and emits nearby block light (level 13) while fuel
burns; breaking a lit furnace or exhausting fuel clears the block light cleanly,
and the menu shows the flame and cooking progress.

| Input | Output |
| --- | --- |
| Cobblestone | Stone |
| Oak log or oak wood, including stripped variants | Charcoal |
| Sand or red sand | Glass |
| Raw iron | Iron ingot |
| Raw gold | Gold ingot |
| Raw copper | Copper ingot |

Fuel includes coal blocks (`16,000` ticks), coal, charcoal, oak logs or wood,
flammable planks, and sticks.
One player uses the menu at a time. Close the menu before mining the furnace
with a pickaxe. Pick up the furnace and its contents where the block breaks.
You can place it again inside the crop. Keep the original `--furnace`
coordinates in the launch command after moving it. Explicit checkpoints save
the current location, slots, fuel and cooking progress. Cooking time pauses
while the server is off. Ground items follow their usual runtime lifetime, so
collect them before checkpointing for a restart.
[Storage format](20_TEMPLATE_FORMAT_AND_LIFECYCLE.md#furnace-and-player-inventories)

## Optional Java SDK

Java **17+**, SDK **0.4.0**, Unix socket schema **1.3**; old 0.1.0/1.0, 0.2.0/1.1
and 0.3.0/1.2 clients retain their operation/event subset. Extensions add immutable
inventory/count/durability/armor snapshots and combat observations,
configured-template discovery and typed supported terrain reads/atomic edits. Bridge-off starts no JVM,
listener, event bus or per-player Java queue. Enabling the bridge adds no Rust
thread or world tick. Java remains a separate process; its memory is reported
separately (not hidden in Rust RSS). No Bukkit/Paper plugin compatibility or plugin
loader is implemented.

```sh
# The directory must be new; default access is observe. Enable control explicitly.
target/release/smolmc --bridge-dir /tmp/smolmc-ipc-new --bridge-access control
scripts/java-check.sh
java -cp target/java/classes TinyArena target/release/smolmc
```

[Typed SDK source](../java/sdk/src/main/java/dev/smolmc/MinecraftRustServer.java),
[tiny guessing-game example](../java/examples/TinyArena.java),
[wire/API/security/backpressure contract](../docs/M2C_BRIDGE_CONTRACT.md),
[ADR-008](../decisions/ADR-008-m2c-optional-java-ipc.md) and
[measurements/regressions/rollback](../docs/M2C_ENGINEERING_REPORT.md).
The example launches its own Rust child on a free loopback port; read its private
log directory for the game address. `/arena guess N` wins a round by guessing 1..10
and moves the winner to a separate lobby. `/arena a` rejoins. Worlds reset only
when empty; buried edits and fixed spawn transfers retain existing M2B limits.

## Responsibilities and limits

| Crate | Responsibility |
|---|---|
| `protocol-777` | Pure bounded field codecs and packet serialization |
| `network` | Admission/recovery, persistent read/write halves, framing/transforms, byte budgets and supervision |
| `auth` | Provider-backed challenge cryptography and Mojang HTTPS session verification |
| `world` | Materials/geometry plus explicit template/instance identities, bounded edits and lifecycle |
| `chunks` | Shared stone/imported chunk packets, palettes, heightmaps and light updates |
| `sessions` | Protocol phases, identity/world leases, trusted lifecycle controls, shared terrain, per-world replication and switching |
| `bridge` | Optional versioned authenticated Unix IPC, bounded control requests and events |
| `server` | Thin assembly root, runtime limits, CLI and shutdown |

A lifecycle manager owns distinct worlds over the shared immutable stone template.
The bootstrap dimension key is wire metadata, separate from WorldId. Sessions own
connection controls/subscriptions and RAII world membership; the directory scopes
visibility/chat by world. No per-world task, timer, thread or simulation loop.
`--instances N` (1–4096, default 1) routes joins round-robin across identical arenas.
Trusted Rust Service controls create/clone/batch-edit/switch/park/reset/destroy worlds;
occupied reset/destroy are rejected. Reset reuses identity with a new generation.
`--world-profile editable|read-only` defaults to editable, preserving M2A's trusted
buried edits. Required protocol/presence/chat capabilities remain on. Unavailable
runtime capabilities such as general physics and mobs fail explicitly. PvP is a separate
startup opt-in; the optional local Java control bridge remains independent. Parked worlds own no
terrain watch channel; terrain watches are created only while occupied. An authenticated local control listener and literal commands are available only
with the explicitly enabled bridge.
Legacy virtual-stone edits remain ephemeral buried Air/Stone overrides only.
Imported edits cover their selected volume, with supported states and atomic light
updates. Both retain sparse COW and per-world/shared budgets. Imported block
checkpoints are available through the operator save option above.

| Resource | Current default/policy |
|---|---|
| Connections / authenticated session slots | 512 / 512; safety budgets, not measured gameplay capacity |
| Connection admission | 256/s global, 32/s/IP, fixed one-second windows; at most 1024 tracked IPs/window |
| Shared frame reservations | 16 MiB; leases follow packets/pending writes |
| Inbound frames | 1 KiB before authentication; 64 KiB control phase |
| Outbound packets | 256 KiB; one pending transformed write per writer; replication batches ≤64 packets / 16 KiB plaintext payload |
| Inbound work | 128 KiB/s per connection before 8 MiB/s shared; wire bodies plus decoded output |
| Compression | Threshold 256; decoded-size/ratio (128)/exact-stream-length checks |
| Authentication | 8 concurrent challenges/verifications; 2 admitted RSA jobs |
| Runtime | One async thread; at most 4 blocking threads, retired after 2 seconds idle |
| Deadlines | Handshake/status 5s; Login 15s; Configuration 20s; Play writes 5s; teleport/batch ACK 10s |
| Persistent Play | Keepalive after 12s, response within 20s; at most 256 inbound packets/s/session |
| Terrain streaming | Radius 2 (25 slots), one batch in flight, ≤4 chunks/batch; shared encoded imported packets; temporary scratch released after imported view completes |
| Presence | At most 511 peers/viewer; latest snapshots/rosters, 50ms minimum dirty publish/flush |
| Chat | System relay only; 3-message sender burst, refill 1/s; 8192 deliveries/s aggregate; 32-message viewer queue |
| Directory | 2048 command slots; coalesced update notices, reserved generation-checked leave |
| Worlds | 4096 live worlds, 16 template descriptors; no per-world task/timer/thread |
| World profile | Up to 512 players, 65,536 overrides, 4096 modified chunks and 1 MiB logical block+light overlay charges/world |
| Retained overlay snapshots | 64 MiB shared charge budget, including pinned old snapshots; charges are payload/header policy accounting, not RSS |
| Edits | ≤4096 operations/transaction; unchanged block/light snapshots shared by clones; imported lighting uses one bounded shared worker |
| Session service | Fixed HTTPS origin; connect 3s/request 8s; response 64 KiB; no redirects/proxy routing |
| Item gameplay | Explicit policy; 1024 entities/world, 8192 shared; configurable up to 4096/world and 32768 shared; 256 visible/viewer |
| Reliable gameplay payloads | 128 KiB logical queued charge/viewer and 8 MiB shared; existing 32-message queue; frame/write budgets separate |
| Interaction pipeline | 16 waiting inputs/player, eight finite delayed records/player, bounded lighting retries; shared scheduler sleeps when no work remains |
| Item reconnect cache | 1024 identities in process; no eviction/repair or disk persistence |

Admission can be configured with `--max-connections N` (up to 4096),
`--connection-rate N` and `--per-ip-rate N` (up to 10000). Other limits remain
the bounded transport profile described in the M1D report; M2B world limits are
listed above and exposed by trusted Rust profile/resource controls. Excess work fails within the connection. Recoverable
accept errors back off without evicting existing peers.

Only the acknowledged **minecraft:core:26.3** known-pack path is supported.
Declining it produces a readable Configuration rejection. The client supplies
its own built-in registry data. The repository contains identifier inventories
only: **32 registries, 432 entries, 773 named tags**. Tag memberships are explicitly
empty for the legacy bootstrap; imported clients receive four supported mining-tag
subsets. Narrow PvP rules explicitly identify supported swords/tools. General vanilla tag/survival semantics are not implemented.
No Mojang registry/tag JSON/NBT assets or implementation bodies are bundled.
