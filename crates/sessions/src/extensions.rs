//! EXT-1: native authoritative extension seam (ADR-012).
//!
//! Terrain-edit providers are trusted in-process extensions (docs/27 tier T1)
//! consulted at the two terrain commit funnels — [`crate::Worlds::edit_batch`]
//! and [`crate::Worlds`]/`submit_terrain` — after all existing guards and
//! handle validation, before overlay preparation. Providers observe the
//! batch and may [`TerrainDecision::Allow`], [`TerrainDecision::Deny`] (new
//! `WorldError::ExtensionDenied`) or [`TerrainDecision::Rewrite`] within a
//! bounded batch. Precedence: a `Deny` from any consulted provider cancels
//! the batch and stops consultation; otherwise the last valid `Rewrite` wins.
//! Decisions flow through the existing funnels, so lighting, container
//! guards, budgets, watch broadcast and ack packets stay intact by
//! construction.
//!
//! Capability enforcement happens at the boundary: a provider without
//! [`CAP_TERRAIN_INTERCEPT`] is skipped and audited — an ungranted extension
//! can never mutate or cancel authoritative state.
//!
//! Lock discipline: the registry lives inside the catalog and is only
//! consulted under the already-held catalog lock on control-plane paths.
//! Provider callbacks are synchronous, non-blocking and must not re-enter
//! `Worlds` (re-entrance would deadlock the catalog). Providers own no tasks
//! or timers: `WorldResources` accounting stays zero with providers
//! registered.
//!
//! Observation is sessions-local: a bounded audit ring plus counters with
//! snapshot accessors. Slice 1 is bridge-neutral — no new wire event kinds
//! and no schema change.
//!
//! EXT-3 (roadmap §EXT-3) adds the versioned native command-provider seam:
//! [`CommandProvider`] consults at the post-lookup point of
//! [`crate::Worlds::invoke_command`] — after the input gate, name extraction,
//! registration lookup, player snapshot and audience re-check, and before the
//! kind-10 emit. Decisions are [`CommandDecision::Allow`] or
//! [`CommandDecision::Deny`] only (no rewrite: invoke is reached only after
//! the vanilla parser reports `Unknown`, and re-entering the parser would
//! violate command precedence/ordering). Capability [`CAP_COMMAND_PROVIDE`]
//! is checked at the boundary: a capability-less provider is skipped and
//! audited, failing closed toward the engine. Providers are synchronous,
//! non-blocking and must not re-enter `Worlds`; they own no tasks or timers.
//! Collision policy is first-registration-wins under the catalog lock;
//! conflicts are audited and counted (previously silent).
//!
//! EXT-5 (roadmap §EXT-5) adds the tick-stage observation seam:
//! [`TickObserver`] is consulted at ONE site inside the replication
//! directory's `run_item_pass` — after the pass's egress flush
//! (`flush_items`), before `prune_empty` — with an immutable
//! [`TickContext`] snapshot (world id, instance presence, bounded counts,
//! egress-dispatched flag). Observers are synchronous, non-blocking and
//! must not re-enter `Worlds`/the directory; they own no tasks or timers.
//! The registry is a standalone holder Arc-cloned to the directory task at
//! spawn (the catalog lock is NEVER taken inside that task); its lock is
//! held only for cheap reads, never across a callback. The empty registry
//! is the disabled identity (one len check, zero allocation). Cap
//! [`MAX_TICK_OBSERVERS`] = 8, excess fails closed
//! ([`ExtensionError::ObserverBudget`]). Diagnostics are sessions-local
//! counters only — no wire op this stage.
use smolmc_world::{Material, WorldHandle, WorldId};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Monotonic, never reused within an incarnation; assigned at registration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExtensionId(pub u64);

/// Capability bitmask, checked at the admission boundary. Slice 1 defines
/// the single terrain-intercept capability; the mask widens additively.
pub const CAP_TERRAIN_INTERCEPT: u32 = 1 << 0;

/// Bounded manifest fields (registration rejects anything larger).
pub const MAX_NAME_LEN: usize = 64;
pub const MAX_VERSION_LEN: usize = 32;
/// Bounded deny-reason capture for the audit ring.
pub const MAX_REASON_LEN: usize = 128;
/// A provider rewrite batch larger than this (or empty) is an invalid
/// decision: it is audited and ignored, and consultation continues with the
/// remaining providers — fail closed toward engine correctness.
pub const MAX_PROVIDER_EDITS: usize = 4096;
/// Audit ring capacity; overflow drops the oldest entry (never blocks).
pub const AUDIT_CAPACITY: usize = 128;
/// EXT-4 D3: hard cap on concurrently registered terrain providers.
/// The count is checked BEFORE insert; the rejection maps to
/// [`ExtensionError::ProviderBudget`].
pub const MAX_TERRAIN_PROVIDERS: usize = 16;
/// EXT-4 D2: grant/revoke lifecycle ring capacity per registry (mirrors
/// [`AUDIT_CAPACITY`]); overflow drops the oldest entry (never blocks).
pub const LIFECYCLE_CAPACITY: usize = 128;

/// EXT-4 D2: one half of a grant/revoke lifecycle pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifecycleAction {
    /// A provider-backed registration was admitted (terrain register,
    /// command provider-backed register).
    Registered,
    /// A provider-backed registration was removed (terrain unregister,
    /// owner-scoped command sweep). Legacy name-only command
    /// registrations are NOT extensions and never emit events.
    Revoked,
}

/// EXT-4 D2: one bounded lifecycle audit entry. `id` is
/// `ExtensionId.0` for terrain and the registry-minted provider id for
/// commands (widened from u32 via `u64::from` at the push site); `0` is
/// also the sentinel for audit-side outcomes with no registered provider
/// (name-gate conflicts). The id is `u64`: the frozen spec's `u32` was
/// superseded by the coordinator 2026-12-28 (u64→u32 narrowing hazard).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LifecycleEvent {
    /// Registry-local lifecycle sequence; monotonic within the incarnation.
    pub seq: u64,
    pub action: LifecycleAction,
    pub id: u64,
    pub name: String,
}

/// Shared bounded-ring push for both registries (drop oldest, never block).
fn push_lifecycle(
    ring: &mut VecDeque<LifecycleEvent>,
    seq: &mut u64,
    action: LifecycleAction,
    id: u64,
    name: &str,
) {
    *seq += 1;
    ring.push_back(LifecycleEvent {
        seq: *seq,
        action,
        id,
        name: name.to_owned(),
    });
    if ring.len() > LIFECYCLE_CAPACITY {
        ring.pop_front();
    }
}

#[derive(Clone, Debug)]
pub struct ExtensionManifest {
    pub name: String,
    pub version: String,
    pub capabilities: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtensionError {
    EmptyName,
    NameTooLong,
    EmptyVersion,
    VersionTooLong,
    UnknownExtension,
    /// EXT-4 D3: the terrain provider registry is at
    /// [`MAX_TERRAIN_PROVIDERS`]; the registration is rejected before
    /// insert and no lifecycle event is emitted.
    ProviderBudget,
    /// EXT-5 D5: the tick-observer registry is at
    /// [`MAX_TICK_OBSERVERS`]; the registration is rejected before
    /// insert (Backpressure class, fail closed toward the engine).
    ObserverBudget,
}

/// Everything a provider may observe about one admission request.
#[derive(Clone, Copy)]
pub struct TerrainContext<'a> {
    /// Generation-checked handle: after a reset, providers see the new
    /// generation, so generation-scoped policies are expressible
    /// provider-side without new engine state.
    pub world: WorldHandle,
    /// True for client-originated edits (dig/place), false for the
    /// control-plane funnel.
    pub client: bool,
    pub edits: &'a [([i32; 3], Material)],
}

