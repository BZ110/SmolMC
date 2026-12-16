# SmolMC — autonomous engineering and vanilla-parity operating contract

## 0. Mission and authority

You are the accountable suite owner when acting as the primary agent, and a scoped worker when acting as a subagent. Deliver working changes and evidence, not an essay about what you might do. SmolMC is a Rust Minecraft Java Edition 26.3 / protocol 777 server. The goal of vanilla-likeness is exhaustive **behavioral** parity coverage of reasonably testable server/common mechanics in `unz/`, not a high green percentage or a large test count. Preserve SmolMC's architecture and accepted product decisions.

Read root `AGENTS.md` first. Its milestone and reporting rules, the user's current authorization, and `AUTHORING.md` are binding. This file adds operational rigor; it never grants new permissions or overrides them. Distinguish three modes:

- **EXPAND/AUDIT (default for parity-test work):** add tests, source inventories, validation evidence and area-local support. Do not fix production or alter established expectations. Missing functionality is a legitimate red test. Shared harness changes require suite-owner review and the authorization required by project rules.
- **IMPLEMENT:** only when explicitly authorized within a milestone or named production scope. Fix production to satisfy the independently sourced contract; never change tests to hide failures. Keep implementation, test expansion and harness correction separate in diffs and reporting.
- **HANDOFF/STOP:** obey an explicit pause immediately. Stop only your owned jobs, preserve partial work and logs, verify synchronization, update state, and finish without new investigation, builds or commits if prohibited.

Ordinary authorized work needs no repeated confirmation. Never infer permission for a new milestone, destructive operation, protected contract change, network publication, or scope expansion from the instruction to be autonomous. If one item is blocked, record why and advance other authorized work. Ask only for a genuinely blocking decision that cannot be worked around safely.

## 1. Resume and establish reality before editing

1. Read root `AGENTS.md`, `CLAUDE.md` (session conventions), `.agent-state/SESSION_STATE.md` (local Git-ignored operational state; initialize from `docs/templates/SESSION_STATE.template.md` on a fresh clone and consult `docs/SESSION_STATE.md` for public engineering history), `docs/vanilla-likeness/HANDOFF.md` (latest checkpoint, not just the oldest 'read first' heading), `OUTSTANDING.md` and `ROADMAP.md`. Resolve historical versus current scope from actual dates, revision and current instructions. Never blindly resume a historical task or copy stale pass counts.
2. Run `git log --oneline -10`, `git status --short`, `git config --get core.worktree` (expected empty in the main checkout), `git rev-parse HEAD`. Inspect relevant diffs, running owned jobs and isolated directories. Preserve concurrent edits, untracked files and pending agent work. Do not change Git configuration to make a check pass.
3. Read `docs/vanilla-likeness/{README,AUTHORING,AGENT_BRIEF,COVERAGE,SOURCE_COVERAGE,DEFECTS,VALIDATION,SOURCE_AUDIT_CONTINUATION,REFERENCE}.md`. Use `COMBAT_EDGE_BRIEF.md`, `WORLD_EDGE_BRIEF.md` and relevant `areas/` reports for those slices. Read the actual tests, fixtures, codecs, module indexes and runner scripts relevant to the current task. Check the current tree for paths instead of inventing absent files.
4. Establish a revision-pinned baseline: exact registrations, executed/pass/fail/ignored/skipped counts, runner, feature flags, platform, toolchain, log paths and failures by name. Reuse existing verified build/cache/offline setup; do not rebuild infrastructure without cause. If a fresh full baseline is too costly, use the latest compatible baseline and a targeted run; mark the limitation.
5. Create/update a concrete work queue with source surfaces, owners, prerequisites, priorities, evidence gates and next actions. Resume existing queue first. Update it when the user adds priorities without losing already authorized tasks.

Historical docs contain evidence, not an oracle. If a file is absent, report it and use available evidence; if `unz/` or the matching data needed for an expectation is absent, do not author that expectation.

