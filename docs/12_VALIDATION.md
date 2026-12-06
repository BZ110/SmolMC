# 12 — Verification, conformance, adversarial and fault-injection plan

**M4B implementation update (2026-10-30):** explicitly configured native item
gameplay now adds counted/component inventory, bounded world-local drops,
durability and armor. The existing directory owns item/interaction ordering;
one shared deadline mechanism handles actual active work, with no inactive-world
scan. Predictive clicks reconcile against Rust state; commit receipts preserve
inventory effects across disconnect. See [M4B report](M4B_ENGINEERING_REPORT.md),
[ADR-011](../decisions/ADR-011-m4b-authoritative-items.md) and
[security/budgets](M4B_SECURITY_REVIEW.md). User-accepted and validated at `m4b-validated`; see the report for evidence and limits.


**M4A implementation update (2026-10-30):** bounded imported templates, sparse
block/light COW, local collision and held mining now extend the historical scope
below. See [M4A contract](M4A_TERRAIN_CONTRACT.md), [M4A report](M4A_ENGINEERING_REPORT.md)
and [ADR-010](../decisions/ADR-010-m4a-imported-arena-terrain.md). One lazy shared
lighting worker; no world/player ticking task and no required Java hot path.
Root AGENTS.md and the roadmap govern current authorization.

## Five independent verification gates
1. **Wire correctness:** stable 26.3 client status/login/config/play and protocol 777 packet fixture checks.
2. **World correctness:** isolation, template immutability, spawn, view subscriptions, reset and destroy.
3. **Security:** online identity, bounded inputs, no unauthorized operations, IPC authentication.
4. **Resource correctness:** no leaks, bounded queues, cold/idle work, cleanup under failures.
5. **Compatibility/API:** Java SDK semantics, event deadlines, version error behavior, feature profile checks.

## High-priority test cases
| ID | Case | Assertion |
|---|---|---|
| P-001 | 26.3 status ping | valid response and ping return |
| P-002 | legitimate online login | reaches config without identity spoof |
| P-003 | registry negotiation | client joins play, no missing/invalid registry |
| P-004 | flat stone 3x3+ chunks | valid terrain/light/heightmaps visible |
| P-005 | fly beyond current view | new chunks load, old ones unload |
| P-006 | two players | mutual movement and orientation visibility |
| P-007 | simple message | both see correct system-label relay |
| P-008 | offline/unsupported client | explicit safe failure, no panic |
| W-001 | cloned template A/B | mutable overlay does not cross to sibling |
| W-002 | destroy occupied world | defined relocate/disconnect policy |
| W-003 | clone/reset 100 times | returned to base state and allocations reclaimed |
| W-004 | concurrent edits/destroy | no stale/mismatched handles or corruption |
| F-001 | ultra-pvp disabled mob AI | zero mob AI tasks/subscriptions/allocations |
| F-002 | invalid feature dependency | rejected before partial activation |
| F-003 | disable active feature | drains tasks and closes resources |
| J-001 | Java feature OFF | JVM and sidecar not started |
| J-002 | Java bridge kill | Rust server remains healthy |
| S-001 | malformed VarInt/length | bounded rejection |
| S-002 | compression bomb | bounded rejection, no OOM |
| S-003 | flood chunk/teleport requests | rate-limited and no starvation |

## Tools/procedures to design later
- Golden packet fixtures from a client running **the exact supported version** (sanitized).
- Property-based testing and fuzz targets: VarInt framing, NBT, packets, compressed frame lengths, palette bit packing, async lifecycle transitions.
- Model/property tests for COW overlay: `read(A,x)=base[x]` until local write; no visible sibling change.
- Long soak (8–24 hours) with world churn and reconnects; inspect memory growth.
- Race tests under constrained thread schedules and randomized task delays.
- Crash injection: disk full, server restart during save, Java bridge restart, malformed client disconnect.
- Negative permissions tests: Java plugin cannot access other tenant's world without declared capability.

## CI and further verification

GitHub CI runs formatting, strict Clippy and the locked Rust workspace tests.
The on-demand extended workflow runs the release build, Java SDK, encrypted
Play fixtures and Unix recovery checks. Real stock-client testing and workload
measurements remain separate verification steps. See the [testing record](TESTED.md)
for completed checks and the limits of the measurements.

### Linux M4B soak