#[derive(Clone, Debug)]
pub enum TerrainDecision<'a> {
    Allow,
    /// Cancels the batch with `WorldError::ExtensionDenied`. `reason` is
    /// captured into the audit ring, truncated at `MAX_REASON_LEN` chars.
    Deny {
        reason: &'a str,
    },
    /// Replaces the batch. Must be non-empty and `<= MAX_PROVIDER_EDITS`;
    /// the replacement re-enters normal engine validation.
    Rewrite {
        edits: Vec<([i32; 3], Material)>,
    },
}

/// Trusted in-process terrain provider. Implementations must be synchronous,
/// non-blocking and must not re-enter `Worlds` (catalog re-entrance
/// deadlocks). They own no tasks or timers. Each provider observes the
/// ORIGINAL submitted batch: an earlier provider's rewrite is not fed back
/// into later providers' context — only the final `Admission` reflects it.
pub trait TerrainProvider: Send + Sync {
    fn manifest(&self) -> &ExtensionManifest;
    fn on_terrain_submit(&self, ctx: &TerrainContext<'_>) -> TerrainDecision<'_>;
}

/// EXT-3: capability for native command providers. Checked at the invoke
/// boundary, mirroring [`CAP_TERRAIN_INTERCEPT`]; the mask widens
/// additively (bit 1 was terrain, bit 2 is commands).
pub const CAP_COMMAND_PROVIDE: u32 = 1 << 1;

/// Player identity visible to a command provider. Frozen EXT-3 shape:
/// world id + uuid only — entity ids and display names stay engine-side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerSnapshot {
    pub world: WorldId,
    pub uuid: [u8; 16],
}

/// Everything a provider may observe about one command invocation. The
/// invocation is reached only after the engine's own gates (input bound,
/// charset, registration lookup, audience re-check), so the context
/// describes an already-admitted candidate command.
#[derive(Clone, Copy)]
pub struct CommandContext<'a> {
    /// Registered command name (the first whitespace-delimited token).
    pub name: &'a str,
    /// The full command string as submitted (bounded by the invoke gate).
    pub command: &'a str,
    /// Generation-checked world handle of the invoking player, or the
    /// engine placeholder (`WorldId(0)`, generation 0) for player-less
    /// invocations (console/control-plane).
    pub world: WorldHandle,
    pub player: Option<PlayerSnapshot>,
}

/// A command provider's decision for one invocation. `Deny` surfaces as
/// `ControlError::PermissionDenied` — the same error the audience gate
/// returns, so the client-side unknown-command collapse and the bridge's
/// status-3 mapping are preserved by construction. No `Rewrite`: invoke is
/// reached only after vanilla `Unknown`, and re-entering the parser would
/// violate precedence/ordering (frozen spec D1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandDecision<'a> {
    /// Proceed with the unchanged success path (silent; kind-10 emit with
    /// the registration owner).
    Allow,
    /// Refuse the invocation. `reason` is captured into the audit ring,
    /// truncated at `MAX_REASON_LEN` chars.
    Deny { reason: &'a str },
}