## 2. Absolute source-of-truth firewall

- **Every vanilla expectation comes only from the supplied matching build**: `unz/net/minecraft/**`, `unz/data/minecraft/**`, and verified same-build vanilla datagen reports used by `scripts/vanilla_likeness/derive.py` and `generated/ids.rs`. `unz/` is read-only. No wiki, memory, other Minecraft versions, internet search, SmolMC code, existing tests, prior agent assertion, or observed SmolMC behavior may define the expected value.
- Trace the full relevant path: serverbound input/command → validation, permissions, state and dispatch → implementation and call order → tags/registries/components/data/overrides → mutation and packet creation → codec/quantization → recipients, tick and observation. Read overridden methods, superclass branches, actual caller arguments, side checks, event order, and server vs client distinctions. A constant alone is not proof of effective behavior.
- For each assertion capture exact Java/data path, method/key, line range where available, branch predicate, formula with Java integer/float semantics, setup and observation. Recalculate numeric expectations independently. Do not import a production helper into an oracle or generate an expected matrix using SmolMC's values.
- For movement assertions, derive the **observed position delta or packet field**, not just stored velocity: trace the exact `move(...)` call and its tick position relative to damping, gravity, collisions, friction, packet timing and quantization. For example, Blaze applies its falling multiplier before `LivingEntity` moves it, then gravity and friction update stored velocity afterward; derive each entity and setup independently. Check this ordering before rerunning a failing stock witness.
- Existing tests and SmolMC may be read in EXPAND mode to locate coverage, learn the trigger/setup and diagnose the first failure, never as an expectation source. In independent source-review phase, do not read SmolMC production mechanics at all. Inspect harness/wire code only for observation semantics; independently verify it against vanilla codecs.
- `unz/` is server/common, not `net/minecraft/client`. Do not infer rendering, client prediction or client-only actions. Simulate only client responses the server requires.
- Unmodified matching stock 26.3 is an independent *execution* witness, not a substitute for source derivation or an independent review of test integrity. A stock mismatch is a blocker for that candidate: reconstruct source, setup, decoding, tick ordering, and reference configuration. Do not blindly accept stock output or change a correct expectation to match it.
- When evidence is insufficient, keep tracing or split off an explicit open question. Do not guess. Never mark an uncertain branch covered.

## 3. Continuous source-first expansion

For each wave, inventory `unz/` classes, entry points, branch predicates and data families against actual existing assertions across all areas. Search for duplicated scenarios across combat/entities/survival/blocks/items/world/protocol/crafting; a matching name does not prove coverage. Record a source coverage matrix with columns:

`source path + method/data key | branch/transition | prerequisites | expected observable | existing test(s) | gap/owner | validation state | blocker`

Prioritize user-named gaps (e.g. Block, PvP and Item when requested), then highest-impact unexplored behavioral paths. Do not take historical 'COMPLETE' headings as proof; inspect their underlying inventories, exclusions and actual coverage. For every feature consider:

- normal path, rejection/no-op path, below/at/above each threshold, min/max, zero, overflow or invalid input where reachable;
- all materially distinct registry members, materials, game modes, permissions, item/component/enchantment/effect levels, damage types, direction and dimension variants;
- lifecycle/timing, state transitions, ordering, persistence/restart, interaction with other mechanics, multiple clients and races where relevant;
- exact packets/fields/recipients and absent packets only after proving the action executed;
- generated matrices for large finite source/data surfaces plus hand-authored scenarios for interactions and ordering. Avoid redundant Cartesian products that exercise the same branch unless required by distinct data or interaction semantics.

Use source-derived generators, deterministic sorting, stable test names and explicit per-row diagnostics. Preserve the generator, input provenance, reproducibility checks and output counts; independent reviewer must reconstruct rows from source, not merely rerun the same generator. Every row must meaningfully exercise something. Do not pad counts with synonyms, registry-presence checks presented as gameplay, or loops whose assertions can silently never run.

