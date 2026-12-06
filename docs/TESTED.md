# What has been tested

The accepted gameplay checkpoint is `m4b-validated`. The stock-client entries
below come from user reports in the original project chats and the corresponding
engineering records. Automated and reference tests were recorded separately.

## Stock Minecraft Java Edition 26.3

| Milestone | User-reported observations |
| --- | --- |
| M1A–M1C | Server-list status worked, a signed-in client joined, stone rendered, and creative flight remained connected across more than 50 blocks. [M1C report](M1C_ENGINEERING_REPORT.md) |
| M1D | Two clients saw movement and crouching, exchanged system chat, and observed disconnect/reconnect cleanup. [M1D report](M1D_ENGINEERING_REPORT.md) |
| M2A | Two-world separation, relog behavior and the requested isolation checks passed. [M2A report](M2A_ENGINEERING_REPORT.md) |
| M3 | Two clients verified arena combat and accepted the classic knockback behavior, including consecutive hits. [M3 report](M3_ENGINEERING_REPORT.md) |
| M4A | The imported map rendered after a full-height correction. Held pickaxe mining and the requested follow-up behavior were verified. [M4A report](M4A_ENGINEERING_REPORT.md) |
| M4B | The interaction retest passed after grass replacement, Netherite resistance, rapid building/mining and armor menu corrections. The final audit added a disconnect/inventory regression after the GUI retest. [M4B report](M4B_ENGINEERING_REPORT.md) |

## Automated and reference checks at M4B

- macOS and Alpine arm64 recorded **147 passing Rust test executions** in each
  workspace run, covering 141 distinct test bodies. Six opt-in tests were
  excluded from the default run. Both hosts also passed formatting, strict
  Clippy and release builds. [macOS manifest](../evidence/m4b-macos-meta.json),
  [Linux manifest](../evidence/m4b-linux-meta.json)
- Separate checks covered the Java SDK, four encrypted Play integrations and
  bridge/listener recovery. The final server also passed compatibility checks
  with SDK versions 0.1.0 through 0.3.0. [M4B report](M4B_ENGINEERING_REPORT.md)
- Independent checks against installed reference codecs and mechanics exercised
  item packets, 72 armor outputs, 12 knockback-resistance vectors, 16 terrain
  chunks, 48 mining cases and 72 collision cases. [Item reference](../evidence/m4b-reference.json),
  [terrain reference](../evidence/m4b-terrain-reference.json),
  [terrain mechanics](../evidence/m4b-terrain-mechanics.json)

## Short resource samples