Use a fixed M4B source snapshot and build its sessions test binary with
`cargo test -p smolmc-sessions --lib --release --locked --no-run`. Supply the
printed executable, the source revision and a new output directory to
`python3 scripts/measure_m4b_soak.py --executable PATH --revision REV --output DIR`.
When reproducing the `m4b-validated` baseline, copy this script and the updated
test-only `crates/sessions/src/m1d_probe.rs` into the isolated checkpoint tree.
The script defaults to eight hours, 16 active clients, two worlds and a pool of
800 reconnecting account identities. Each reconnect gets a fresh entity ID. Use
`--duration 10 --round-seconds 4 --players 8 --accounts 12` for a smoke run that
reuses the same accounts in the next batch. The initial run completed 51 clean
rounds before synthetic accounts consumed all 1,024 entries in the M4B item
identity cache. The reconnect workload keeps that production budget intact.

On 2026-12-05, the reconnect run stopped at the cleanup gate after 63 clean
rounds in about 37 minutes. It recorded three `slow_viewers` events while
`server.log` had zero `WouldBlock` slow-reader disconnects and `closed_clients`
remained zero across all 64 rounds. Investigation traced the cause to
`InstanceDir::deliver` (`crates/sessions/src/replication.rs`) and
`InstanceDir::critical` (`crates/sessions/src/replication/combat.rs`) treating
`TrySendError::Closed` identically to `TrySendError::Full` during concurrent
disconnect bursts before `Command::Leave` ran, compounded by joining sessions
dropping their `mpsc::Receiver`s before `replica_lease`. A focused repro on
unmodified `m4b-validated` (`c17f822`) recorded `unit_repro_slow_viewers=1` and
`64` `slow_viewers` in 5 encrypted-Play disconnect-burst rounds (first triggered on
round 1), whereas the fixed `c17f822` baseline recorded `0` `slow_viewers` across
unit tests, existing slow-reader tests and 10 encrypted-Play rounds
( `.tools/slow-viewers-repro/report.json`). The detached 8-hour Alpine arm64 QEMU
soak on the fixed baseline (`.tools/m4b-soak-fixed-baseline/progress.json`)
completed with **`status = "PASS"`** across **832 rounds** (`28,830.87 s`),
recording **`0` nonzero cleanup/error rounds**, `slow_viewers = 0`,
`protocol_errors = 0`, `initial_rss_kib = 14,200`, `first_post_reset_rss_kib = 14,460`,
`last_post_reset_rss_kib = 14,928` (`min = 14,460`, `max = 16,788`),
`max_active_rss_peak_kib = 17,280`, and `2.94%` mean / `5.59%` max single-core CPU.

For the craftable chests, torches, and tools batch (2026-12-05), acceptance
gated on `craftable_chests_torches_and_tools_survive_v6_checkpoint`, plus
official 26.3 cross-checks covering the 18-recipe book (8 reference packet
entries), torch block states, and 442 `TerrainMechanicsReferenceCheck` mining
vectors across axe, shovel, sword, pickaxe, and bare-hand tiers (accepted by user
after stock-client test on `127.0.0.1:25578`).

For the directional containers, interactive oak doors, diamond gear/armor, and
extended smelting batch (2026-12-05), acceptance also gates on
`directional_containers_oak_doors_diamond_armor_and_smelting` (yaw-based chest/furnace
facings preserved across lit state and `SMOLWS06` restart, 2-block `oak_door`
placement, closed-door AABB blocking vs open passage with `wooden_door` sounds,
upper-half and floor support-pop removal, armor equipping, storage-block
compact/unpack, `cobblestone/raw_gold/raw_copper` smelting with `coal_block`
fuel, and `IronPickaxe` vs `DiamondPickaxe` `obsidian` tier gating), plus 47
`check_reference_packets.py` packet checks (including 11 recipe-book sample
entries, lit directional furnace, `oak_door` block update, and `1.0f` door sound)
and **680 mining + 72 collision** `TerrainMechanicsReferenceCheck` vectors.

The synthetic terrain exercises mining, world-local drops, pickup, movement
and combat. Clients disconnect between batches. The server checks parked world
ownership, resets both arenas and clones/destroys an instance every round.
`progress.json` is updated per round with server PID CPU and RSS, cleanup
counters and server-side p99 timing buckets. Offline synthetic Play covers the
encrypted packet path after login. Two stock 26.3 clients cover online login
and UI behavior separately. Resource trends describe the recorded Linux host
and settings.

## Evidence requirements
Every test result includes version, host, exact command/config, output log, timestamps, failure reproduction or pass signal. A task is NOT complete merely because compiled code exists.