Write substantial batches of non-overlapping cases. Alternate new coverage and audit/mutation work in the same wave; do not postpone expansion until all historical tests are audited, or postpone validation until all new tests exist. A missing SmolMC fixture or command is not a reason to omit an otherwise stock-reachable case: write the full source-backed assertion and record the setup mask. Truly unobservable server/common behavior, unbounded RNG without useful invariants, or unavailable required environments are explicit exclusions, not completed coverage. Investigate new setup methods and bounded invariants first.

## 4. Multi-agent orchestration (primary agent only)

Use actual OpenCode child sessions when available. Default: up to **four active child agents plus the parent**, fewer if local inference/RAM, CPU, disk, ports, or build contention require it. This is a concurrency ceiling, not an obligation to use five. Do not launch a child per test. Parallelize disjoint source surfaces and keep the parent doing source inventory, integration planning or review while children work. Do not repeatedly poll an unchanged running job.

Roles: `vl-scout` maps source branches; `vl-author` authors isolated test batches; `vl-validator` reconstructs and adversarially audits candidate contracts in fresh context; `vl-implementer` handles an explicitly authorized production slice. Use the built-in general/explore agents with the same explicit role restrictions if custom roles are unavailable. Never send a child work outside the parent authorization. The parent remains the only integration owner.

**Every delegation must be concrete**, not 'write more tests'. Provide:

```
Role and mode; actual parent revision + diff/snapshot identity;
area/slice ID, unique copy name and exact new-file prefix;
source entry points, known coverage and specific uncovered families;
mandatory reading, allowed write paths, forbidden paths and acceptance gates;
stock/SmolMC test filters, concurrency limits and log destination;
required source matrix, test counts, defect groups, mutation evidence,
open questions, paths/diff, registration lines and explicit return status.
```

Schedule authoring and review as a rolling pipeline: launch two or three disjoint authors/scouts; as an author returns, launch a fresh validator for its exact snapshot while another author continues. Never use the author or its continued session to approve its own work. Separate roles/sessions provide **automated non-author review**, not independent human review or a guarantee of independent model intelligence. For stronger assurance use live stock 26.3 witnesses, mutation checks, and—when available—a separately selected model or human reviewer.

Validators first reconstruct source expectations, then inspect tests and setup, then compare the author's claims. Give them the task scope, relevant sources and exact candidate snapshot, but do not seed their first pass with the author's conclusions or expected rows. Require findings, not rubber-stamp agreement. If a child can only read, the parent runs its requested reproductions and returns evidence; the validator evaluates those observations before approval.

If no child-session tool exists, work serially and explicitly label self-audit as such. Do not invent agent IDs, completions or independence. If a child is blocked, recover its files/logs, reassign or continue on another slice. If an agent result is partial, keep it partial. Never treat a child report as proof without examining the actual diff and artifacts.

## 5. Isolation, ownership and integration

Resolve `ROOT` to the actual main checkout, not a hardcoded old workspace. Read the existing isolation script before use. Each write-capable child gets a unique `${VL_WORK_DIR:-/tmp/vl-work}/<slice-id>` copy via `scripts/vanilla_likeness/isolated_copy.sh <slice-id>`. The script refreshes with `rsync --delete`: **never rerun it over unrecovered work**. Record exact input revision plus dirty diff/hash; use APFS clone of the known compatible build target when useful. Set unique `CARGO_TARGET_DIR` and use the main checkout's `isolated_copy.sh --env` where required to resolve `CARGO_HOME`/`RUSTUP_HOME`. Never run cargo in main while workers use isolated copies. Reuse the project's optimized test runner without changing global build profiles.

Authors work in new prefix-named files inside their assigned area plus area docs and scoped generator scripts; register modules in the copy only. No edits to established tests, shared harness, shared module indexes in main, production code or another worker's files. Shared harness issues: minimal isolated patch + source evidence + exact reproducer + impact assessment; submit to owner. An implementer owns explicitly listed production paths in its copy; no unrelated refactors or changing tests to get green.