/// Trusted in-process command provider (frozen EXT-3 D1). Implementations
/// must be synchronous, non-blocking and must not re-enter `Worlds`
/// (catalog re-entrance deadlocks). They own no tasks or timers.
pub trait CommandProvider: Send + Sync {
    fn manifest(&self) -> &ExtensionManifest;
    fn on_command(&self, ctx: &CommandContext<'_>) -> CommandDecision<'_>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandAuditOutcome {
    Allowed,
    Denied,
    CapabilitySkipped,
    /// First-registration-wins collision at the name gate.
    Conflict,
}

#[derive(Clone, Debug)]
pub struct CommandAuditEntry {
    /// Registry-local sequence; monotonic within the incarnation.
    pub sequence: u64,
    /// EXT-4 D1: registry-minted provider id of the consulted provider
    /// (monotonic from 1). `0` is the sentinel for outcomes with no
    /// registered provider (name-gate conflicts).
    pub provider: u32,
    /// Registered command name (bounded: registration rejects > 32 bytes).
    pub name: String,
    pub outcome: CommandAuditOutcome,
    /// Bounded diagnostic: deny reason or conflict note. Empty for
    /// outcomes that need none.
    pub detail: String,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct CommandCounters {
    pub consulted: u64,
    pub allowed: u64,
    pub denied: u64,
    pub capability_skipped: u64,
    pub conflicts: u64,
}

#[derive(Clone, Debug)]
pub struct CommandDiagnostics {
    /// Live provider registrations (registrations carrying a provider).
    pub providers: usize,
    pub counters: CommandCounters,
    /// Oldest first, bounded by `AUDIT_CAPACITY`.
    pub audit: Vec<CommandAuditEntry>,
    /// EXT-4 D2: grant/revoke lifecycle, oldest first, bounded by
    /// `LIFECYCLE_CAPACITY`. Empty is the disabled identity.
    pub lifecycle: Vec<LifecycleEvent>,
}

/// Result of consulting a command provider for one invocation.
#[derive(Debug)]
pub(crate) enum CommandAdmission {
    /// Proceed with the unchanged success path (allow, capability skip).
    Proceed,
    /// Refuse: the caller returns `ControlError::PermissionDenied`.
    Denied,
}

#[derive(Default)]
pub(crate) struct CommandRegistry {
    audit: VecDeque<CommandAuditEntry>,
    sequence: u64,
    counters: CommandCounters,
    /// EXT-4 D1: monotonic provider-id mint, from 1, never reused within
    /// an incarnation. Ids are minted only for admitted provider-backed
    /// registrations (rejected registrations consume none).
    next_provider_id: u32,
    /// EXT-4 D2: bounded grant/revoke ring + its own monotonic sequence.
    lifecycle: VecDeque<LifecycleEvent>,
    lifecycle_seq: u64,
}

impl CommandRegistry {
    fn audit_push(
        &mut self,
        provider: u32,
        name: &str,
        outcome: CommandAuditOutcome,
        detail: &str,
    ) {
        self.sequence += 1;
        self.audit.push_back(CommandAuditEntry {
            sequence: self.sequence,
            provider,
            name: name.to_owned(),
            outcome,
            detail: detail.to_string(),
        });
        if self.audit.len() > AUDIT_CAPACITY {
            self.audit.pop_front();
        }
    }

    /// EXT-4 D1: mint the next provider id. Called by
    /// [`crate::Worlds::register_command_provider`] only after every
    /// rejection gate has passed, so ids stay dense and monotonic from 1.
    pub fn mint_provider_id(&mut self) -> u32 {
        self.next_provider_id += 1;
        self.next_provider_id
    }

    /// EXT-4 D2: record one lifecycle event (drop oldest past
    /// `LIFECYCLE_CAPACITY`; sequence stays monotonic).
    pub fn record_lifecycle(&mut self, action: LifecycleAction, id: u64, name: &str) {
        push_lifecycle(
            &mut self.lifecycle,
            &mut self.lifecycle_seq,
            action,
            id,
            name,
        );
    }

    /// Records a first-registration-wins collision at the name gate
    /// (previously silent): counter + bounded audit entry. The colliding
    /// provider was never admitted, so no id is minted for it; the entry
    /// carries the `0` no-provider sentinel.
    pub fn record_conflict(&mut self, name: &str) {
        self.counters.conflicts += 1;
        self.audit_push(
            0,
            name,
            CommandAuditOutcome::Conflict,
            "first registration wins",
        );
    }

    /// Consult one provider under the already-held catalog lock: the
    /// capability bit is checked HERE at the boundary, and an ungranted
    /// provider is skipped and audited — fail closed toward the engine.
    /// EXT-4 D1: `provider_id` is the registry-minted id of the
    /// registration being consulted and is attributed to every audit
    /// entry this call records.
    pub fn consult(
        &mut self,
        ctx: &CommandContext<'_>,
        provider_id: u32,
        provider: &Arc<dyn CommandProvider>,
    ) -> CommandAdmission {
        self.counters.consulted += 1;
        if provider.manifest().capabilities & CAP_COMMAND_PROVIDE == 0 {
            self.counters.capability_skipped += 1;
            self.audit_push(
                provider_id,
                ctx.name,
                CommandAuditOutcome::CapabilitySkipped,
                "",
            );
            return CommandAdmission::Proceed;
        }
        match provider.on_command(ctx) {
            CommandDecision::Allow => {
                self.counters.allowed += 1;
                self.audit_push(provider_id, ctx.name, CommandAuditOutcome::Allowed, "");
                CommandAdmission::Proceed
            }
            CommandDecision::Deny { reason } => {
                self.counters.denied += 1;
                let detail = bounded_reason(reason);
                self.audit_push(provider_id, ctx.name, CommandAuditOutcome::Denied, &detail);
                CommandAdmission::Denied
            }
        }
    }

    pub fn diagnostics(&self, providers: usize) -> CommandDiagnostics {
        CommandDiagnostics {
            providers,
            counters: self.counters,
            audit: self.audit.iter().cloned().collect(),
            lifecycle: self.lifecycle.iter().cloned().collect(),
        }
    }
}

/// EXT-5 D5: hard cap on concurrently registered tick observers — the
/// directory-task stall-surface bound. The count is checked BEFORE insert;
/// the excess fails closed (Backpressure class) as
/// [`ExtensionError::ObserverBudget`].
pub const MAX_TICK_OBSERVERS: usize = 8;

/// EXT-5 D4: immutable, pre-built per-pass observation snapshot. Built by
/// the directory task at the settled-state site and passed by reference to
/// every registered observer; no `&mut Directory` crosses the callback, so
/// mutation by an observer is impossible by construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickContext {
    /// The world whose pass executed.
    pub world: WorldId,
    /// The instance was present in the directory at observation time. At
    /// the single EXT-5 site this is always true: the site sits inside the
    /// instance-presence block of `run_item_pass`.
    pub instance_present: bool,
    /// Member count at observation time.
    pub members: usize,
    /// Pending item-entity count at observation time.
    pub drops_pending: usize,
    /// True while the instance holds no sim entities.
    pub sim_empty: bool,
    /// True once the pass's egress (`flush_items`) has been dispatched —
    /// settled pass-end state at the single EXT-5 site.
    pub egress_dispatched: bool,
}

/// Trusted in-process tick observer (frozen EXT-5 D1). Implementations must
/// be synchronous, non-blocking and must not re-enter `Worlds` or the
/// directory (the callback runs on the single directory task that hosts
/// every world). Observers own no tasks or timers: `WorldResources`
/// accounting stays zero with observers registered.
///
/// Trust model (EXT-5 D5, the EXT-1/EXT-3 precedent): no `catch_unwind` —
/// a panicking observer unwinds the directory task (every world it hosts
/// dies with it); the risk is bounded by the [`MAX_TICK_OBSERVERS`] cap.
pub trait TickObserver: Send + Sync {
    fn manifest(&self) -> &ExtensionManifest;
    /// Called once per executed pass — including the Drop/ControlWorld
    /// catch-up passes — with the immutable snapshot.
    fn on_tick(&self, ctx: &TickContext);
}

/// EXT-5 D7: bounded observation snapshot (no wire op this stage).
/// `consults` is per registered observer, in registration order (bounded
/// by [`MAX_TICK_OBSERVERS`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TickObserverDiagnostics {
    pub observers: usize,
    pub passes_observed: u64,
    pub consults: Vec<u64>,
}

#[derive(Default)]
struct TickObserverInner {
    observers: Vec<Arc<dyn TickObserver>>,
    passes_observed: u64,
    consults: Vec<u64>,
}

/// EXT-5 D3: standalone observer holder — NOT catalog-held. The directory
/// task Arc-clones it at spawn and never takes the catalog lock there. The
/// inner `std::sync::Mutex` is held only for the cheap registry read /
/// Arc clone — never across an observer callback.
#[derive(Default)]
pub(crate) struct TickObserverRegistry {
    inner: std::sync::Mutex<TickObserverInner>,
}

impl TickObserverRegistry {
    #[cfg(test)]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Registers an observer: the shared manifest validation runs first,
    /// then the cap check BEFORE insert (the excess fails closed; a
    /// rejected registration leaves the registry untouched).
    pub fn register(
        &self,
        manifest: &ExtensionManifest,
        observer: Arc<dyn TickObserver>,
    ) -> Result<(), ExtensionError> {
        validate_manifest(manifest)?;
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.observers.len() >= MAX_TICK_OBSERVERS {
            return Err(ExtensionError::ObserverBudget);
        }
        inner.observers.push(observer);
        inner.consults.push(0);
        Ok(())
    }

    /// Notifies every registered observer of one executed pass.
    ///
    /// EXT-5 D6: the empty registry is the disabled identity — one len
    /// check, zero allocation, no counter movement. The registry lock is
    /// released before any callback runs.
    pub fn notify(&self, ctx: &TickContext) {
        let snapshot: Vec<Arc<dyn TickObserver>> = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.observers.is_empty() {
                return;
            }
            inner.passes_observed += 1;
            for consult in &mut inner.consults {
                *consult += 1;
            }
            inner.observers.iter().map(Arc::clone).collect()
        };
        for observer in &snapshot {
            observer.on_tick(ctx);
        }
    }

