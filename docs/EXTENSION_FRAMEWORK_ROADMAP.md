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

**Product decision (2026-12-28, user): maximum authoritative extensibility —
all F1–F16 forks authorized** (fork map: `.agent-state/agent/ext6-decision-
menu.md`; frozen design: `.agent-state/agent/ext6-design-notes.md`).
Constraints: explicit granular capability per replacement (16 dedicated u32
manifest bits); operator-controlled grants (T1 trusted boundary now; T2 wire
+ grant policy = EXT-6h); byte-identical vanilla when inactive; full
behavioural replacement via typed payloads (beyond observe/cancel);
deterministic first-wins conflict resolution + audit; explicit Decline/
validation fallback semantics (synchronous trust model, no timeout surface
this stage); integrity/auth/memory/protocol invariants preserved (no new
wire ops in EXT-6a..g, immutable snapshots only, bounded validated payloads);
no overhead on unmodified paths (empty-registry len check); unz/
observable-evidence contract per sub-slice. WASM (EXT-7B) stays deferred.
Sub-slices: 6a framework+F13 pilot → 6b F14/F9 → 6c F7 → 6d F10 → 6e core
damage chain (F1-F6+F15) → 6f F11/F12 → 6g F8/F16 → 6h T2 wire exposure;
each with the full independent-validation/mutation/regression/merge-time
chain.

**EXT-6a complete + integrated 2026-12-28** (fork-replacement framework:
16 capability bits, ForkRegistry first-wins + audit, typed ForkDecision
payloads, synchronous Decline→vanilla fallback; F13 XP-orb pilot: 17
witnesses, 6/6 mutations killed, validator CONFIRM-ACCEPT after parity-
evidence remediation, orb parity test green on candidate bytes, 3 sibling
parity failures proven pre-existing via identical main-baseline set).

**EXT-6b complete + integrated 2026-12-28** (F14 thorns + F9 drowning
fork sites — additive ThornsProcs/Drowning payloads, 17 witnesses,
9/9 mutations killed, validator ACCEPT with F-1/F-2/F-3 conditions
closed incl. one-time air-regen flake triaged via 3-round control on
both sides; merge-time retest green: ext6b 17/17, ext 95/95, 264P/28F/13I
name-diff EMPTY).

**EXT-6c complete + integrated 2026-12-28** (F7 fall damage —
FallDamage payload with landing-class snapshots mirroring the vanilla
hay/slime/bed probe precedence, 13 witnesses, 7/7 mutations killed +
M8 proven neutral, validator ACCEPT with damage_matrix ENV-flake and
strict name-diff rows closed; parity survival::fall 34/34 incl. the
3-block=0/4-block=1 pins; merge-time retest green: ext6c 13/13, ext
108/108, 277P/28F/13I name-diff EMPTY).

**EXT-6d complete + integrated 2026-12-28** (F10 mob fire/lava —
FireDamage payload, tick_fire consult after guards/before the lava-4.0/
fire-1.0 decision, 12 witnesses, 7/7 mutations killed + M8 proven
neutral, validator ACCEPT incl. stock 26.3 cow-burn witness 1/1 on
candidate bytes; player-side combat.rs block deferred per single-consult
rule — partial-coverage follow-up registered in design notes; merge-time
retest green: ext6d 12/12, ext 120/120, 289P/28F/13I name-diff EMPTY).

**EXT-6e complete + integrated 2026-12-28** (core damage chain F1 melee
+ F2 armor + F3 protection + F4 resistance/absorption + F5 damage event
+ F15 knockback — hurt_phase stage order armor→resistance→EPF→absorption
per unz, 27 witnesses, 7/7 mutations killed, validator ACCEPT after
execution-gate evidence re-run (27/27, 147/147, strict name-diff EMPTY);
absorption-validation refinement + w9 independently derived CombatRules
expectation; merge-time retest green: ext6e 27/27, ext 147/147,
316P/28F/13I name-diff EMPTY).

**EXT-6f complete + integrated 2026-12-28** (F11 equipment durability +
F12 mining speed — consults in hurt_equipment/mining_progress, enchant.rs
subsumption documented, 19 witnesses, 9/9 mutations killed, Terrain-
Mechanics oracle PASS 2232 mining + 72 collision + 32 fall vectors on the
real 26.3 jar, validator ACCEPT; pre-existing zero-damage wear quirk
recorded in the follow-up register; merge-time retest green: ext6f 19/19,
ext 166/166, 335P/28F/13I name-diff EMPTY).

**EXT-6g complete + integrated 2026-12-28** (F8 hunger/regen/starvation +
F16 damage-type-catalog — F8 consult in food_tick :2375-2413 with F5-
difficulty interlock engine-owned when inactive; F16 consult in hurt_phase
:2152-2203 replacing only the generated-table exhaustion read, TAG_*
consumers engine-owned per menu §E; 19 witnesses, 7/7 mutations killed
incl. M7 survive→strengthen→kill; stock 51/51 edge_audit_exhaustion;
validator CONFIRM-ACCEPT after F-1 debug-stub removal + re-run; merge-time
retest green: ext6g 19/19, ext 185/185, 354P/28F/13I name-diff EMPTY).
EXT-6g2 (F10b split + F11 vanilla fix — user decisions) integrated +
validated 2026-12-29: Part A engine-owned `damage > 0` wear gate before
the F11 consult (vanilla doHurtEquipment :2006-2023, NaN-safe); Part B
ForkId::F10B + CAP_FORK_F10B bit 18 + HazardFireDamageUpdate three-leg
player-hazard consult (FORK_IDS 16→17 dense); 15 witnesses, 8/8 mutations
KILL, stock edge_defense_wear 6/6 + edge_phys_hazards 17/17, validator
ACCEPT; merge-time retest green: ext6g2 15/15, ext 200/200, 369P/28F/13I
name-diff EMPTY). EXT-6h (T2 wire, schema minor 7) in authoring.

**EXT-6h complete + integrated 2026-12-29** (T2 wire exposure — schema
minor 7: u32 cap fields covering fork bits 2..18 incl. F10b; answers
0.9.0, minor 6 pinned 0.8.0 byte-stable; operator grant policy fail-closed
(default deny-all fork allowlist, --bridge-allow-fork-caps HEX); no new
opcodes; sessions untouched; Java SDK 0.9.0 mirror; bridge 18/18, 9/9
mutations KILL + M9 documented-neutral, java-check PASS fresh release,
validator ACCEPT; M2C contract doc updated at integration). FINAL stage —
merge-time retest in flight; then final commit checkpoint.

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