# Authoritative extension framework — roadmap

Status: design accepted 2026-12-28 (user-authorized goal lane). EXT-1
complete and integrated 2026-12-28 (23 tests, mutations M1-M6 killed, fresh
automated re-audit ACCEPT). EXT-2 complete and integrated 2026-12-28 (bridge
13/13 incl. old-peer byte stability, Java SDK 0.7.0 java-check PASS, faults
13/13 incl. two new 1.6 checks, mutations 5/5 author + 3/3 validator-run +
M-A closed F-1, fresh automated review ACCEPT + amendment confirmation);
EXT-3 complete and integrated 2026-12-28 (command providers: 9 integration +
5 unit tests, mutations M1-M8 all killed with provenance, validator CONFIRM
+ ACCEPT, integrated retest green with failure-set parity); EXT-4 complete
and integrated 2026-12-28 (governance foundations: provider-id attribution,
lifecycle rings, terrain provider cap 16; 8 witnesses, mutations N1-N5 + M6
killed, validator ACCEPT + amendment confirmation, integrated retest green);
EXT-5 complete and integrated 2026-12-28 (tick-stage observation hook: 11
witnesses incl. production-spawn W8, mutations N1-N6 killed, validator
ACCEPT + remediation confirmation, integrated retest green); EXT-7 Part A
complete and integrated 2026-12-28 (T2 capability enforcement: per-peer
granted masks, command-op gating with status 3 + counter, op 35 diagnostics,
SDK 0.8.0; bridge 14/14, java-check + faults incl. cap-gate checks,
mutations M1-M5/M6b killed, M6 proven observationally neutral, validator
ACCEPT); EXT-6 remains product-gated; later stages require their own
acceptance gates.
Decision record: [ADR-012](../decisions/ADR-012-authoritative-extension-framework.md).
Source audits: EXT-ARCH-01 (authority seams), EXT-ARCH-02 (bridge reuse),
EXT-ARCH-03 (world/zero-idle seams), all pinned to `fcf7039`.

## Goal → invariants

A first-class extension/plugin framework in which Rust-owned authority decides
every gameplay outcome. Extensions may observe, intercept, mutate within
granted capabilities, and replace subsystem behavior at explicit seams —
never by bypassing them. Preserved throughout: protocol 777 wire contract,
zero-idle parked worlds, single-directory-task scheduling, catalog lock
discipline (lifecycle/admin only), bounded resources and fail-closed
admission, generation-checked handles, additive persistence magic ladder,
optional Java, and identical behavior when the framework is disabled.

## Trust tiers (docs/27)

| Tier | Runtime | Isolation | Stage |
|---|---|---|---|
| T1 trusted native | in-process Rust | none (crash-coupled) | EXT-1 |
| T2 sidecar | Java via bridge IPC | process, bounded queues | EXT-2/EXT-7 |
| T3 sandbox | WASM (decision pending) | capability sandbox | EXT-7+ |

## Stages

### EXT-0 — Source cartography (complete 2026-12-28)

Three read-only audits at `fcf7039`: authoritative action seams, bridge
reuse boundaries, world/zero-idle seams. Output: ranked seam map, rejected
designs, open questions (recorded in `.agent-state/SESSION_STATE.md` and
ADR-012).

### EXT-1 — Native terrain provider seam (current)

New module `crates/sessions/src/extensions.rs` plus minimal wiring:

- `ExtensionId` (monotonic, never reused within an incarnation), bounded
  manifest, capability bitmask checked at the boundary.
- `TerrainProvider` trait consulted at the two terrain commit funnels — the
  control-plane `Worlds::edit_batch` and the client/command
  `submit_terrain` admission path — after all existing guards and handle
  validation (and, on the client path, after the optimistic-concurrency
  precondition), before overlay preparation. Decisions: `Allow`, `Deny`,
  `Rewrite` (bounded batch). Precedence: a `Deny` from any provider cancels
  and stops consultation; otherwise the last valid `Rewrite` wins.