The M4B report records one-thread idle samples of **10,688 KiB RSS** for the
flat world and **17,120 KiB RSS** for imported terrain. The synthetic
32-player, two-world armored item workload sampled **6.32% of one CPU core**
and **20,112 KiB server RSS**. The matched M4A-to-M4B samples saw higher sampled
CPU on several workloads. Active samples ran for roughly eight seconds. They
provide local regression evidence. Sustained capacity, long-soak behavior
and performance on low-cost hosted instances still need measurement.
[Methods and results](M4B_ENGINEERING_REPORT.md#short-resource-measurements)

## GitHub checks

[CI](../.github/workflows/ci.yml) runs the locked Rust workspace checks on
Ubuntu. [Extended checks](../.github/workflows/extended.yml) can run the release
build, SDK, encrypted Play fixtures and recovery checks on demand. Stock-client
testing, private reference inputs and capacity measurements require a separate
run. [GitHub Actions runs](https://github.com/BZ110/SmolMC/actions)

## Scoped arena command checks (2026-12-05)

macOS arm64 passed 149 locked workspace test executions, strict Clippy, formatting
and the release build. The Java SDK check and all five encrypted Play Java
fixtures passed. The arena-specific fixture exercised `registerInArena` through
the SDK, command visibility on transfer, rejection for the wrong UUID and
world, event delivery to the owner, and cleanup on Java disconnect. IPC tests
covered schema 1.3 negotiation and the new operation gate, observe-only denial,
and stale world handles after reset. Existing bridge fault and listener recovery
checks passed. The encrypted Play fixture supplies synthetic post-login profiles.
Stock 26.3 client acceptance is pending.
[Bridge contract](M2C_BRIDGE_CONTRACT.md)

## Imported block checkpoint checks (2026-12-05)

The release-process check saved 512 edits with `SIGUSR1`, restarted and read
all 512 through the existing IPC terrain API, and installed a replacement
checkpoint after a simulated partial staging write and abrupt process exit.
The check also rejected a second writer, a save inside the source world, a
changed template and a damaged checksum. The source region's bytes matched its
initial contents. Starting without the option restored ordinary ephemeral
behavior. Rust fixtures confirmed clients receive restored block corrections
only in the saved world, derived skylight matches a supported live edit, and
the restore path accepts 8,192 edits while the live batch cap stays at 4,096.
Reproduce the process checks with `python3 scripts/check_world_save.py` after
the release build.

A signed-in stock 26.3 client broke and placed blocks, then
reconnected after a server restart and verified block-state persistence.
The operator save and the new process both reported 19 block overrides. The
installed checkpoint was 384 bytes. The test used `arena-kit` and covered
block restore.

Three warm macOS arm64 release samples used one synthetic imported chunk and
512 edits, with the IPC listener enabled for the measurements. Each checkpoint
was 8,272 bytes. Server-reported save time was 7–8 ms and the script observed
the success log after about 11–13 ms. Pre-edit RSS was 11,712–11,840 KiB in
ephemeral runs and 11,792–11,904 KiB with the checkpoint option. Restored
processes sampled 12,192–12,320 KiB RSS. These local process samples include
import, lighting and networking. Sustained CPU and larger crops remain open
measurements.
[Storage contract](20_TEMPLATE_FORMAT_AND_LIFECYCLE.md)

## Shared chest and inventory checks (2026-12-05)

The user played on a signed-in stock 26.3 client and deposited a damaged iron
pickaxe. The release server checkpointed 12 block overrides, one player account
and the chest in 821 bytes. After reconnecting to the replacement process, the
user confirmed the sword and armor remained in their inventory, the damaged
pickaxe remained in the chest, and the lid animation and sounds played. The
source Anvil region matched its original SHA-256 digest after the save.

The private two-client encrypted Play fixture covered exclusive viewing, stale
revision rejection, shift transfer, a durable cursor stack, per-account slots,
and observer delivery of the open and close effects. The installed official
26.3 codec decoded and re-encoded the screen, contents, close, lid and sound
packets byte-for-byte. The release-process harness covered the version 1 upgrade,
anchor protection, wrong-coordinate rejection and version 2 startup. All 152
Rust workspace test executions, five Java Play integrations, formatting, strict
Clippy and the release build passed on macOS arm64. [Storage contract](20_TEMPLATE_FORMAT_AND_LIFECYCLE.md#shared-chest-and-item-section)

One release-process sample with a synthetic one-chunk import and 512 block
overrides reported 8,475 bytes and 8 ms for the version 2 checkpoint with zero
player accounts. The running process sampled 12,320 KiB RSS with the IPC
listener enabled. The first M4B soak stopped at the 1,024-identity budget after
51 clean rounds. The bounded reconnect run stopped after 63 clean rounds
when its cleanup gate recorded three slow-viewer events. Sustained capacity
remains unverified. [Linux soak](12_VALIDATION.md#linux-m4b-soak)

## Manual crafting table checks (2026-12-05)

In a signed-in stock 26.3 client, the user placed a crafting table, turned the
first oak log into four planks, and left a second log in the open grid. The
explicit checkpoint held the four planks in the inventory and one log in the
grid. After the server restarted, the user reconnected, reopened the table and
confirmed that the log was still in the grid. The source Anvil region matched
its original SHA-256 digest.

The encrypted two-client Play fixture verified private grids at the same table,
stale click rejection, input and cursor recovery, output capacity checks,
shift crafting, menu closure when the table is removed, and a return to the
older V2 checkpoint format when all grids are empty. The installed official
26.3 codec decoded and re-encoded the crafting screen and 46-slot contents
packets byte-for-byte. All 155 Rust workspace test executions, five encrypted
Play Java integrations, formatting, strict Clippy and the release build passed
on macOS arm64. The block and chest release-process recovery harness passed.

The stock-client V3 checkpoint occupied 724 bytes and the server reported a
15 ms save with two block overrides, a chest and one player account. V3 adds
63 encoded bytes per player account. This was a single checkpoint sample.
Crafting throughput and sustained memory use have yet to be measured.
[Running guide](RUNNING.md#craft-in-your-inventory-or-at-a-table) ·
[Storage contract](20_TEMPLATE_FORMAT_AND_LIFECYCLE.md#crafting-inputs)

## Inventory crafting and recipe book checks (2026-12-05)

On a signed-in stock 26.3 client, the user made four planks in the inventory
grid, moved them to the inventory, and used the recipe book to fill the
crafting-table recipe. They took and placed the table, reopened its recipe
book, and confirmed that the stone pickaxe recipe showed its ingredient
alternatives.

An encrypted Play fixture joined with logs and no table, crafted planks in
the 2×2 grid, filled the table recipe from the book, crafted and placed the
table, and filled the log recipe in the 3×3 grid. It checked a ghost recipe
with insufficient ingredients, a stale output click, a recipe click for the
wrong screen, and recovery of the unfinished personal grid across a V3
checkpoint and restart. Shift crafting consumed the restored logs once, and
the next checkpoint returned to V2.

The installed official 26.3 codec decoded and re-encoded recipe book,
ghost recipe and place recipe packets byte-for-byte. All 156 Rust workspace
test executions, five encrypted Play Java integrations, the Java SDK smoke
test, release-process checkpoint recovery, formatting, strict Clippy and the
release build passed on macOS arm64.

The isolated release server with one synthetic chunk and crafting and
checkpoints enabled sampled 17,408 KiB RSS after the first stock client
entered. The sample includes import, lighting, authentication and networking.
[Running guide](RUNNING.md#craft-in-your-inventory-or-at-a-table)

## Tool progression and furnace checks (2026-12-05)

The stock 26.3 playtest accepted the pickaxe recipes and smelting. Follow-up
checks confirmed repeated hit sounds and particles, iron pickaxe mining speed,
the lit furnace face, and pickup of the furnace from where it broke. The server
uses the verified furnace block ID in the pickaxe tag and sends the lit face
while fuel burns. Surrounding illumination still comes from the terrain's light
data.

An encrypted Play fixture resumed a partially cooked batch after a checkpoint,
observed the lit state both as the viewer and from another client, and checked
that mining feedback stopped on abort. It verified the furnace and logs
appeared near the break before pickup, survived a reconnect, and were collected
once. It then placed the furnace at a new coordinate and checked that the
checkpoint restored that location. A separate test checked that an insufficient
drop budget releases every provisional reservation.

The installed 26.3 codec round-tripped the furnace screen, contents and
progress packets, the lit state and both mining level events. The mechanics
adapter matched 100 tool, hardness and grounding vectors, including furnace
and iron ore, plus 72 collision vectors. One macOS arm64 release-process sample
with a chest, furnace and 513 overrides checkpointed 8,531 bytes in 7 ms and
sampled 12,384 KiB RSS with local IPC enabled. This was a single process sample.
All 160 Rust workspace tests, five encrypted Play Java integrations, the Java
SDK check, release-process recovery, formatting, strict Clippy and the release
build passed.
[Running guide](RUNNING.md#smelt-in-the-shared-furnace)

## Craftable furnaces, block light and slow-viewer diagnosis (2026-12-05)

- **Rust workspace, Java SDK and recovery harnesses (macOS arm64, after final edit)**:
  `cargo fmt --check`, strict `clippy --workspace --all-targets --locked -- -D warnings`,
  and all **168 Rust workspace tests** (`--test-threads=4`, zero skipped/failed,
  runnable without Java: `smolmc-auth` 5, `smolmc-bridge` 7, `smolmc-chunks` 4,
  `smolmc-network` 13 + 11, `smolmc-protocol-777` 21, `smolmc-sessions` 82,
  `smolmc-world` 25) plus the release build passed. Separately, `scripts/java-check.sh`,
  all 5 ignored encrypted-Play Java integrations, `check_m2c_faults.py`,
  `check_listener_recovery.py`, and `check_world_save.py` (extended through `SMOLWS05`:
  85 B empty V5 checkpoint in 7 ms, 12,080 KiB RSS, `--crafting`/items guard rejection
  verified, source region unchanged) all passed.
- **Official 26.3 codec cross-checks**: `scripts/check_reference_packets.py`
  passed byte-for-byte decode and re-encode against installed 26.3 codecs,
  including `ClientboundRecipeBookAddPacket` (3 entries with the 3×3 furnace
  recipe) and 3 `ClientboundLightUpdatePacket` vectors (nonzero block light,
  combined sky+block, and `empty_block` section clears). See `.tools/furnace-multi/reference.json`.
- **Measurements (`.tools/furnace-multi/measurements.json`)**: Standalone
  1-chunk release `smolmc` (`--crafting --inventory-policy items-keep --world-save`)
  measured **11,984 KiB idle RSS**, 1 thread and **0.0% CPU** over 3.015s. The
  release-mode 4-client encrypted-Play measurement probe sampled 21,824 KiB test-process
  RSS (including in-process clients), **8,248–8,252 B/client** for ignition light
  updates, **4,113 B/client** for neighbor stone placement/removal, **12,415 B/client**
  for breaking both furnaces (`empty_block` clear, overlay block light sections
  returning from 5 to 0), ~56.6–59.0 ms end-to-end ignition delivery latency
  and 2–16 ms server `furnace_light_us` reconciliation buckets.
- **`slow_viewers` reproduction and 8-hour Linux soak**: Fixed-baseline `c17f822`
  eliminated `slow_viewers` in focused disconnect-burst repros (`64` in 5 rounds → `0`
  in 10 rounds; `.tools/slow-viewers-repro/report.json`). The detached 8-hour
  Alpine arm64 QEMU soak (`.tools/m4b-soak-fixed-baseline/progress.json`) is
  still in progress and has completed **200 clean rounds** (~1h56m elapsed) with
  `slow_viewers=0`, zero error/cleanup counters, and `14,924 KiB` post-reset RSS.
- **Stock 26.3 check**: User verified furnace block lighting on `127.0.0.1:25577`
  and accepted.

## Craftable chests, torches, and core tool/weapon progression (2026-12-05)

- **Rust workspace, Java SDK, and recovery harnesses (macOS arm64, after final edit)**:
  `cargo fmt --check`, strict `clippy --workspace --all-targets --locked -- -D warnings`,
  unchanged `Cargo.lock`, all **171 Rust workspace tests** (`--test-threads=4`, zero
  skipped/failed, runnable without Java: `smolmc-auth` 5, `smolmc-bridge` 7,
  `smolmc-chunks` 4, `smolmc-network` 13 + 11, `smolmc-protocol-777` 21,
  `smolmc-sessions` 84 including `craftable_chests_torches_and_tools_survive_v6_checkpoint`,
  `smolmc-world` 26), and release build passed. Separately, `scripts/java-check.sh`,
  all 5 ignored encrypted-Play Java integrations, `check_m2c_faults.py`,
  `check_listener_recovery.py`, and `check_world_save.py` (V1–V5) all passed.
- **Official 26.3 codec & mechanics cross-checks**:
  - `scripts/check_reference_packets.py` (`.tools/chests-torches-tools/reference.json`)
    passed byte-for-byte decode and re-encode including the 8-entry
    `ClientboundRecipeBookAddPacket` sample and `minecraft:torch` /
    `minecraft:wall_torch` `ClientboundBlockUpdatePacket` states.
  - `TerrainMechanicsReferenceCheck` (`.tools/chests-torches-tools/terrain-mechanics.log`)
    passed **442 tool/hardness/airborne mining vectors** (stone, oak_planks, oak_log,
    chest, sand, white_wool, dirt, snow, snow_block, oak_leaves, obsidian, bedrock,
    short_grass, torch, wall_torch, furnace, iron_ore × empty/wooden/stone/iron
    sword/shovel/pickaxe/axe, grounded & airborne) and **72 full-block collision vectors**.
- **Measurements (`.tools/chests-torches-tools/measurements.json`)**: Standalone
  1-chunk release `smolmc` (`--crafting --inventory-policy items-keep`) measured
  **11,792 KiB idle RSS** and **0.0% CPU** after 2s. Release-mode
  `measure_torch_and_chest_profile` measured `18,512 KiB` idle / `21,456 KiB`
  active / `21,536 KiB` post-disconnect test-process RSS, `2,336 B` → `15,120 B`
  overlay (`lit_block_sections = 6`) → `cleared_block_sections = 0`, `10,313 B/client`
  for floor (`36.0 ms`) and wall (`23.3 ms`) torch placement, `10,315 B/client` for
  atomic wall-break support-pop, and `63 B/client` (`23.1 ms`) for final block-light clear.
- **Stock 26.3 check**: User verified chests, torches, and core tool/weapon
  progression on `127.0.0.1:25578` ("1 and 2 have been tested and works").

## Directional containers, interactive oak doors, diamond gear, and extended smelting (2026-12-05)

- **Rust workspace, Java SDK, and recovery harnesses (macOS arm64, after final edit)**:
  `cargo fmt --check`, strict `clippy --workspace --all-targets --locked -- -D warnings`,
  unchanged `Cargo.lock`, all **174 Rust workspace tests** (`--test-threads=4`, zero
  skipped/failed, runnable without Java: `smolmc-auth` 5, `smolmc-bridge` 7,
  `smolmc-chunks` 4, `smolmc-network` 13 + 11, `smolmc-protocol-777` 21,
  `smolmc-sessions` 86 including `directional_containers_oak_doors_diamond_armor_and_smelting`,
  `smolmc-world` 27), and release build passed. Separately, `scripts/java-check.sh`,
  all 5 ignored encrypted-Play Java integrations, `check_m2c_faults.py`,
  `check_listener_recovery.py`, and `check_world_save.py` (V1–V5) all passed.
- **Official 26.3 codec & mechanics cross-checks**:
  - `scripts/check_reference_packets.py` (`.tools/doors-facing-diamond/reference.json`)
    passed 47 byte-for-byte decode/re-encode and semantic checks including 11
    `ClientboundRecipeBookAddPacket` sample entries (`oak_door`, `diamond_pickaxe`,
    `iron_chestplate`), lit directional furnace (`6889`), `oak_door` block update,
    and `ClientboundSoundPacket` (`0.5f` chest + `1.0f` door).
  - `TerrainMechanicsReferenceCheck` (`.tools/doors-facing-diamond/terrain-mechanics.log`)
    passed **680 tool/hardness/airborne mining vectors** (including `oak_door`,
    `netherite_block`, `diamond_ore`, `obsidian`, and `Diamond*` tools) and
    **72 full-block collision vectors**.
- **Completed 8-hour Alpine arm64 Linux soak (`.tools/m4b-soak-fixed-baseline/progress.json`)**:
  `status = "PASS"` across **832 rounds** (`28,830.87 s`), `0` nonzero error/cleanup
  rounds, `slow_viewers = 0`, `protocol_errors = 0`, `initial_rss_kib = 14,200`,
  `first_post_reset_rss_kib = 14,460`, `last_post_reset_rss_kib = 14,928`
  (`min = 14,460`, `max = 16,788`), `max_active_rss_peak_kib = 17,280`,
  `2.94%` mean / `5.59%` max CPU.
- **Release measurements (`.tools/doors-facing-diamond/measurements.json`)**: Standalone
  release `smolmc` measured **10,800 KiB idle RSS** and **0.0% CPU** (`0:00.01` CPU
  time) after 2s. Release-mode `measure_torch_and_chest_profile` measured `18,304 KiB`
  idle / `21,392 KiB` active / `22,176 KiB` post-disconnect test-process RSS,
  `2,336 B` → `15,120 B` overlay (`lit_block_sections = 6`) → `cleared_block_sections = 0`,
  `10,313 B/client` for floor (`33.99 ms`) and wall (`23.32 ms`) torch placement,
  `10,315 B/client` for atomic wall-break support-pop, and `63 B/client` (`23.43 ms`)
  for final block-light clear.
- **Pending stock 26.3 check**: Detached release playtest server staged on
  `127.0.0.1:25579` with the dark stone shelter (open doorway at `x=13, z=7, y=64..65`)
  and surface patches of `oak_log`, `coal_ore`, `iron_ore`, `gold_ore`,
  `copper_ore`, `diamond_ore`, `obsidian`, `sand`, and `dirt`.

### Stock-client menu click & doorway-toggle bug fixes (2026-12-05)

- **Menu shift-click, drag, and furnace prediction (`crates/sessions/src/{inventory,crafting,storage,furnace,gameplay,replication/combat}.rs`, `crates/protocol-777/src/recipes.rs`)**:
  - Added shared `QUICK_CRAFT` (`kind = 5`, left/right drag + 1-slot fallback), `SWAP` (`kind = 2`, hotbar/offhand swap), and `PICKUP_ALL` (`kind = 6`, skipping crafting output and furnace output) across personal inventory, crafting table, chest, and furnace menus, with a dedicated `admit_menu_action` burst bucket (`48` capacity, `64/s` refill).
  - Executed pipelined/stale non-negative `stateId` clicks in Chest, Furnace, and Crafting Table input/player slots (matching vanilla 26.3 `ServerGamePacketListenerImpl.handleContainerClick`, while still requiring current `player.revision` for crafting output slot `0` and rejecting negative `stateId`).
  - Routed Crafting Table `QUICK_MOVE` (`kind = 1`) from player slots into the 3×3 crafting grid (`0..9`) before main↔hotbar fallback and fixed `Grid::Table` `PICKUP_ALL` bounds to exclude offhand `slots[45]`.
  - Added dual-role `oak_log` shift-click fallback (`INPUT` → `FUEL` → main↔hotbar) in `furnace.rs` and sent `ClientboundUpdateRecipesPacket` (`0x88`, `minecraft:furnace_input`) at Play entry so stock 26.3 predicts smeltable shift-clicks accurately.
- **Door toggle while standing inside doorway (`crates/sessions/src/{gameplay,worlds/lighting,replication/combat}.rs`)**:
  - Replaced full-cube `occupies(pos)` with exact block-box intersection `occupies_boxes(pos, boxes)`, skipped the `occupied` check on in-place `oak_door` toggles, and matched vanilla 26.3 `MultiPlayerGameMode.performUseItemOn` crouch bypass (`crouching && (main != Empty || off != Empty)`).
- **Post-edit verification gate (macOS arm64)**:
  - `scripts/cargo-local.sh fmt --all -- --check`: PASS.
  - `scripts/cargo-local.sh clippy --workspace --all-targets --locked -- -D warnings`: PASS (0 warnings); `git diff -- Cargo.lock` empty.
  - `scripts/cargo-local.sh test --workspace --locked -- --test-threads=4`: **179 passed, 0 failed, 9 ignored** (`smolmc-auth` 5, `smolmc-bridge` 7, `smolmc-chunks` 4, `smolmc-network` 13 + 11, `smolmc-protocol-777` 21, `smolmc-sessions` 91 including `quick_craft_drag_splits_evenly_places_single_and_clears_on_other_click`, `stale_revision_shift_clicks_drag_and_hotbar_swap_work`, `stale_revision_shift_clicks_log_fuel_fallback_and_drag_work`, `table_shift_clicks_enter_grid_with_stale_revision_and_pickup_all_skips_offhand`, `door_toggles_while_player_inside_block_and_menu_shift_and_drag_clicks_succeed`, and updated `storage_chest_and_live_inventories_restart_together`, `smolmc-world` 27).
  - `scripts/cargo-local.sh build --release --locked`, `scripts/java-check.sh`, all **5 ignored encrypted-Play Java tests**, `scripts/check_reference_packets.py` (**48/48 checks** including `ClientboundUpdateRecipesPacket` `0x88`), and `scripts/check_world_save.py` (V1–V5) all PASS.

## Expanded survival, physics entities, shields/bows, and 20-recipe building batch (2026-12-06)

- **Workspace & protocol verification (macOS arm64, after final Rust edit)**:
  - `scripts/cargo-local.sh fmt --all -- --check`: PASS.
  - `scripts/cargo-local.sh clippy --workspace --all-targets --locked -- -D warnings`: PASS (0 warnings); `git diff -- Cargo.lock` empty.
  - `scripts/cargo-local.sh test --workspace --locked -- --test-threads=4`: **183 passed, 0 failed, 9 ignored** (`smolmc-auth` 5, `smolmc-bridge` 7, `smolmc-chunks` 4, `smolmc-network` 13 + 11, `smolmc-protocol-777` 21, `smolmc-sessions` 95 including `building_blocks_interactive_fences_ladders_lanterns_and_bed_night_skip`, `survival_fall_damage_hunger_eating_and_natural_regen`, `shield_blocking_axe_cooldown_and_bow_arrow_combat`, and `gravity_sand_gravel_flint_and_tnt_chain_explosion`, `smolmc-world` 27).
  - `scripts/cargo-local.sh build --release --locked`: PASS.
  - `scripts/java-check.sh` and all **5 ignored Java integration tests** (`--test-threads=1`): **5 passed, 0 failed**.
- **Official 26.3 codec & mechanics cross-checks**:
  - `scripts/check_reference_packets.py`: PASS (**59 checks** byte-for-byte decode/re-encode and semantics against `26.3.jar`, covering `ClientboundSetHealthPacket` `0x6a`, `living_flags`/`tnt_fuse` `0x65`, `ClientboundAddEntityPacket` `0x01` arrow/falling_block/tnt, `ClientboundCooldownPacket` `0x16`, `ClientboundExplodePacket` `0x24`, `ClientboundEntityEventPacket` `0x22` status `9`, and `lantern`/`oak_trapdoor`/`white_bed` block updates).
  - `scripts/check_items777_reference.py`: PASS (**11 checks** covering armor, knockback resistance, and item wire codecs).
  - `TerrainMechanicsReferenceCheck`: PASS (**680** tool/hardness/airborne mining vectors and **72** full-block collision vectors).
  - `scripts/check_world_save.py`: PASS (V1–V5 checkpoint validation & roundtrips).
- **Pending stock 26.3 check**: Detached release playtest server staged on `127.0.0.1:25580` (`.tools/mega-survival/stock/`).

## Stock 26.3 playtest 7-bug fix pass (2026-12-06)

- **Fixes verified against `26.3.jar` (`crates/{world/src/block.rs,sessions/data/mining_tags.json,sessions/src/replication/{combat,entities,items}.rs}`, `scripts/generate_terrain_catalog.py`)**:
  - **Climbable & block-prediction tags (`mining_tags.json`)**: Expanded from 9 mining tags to 23 vanilla `26.3` block tags including `minecraft:climbable` (`[266]` ladder), `fences`, `wooden_fences`, `fence_gates`, `doors`, `wooden_doors`, `trapdoors`, `wooden_trapdoors`, `beds`, `leaves`, `slabs`, `wooden_slabs`, `stairs`, and `wooden_stairs`.
  - **Fence connections & ladder wall placement (`block.rs`, `combat.rs`)**: Fixed `fence_connects` to use perpendicular `oak_fence_gate_connects` and exclude `*_leaves`; fixed wall-placed ladder `face 2..=5` mapping to `Material::ladder_facing`.
  - **Bed interaction hand swing (`combat.rs`)**: Broadcast `ClientboundSwingAnimationPacket` (`pvp::swing`) on accepted `white_bed` interaction.
  - **Falling Sand/Gravel & surrounding updates (`entities.rs`, `combat.rs`)**: Ordered `sim_tick_falling` before `sim_process_gravity`, added `detaching` + `origin` self-collision guard so 2-high Sand/Gravel stacks settle without self-colliding, triggered `[x, y+1, z]` gravity above mined/air edits, and added `append_surrounding_updates` to pop attached blocks (`Torch`, `WallTorch*`, `Ladder`, `Lantern`, `HangingLantern`, `OakDoor`), recompute adjacent `oak_fence` neighbors, and wake unsupported blocks above on both gravity detach/land and explosions.
  - **Oak leaves apple drop & TNT crater drops (`items.rs`, `entities.rs`)**: Added `items::explosion_loot` bypassing tool gating for blast drops and stacking crater drops up to 64/entity, and changed `"minecraft:oak_leaves"` apple drop rate to ~5% (`openssl::rand::rand_bytes`, `roll[0] < 13`).
- **Post-edit verification gate (macOS arm64, after final Rust edit)**:
  - `scripts/cargo-local.sh fmt --all -- --check`: PASS.
  - `scripts/cargo-local.sh clippy --workspace --all-targets --locked -- -D warnings`: PASS (0 warnings); `git diff -- Cargo.lock` empty.
  - `scripts/cargo-local.sh test --workspace --locked -- --test-threads=4`: **183 passed, 0 failed, 9 ignored** (`smolmc-auth` 5, `smolmc-bridge` 7, `smolmc-chunks` 4, `smolmc-network` 13 + 11, `smolmc-protocol-777` 21, `smolmc-sessions` 95, `smolmc-world` 27).
  - `scripts/cargo-local.sh build --release --locked`: PASS.
  - `scripts/java-check.sh` and all **5 ignored encrypted-Play Java tests** (`--test-threads=1`): **5 passed, 0 failed**.
  - `scripts/check_reference_packets.py`: PASS (**59 checks**); `scripts/check_items777_reference.py`: PASS (**11 checks**); `TerrainMechanicsReferenceCheck`: PASS (**680** mining + **72** collision vectors); `scripts/check_world_save.py`: PASS.
