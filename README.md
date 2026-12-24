# SmolMC

[![CI](https://github.com/BZ110/SmolMC/actions/workflows/ci.yml/badge.svg)](https://github.com/BZ110/SmolMC/actions/workflows/ci.yml)
[![Blocks pass rate](docs/vanilla-likeness/test-status/badges/blocks.svg)](docs/vanilla-likeness/test-status/README.md#latest-results-by-category)
[![Combat pass rate](docs/vanilla-likeness/test-status/badges/combat.svg)](docs/vanilla-likeness/test-status/README.md#latest-results-by-category)
[![Crafting pass rate](docs/vanilla-likeness/test-status/badges/crafting.svg)](docs/vanilla-likeness/test-status/README.md#latest-results-by-category)
[![Entities pass rate](docs/vanilla-likeness/test-status/badges/entities.svg)](docs/vanilla-likeness/test-status/README.md#latest-results-by-category)
[![Items pass rate](docs/vanilla-likeness/test-status/badges/items.svg)](docs/vanilla-likeness/test-status/README.md#latest-results-by-category)
[![Protocol pass rate](docs/vanilla-likeness/test-status/badges/protocol.svg)](docs/vanilla-likeness/test-status/README.md#latest-results-by-category)
[![Survival pass rate](docs/vanilla-likeness/test-status/badges/survival.svg)](docs/vanilla-likeness/test-status/README.md#latest-results-by-category)
[![World pass rate](docs/vanilla-likeness/test-status/badges/world.svg)](docs/vanilla-likeness/test-status/README.md#latest-results-by-category)
[![Harness and core pass rate](docs/vanilla-likeness/test-status/badges/other.svg)](docs/vanilla-likeness/test-status/README.md#latest-results-by-category)

## Vanilla test status

[![Latest vanilla parity run as a mosaic of categories, with one square per executed test ordered green, red, then gray within each tile](docs/vanilla-likeness/test-status/grid.svg)](docs/vanilla-likeness/test-status/README.md)

**Green** Passed · **Red** Re-implementation required · **Gray** Failed, possible missing functionality

The `s126-map-closeout` snapshot passed **7,521 of 13,627** executed
tests (**55.2%**), up from **7,171 of 13,419 (53.4%)** at
`ci-restoration-2026-12-22`. The run accounted for **16,311 of 16,312**
binary registrations (**2,684 ignored**); the 16,313th registration
(`packet_map_itemframe::fixed_frame_rejects_map_insertion`) landed after
the suite run and is verified by the family shard (9/9 smolmc; the
itemframe stock witnesses went 3/3 ×3 after the bounded former-holder
window fix — `f689f29` + `e8f7fca`). Among the vanilla-likeness
tests in both ledgers, **27** previously failing tests now pass — the
s123–s126 defect-ID closures (saved live position, written-book open/
sign, bundle delimiter framing + select/throw, and the map subsystem).
Three flipped the other way and were each triaged as a flake or
pre-existing condition (concurrent-lighting timing re-ran green;
statistical loot; knockback-vs-reach combat RNG 4/8 vs 6/6 at
`d58556c`) — zero deterministic regressions.
`tests::declining_core_pack_is_explicitly_unsupported` stalls
pre-existing at `d58556c` (config-phase unit test; excluded from both
snapshots' verdicts; fix = separate authorization).

Combat holds at **99.8%**, World at **66.9%**, and Survival rose to
**98.7%**. The entity suite holds at **1,143** executed cases (**20.5%**
passing); its **909** re-implementation reds, most added by the entity
unmask campaign, record known vanilla-parity gaps. The Protocol defect
ledger stands at **402** registered cases — **257** executed, whose
**53** defect-reds each carry a source-traced vanilla contract
([DEFECTS.md](docs/vanilla-likeness/DEFECTS.md)), plus **145** ignored
stock witnesses verified in the differential runs. The 44-ID protocol
defect campaign is closed: 37 IDs fixed in s107–s122 and the final seven
(SP-01, BOK-01..03, BUN-01..02, MAP-01) in s123–s126.

[Open run history and individual test results](docs/vanilla-likeness/test-status/README.md)

## Release performance

### World microbenchmarks

**December 8, 2026 · macOS arm64.** Medians from five alternating
before-and-after trials on the chunk and lighting code.

| Operation | Before | After |
| --- | ---: | ---: |
| Recompute skylight after a two-block edit | 18.41 ms | **3.03 ms** |
| Shift and reconcile a chunk view | 426.66 ns | **53.29 ns** |
| Fill a fresh 25-chunk view | 1,378.90 ns | **83.66 ns** |
| Check a settled chunk view | 27.09 ns | **1.33 ns** |
| Memory per chunk view | 308 B | **220 B** |

Skylight output matched byte for byte across **24** terrain fixtures.
[Benchmark scope and reproduction](docs/vanilla-likeness/HANDOFF.md#world-production-implementation-2026-12-08)

### Release workloads

[![Release benchmark highlights, including 65,536 peak connections, 40,960 clients sending every action with teardown timeouts, and a clean 24,576-client gameplay run](docs/performance/overview.svg)](docs/PERFORMANCE.md)

**December 7, 2026 · Apple M5 Pro · macOS arm64.** Medians from three release
trials per workload. Synthetic Play clients used encrypted local TCP with
20 Hz movement.

| Play workload | Position packets/s | Server RSS | CPU, one core |
| --- | ---: | ---: | ---: |
| 128 clients in one world | 304,526 | 27.9 MiB | 29.75% |
| 256 clients in one world | **1,033,468** | 55.6 MiB | 87.89% |
| 256 clients across 16 worlds | 75,077 | **32.1 MiB** | **21.09%** |

All **nine** Play trials completed with zero early disconnects, protocol
errors, or slow-viewer events. Parking **4,096 empty worlds** added a median
**1.92 MiB** to the lifecycle probe, with zero world-owned tasks or timers.

### Scale stress tests

**65,536 concurrent encrypted Play connections** reached one server process
across 4,096 worlds. The run hit acknowledgement timeouts after the full
gameplay phase started. The completed all-client workload is below.

**40,960 clients all sent gameplay actions** across 4,096 worlds at 1 Hz
movement. Every client sent movement, swings, jump and crouch inputs, and
mining starts and finishes. **132 clients** saw their block break. All
connections were live at the 55-second end sample, then **5,554**
acknowledgement timeouts were recorded during teardown.

**24,576 clients completed the clean 2 Hz run.** The server processed
**49,082 movement packets/s**, **3,885 clients** saw their block break,
and the run recorded zero disconnects or timeouts before normal shutdown.

**20,000 concurrent encrypted Play clients across 4,096 worlds** on one
server process. The isolated release probe held all 20,000 for **15 seconds**,
with **1,260 clients sending movement**, **zero early disconnects**, and
**1.32 GiB** of sampled server RSS.

| Scenario | Concurrent clients | Worlds | Server RSS | Position packets/s |
| --- | ---: | ---: | ---: | ---: |
| Shipped player caps, all clients sending movement | 512 | 2 | 97.4 MiB | **1,316,841** |
| Isolated raised-cap probe, stationary clients | **2,048** | **2** | 694.5 MiB | 0 |
| Isolated raised-cap probe, 1,260 clients sending movement | **20,000** | **4,096** | 1.32 GiB | 93,520 |
| Isolated raised-cap probe, 5,004 clients sending movement | **20,000** | **4,096** | 1.33 GiB | 17,884 |
| Isolated raised-cap probe, all clients sending gameplay | **24,576** | **4,096** | 699.9 MiB | 16,497 |
| Isolated raised-cap probe, all clients sending gameplay, teardown timeouts | **40,960** | **4,096** | 1.09 GiB | 4,446 |
| Isolated raised-cap probe, gameplay window incomplete | **65,536** | **4,096** | 1.81 GiB at join | — |

The shipped server caps Play at 512 players per process. The larger runs
use benchmark-only builds with raised caps and synthetic
post-authentication clients on loopback. With 5,004 clients moving, the
server processed **99,689 movement packets/s**, while outgoing position
updates dropped under load.

A separate lifecycle build parked **20,000 empty worlds** in **17.8 MiB**
median RSS, with zero world-owned tasks or timers. [Stress-test results and reproduction](docs/PERFORMANCE.md#scale-stress-tests)

In a separate **8-hour Alpine arm64 Linux soak**, the fixed M4B baseline
completed **832 clean rounds** with zero protocol errors or slow viewers.
The report includes trial ranges, latency percentiles, and commands to
reproduce the measurements. [Performance report and evidence](docs/PERFORMANCE.md)

## About SmolMC

SmolMC is an experimental Rust server for **Minecraft Java Edition 26.3
(protocol 777)**. It is designed for minigames and small arenas on modest
hardware. Many isolated worlds can run in one process, share immutable
terrain and keep their own edits. Parked instances have no world-owned
simulation loop.

[Roadmap](ROADMAP.md) · [What has been tested](docs/TESTED.md) ·
[Run the server](docs/RUNNING.md) · [Contribute](CONTRIBUTING.md)

## Current state

**M4B is implemented and user-accepted.** The milestone checkpoint is
`m4b-validated`.

- Online-mode login, creative flight over a stone world, multiplayer
  presence, and world-scoped system chat.
- Isolated arenas with shared templates, bounded edits, clone and reset.
  Imported Anvil terrain supports collision, placement, and held mining
  within bounded maps. The original save is read-only.
- The 26.3 catalogs represent **1,658 items** and **35,723 states across
  1,286 blocks**, with constant-time numeric ID lookups. The parity grid
  tracks gameplay behavior separately.
- Vanilla command trees are filtered by operator level. Start with
  `--console` for server commands and `--ops-file ops.json` to persist
  operator grants. Operators can configure a world's rules, difficulty,
  and default game mode with `/gamerule`, `/difficulty`, and
  `/defaultgamemode`. [Command core](docs/COMMAND_CORE.md)
- Opt-in arena PvP with server-authoritative combat, death and respawn.
  Imported maps can opt into counted inventories, dropped items, supported
  loot, durability and armor.
- An optional Java SDK for managing arenas through local IPC. The Rust
  server runs on its own. [Java example](java/examples/TinyArena.java)
- An imported arena can opt into operator-triggered checkpoints for block
  edits, containers, player inventories, game rules, and the difficulty lock.
  [Running guide](docs/RUNNING.md#save-an-imported-arenas-block-edits)
- Imported build worlds can opt into 2×2 inventory crafting, 3×3 tables,
  and a stock-client recipe book. Item checkpoints can restore unfinished
  crafting inputs.
  [Crafting setup](docs/RUNNING.md#craft-in-your-inventory-or-at-a-table)
- Imported build worlds support independently craftable chests and
  furnaces. Furnace checkpoints include slots and cooking progress.
  [Furnace setup](docs/RUNNING.md#smelt-in-independent-or-shared-furnaces)

The supported gameplay subset is aimed at arenas. The test history tracks
the remaining parity gaps.
[M4B engineering report](docs/M4B_ENGINEERING_REPORT.md)

## Quick start

Install [rustup](https://rustup.rs/) and your platform's OpenSSL development
libraries. On Debian or Ubuntu, install `build-essential pkg-config libssl-dev`.
On macOS, install `pkgconf openssl@3` with Homebrew. The repository pins
Rust 1.99.1.

```sh
cargo build --release --locked
target/release/smolmc
```

Add **127.0.0.1:25565** in a signed-in Minecraft Java Edition 26.3 client's
Multiplayer menu. See the [running guide](docs/RUNNING.md) for imported
terrain, PvP, inventory modes, Java and resource defaults.

SmolMC reads and writes a vanilla-format `server.properties` in its working
directory (or `--properties PATH`), with `max-players` defaulting to 20.
Command-line options override it. The
[server properties reference](docs/SERVER_PROPERTIES.md) lists every key,
its default, and whether SmolMC honours it.

## Testing, methodology, and contributions

User testing covered stock-client login, flight, instance isolation, PvP,
imported terrain and the M4B interaction fixes. The M4B record also includes
Rust checks on macOS and Alpine Linux, Java integrations and independent
reference checks. [Testing record and measurement scope](docs/TESTED.md)

SmolMC is developed with an evidence-driven, AI-assisted engineering workflow:
parity expectations are derived from local 26.3 reference inputs rather than
SmolMC's own behavior, new test slices undergo **automated non-author review**
(fresh non-author AI sessions, distinct from independent human review),
nontrivial contracts are cross-checked differentially against an unmodified
stock 26.3 server, and passing assertions are audited with isolated mutation
tests. Rejected validations and corrections remain recorded in the public
[validation ledger](docs/vanilla-likeness/VALIDATION.md). See the
[data provenance guide](docs/DATA_PROVENANCE.md) for how derived protocol and
game tables are generated and classified.

Send reproducible bugs and scoped proposals through
[GitHub Issues](https://github.com/BZ110/SmolMC/issues/new/choose). Report
security issues [privately](SECURITY.md). The project license is pending.