    pub fn diagnostics(&self) -> TickObserverDiagnostics {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        TickObserverDiagnostics {
            observers: inner.observers.len(),
            passes_observed: inner.passes_observed,
            consults: inner.consults.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditOutcome {
    Allowed,
    Denied,
    Rewritten { entries: usize },
    CapabilitySkipped,
    InvalidRewrite,
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub sequence: u64,
    pub extension: ExtensionId,
    pub world: WorldHandle,
    pub client: bool,
    pub outcome: AuditOutcome,
    /// Bounded diagnostic: deny reason or invalid-rewrite note. Empty for
    /// outcomes that need none.
    pub detail: String,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct ExtensionCounters {
    pub consulted: u64,
    pub allowed: u64,
    pub denied: u64,
    pub rewritten: u64,
    pub capability_skipped: u64,
    pub invalid_rewrite: u64,
}

#[derive(Clone, Debug)]
pub struct ExtensionDiagnostics {
    pub providers: usize,
    pub counters: ExtensionCounters,
    /// Oldest first, bounded by `AUDIT_CAPACITY`.
    pub audit: Vec<AuditEntry>,
    /// EXT-4 D2: grant/revoke lifecycle, oldest first, bounded by
    /// `LIFECYCLE_CAPACITY`. Empty is the disabled identity.
    pub lifecycle: Vec<LifecycleEvent>,
}

/// Result of consulting providers for one admission request.
#[derive(Debug)]
pub(crate) enum Admission {
    /// Proceed with the original batch (no providers, all allow/skip).
    Proceed,
    /// Proceed with the provider-rewritten batch.
    Rewrite(Vec<([i32; 3], Material)>),
    /// Cancel: the caller returns `WorldError::ExtensionDenied`.
    Denied,
}

struct Registration {
    id: ExtensionId,
    provider: Arc<dyn TerrainProvider>,
}

pub(crate) struct TerrainRegistry {
    next_id: AtomicU64,
    providers: Vec<Registration>,
    audit: VecDeque<AuditEntry>,
    sequence: u64,
    counters: ExtensionCounters,
    /// EXT-4 D2: bounded grant/revoke ring + its own monotonic sequence.
    lifecycle: VecDeque<LifecycleEvent>,
    lifecycle_seq: u64,
}

impl Default for TerrainRegistry {
    fn default() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            providers: Vec::new(),
            audit: VecDeque::new(),
            sequence: 0,
            counters: ExtensionCounters::default(),
            lifecycle: VecDeque::new(),
            lifecycle_seq: 0,
        }
    }
}

fn bounded_reason(reason: &str) -> String {
    reason.chars().take(MAX_REASON_LEN).collect()
}

/// Manifest validation shared by both provider seams (EXT-1 terrain and
/// EXT-3 commands): bounded name/version, single source of truth.
pub(crate) fn validate_manifest(manifest: &ExtensionManifest) -> Result<(), ExtensionError> {
    if manifest.name.is_empty() {
        return Err(ExtensionError::EmptyName);
    }
    if manifest.name.len() > MAX_NAME_LEN {
        return Err(ExtensionError::NameTooLong);
    }
    if manifest.version.is_empty() {
        return Err(ExtensionError::EmptyVersion);
    }
    if manifest.version.len() > MAX_VERSION_LEN {
        return Err(ExtensionError::VersionTooLong);
    }
    Ok(())
}

impl TerrainRegistry {
    fn validate(manifest: &ExtensionManifest) -> Result<(), ExtensionError> {
        validate_manifest(manifest)
    }

    pub fn register(
        &mut self,
        manifest: ExtensionManifest,
        provider: Arc<dyn TerrainProvider>,
    ) -> Result<ExtensionId, ExtensionError> {
        Self::validate(&manifest)?;
        // EXT-4 D3: the count cap is checked BEFORE insert; a rejected
        // registration consumes no id and emits no lifecycle event.
        if self.providers.len() >= MAX_TERRAIN_PROVIDERS {
            return Err(ExtensionError::ProviderBudget);
        }
        let id = ExtensionId(self.next_id.fetch_add(1, Ordering::Relaxed));
        // EXT-4 D2: admission emits the Registered half of the lifecycle
        // pair. `ExtensionId.0` is already u64: no narrowing (the frozen
        // spec's u32 id was superseded by the coordinator 2026-12-28).
        push_lifecycle(
            &mut self.lifecycle,
            &mut self.lifecycle_seq,
            LifecycleAction::Registered,
            id.0,
            &manifest.name,
        );
        self.providers.push(Registration { id, provider });
        Ok(id)
    }

    pub fn unregister(&mut self, id: ExtensionId) -> Result<(), ExtensionError> {
        match self.providers.iter().position(|r| r.id == id) {
            Some(at) => {
                // EXT-4 D2: removal emits the Revoked half, carrying the
                // provider's manifest name. An unknown id errors with no
                // event (the positive trigger is the valid path).
                let name = self.providers[at].provider.manifest().name.clone();
                self.providers.remove(at);
                push_lifecycle(
                    &mut self.lifecycle,
                    &mut self.lifecycle_seq,
                    LifecycleAction::Revoked,
                    id.0,
                    &name,
                );
                Ok(())
            }
            None => Err(ExtensionError::UnknownExtension),
        }
    }

    fn audit_push(
        &mut self,
        outcome: AuditOutcome,
        extension: ExtensionId,
        handle: WorldHandle,
        client: bool,
        detail: &str,
    ) {
        self.sequence += 1;
        self.audit.push_back(AuditEntry {
            sequence: self.sequence,
            extension,
            world: handle,
            client,
            outcome,
            detail: detail.to_string(),
        });
        if self.audit.len() > AUDIT_CAPACITY {
            self.audit.pop_front();
        }
    }

    /// Consult every registered provider in registration order. The empty
    /// registry is the disabled path: one branch, zero allocation.
    pub fn admit(
        &mut self,
        handle: WorldHandle,
        client: bool,
        edits: &[([i32; 3], Material)],
    ) -> Admission {
        if self.providers.is_empty() {
            return Admission::Proceed;
        }
        let ctx = TerrainContext {
            world: handle,
            client,
            edits,
        };
        let mut rewrite: Option<Vec<([i32; 3], Material)>> = None;
        let count = self.providers.len();
        for index in 0..count {
            // Clone the Arc handle out of the registry first so the
            // callback can run while `self` counters/audit mutate.
            let (id, provider) = {
                let registration = &self.providers[index];
                (registration.id, Arc::clone(&registration.provider))
            };
            self.counters.consulted += 1;
            if provider.manifest().capabilities & CAP_TERRAIN_INTERCEPT == 0 {
                self.counters.capability_skipped += 1;
                self.audit_push(AuditOutcome::CapabilitySkipped, id, handle, client, "");
                continue;
            }
            match provider.on_terrain_submit(&ctx) {
                TerrainDecision::Allow => {
                    self.counters.allowed += 1;
                    self.audit_push(AuditOutcome::Allowed, id, handle, client, "");
                }
                TerrainDecision::Deny { reason } => {
                    self.counters.denied += 1;
                    let detail = bounded_reason(reason);
                    self.audit_push(AuditOutcome::Denied, id, handle, client, &detail);
                    return Admission::Denied;
                }
                TerrainDecision::Rewrite { edits: replacement } => {
                    if replacement.is_empty() || replacement.len() > MAX_PROVIDER_EDITS {
                        self.counters.invalid_rewrite += 1;
                        self.audit_push(
                            AuditOutcome::InvalidRewrite,
                            id,
                            handle,
                            client,
                            "rewrite batch empty or exceeds MAX_PROVIDER_EDITS",
                        );
                        continue;
                    }
                    self.counters.rewritten += 1;
                    self.audit_push(
                        AuditOutcome::Rewritten {
                            entries: replacement.len(),
                        },
                        id,
                        handle,
                        client,
                        "",
                    );
                    // Keep consulting: a later Deny beats this Rewrite.
                    rewrite = Some(replacement);
                }
            }
        }
        match rewrite {
            Some(replacement) => Admission::Rewrite(replacement),
            None => Admission::Proceed,
        }
    }

    pub fn diagnostics(&self) -> ExtensionDiagnostics {
        ExtensionDiagnostics {
            providers: self.providers.len(),
            counters: self.counters,
            audit: self.audit.iter().cloned().collect(),
            lifecycle: self.lifecycle.iter().cloned().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smolmc_world::WorldId;
    use std::sync::atomic::Ordering;

    type RewriteBatch = Option<Vec<([i32; 3], Material)>>;

    struct Probe {
        manifest: ExtensionManifest,
        deny: std::sync::atomic::AtomicBool,
        rewrite: std::sync::Mutex<RewriteBatch>,
        observed: std::sync::Mutex<Option<(WorldHandle, bool, usize)>>,
        last_edits: std::sync::Mutex<Vec<([i32; 3], Material)>>,
    }
    impl Probe {
        fn new(name: &str, capabilities: u32) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities,
                },
                deny: std::sync::atomic::AtomicBool::new(false),
                rewrite: std::sync::Mutex::new(None),
                observed: std::sync::Mutex::new(None),
                last_edits: std::sync::Mutex::new(Vec::new()),
            })
        }
    }
    impl TerrainProvider for Probe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn on_terrain_submit(&self, ctx: &TerrainContext<'_>) -> TerrainDecision<'_> {
            *self.observed.lock().unwrap() = Some((ctx.world, ctx.client, ctx.edits.len()));
            *self.last_edits.lock().unwrap() = ctx.edits.to_vec();
            if self.deny.load(Ordering::Relaxed) {
                return TerrainDecision::Deny {
                    reason: "probe denial",
                };
            }
            match self.rewrite.lock().unwrap().clone() {
                Some(edits) => TerrainDecision::Rewrite { edits },
                None => TerrainDecision::Allow,
            }
        }
    }