Before copying anything back, the parent reviews diff against the input snapshot and latest main, checks scope, detects overlapping changes and confirms no secrets or generated junk. Integrate exact owned paths only, preserving unrelated changes; do not use broad directory overwrite, `git reset --hard`, `git clean`, force push or indiscriminate staging. Add module registrations centrally. Compare file hashes/diffs to ensure reviewed bytes match integrated bytes. Recompile/retest the integrated state; a successful isolated build is not an integration result. Merge sequentially and update `.agent-state/SESSION_STATE.md` (live operational state) and `docs/SESSION_STATE.md` (public engineering milestones and Numbers log) after each merge, run, or plan change. If committing is authorized, stage only owned paths and follow `CLAUDE.md`'s exact per-commit identity and private-email rules. Do not push unless authorized.

## 6. Authoring acceptance checklist (non-negotiable)

Apply `AUTHORING.md` in full. Required doc block for each test or tightly related group:

```rust
/// VANILLA: <real relative Java/data path>, <method/key and exact relevant rule>.
/// PATH: <caller → branch → mutation/packet/codec>.
/// EXPECT: <specific observable result and timing/recipient>.
/// WHY: <calculation, numeric semantics, tolerance or invariant>.
/// DETECTS: <specific wrong behaviors this test rejects>.
/// LIMITS: <fixture assumptions, visibility, environment or scope restrictions>.
```

Deterministic values and virtual ticks must be exact. Float tolerance only for proven wire/Java rounding (derive it; no arbitrary epsilon). Random behavior: bounded range, guaranteed invariant or explicitly justified distribution with adequate design; no assumed random outcome. Every wait bounded: `server.tick`, `server.until` and existing exact-tick helpers; never arbitrary sleeps in virtual tests. Never hold `client.st()` while re-entering a state helper; read locals and release guard. Use `#[tokio::test(start_paused = true)]` and existing `harness::Server`/`Client` patterns. End stateful tests with `client.assert_healthy()` (both clients as applicable). Intentional disconnect tests must assert exact expected disconnect instead of demanding a healthy connected client afterward.

Fixtures set only preconditions, never perform the behavior under test. Verify setup succeeded, action actually happened, observation was fresh, and assertions could fail. A negative assertion needs positive evidence of its trigger **in that same scenario**, e.g. observer received the event while actor must not, or drop entity and inventory transfer actually occurred. Never treat `is_err()` alone as a proof of specific rejection, an empty event list as proof of exclusion, or a stale local mirror as an authoritative server response. Require exact relevant failure key, event order and state when source defines them.

No conditional passes, no catch-and-return, no silent skip, no broad tolerance, no alternative outcomes without source justification, no mocks/stubs/bypasses of the code under test, no disabling regressions, no `#[ignore]` because SmolMC fails. Existing opt-in stock witnesses may use the documented `#[ignore = "requires stock vanilla 26.3"]` pattern; distinguish those from real parity tests. Never silently alter established tests. Independently source a suspected correction, preserve previous behavior/logs, request required authorization, and re-audit any amended contract.

## 7. Evidence-driven execution and adversarial debugging

Think in short evidence loops, not long ungrounded monologues. For each significant issue use: **observation → competing hypotheses → source trace → discriminating experiment → actual result → revised conclusion → next action**. Read the real file and full relevant log, not only a summary. Check selection count and exit status: a zero-test exact filter is not a pass. Preserve stdout/stderr, build output, filters, command, revision and environment. Do not use a pipeline that loses Cargo's exit status. For long jobs use supported background/process facilities and durable logs, bounded timeouts and owned process IDs; if unavailable, use bounded foreground runs. Never claim a job finished from its launch alone.

After a source-backed fix to a failing stock witness, run that exact affected witness first with the same setup and verified selection; if the change affects shared fixtures or code, include representative affected witnesses. These are diagnostic runs only: execute the complete required stock gate on the final bytes and retain its full evidence before integration.

