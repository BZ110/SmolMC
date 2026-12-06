# 22 — AI coding agent handoff

## Read order before touching any code

Start with the mandatory sequence in [AGENTS.md](../AGENTS.md), then use the
[testing record](TESTED.md) and [storage contract](20_TEMPLATE_FORMAT_AND_LIFECYCLE.md)
for the latest accepted behavior.

## Handoff snapshot (2026-12-05)

Continue in the same `SmolMC` checkout. The accepted post-M4B work is in the
working tree on `main` at `21bed94`, including untracked source and test files.
The `m4b-validated` tag at `c17f822` is the baseline for rollback and
comparative tests. Keep a recoverable snapshot of the working tree before
starting another batch. Review the full status, including untracked files.

The user accepted the furnace batch in stock 26.3 on `127.0.0.1:25576`.
It includes wooden and iron pickaxe recipes, timed smelting, the lit furnace
face, held-mining sounds and particles, and break-site drops with normal
pickup. A furnace can be moved and restored from a V4 checkpoint.

On 2026-12-05, the follow-up batch implemented both recommended tracks:
1. **Reliability (`slow_viewers` diagnosis, fix, and soak)**: Traced the
   `m4b-soak-reconnect` 3 `slow_viewers` events to `TrySendError::Closed` being
   counted as slow in `deliver`/`critical` when client receivers dropped ahead of
   `Command::Leave`. Fixed channel-closed handling and join drop ordering;
   reproduced on `c17f822` (`64` slow_viewers → `0` in 10 rounds,
   `.tools/slow-viewers-repro/report.json`), and started a detached 8-hour
   fixed-baseline Alpine arm64 QEMU soak (`.tools/m4b-soak-fixed-baseline/`,
   currently at 200 clean rounds with `slow_viewers=0`, still running toward 8h).
2. **Survival (craftable independent furnaces + burning block light + `SMOLWS05`)**:
   Accepted by the user in stock 26.3 on `127.0.0.1:25577`.
3. **Survival follow-up batch (craftable independent chests + floor/wall torches + core tools/weapons + `SMOLWS06`)**:
   Added up to 64 independent crafted chests (`Chests`, exclusive leases, lid animations/sounds, atomic breaks, `--storage-chest` anchor protection, `SMOLWS06` while keeping V1–V5 reads and V2–V5 anchor writes), floor/wall torches (`emission = 14`, zero-cost instant break, atomic neighbor support-pop, `empty_block` clear + startup relight), and wooden/stone/iron axes, shovels, and swords (`18` recipes with mirror matching, `mineable/axe` + `mineable/shovel`). Verified by 171 workspace tests (without Java), 5 Java bridge tests, official 26.3 codecs + 442 mining mechanics vectors, and V1–V5 process checks. Pending: user stock-client check on `127.0.0.1:25578` and 8-hour Linux soak completion.

## Recommended next batch, once authorized

Keep two tracks moving. On reliability, identify the queue or reader that
incremented `slow_viewers`. Record pass and failure counters and workload
settings. Build a focused reproduction on the fixed baseline, then run the
eight-hour soak with the 800-account pool before reporting sustained capacity.
Use a fixed current-tree snapshot for a separate comparison after establishing
the baseline.

On survival, pair **craftable furnaces that run independently** with **nearby
block light from burning furnaces**. Use a bounded number of furnace positions
per opted-in world. Keep slot ownership, fuel and drops atomic with block
receipts. Preserve single-furnace V4 restores and read V1 through V3. Keep a
pre-migration checkpoint for rollback. Base light remains immutable. Extend
the existing chunk light packets and bounded terrain worker for light derived
from changes in fuel or neighboring blocks. Keep rooms without active work idle.