    fn handle(generation: u64) -> WorldHandle {
        WorldHandle {
            id: WorldId(7),
            generation,
        }
    }
    fn edits(material: Material) -> Vec<([i32; 3], Material)> {
        vec![([1, 2, 3], material)]
    }

    #[test]
    fn registration_validates_manifest_and_ids_are_monotonic() {
        let mut registry = TerrainRegistry::default();
        assert_eq!(
            registry.register(
                ExtensionManifest {
                    name: String::new(),
                    version: "1".into(),
                    capabilities: CAP_TERRAIN_INTERCEPT,
                },
                Probe::new("empty", CAP_TERRAIN_INTERCEPT),
            ),
            Err(ExtensionError::EmptyName)
        );
        assert_eq!(
            registry.register(
                ExtensionManifest {
                    name: "n".repeat(MAX_NAME_LEN + 1),
                    version: "1".into(),
                    capabilities: 0,
                },
                Probe::new("long", 0),
            ),
            Err(ExtensionError::NameTooLong)
        );
        assert_eq!(
            registry.register(
                ExtensionManifest {
                    name: "n".into(),
                    version: String::new(),
                    capabilities: 0,
                },
                Probe::new("empty-v", 0),
            ),
            Err(ExtensionError::EmptyVersion)
        );
        assert_eq!(
            registry.register(
                ExtensionManifest {
                    name: "n".into(),
                    version: "v".repeat(MAX_VERSION_LEN + 1),
                    capabilities: 0,
                },
                Probe::new("long-v", 0),
            ),
            Err(ExtensionError::VersionTooLong)
        );
        let a = registry
            .register(
                ExtensionManifest {
                    name: "a".into(),
                    version: "1".into(),
                    capabilities: CAP_TERRAIN_INTERCEPT,
                },
                Probe::new("a", CAP_TERRAIN_INTERCEPT),
            )
            .unwrap();
        let b = registry
            .register(
                ExtensionManifest {
                    name: "b".into(),
                    version: "1".into(),
                    capabilities: CAP_TERRAIN_INTERCEPT,
                },
                Probe::new("b", CAP_TERRAIN_INTERCEPT),
            )
            .unwrap();
        assert_ne!(a, b);
        assert_eq!(registry.diagnostics().providers, 2);
        assert_eq!(
            registry.unregister(ExtensionId(u64::MAX)),
            Err(ExtensionError::UnknownExtension)
        );
        registry.unregister(a).unwrap();
        assert_eq!(registry.diagnostics().providers, 1);
    }

    #[test]
    fn empty_registry_is_the_disabled_path() {
        let mut registry = TerrainRegistry::default();
        assert!(matches!(
            registry.admit(handle(1), false, &edits(Material::Air)),
            Admission::Proceed
        ));
        assert_eq!(
            registry.diagnostics().counters,
            ExtensionCounters::default()
        );
        assert!(registry.diagnostics().audit.is_empty());
    }

    #[test]
    fn allow_proceeds_and_audits_with_context() {
        let mut registry = TerrainRegistry::default();
        let probe = Probe::new("allow", CAP_TERRAIN_INTERCEPT);
        let id = registry
            .register(
                ExtensionManifest {
                    name: "allow".into(),
                    version: "1".into(),
                    capabilities: CAP_TERRAIN_INTERCEPT,
                },
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        let batch = edits(Material::Air);
        assert!(matches!(
            registry.admit(handle(4), true, &batch),
            Admission::Proceed
        ));
        assert_eq!(*probe.observed.lock().unwrap(), Some((handle(4), true, 1)));
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.consulted, 1);
        assert_eq!(diagnostics.counters.allowed, 1);
        assert_eq!(diagnostics.audit.len(), 1);
        assert_eq!(diagnostics.audit[0].sequence, 1);
        assert_eq!(diagnostics.audit[0].extension, id);
        assert_eq!(diagnostics.audit[0].outcome, AuditOutcome::Allowed);
    }