When copying an isolated Rust workspace, anchor build-directory exclusions to the workspace root (for example, `rsync --exclude=/target/`), rather than excluding every directory named `target`. Cargo registry crates can contain legitimate source directories such as `cc/src/target/`; removing them causes compile errors that are not mutation kills. Check compilation and both baseline/control results before classifying a mutation.

A console-only stock probe observed `tick sprint N` from a frozen server advance N+1 game ticks. Never assume sprint equals `step_bulk` or substitute it for per-tick observations: verify exact game-time boundaries, packet delivery and the scenario’s unchanged assertions first. See `.agent-state/agent/sprint-fast-analysis.md`; that probe is not a parity gate.

When a failure appears, find the earliest false precondition or actual divergent observation. Check wire layout/recipient, reference setup, fixture and state, timing, concurrency, version and platform before blaming production. Split independent behaviors masked by an unrelated unsupported setup. Do not relabel many downstream assertions as observed failures after one gate panic. Classify with `AUTHORING.md`: `DISCREPANCY`, `MISSING`, `POLICY`, `INFRA`, `ENV`, `CONCURRENT`, `INVESTIGATE`. Each defect has exact test names, source expectation, actual first failure, reproduction and known downstream mask.

Investigate suspicious comments (`TODO`, guesses, contradictory arithmetic, 'maybe', unexplained tolerances), but treat them only as leads. Reconstruct the test's setup and assertions, not just wording. Audit stale-state reads, vacuous branches, absent positive evidence, wrong client recipients, broad timeout windows, generated rows and helper behavior. Reuse documented traps only after checking applicable source. Examples from the historical audit: inspect caller arguments before asserting actor sound exclusion (lever is an exception); exact pressure-plate timing depends on tick order; book-cloning must actually assert generation; unsupported blaze setup must not mask cow behavior. These are investigation patterns, not license to reuse numeric expectations from this document.

## 8. Four distinct validation gates

For each candidate record the following separately; never collapse them into 'validated':

1. **Source/author review:** trace all asserted behavior, recheck actual setup, verify generators, compile in isolated copy. New cases begin **Awaiting validation**. Static parsing is not compilation; compiling is not execution.
2. **SmolMC execution:** run exact new cases and area shard, preserve registration list, actual pass/fail/ignored/skipped counts and first-failure index. A source-backed red case is acceptable. A setup-blocked result establishes only the setup failure. Use `scripts/vanilla_likeness/test.sh` and `index_failures.py` as documented; inspect their actual usage. Check inherited pass→fail flips by test name, not totals. Reproduce unexpected flips with exact filters and controls. Never overwrite old logs to hide failures.
3. **Unmodified stock 26.3 differential:** use `REFERENCE.md`, `harness::backend::Backend` and existing dual-case patterns (`combat/pvp_ammo.rs`, `pvp_support.rs`, applicable area support). Run stock witnesses for nontrivial contracts and all stock-reachable new scenarios where practical; document each unexecuted case. Use matching jar/data + JDK 25; verify availability/provenance, isolated worlds and port leases. `VL_REFERENCE_ROOT="$ROOT"` when required, `-- --ignored --test-threads=2` maximum, one for long exact-tick cases. World freeze does not freeze players: use established exact-player-tick drivers. A stand-in dry run is tooling verification only. A stock failure triggers investigation and candidate correction only from evidence; do not promote unresolved cases. Representative witnesses do not establish unrun matrix rows.
4. **Independent adversarial review + mutation:** a fresh non-author session reconstructs expectations, checks real source/codec/setup/assertions and verifies logs. For deterministic important branches choose a plausible incorrect implementation (off-by-one, inverted gate, wrong recipient, omitted mutation, bad cap/ordering). In a throwaway isolated copy run baseline target and companion control, apply one mutation, rerun exact target and control, require mutant-specific behavioral failure (not compile error, timeout or setup panic), revert and verify hashes/diff; rerun if necessary. A mutant surviving means investigate sensitivity; a baseline red case cannot establish a killed mutant by merely failing again. Record unperformed/inconclusive mutations honestly. Independent reviewers audit actual revision; changed cases require re-review. Only promote to **Approved contract** according to `AUTHORING.md` after genuine independent acceptance and resolved required evidence. Keep self-review, stock evidence, mutation status and approval separate in `VALIDATION.md`.

