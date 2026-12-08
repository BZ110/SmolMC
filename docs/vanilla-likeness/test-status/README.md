# Vanilla test history

Each square in the [README grid](../../../README.md#vanilla-test-status) is one test from the latest complete default parity run on protocol 777. The mosaic groups category tiles by whether they have at least 1,000 executed tests. Within each tile, green squares come first, then red, then gray.

- **Green.** SmolMC matched the test’s assertion.
- **Red (Re-implementation required).** A failed test flagged for review of SmolMC’s behavior.
- **Gray.** The failure diagnostic points to missing functionality. A missing prerequisite can hide the behavior the test was written to check.

Percentages use the number of executed tests in the row. Ignored cases, including opt-in stock reference checks, count toward registrations. Red and gray are triage signals based on the first failure diagnostic. The number of registered tests changes as the suite grows.

## Latest results by category

| Category | Executed | Passed | Re-implementation required (red) | Possibly missing (gray) | Ignored |
| --- | ---: | ---: | ---: | ---: | ---: |
| Blocks | 3,844 | 1,123 (29.2%) | 271 (7.0%) | 2,450 (63.7%) | 45 |
| Combat | 2,668 | 634 (23.8%) | 646 (24.2%) | 1,388 (52.0%) | 957 |
| Crafting | 2,620 | 117 (4.5%) | 1,218 (46.5%) | 1,285 (49.0%) | 0 |
| Entities | 245 | 59 (24.1%) | 111 (45.3%) | 75 (30.6%) | 10 |
| Items | 1,387 | 596 (43.0%) | 231 (16.7%) | 560 (40.4%) | 49 |
| Protocol | 97 | 19 (19.6%) | 71 (73.2%) | 7 (7.2%) | 30 |
| Survival | 369 | 104 (28.2%) | 154 (41.7%) | 111 (30.1%) | 0 |
| World | 1,056 | 160 (15.2%) | 237 (22.4%) | 659 (62.4%) | 594 |
| Harness & core | 42 | 42 (100.0%) | 0 (0.0%) | 0 (0.0%) | 6 |
| **Total** | **12,328** | **2,854 (23.2%)** | **2,939 (23.8%)** | **6,535 (53.0%)** | **1,691** |

## Run history

![Completed runs with bars for passed, re-implementation required, and possibly missing tests](history.svg)

Bars are numbered in run order. Dates use America/Toronto.

| Run | Date | Snapshot | Executed | Passed | Re-implementation required (red) | Possibly missing (gray) | Ignored | Test results |
| ---: | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| 1 | 2026-12-06 | Kiro baseline | 4,622 | 1,009 (21.8%) | 1,805 (39.1%) | 1,808 (39.1%) | 0 | Totals only |
| 2 | 2026-12-06 | macOS recovery | 5,731 | 1,854 (32.4%) | 1,667 (29.1%) | 2,210 (38.6%) | 6 | Totals only |
| 3 | 2026-12-07 | Offline recovery | 7,084 | 2,092 (29.5%) | 1,801 (25.4%) | 3,191 (45.0%) | 19 | [TSV](runs/offline-recovery.tsv) |
| 4 | 2026-12-07 | Native PvP expansion | 10,315 | 2,613 (25.3%) | 2,438 (23.6%) | 5,264 (51.0%) | 205 | Totals only |
| 5 | 2026-12-07 | README status run | 10,323 | 2,612 (25.3%) | 2,440 (23.6%) | 5,271 (51.1%) | 211 | [TSV](runs/readme-status.tsv) |
| 6 | 2026-12-07 | Combat edge-case wave 1 | 11,202 | 2,735 (24.4%) | 2,749 (24.5%) | 5,718 (51.0%) | 629 | [TSV](runs/combat-edge-wave1.tsv) |
| 7 | 2026-12-08 | Combat edge-case coverage complete | 11,690 | 2,761 (23.6%) | 2,778 (23.8%) | 6,151 (52.6%) | 1,096 | [TSV](runs/combat-edge-complete.tsv) |
| 8 | 2026-12-08 | World edge-case coverage complete | 12,328 | 2,813 (22.8%) | 2,980 (24.2%) | 6,535 (53.0%) | 1,691 | [TSV](runs/world-edge-complete.tsv) |
| 9 | 2026-12-08 | World production optimization | 12,328 | 2,854 (23.2%) | 2,939 (23.8%) | 6,535 (53.0%) | 1,691 | [TSV](runs/world-production-optimization.tsv) |

TSVs use test IDs without the shared `vanilla_likeness::` prefix. Older runs with aggregate evidence have no named results here. Source log names and checksums are in [history.json](history.json). See the [suite handoff](../HANDOFF.md) for the original validation records.

## Record another run

From the repository root, run the suite twice through the same build to list the registrations and capture named outcomes. A completed run can exit with failures.

```sh
mkdir -p target/vl-status
scripts/vanilla_likeness/test.sh vanilla_likeness:: --locked -- --list > target/vl-status/tests.txt
scripts/vanilla_likeness/test.sh vanilla_likeness:: --locked -- --format pretty > target/vl-status/run.log
python3 scripts/vanilla_likeness/index_failures.py target/vl-status/run.log target/vl-status/failures.tsv
python3 scripts/vanilla_likeness/test_status.py --log target/vl-status/run.log \
  --failures target/vl-status/failures.tsv --list-file target/vl-status/tests.txt \
  --id your-run-id --date YYYY-MM-DD --label 'Short snapshot name'
```

Run `python3 scripts/vanilla_likeness/test_status.py` to regenerate the badges, charts, and this page from the recorded data.