    #[test]
    fn deny_cancels_and_stops_consultation() {
        let mut registry = TerrainRegistry::default();
        let first = Probe::new("first", CAP_TERRAIN_INTERCEPT);
        first.deny.store(true, Ordering::Relaxed);
        let second = Probe::new("second", CAP_TERRAIN_INTERCEPT);
        registry
            .register(
                ExtensionManifest {
                    name: "first".into(),
                    version: "1".into(),
                    capabilities: CAP_TERRAIN_INTERCEPT,
                },
                Arc::clone(&first) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        registry
            .register(
                ExtensionManifest {
                    name: "second".into(),
                    version: "1".into(),
                    capabilities: CAP_TERRAIN_INTERCEPT,
                },
                Arc::clone(&second) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        assert!(matches!(
            registry.admit(handle(1), false, &edits(Material::Air)),
            Admission::Denied
        ));
        // Consultation stopped at the denying provider.
        assert_eq!(registry.diagnostics().counters.consulted, 1);
        assert_eq!(registry.diagnostics().counters.denied, 1);
        assert!(second.observed.lock().unwrap().is_none());
        let audit = &registry.diagnostics().audit[0];
        assert_eq!(audit.outcome, AuditOutcome::Denied);
        assert_eq!(audit.detail, "probe denial");
    }

    #[test]
    fn deny_beats_rewrite_in_either_order() {
        // Rewrite first, Deny second: Deny cancels.
        let mut registry = TerrainRegistry::default();
        let rewriter = Probe::new("rewriter", CAP_TERRAIN_INTERCEPT);
        *rewriter.rewrite.lock().unwrap() = Some(edits(Material::Stone));
        let denier = Probe::new("denier", CAP_TERRAIN_INTERCEPT);
        denier.deny.store(true, Ordering::Relaxed);
        for probe in [&rewriter, &denier] {
            registry
                .register(
                    ExtensionManifest {
                        name: probe.manifest.name.clone(),
                        version: "1".into(),
                        capabilities: CAP_TERRAIN_INTERCEPT,
                    },
                    Arc::clone(probe) as Arc<dyn TerrainProvider>,
                )
                .unwrap();
        }
        assert!(matches!(
            registry.admit(handle(1), false, &edits(Material::Air)),
            Admission::Denied
        ));
        // Deny second, Rewrite first in registration order is covered above;
        // reverse order: Deny first stops before the rewriter runs. Fresh
        // probes so observation state cannot leak between registries.
        let mut registry = TerrainRegistry::default();
        let denier = Probe::new("denier", CAP_TERRAIN_INTERCEPT);
        denier.deny.store(true, Ordering::Relaxed);
        let rewriter = Probe::new("rewriter", CAP_TERRAIN_INTERCEPT);
        *rewriter.rewrite.lock().unwrap() = Some(edits(Material::Stone));
        registry
            .register(
                ExtensionManifest {
                    name: "denier".into(),
                    version: "1".into(),
                    capabilities: CAP_TERRAIN_INTERCEPT,
                },
                Arc::clone(&denier) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        registry
            .register(
                ExtensionManifest {
                    name: "rewriter".into(),
                    version: "1".into(),
                    capabilities: CAP_TERRAIN_INTERCEPT,
                },
                Arc::clone(&rewriter) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        assert!(matches!(
            registry.admit(handle(1), false, &edits(Material::Air)),
            Admission::Denied
        ));
        assert!(rewriter.observed.lock().unwrap().is_none());
    }

    #[test]
    fn last_valid_rewrite_wins_and_replacement_flows() {
        let mut registry = TerrainRegistry::default();
        let first = Probe::new("first", CAP_TERRAIN_INTERCEPT);
        *first.rewrite.lock().unwrap() = Some(vec![([9, 9, 9], Material::Stone)]);
        let second = Probe::new("second", CAP_TERRAIN_INTERCEPT);
        *second.rewrite.lock().unwrap() = Some(vec![([8, 8, 8], Material::Air)]);
        for probe in [&first, &second] {
            registry
                .register(
                    ExtensionManifest {
                        name: probe.manifest.name.clone(),
                        version: "1".into(),
                        capabilities: CAP_TERRAIN_INTERCEPT,
                    },
                    Arc::clone(probe) as Arc<dyn TerrainProvider>,
                )
                .unwrap();
        }
        match registry.admit(handle(2), false, &edits(Material::Air)) {
            Admission::Rewrite(replacement) => {
                assert_eq!(replacement, vec![([8, 8, 8], Material::Air)]);
            }
            other => panic!("expected rewrite, got {other:?}"),
        }
        assert_eq!(registry.diagnostics().counters.rewritten, 2);
    }

    #[test]
    fn provider_without_capability_is_skipped_and_audited() {
        let mut registry = TerrainRegistry::default();
        let probe = Probe::new("observer", 0);
        registry
            .register(
                ExtensionManifest {
                    name: "observer".into(),
                    version: "1".into(),
                    capabilities: 0,
                },
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        assert!(matches!(
            registry.admit(handle(1), false, &edits(Material::Air)),
            Admission::Proceed
        ));
        // The ungranted provider never ran.
        assert!(probe.observed.lock().unwrap().is_none());
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.capability_skipped, 1);
        assert_eq!(diagnostics.counters.consulted, 1);
        assert_eq!(
            diagnostics.audit[0].outcome,
            AuditOutcome::CapabilitySkipped
        );
    }

    #[test]
    fn invalid_rewrites_are_audited_and_ignored() {
        let mut registry = TerrainRegistry::default();
        let empty = Probe::new("empty", CAP_TERRAIN_INTERCEPT);
        *empty.rewrite.lock().unwrap() = Some(Vec::new());
        let oversized = Probe::new("oversized", CAP_TERRAIN_INTERCEPT);
        *oversized.rewrite.lock().unwrap() =
            Some(vec![([0, 0, 0], Material::Air); MAX_PROVIDER_EDITS + 1]);
        for probe in [&empty, &oversized] {
            registry
                .register(
                    ExtensionManifest {
                        name: probe.manifest.name.clone(),
                        version: "1".into(),
                        capabilities: CAP_TERRAIN_INTERCEPT,
                    },
                    Arc::clone(probe) as Arc<dyn TerrainProvider>,
                )
                .unwrap();
        }
        assert!(matches!(
            registry.admit(handle(1), false, &edits(Material::Air)),
            Admission::Proceed
        ));
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.invalid_rewrite, 2);
        assert_eq!(diagnostics.counters.rewritten, 0);
        assert_eq!(diagnostics.audit.len(), 2);
        assert!(
            diagnostics
                .audit
                .iter()
                .all(|e| e.outcome == AuditOutcome::InvalidRewrite)
        );
    }

    #[test]
    fn audit_ring_is_bounded_and_keeps_newest() {
        let mut registry = TerrainRegistry::default();
        let probe = Probe::new("busy", CAP_TERRAIN_INTERCEPT);
        registry
            .register(
                ExtensionManifest {
                    name: "busy".into(),
                    version: "1".into(),
                    capabilities: CAP_TERRAIN_INTERCEPT,
                },
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        for _ in 0..(AUDIT_CAPACITY + 32) {
            registry.admit(handle(1), false, &edits(Material::Air));
        }
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.audit.len(), AUDIT_CAPACITY);
        assert_eq!(
            diagnostics.audit.first().unwrap().sequence,
            (AUDIT_CAPACITY + 32) as u64 - AUDIT_CAPACITY as u64 + 1
        );
        assert_eq!(
            diagnostics.audit.last().unwrap().sequence,
            (AUDIT_CAPACITY + 32) as u64
        );
    }

    #[test]
    fn revocation_stops_future_consultation() {
        let mut registry = TerrainRegistry::default();
        let probe = Probe::new("temp", CAP_TERRAIN_INTERCEPT);
        probe.deny.store(true, Ordering::Relaxed);
        let id = registry
            .register(
                ExtensionManifest {
                    name: "temp".into(),
                    version: "1".into(),
                    capabilities: CAP_TERRAIN_INTERCEPT,
                },
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        assert!(matches!(
            registry.admit(handle(1), false, &edits(Material::Air)),
            Admission::Denied
        ));
        registry.unregister(id).unwrap();
        assert!(matches!(
            registry.admit(handle(1), false, &edits(Material::Air)),
            Admission::Proceed
        ));
        assert_eq!(registry.diagnostics().providers, 0);
        assert_eq!(registry.diagnostics().counters.consulted, 1);
    }

    #[test]
    fn generation_is_visible_for_provider_side_scoping() {
        let mut registry = TerrainRegistry::default();
        let probe = Probe::new("gen", CAP_TERRAIN_INTERCEPT);
        // Provider-side policy: deny generation 0 only.
        probe.deny.store(true, Ordering::Relaxed);
        registry
            .register(
                ExtensionManifest {
                    name: "gen".into(),
                    version: "1".into(),
                    capabilities: CAP_TERRAIN_INTERCEPT,
                },
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        assert!(matches!(
            registry.admit(handle(0), false, &edits(Material::Air)),
            Admission::Denied
        ));
        probe.deny.store(false, Ordering::Relaxed);
        assert!(matches!(
            registry.admit(handle(1), false, &edits(Material::Air)),
            Admission::Proceed
        ));
        assert_eq!(*probe.observed.lock().unwrap(), Some((handle(1), false, 1)));
    }

    #[test]
    fn deny_reason_is_truncated_at_the_audit_bound() {
        let mut registry = TerrainRegistry::default();
        let probe = Probe::new("verbose", CAP_TERRAIN_INTERCEPT);
        probe.deny.store(true, Ordering::Relaxed);
        // The bound helper is asserted directly; the registry path pins
        // that a denial is audited with its (bounded) reason.
        let long = "x".repeat(MAX_REASON_LEN + 64);
        assert_eq!(bounded_reason(&long).chars().count(), MAX_REASON_LEN);
        registry
            .register(
                ExtensionManifest {
                    name: "verbose".into(),
                    version: "1".into(),
                    capabilities: CAP_TERRAIN_INTERCEPT,
                },
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        assert!(matches!(
            registry.admit(handle(1), false, &edits(Material::Air)),
            Admission::Denied
        ));
        let entry = registry.diagnostics().audit.into_iter().next().unwrap();
        assert_eq!(entry.detail, "probe denial");
        assert!(entry.detail.chars().count() <= MAX_REASON_LEN);
    }

    #[test]
    fn rewrite_at_the_exact_max_batch_size_is_valid() {
        let mut registry = TerrainRegistry::default();
        let probe = Probe::new("max", CAP_TERRAIN_INTERCEPT);
        *probe.rewrite.lock().unwrap() = Some(vec![([0, 0, 0], Material::Air); MAX_PROVIDER_EDITS]);
        registry
            .register(
                ExtensionManifest {
                    name: "max".into(),
                    version: "1".into(),
                    capabilities: CAP_TERRAIN_INTERCEPT,
                },
                Arc::clone(&probe) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        match registry.admit(handle(1), false, &edits(Material::Stone)) {
            Admission::Rewrite(replacement) => {
                assert_eq!(replacement.len(), MAX_PROVIDER_EDITS);
            }
            other => panic!("expected valid max rewrite, got {other:?}"),
        }
        assert_eq!(registry.diagnostics().counters.invalid_rewrite, 0);
    }

    #[test]
    fn valid_then_invalid_rewrite_keeps_the_last_valid_batch() {
        let mut registry = TerrainRegistry::default();
        let valid = Probe::new("valid", CAP_TERRAIN_INTERCEPT);
        *valid.rewrite.lock().unwrap() = Some(vec![([7, 7, 7], Material::Air)]);
        let invalid = Probe::new("invalid", CAP_TERRAIN_INTERCEPT);
        *invalid.rewrite.lock().unwrap() = Some(Vec::new());
        for probe in [&valid, &invalid] {
            registry
                .register(
                    ExtensionManifest {
                        name: probe.manifest.name.clone(),
                        version: "1".into(),
                        capabilities: CAP_TERRAIN_INTERCEPT,
                    },
                    Arc::clone(probe) as Arc<dyn TerrainProvider>,
                )
                .unwrap();
        }
        match registry.admit(handle(1), false, &edits(Material::Stone)) {
            Admission::Rewrite(replacement) => {
                assert_eq!(replacement, vec![([7, 7, 7], Material::Air)]);
            }
            other => panic!("expected last-valid rewrite, got {other:?}"),
        }
    }

    #[test]
    fn providers_observe_the_original_batch_not_earlier_rewrites() {
        let mut registry = TerrainRegistry::default();
        let rewriter = Probe::new("rewriter", CAP_TERRAIN_INTERCEPT);
        *rewriter.rewrite.lock().unwrap() = Some(vec![([1, 1, 1], Material::Stone)]);
        let observer = Probe::new("observer", CAP_TERRAIN_INTERCEPT);
        for probe in [&rewriter, &observer] {
            registry
                .register(
                    ExtensionManifest {
                        name: probe.manifest.name.clone(),
                        version: "1".into(),
                        capabilities: CAP_TERRAIN_INTERCEPT,
                    },
                    Arc::clone(probe) as Arc<dyn TerrainProvider>,
                )
                .unwrap();
        }
        let original = edits(Material::Air);
        assert!(matches!(
            registry.admit(handle(1), false, &original),
            Admission::Rewrite(_)
        ));
        // The second provider saw the ORIGINAL batch (position [1,2,3]),
        // not the first provider's rewrite ([1,1,1]).
        assert_eq!(*observer.last_edits.lock().unwrap(), original);
    }
}

/// EXT-3 (ADR-012): the command-provider registry state — boundary
/// capability check, Deny/Allow consultation, conflict recording and the
/// bounded audit ring — independent of the worlds funnel.
#[cfg(test)]
mod cmd_tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    struct CmdProbe {
        manifest: ExtensionManifest,
        deny: AtomicBool,
        consulted: AtomicBool,
    }
    impl CmdProbe {
        fn new(name: &str, capabilities: u32) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities,
                },
                deny: AtomicBool::new(false),
                consulted: AtomicBool::new(false),
            })
        }
    }
    impl CommandProvider for CmdProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn on_command(&self, _ctx: &CommandContext<'_>) -> CommandDecision<'_> {
            self.consulted.store(true, Ordering::Relaxed);
            if self.deny.load(Ordering::Relaxed) {
                CommandDecision::Deny {
                    reason: "probe denial",
                }
            } else {
                CommandDecision::Allow
            }
        }
    }
    fn ctx<'a>(name: &'a str) -> CommandContext<'a> {
        CommandContext {
            name,
            command: name,
            world: WorldHandle {
                id: WorldId(7),
                generation: 1,
            },
            player: None,
        }
    }