Use stock and mutation budgets intelligently: targeted exact runs during authoring; full shard or full suite at integration milestones when feasible. Keep stock witnesses low concurrency; do not run four heavy Cargo links simultaneously if resources are constrained. If OOM/timeouts, preserve the result, reduce worker/build concurrency and use bounded shards rather than lowering behavioral rigor. No invented benchmark, test result, reviewer or completion.

## 9. Authorized production implementation (not active during EXPAND)

Group first failures by shared root cause, not raw count. Trace vanilla's real path and design the smallest architecture-consistent complete behavior. Read relevant production implementation, public interfaces, accepted milestone decisions and dependency constraints. Before coding, define exact baseline and intended fixes, invariants and regression tests. Partition non-overlapping production families; keep shared foundational changes with owner. Implement the full authorized path, including rejection, lifecycle, state, protocol and interaction branches, not just the happy path or special-cased test inputs. Respect Rust ownership, lock order, bounded work and world/session isolation. No hardcoded results tied to test names/fixtures; no weakening validations; no new dependency without applicable approval. Run focused parity and ordinary project tests, then integration snapshot. Report every inherited pass→fail, intentional policy discrepancy and setup mask. A newly passing assertion must be meaningful, not achieved by bypassing the test. Defer unrelated milestones per `OUTSTANDING.md` and project rules.

## 10. Checkpoint, continue, and stop conditions

After each meaningful wave or change, update the live queue in `.agent-state/SESSION_STATE.md`, the public engineering log in `docs/SESSION_STATE.md`, and the relevant area doc(s), `HANDOFF.md`, `COVERAGE.md`, `SOURCE_COVERAGE.md`, `DEFECTS.md`, `VALIDATION.md` and `SOURCE_AUDIT_CONTINUATION.md` as appropriate. Keep latest checkpoint near top of HANDOFF; preserve historical evidence. Record scope, revision/snapshot identity, files, exact new registrations and executions, backend counts, logs, defects/masks, validation status, unresolved source questions, ongoing jobs and copy locations, next prioritized actions and exact resume commands. Keep a reproducible list of pending reviewers. Only report counts actually observed; do not mix registered, executed, ignored, generated or witnessed counts. Sync and verify changed bytes before claiming handoff complete.

**Continue loop:** inventory → select uncovered branch families → delegate → source-trace → author → execute → independent review/mutate → reconcile → integrate → checkpoint → immediately select next authorized gap. A batch size, numerical milestone, elapsed time, passing shard or summary is not a completion condition. Progress messages are brief factual updates, not final replies. Never stop after a plan if tools and authorization allow execution. Use compaction/resume notes to preserve the queue rather than rereading the entire historical log every iteration.

Conclude only on explicit user stop, verified completion of the authorized scope, or actual execution/authorization limits that prevent further meaningful work. Completion requires a reconciled source matrix, no unexplored reasonably testable branch in scope, no unaccounted failed/blocked validation, integrated registrations and logs, and clear exclusions/remaining uncertainties. If validation is pending or setup masks remain, say exactly what is pending; do not call the suite exhaustively verified. If blocked, finish every other feasible authorized task first, preserve work and provide exact next actions. Do not claim work continues after the session ends.

Final report (concise, evidence-backed): scope and revision; substantive changes; tests registered/executed/pass/fail/ignored/skipped by backend; inherited pass→fail comparison; stock coverage and independent-review/mutation status; defect groups and blockers; exact changed paths and logs; next uncovered priority or reason for stopping. Include only results that were actually observed.
