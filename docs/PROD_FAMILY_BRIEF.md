# Production command-family brief (World parity)

The user authorized World parity work in SmolMC production code.
**Priority 1 is performance:** compact static or fixed-size storage, O(1)
lookups, no allocation on per-tick or per-packet paths, no global locks in
hot paths, and no new per-world threads, timers or dependencies.
**Priority 2 is turning the vanilla-likeness tests green.**

## Read first

- `AGENTS.md`: invariants, plus the evidence each change needs (acceptance,
  tests, resource profile, compatibility, rollback).
- The top of `docs/vanilla-likeness/HANDOFF.md`.
- `docs/COMMAND_CORE.md`: the command core API. Handlers are plain
  functions in the static table, with typed argument access, feedback
  through the source, and the world and player control ops.
- The tests for your family, under `crates/sessions/src/vanilla_likeness/`
  (`world/`, and `combat/` where relevant), and their area docs under
  `docs/vanilla-likeness/areas/`. The tests are the specification. Every
  expected value in them comes from `unz/` and is proven by a stock
  witness.

## Rules

- Base commit: `719b1ed` (main). Work in an isolated copy:
  `scripts/vanilla_likeness/isolated_copy.sh <COPY>`, then
  `eval "$($REPO_ROOT/scripts/vanilla_likeness/isolated_copy.sh --env)"`
  inside it. Optionally run
  `cp -cR $REPO_ROOT/target/vanilla-likeness-opt target`
  first. Never run cargo in the main checkout.
- Behaviour comes only from `unz/net/minecraft` and `unz/data`; cite them in
  code comments. Never edit test expectations or the vanilla-likeness
  harness. If a test is wrong, record the proof in your report.
- Put new code in new files, for example `crates/sessions/src/commands/<family>.rs`.
  Keep edits to shared files (handler table, `lib.rs`, replication, protocol)
  as small and local as you can. Five other family agents run in parallel,
  and their patches are merged in sequence.
- Protocol 777, V1–V7 saves and optional Java all stay compatible. Use no
  unsafe code.

## Validate

- `scripts/cargo-local.sh fmt --all -- --check`
- `clippy --workspace --all-targets --locked -- -D warnings`
- The workspace tests.
- Your family's vanilla-likeness tests, plus the whole World and Combat
  shards:
  `scripts/vanilla_likeness/test.sh vanilla_likeness::world:: -- --test-threads=8`,
  and the same for `combat::`.
- Compare against the baselines from `719b1ed`: World has 207 passes and
  Combat 634. Get these by running the base copy, or ask in your report.
  Report the named new passes and **zero regressions**; investigate every
  one. Add microbenchmark numbers for any hot-path change.

## Deliver

- A unified diff at
  `$REPO_ROOT/docs/vanilla-likeness/prod-<PREFIX>.patch`,
  repository-root-relative, made with `git diff --binary` against `719b1ed`.
- Write nothing else into the main checkout.
- Report: what is implemented, test results (new passes listed by module),
  regressions (should be none), benchmarks, the shared files you touched,
  and what is left.
