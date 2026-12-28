# ADR-012: authoritative extension framework — first native seam

Date: 2026-12-28. Status: accepted design; EXT-1 implementation in progress.
User-authorized goal lane (2026-12-28); roadmap
[EXTENSION_FRAMEWORK_ROADMAP](../docs/EXTENSION_FRAMEWORK_ROADMAP.md).
Baseline `fcf70392dec010c1e0f2d19b7bc63ad7f7972788`.

## Goal → invariants → source evidence

Introduce a first-class authoritative extension framework, starting with the
narrow vertical slice that proves observation → interception/mutation →
authoritative replacement at a real authority boundary. Preserve protocol
777, zero-idle parked worlds, single-directory-task scheduling, catalog lock
discipline, bounded fail-closed admission, generation-checked handles,
additive persistence, optional Java, and identical behavior when disabled.

Source evidence (three read-only audits pinned to `fcf7039`, parent-verified):

- Every runtime terrain edit funnels through two commit paths: the
  control-plane `Worlds::edit_batch` (`crates/sessions/src/worlds.rs:167`)
  and the client/command `Worlds::submit_terrain`
  (`crates/sessions/src/worlds/lighting.rs:340`) → lighting worker →
  `commit_light_completion` → `manager.commit_prepared` under the catalog
  lock, with container/anchor guards, optimistic `expected` compare, budget
  checks, watch broadcast and ack packets (EXT-ARCH-01 §0, §1.3; two-funnel
  correction recorded during EXT-1 implementation). Out-of-seam, pre-existing
  direct commit sites that EXT-1 does not cover and providers cannot reach:
  furnace-light reconcile (`lighting.rs`, lighting-only patches, materials
  unchanged) and save-import restore (`world_save.rs` → `worlds.rs`,
  `#[cfg(unix)]` bootstrap).
- The existing external provider seam is command registration
  (`worlds.rs:665-777`, owner-scoped, ≤64, audience re-check); the bridge
  reuses it (EXT-ARCH-02 §1).
- Control plane is lazily constructed and startup-only; bridge-off allocates
  nothing (EXT-ARCH-02 §1; EXT-ARCH-03 §1.5).
- Worlds own zero tasks/timers by construction (`worlds.rs:341-342`) and
  parked worlds hold no watch allocation (EXT-ARCH-03 §1.2-1.3).
- The bridge has no extension identity, capability grants, permissions,
  lifecycle, audit or per-extension quotas (EXT-ARCH-02 §2).

## Design decision

**Seam.** Terrain-edit providers are consulted at the two terrain commit
funnels — the control-plane `Worlds::edit_batch` and the client/command
`submit_terrain` admission path — after all existing guards and handle
validation, and (on the client path) after the optimistic-concurrency
precondition, before overlay preparation. Providers receive `(WorldHandle,
client flag, edits slice)`, are synchronous and non-blocking, and run under
the catalog lock already held on these control-plane paths. They must not
re-enter `Worlds` (trusted native tier; documented, tested by
non-re-entrance).

**Decisions.** `Allow`, `Deny { reason }`, or `Rewrite { edits }` with a
bounded batch cap. Precedence: a `Deny` from any consulted provider cancels
the batch and stops consultation; otherwise the last valid `Rewrite` wins.
`Rewrite` output re-enters normal validation (`prepare_blocks`/`set_blocks`
budgets/positions), so no provider can commit outside the engine's funnel —
lighting, container guards, budgets, watch broadcast and ack packets stay
intact by construction.

**Capabilities at the boundary.** Each provider declares a capability
bitmask; a provider lacking the intercept capability is skipped and audited.
Fail closed toward engine correctness: an ungranted provider can never mutate
or cancel authoritative state.

**Observation.** Sessions-local bounded audit ring + counters with snapshot
accessors. Bridge-neutral: no new wire event kinds and no schema change in
this slice (old bridge peers are unaffected by construction).

**Errors.** Additive `WorldError::ExtensionDenied`. The
`FeatureDisabled` variant is not overloaded for extensions (protection-state
conflation audit finding).

**Lifecycle.** Monotonic never-reused `ExtensionId`; explicit revocation
unregisters and stops future consultation. Providers are generation-agnostic:
a reset produces a new `WorldHandle`, and providers see the new generation in
context, so stale-generation scoping is expressible provider-side without
new engine state.

## Design trade-offs → dependencies

Trusted in-process native providers (docs/27 Scale A) precede sidecar/WASM
tiers: no new IPC surface, no new dependency, no trust-model expansion in the
first slice; the cost is crash coupling, which is inherent to the tier.
Consulting at admission (rather than per-block) keeps the hot path allocation
free and preserves optimistic concurrency semantics; the cost is that
providers see batches, not individual block semantics. Audit stays
sessions-local rather than joining the bridge bus: adding wire kinds would
touch the negotiated schema and old-SDK compatibility for zero slice-1
benefit (EXT-ARCH-02 §6). No profile-bit widening: the `u8` feature field
stays untouched because extension capabilities live in the extension
registry, not the world profile (EXT-ARCH-03 §1.1).

Rejected: hot-path global listener bus (races directory serialization);
extension-overridable movement/rate admission (anti-cheat/anti-DoS
invariants); per-world tick threads (anti-goal); exposing `gameplay::State`
mutexes (lock-order/IO hazard); committing terrain outside `submit_terrain`
(bypasses guards); damage-formula replacement in this slice (forks the
`unz`-derived parity contract; product-gated at EXT-6).

## Measurable acceptance → open questions

EXT-1 gate: allow/deny/rewrite/capability-skip/stale-generation/revocation/
audit-bound/churn tests; `WorldResources.owned_tasks/owned_timers == 0` with
providers registered; disabled-path identity to base; fmt/clippy clean;
fresh non-author automated review; mutation evidence on the integrated bytes.

Open (carried to later stages): per-world vs per-operation-class grants;
multi-plugin sidecar multiplexing; op-level exposure; provider persistence
ownership; cancellation point for actions deferred in the 16-deep
`pending_block` queue.

## Rollback

Revert the EXT-1 commit, or use a separate worktree at `fcf7039` with its own
Cargo target. No persistent state, schema or wire format was introduced, so
no migration exists; the Java SDK and bridge are untouched by this slice.