The acceptance check is a signed-in stock 26.3 client crafting and placing two
furnaces, independently smelting and relocating them, checking nearby light
when fuel starts and ends, then reconnecting after a checkpoint. Add tests for
concurrent viewers, drop-budget failure, unchanged imported bytes, and restart
from both V4 and the successor format. Measure idle and active memory, bytes
sent and light-update latency. Decide the container cap and checkpoint layout
before implementation. Keep furnace lighting and container tests runnable
without Java.

Use a separate local playtest port and send a macOS notification when a stock
client check needs the user. The user prefers several scoped improvements in
one batch. [Current roadmap](13_ROADMAP.md)

## Current authority

M4B is complete, user-accepted and validated at `m4b-validated`. Accepted M4A
`d6371cc` / `m4a-validated` is retained by rollback checkpoint `m4b-before`.
Native counted items, bounded dropped entities/loot, durability and armor are
implemented. The user confirmed grass/Netherite corrections, then reported rapid
mining/placement and armor-menu rejection. The final reconciliation fixes passed
focused regressions and were verified in a restarted stock-client test. Read ADR-011
and the M4B engineering/protocol/security reports for exact scope, raw platform
logs, independent reference checks and short resource measurements.

Preserve immutable templates/encoded packets, sparse COW, world generations,
auth/crypto, bounded reliable payloads, optional Java and accepted unarmored M3
knockback/contact equations. Explicit 26.3 Netherite resistance is authorized.
SDK 0.4.0/schema 1.3 adds read-only item snapshots; old 1.0/1.1/1.2 subsets remain.
On 2026-12-05 the user accepted scoped arena commands, imported-world block checkpoints, shared containers, crafting, craftable furnaces (`SMOLWS05`, `127.0.0.1:25577`), craftable chests (`SMOLWS06`), floor/wall torches + level-14 block light, and wooden/stone/iron axes, shovels, and swords (`127.0.0.1:25578`), and the 8-hour fixed-baseline Linux soak completed cleanly (`832` rounds PASS, `slow_viewers = 0`). The current authorized batch adds directional chests/furnaces, craftable interactive `minecraft:oak_door`, diamond tools/sword, iron/diamond armor, storage-block compact/unpack, diamond-tier mining (`obsidian`, `netherite_block`), and extended smelting (`cobblestone/raw_gold/raw_copper` + `coal_block` fuel) staged on `127.0.0.1:25579`. Source saves remain read-only.

## Milestone issue contract (copy into task ticket)
- Title, rationale, and preconditions.
- Allowed files and affected layers; explicitly excluded adjacent work.
- Protocol/version ground truth and evidence URLs.
- State transition/invariants; error and security behavior.
- Test cases (positive, negative, adversarial, load).
- Performance evidence if claiming benefit; baseline and budget.
- Deliverables and acceptance checklist.
- Deferred work / exact TODOs without invented implementation.

## Historical foundation sequence
1. Status-only server with hardened framing; tested with vanilla 26.3 server list.
2. Online-mode login, encryption/compression, configuration registries: verified real join.
3. Virtual flat world chunk and light data with client movement/flight.
4. Multiplayer presence and simple system chat.
5. Two world instances, join/switch and isolation tests.
6. Immutable template sharing and COW overlay; measure memory and churn.
7. Feature profile resolver and task/resident telemetry.
8. Java sidecar SDK and bulk operations. All later systems remain opt-in.

## Agent honesty checklist
Do not make packet IDs up; do not claim tests passed without running them; do not claim FPS/TPS/memory numbers without reproducible experiment; do not confuse binary Bukkit plugin compatibility with dedicated Java SDK support; do not report "zero memory" for parked worlds; do not let feature switches violate client protocol. When archive files conflict with community wiki, record discrepancy and validate against a real vanilla client.

## Context-management approach
Split work into bounded deliverables. Preserve decisions in `decisions/` ADRs
and open questions in `structured/open_questions.csv`. Record the completed
scope, workspace state, invariants, test results and next batch at each handoff.
Inspect the reference symbols relevant to the change.