    #[test]
    fn default_command_registry_is_the_disabled_state() {
        let registry = CommandRegistry::default();
        let diagnostics = registry.diagnostics(0);
        assert_eq!(diagnostics.providers, 0);
        assert_eq!(diagnostics.counters, CommandCounters::default());
        assert!(diagnostics.audit.is_empty());
    }

    #[test]
    fn allow_denied_and_capability_skip_are_counted_and_audited() {
        let mut registry = CommandRegistry::default();
        let allow_probe = CmdProbe::new("allow", CAP_COMMAND_PROVIDE);
        let deny_probe = CmdProbe::new("deny", CAP_COMMAND_PROVIDE);
        deny_probe.deny.store(true, Ordering::Relaxed);
        let skip_probe = CmdProbe::new("skip", 0);
        let allow: Arc<dyn CommandProvider> = Arc::clone(&allow_probe) as Arc<dyn CommandProvider>;
        let deny: Arc<dyn CommandProvider> = Arc::clone(&deny_probe) as Arc<dyn CommandProvider>;
        let skip: Arc<dyn CommandProvider> = Arc::clone(&skip_probe) as Arc<dyn CommandProvider>;
        // EXT-4 D1: consult now carries the registry-minted provider id.
        assert!(matches!(
            registry.consult(&ctx("allow"), 1, &allow),
            CommandAdmission::Proceed
        ));
        assert!(matches!(
            registry.consult(&ctx("deny"), 2, &deny),
            CommandAdmission::Denied
        ));
        assert!(matches!(
            registry.consult(&ctx("skip"), 3, &skip),
            CommandAdmission::Proceed
        ));
        // The capability-less provider never ran.
        assert!(!skip_probe.consulted.load(Ordering::Relaxed));
        let diagnostics = registry.diagnostics(3);
        assert_eq!(diagnostics.counters.consulted, 3);
        assert_eq!(diagnostics.counters.allowed, 1);
        assert_eq!(diagnostics.counters.denied, 1);
        assert_eq!(diagnostics.counters.capability_skipped, 1);
        assert_eq!(diagnostics.audit.len(), 3);
        assert_eq!(diagnostics.audit[0].sequence, 1);
        assert_eq!(diagnostics.audit[0].name, "allow");
        assert_eq!(diagnostics.audit[0].outcome, CommandAuditOutcome::Allowed);
        assert_eq!(diagnostics.audit[1].outcome, CommandAuditOutcome::Denied);
        assert_eq!(diagnostics.audit[1].detail, "probe denial");
        assert_eq!(
            diagnostics.audit[2].outcome,
            CommandAuditOutcome::CapabilitySkipped
        );
    }