- Capability enforcement: a provider without the intercept capability is
  skipped and audited; engine correctness fails closed toward the engine.
- Observability: sessions-local bounded audit ring + counters
  (bridge-neutral; no new wire event kinds).
- Additive `WorldError::ExtensionDenied`; no `FeatureDisabled` overload.
- Disabled path: empty registry ⇒ one branch, zero allocation.
- Providers add no tasks/timers: `WorldResources.owned_tasks/owned_timers`
  must remain 0 with providers registered.

Gate: unit/integration tests (allow/deny/rewrite/capability-skip/stale
generation/revocation/audit bound/churn/no-task), fresh non-author automated
review, mutation evidence, recompile on integrated bytes. Rollback: revert
the EXT-1 commit or check out `fcf7039` in a separate worktree; no persistent
state exists to migrate.

### EXT-2 — Operator wiring + bridge identity/audit (schema 1.6 / SDK 0.7.0)

Additive bridge minor per EXT-ARCH-02 §6: manifest/identity at attach bound
to the existing owner id, capability advertisement in a new handshake (old
1.0–1.5 peers keep their exact layout), bounded denial/audit logging with
correlation ids (no secrets, no raw payloads), counters snapshot. Explicitly
excluded there: cancellation events, chat/movement streams, remote transport.

Gate: old-peer compatibility tests, Java SDK update + `java-check.sh`,
fault-client isolation preserved.

### EXT-3 — Command provider generalization

Generalize `Worlds::register_command`/`register_arena_command` into a
versioned provider trait preserving: owner-scoped cleanup, ≤64 budget, name
charset/length rules, arena audience re-check at invoke, vanilla tree
precedence (`packet_with_extras` + unknown-command fallthrough). Provider-vs-
provider collision policy resolved explicitly (first registration wins today;
make it deterministic and audited).

### EXT-4 — Scopes, grants, revocation, quotas

Server/world/entity/player scope model; grant/revoke lifecycle with audit;
dependencies, conflicts and registration ordering; namespaced extension
ids; per-extension slices of the existing shared rate/ring budgets. Runtime
toggle policy limited to documented restart-required cases (control plane is
startup-only today).

### EXT-5 — Hub tick-stage observation hook

Per-world observer stage inside `run_item_pass`, preserving the documented
pass ordering, the due-pass-before-insert invariant, empty-instance quiet,
and AIMD drain budgets. Observation-only in this stage.

### EXT-6 — Authoritative replacement decisions (product-gated)

Damage formulas and other parity-contract forks may not be replaced without
an explicit product decision: vanilla expectations come exclusively from the
matching `unz/` build. Any replacement must live behind a capability and keep
the unmodified path byte-identical for parity tests.

### EXT-7 — Sandboxed/IPC runtimes

T2 capability enforcement over the bridge and the T3 WASM decision with its
own reviewed design (docs/27), benchmarks and threat model.

## Cross-cutting acceptance evidence per stage

- Behavior with the stage disabled is identical to the stage's base revision.
- No per-world task/thread/timer; parked worlds stay zero-work.
- No global gameplay locks; catalog lock never covers IO or callbacks.
- Bounded queues/rings; fail-closed on overflow, never silent drops of
  committed mutations.
- Fresh non-author automated review (not independent human review) plus
  mutation evidence before integration.

## Open questions (carried, not blocking EXT-1)

1. Per-world vs per-operation-class capability grants (no code evidence
   either way).
2. Multi-plugin multiplexing inside one sidecar JVM (co-trusted only per
   docs/21).
3. Exposure of the op-level system to extensions (native-only today).
4. Provider persistence ownership if/when provider state must survive
   restarts (additive SMOLWS magic ladder precedent).
5. Exact cancellation point for actions already deferred in the 16-deep
   `pending_block` queue.