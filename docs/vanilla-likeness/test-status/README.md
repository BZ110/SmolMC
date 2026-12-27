# Vanilla test history

Each square in the [README grid](../../../README.md#vanilla-test-status) is one test from the latest complete default parity run on protocol 777. The mosaic groups category tiles by whether they have at least 1,000 executed tests. Within each tile, green squares come first, then red, then gray.

- **Green.** SmolMC matched the test’s assertion.
- **Red (Re-implementation required).** A failed test flagged for review of SmolMC’s behavior.
- **Gray.** The failure diagnostic points to missing functionality. A missing prerequisite can hide the behavior the test was written to check.

Percentages use the number of executed tests in the row. Ignored cases, including opt-in stock reference checks, count toward registrations. Red and gray are triage signals based on the first failure diagnostic. The number of registered tests changes as the suite grows.

## Latest results by category

| Category | Executed | Passed | Re-implementation required (red) | Possibly missing (gray) | Ignored |
| --- | ---: | ---: | ---: | ---: | ---: |
| Blocks | 3,844 | 1,925 (50.1%) | 1,857 (48.3%) | 62 (1.6%) | 45 |
| Combat | 2,670 | 2,670 (100.0%) | 0 (0.0%) | 0 (0.0%) | 960 |
| Crafting | 2,620 | 2,620 (100.0%) | 0 (0.0%) | 0 (0.0%) | 0 |
| Entities | 1,143 | 526 (46.0%) | 617 (54.0%) | 0 (0.0%) | 870 |
| Items | 1,387 | 1,122 (80.9%) | 265 (19.1%) | 0 (0.0%) | 49 |
| Protocol | 258 | 207 (80.2%) | 51 (19.8%) | 0 (0.0%) | 145 |
| Survival | 399 | 397 (99.5%) | 2 (0.5%) | 0 (0.0%) | 0 |
| World | 1,056 | 728 (68.9%) | 310 (29.4%) | 18 (1.7%) | 594 |
| Harness & core | 46 | 46 (100.0%) | 0 (0.0%) | 0 (0.0%) | 6 |
| **Total** | **13,423** | **10,241 (76.3%)** | **3,102 (23.1%)** | **80 (0.6%)** | **2,669** |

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
| 10 | 2026-12-08 | Command core and full registries (a3f6b09) | 12,328 | 4,325 (35.1%) | 7,703 (62.5%) | 300 (2.4%) | 1,691 | [TSV](runs/command-core-registries.tsv) |
| 11 | 2026-12-08 | Game rules and mining timing (fbb5158) | 12,328 | 4,518 (36.6%) | 7,476 (60.6%) | 334 (2.7%) | 1,691 | [TSV](runs/game-rules-mining.tsv) |
| 12 | 2026-12-08 | Production command families and server.properties (4439b60) | 12,325 | 4,786 (38.8%) | 7,229 (58.7%) | 310 (2.5%) | 1,688 | [TSV](runs/production-families.tsv) |
| 13 | 2026-12-10 | Main movement, combat and entity coverage (83576f5) | 12,680 | 5,939 (46.8%) | 6,477 (51.1%) | 264 (2.1%) | 1,969 | [TSV](runs/main-83576f5.tsv) |
| 14 | 2026-12-20 | Entity campaign + progress-aware watchdog fix | 13,230 | 6,745 (51.0%) | 6,354 (48.0%) | 131 (1.0%) | 2,551 | [TSV](runs/main-watchdog-fix.tsv) |
| 15 | 2026-12-21 | Protocol campaign close: 24 slices through PAF-01 (D6 non-arena harness path; DIR/PAF fault classes) | 13,389 | 6,950 (51.9%) | 6,321 (47.2%) | 118 (0.9%) | 2,666 | [TSV](runs/protocol-campaign-close.tsv) |
| 16 | 2026-12-22 | CI restoration s103-s105 (fmt/clippy/test gates green); pre-protocol-campaign stats | 13,419 | 7,171 (53.4%) | 6,131 (45.7%) | 117 (0.9%) | 2,669 | [TSV](runs/ci-restoration-2026-12-22.tsv) |
| 17 | 2026-12-24 | survival-campaign-close | 13,423 | 7,358 (54.8%) | 5,952 (44.3%) | 113 (0.8%) | 2,669 | [TSV](runs/survival-campaign-close-2026-12-24.tsv) |
| 18 | 2026-12-24 | survival-fixes | 13,423 | 7,372 (54.9%) | 5,938 (44.2%) | 113 (0.8%) | 2,669 | [TSV](runs/survival-fixes-2026-12-24.tsv) |
| 19 | 2026-12-26 | Crafting W1-W4 + special/furnace/menus/book-wire (0d3711c) | 13,423 | 9,897 (73.7%) | 3,414 (25.4%) | 112 (0.8%) | 2,669 | [TSV](runs/crafting-close-2026-12-26.tsv) |
| 20 | 2026-12-26 | Entities campaign consolidation (faff291) | 13,423 | 10,226 (76.2%) | 3,117 (23.2%) | 80 (0.6%) | 2,669 | [TSV](runs/entities-consolidate-2026-12-26.tsv) |
| 21 | 2026-12-27 | Entities campaign close (63e3f30): TNT boundary + same-pass drops, drop pre-pass, vindicator health, harness vd advertisement, source-faithful PrimedTnt centre | 13,423 | 10,241 (76.3%) | 3,102 (23.1%) | 80 (0.6%) | 2,669 | [TSV](runs/entities-campaign-close-2026-12-27.tsv) |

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