    #[test]
    fn deny_reason_is_bounded_like_the_terrain_ring() {
        // The shared bound helper is asserted directly at the exact char
        // boundary; the registry path pins that a denial is audited with
        // its bounded reason.
        let at_bound = "x".repeat(MAX_REASON_LEN);
        assert_eq!(bounded_reason(&at_bound).chars().count(), MAX_REASON_LEN);
        let over_bound = "x".repeat(MAX_REASON_LEN + 64);
        assert_eq!(bounded_reason(&over_bound).chars().count(), MAX_REASON_LEN);
        let mut registry = CommandRegistry::default();
        struct Verbose {
            manifest: ExtensionManifest,
            reason: String,
        }
        impl CommandProvider for Verbose {
            fn manifest(&self) -> &ExtensionManifest {
                &self.manifest
            }
            fn on_command(&self, _ctx: &CommandContext<'_>) -> CommandDecision<'_> {
                CommandDecision::Deny {
                    reason: &self.reason,
                }
            }
        }
        let provider: Arc<dyn CommandProvider> = Arc::new(Verbose {
            manifest: ExtensionManifest {
                name: "verbose".to_string(),
                version: "0.1.0".to_string(),
                capabilities: CAP_COMMAND_PROVIDE,
            },
            reason: "x".repeat(MAX_REASON_LEN + 64),
        }) as Arc<dyn CommandProvider>;
        assert!(matches!(
            registry.consult(&ctx("verbose"), 1, &provider),
            CommandAdmission::Denied
        ));
        let entry = registry.diagnostics(1).audit.into_iter().next().unwrap();
        assert_eq!(entry.detail.chars().count(), MAX_REASON_LEN);
    }

    #[test]
    fn conflict_records_counter_and_audit_entry() {
        let mut registry = CommandRegistry::default();
        registry.record_conflict("dup");
        registry.record_conflict("dup");
        let diagnostics = registry.diagnostics(0);
        assert_eq!(diagnostics.counters.conflicts, 2);
        assert_eq!(diagnostics.audit.len(), 2);
        assert!(
            diagnostics
                .audit
                .iter()
                .all(|e| e.outcome == CommandAuditOutcome::Conflict && e.name == "dup")
        );
        assert_eq!(
            diagnostics
                .audit
                .iter()
                .map(|e| e.detail.as_str())
                .collect::<Vec<_>>(),
            vec!["first registration wins"; 2]
        );
    }

    #[test]
    fn command_audit_ring_is_bounded_and_keeps_newest() {
        let mut registry = CommandRegistry::default();
        for index in 0..(AUDIT_CAPACITY + 32) {
            registry.record_conflict(&format!("n{index}"));
        }
        let diagnostics = registry.diagnostics(0);
        assert_eq!(diagnostics.audit.len(), AUDIT_CAPACITY);
        assert_eq!(
            diagnostics.audit.first().unwrap().sequence,
            (AUDIT_CAPACITY + 32) as u64 - AUDIT_CAPACITY as u64 + 1
        );
        assert_eq!(
            diagnostics.audit.last().unwrap().sequence,
            (AUDIT_CAPACITY + 32) as u64
        );
        assert_eq!(diagnostics.audit.first().unwrap().name, format!("n{}", 32));
    }
}

/// EXT-5 (ADR-012): registry-level witnesses for the tick-observer seam —
/// shared manifest validation, the exact cap boundary in both directions,
/// the disabled identity and per-pass counter semantics. Independent of
/// the worlds funnel and of the directory task (the Hub-level witnesses
/// live in `replication::tests::ext5_tests`).
#[cfg(test)]
mod tick_tests {
    use super::*;

    struct TickProbe {
        manifest: ExtensionManifest,
        contexts: std::sync::Mutex<Vec<TickContext>>,
    }
    impl TickProbe {
        fn new(name: &str) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities: 0,
                },
                contexts: std::sync::Mutex::new(Vec::new()),
            })
        }
        fn contexts(&self) -> Vec<TickContext> {
            self.contexts.lock().unwrap().clone()
        }
    }
    impl TickObserver for TickProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn on_tick(&self, ctx: &TickContext) {
            self.contexts.lock().unwrap().push(*ctx);
        }
    }

    fn manifest(name: &str) -> ExtensionManifest {
        ExtensionManifest {
            name: name.to_string(),
            version: "1".to_string(),
            capabilities: 0,
        }
    }
    fn ctx(world: WorldId) -> TickContext {
        TickContext {
            world,
            instance_present: true,
            members: 1,
            drops_pending: 0,
            sim_empty: true,
            egress_dispatched: true,
        }
    }

    #[test]
    fn ext5_registry_validates_manifests_like_the_provider_seams() {
        let registry = TickObserverRegistry::new();
        assert_eq!(
            registry.register(&manifest(""), TickProbe::new("e") as Arc<dyn TickObserver>),
            Err(ExtensionError::EmptyName)
        );
        assert_eq!(
            registry.register(
                &manifest(&"n".repeat(MAX_NAME_LEN + 1)),
                TickProbe::new("l") as Arc<dyn TickObserver>
            ),
            Err(ExtensionError::NameTooLong)
        );
        let mut empty_version = manifest("v");
        empty_version.version = String::new();
        assert_eq!(
            registry.register(
                &empty_version,
                TickProbe::new("ev") as Arc<dyn TickObserver>
            ),
            Err(ExtensionError::EmptyVersion)
        );
        let mut long_version = manifest("v");
        long_version.version = "v".repeat(MAX_VERSION_LEN + 1);
        assert_eq!(
            registry.register(&long_version, TickProbe::new("lv") as Arc<dyn TickObserver>),
            Err(ExtensionError::VersionTooLong)
        );
        // Nothing above was admitted: the disabled identity survives.
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.observers, 0);
        assert_eq!(diagnostics.passes_observed, 0);
        assert!(diagnostics.consults.is_empty());
    }

    #[test]
    fn ext5_observer_cap_boundary_is_exact_in_both_directions() {
        // W5 (registry level): the first MAX_TICK_OBSERVERS registrations
        // are admitted; the 9th fails closed with ObserverBudget.
        let registry = TickObserverRegistry::new();
        let probes: Vec<Arc<TickProbe>> = (0..MAX_TICK_OBSERVERS)
            .map(|index| TickProbe::new(&format!("p{index}")))
            .collect();
        for probe in &probes {
            registry
                .register(
                    &manifest(&probe.manifest.name),
                    Arc::clone(probe) as Arc<dyn TickObserver>,
                )
                .unwrap();
        }
        assert_eq!(
            registry.register(
                &manifest("overflow"),
                TickProbe::new("overflow") as Arc<dyn TickObserver>
            ),
            Err(ExtensionError::ObserverBudget)
        );
        // The rejected registration left the registry untouched.
        assert_eq!(registry.diagnostics().observers, MAX_TICK_OBSERVERS);
        // The first 8 fire (and only the 8 exist).
        registry.notify(&ctx(WorldId(3)));
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.passes_observed, 1);
        assert_eq!(diagnostics.consults, vec![1; MAX_TICK_OBSERVERS]);
        for probe in &probes {
            assert_eq!(probe.contexts().len(), 1);
        }
        // Manifest validation precedes the cap: at a full registry an
        // invalid manifest is rejected as invalid, not as budget.
        assert_eq!(
            registry.register(&manifest(""), TickProbe::new("e") as Arc<dyn TickObserver>),
            Err(ExtensionError::EmptyName)
        );
    }

    #[test]
    fn ext5_empty_registry_is_the_disabled_identity() {
        let registry = TickObserverRegistry::new();
        registry.notify(&ctx(WorldId(1)));
        registry.notify(&ctx(WorldId(2)));
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.observers, 0);
        assert_eq!(diagnostics.passes_observed, 0);
        assert!(diagnostics.consults.is_empty());
    }

    #[test]
    fn ext5_notify_counts_one_pass_and_one_consult_per_observer() {
        let registry = TickObserverRegistry::new();
        let first = TickProbe::new("first");
        let second = TickProbe::new("second");
        registry
            .register(
                &manifest("first"),
                Arc::clone(&first) as Arc<dyn TickObserver>,
            )
            .unwrap();
        registry
            .register(
                &manifest("second"),
                Arc::clone(&second) as Arc<dyn TickObserver>,
            )
            .unwrap();
        registry.notify(&ctx(WorldId(5)));
        registry.notify(&ctx(WorldId(5)));
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.observers, 2);
        assert_eq!(diagnostics.passes_observed, 2);
        assert_eq!(diagnostics.consults, vec![2, 2]);
        assert_eq!(first.contexts().len(), 2);
        assert_eq!(second.contexts().len(), 2);
        assert!(first.contexts().iter().all(|c| c.world == WorldId(5)));
    }
}
