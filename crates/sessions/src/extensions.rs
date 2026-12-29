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
    /// EXT-6a: the fork-provider registry is at
    /// [`MAX_FORK_PROVIDERS`]; the registration is rejected before
    /// insert and no lifecycle event is emitted (the EXT-4 D3
    /// terrain-budget pattern).
    ForkBudget,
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

/// EXT-6a (roadmap §EXT-6, frozen design notes P1): capability bits for the
/// fork-replacement seam — one bit per fork site F1..F16, laid out
/// additively over the existing mask (bit 0 = [`CAP_TERRAIN_INTERCEPT`],
/// bit 1 = [`CAP_COMMAND_PROVIDE`]). A `u32` has room for all 16 bits
/// (bits 2..17; EXT-6g2 appends F10b at bit 18), so no grouping is
/// needed; T2 wire exposure of the fork
/// bits is a later sub-slice (EXT-6h, the wire `granted` mask is u16).
pub const CAP_FORK_F1: u32 = 1 << 2;
pub const CAP_FORK_F2: u32 = 1 << 3;
pub const CAP_FORK_F3: u32 = 1 << 4;
pub const CAP_FORK_F4: u32 = 1 << 5;
pub const CAP_FORK_F5: u32 = 1 << 6;
pub const CAP_FORK_F6: u32 = 1 << 7;
pub const CAP_FORK_F7: u32 = 1 << 8;
pub const CAP_FORK_F8: u32 = 1 << 9;
pub const CAP_FORK_F9: u32 = 1 << 10;
pub const CAP_FORK_F10: u32 = 1 << 11;
pub const CAP_FORK_F11: u32 = 1 << 12;
pub const CAP_FORK_F12: u32 = 1 << 13;
/// The EXT-6a pilot: XP-orb attraction/movement/collection
/// (`replication/entities.rs` `sim_tick_experience_orbs`).
pub const CAP_FORK_F13: u32 = 1 << 14;
pub const CAP_FORK_F14: u32 = 1 << 15;
pub const CAP_FORK_F15: u32 = 1 << 16;
pub const CAP_FORK_F16: u32 = 1 << 17;
/// EXT-6g2 (the menu F10 row's player-side half, the frozen F10b split
/// decision of 2026-12-28): the PLAYER-side combat.rs lava/fire/burn
/// hazard block (`replication/combat.rs` `sim_tick_hazards` — lava 4.0 /
/// in_fire 1.0+ignite / `% 20` burn 1.0). The mob `tick_fire` site keeps
/// [`CAP_FORK_F10`]; this dedicated bit lets a provider claim the player
/// hazard replacement independently. Next free bit after F16's bit 17
/// (bits 2..18; the u32 manifest mask and the EXT-1/3 bits 0/1 untouched —
/// the wire `granted` mask exposure stays EXT-6h's job, P7).
pub const CAP_FORK_F10B: u32 = 1 << 18;

/// EXT-6a: hard cap on concurrently registered fork providers (mirrors the
/// [`MAX_TERRAIN_PROVIDERS`] cap precedent). The count is checked BEFORE
/// insert; the excess fails closed as [`ExtensionError::ForkBudget`] and
/// consumes no id and no lifecycle event.
pub const MAX_FORK_PROVIDERS: usize = 16;

/// EXT-6a P7: bound on the updates one [`ForkPayload::OrbUpdates`] may
/// carry — the orb batch ceiling (replication `MAX_ORBS`). An oversized
/// batch is a validation failure (Decline + audit), never a truncation.
pub const MAX_FORK_ORB_UPDATES: usize = 64;

/// EXT-6b P7: bound on the procs one [`ForkPayload::ThornsProcs`] may
/// carry — the F14 site visits exactly the six player equipment slots
/// (`runIterationOnEquipment` order, a player has no BODY/SADDLE slot), so
/// a seventh proc can never map to a slot: oversized, a validation failure
/// (Decline + audit), never a truncation.
pub const MAX_FORK_THORNS_PROCS: usize = 6;

/// EXT-6b P7: the vanilla air-supply domain an [`ForkPayload::Drowning`]
/// replacement may set. Upper bound = `Entity.getMaxAirSupply` 300
/// (`unz/net/minecraft/world/entity/Entity.java:3078-3080`; vanilla never
/// syncs air above it). Lower bound = the drowning clamp threshold −20
/// (`LivingEntity.shouldTakeDrowningDamage`: `air <= -20`,
/// `unz/net/minecraft/world/entity/LivingEntity.java:506-508`; the clamp
/// at `:444` keeps vanilla state from ever holding less). Outside the
/// domain is oversized → Decline + audit, never a clamp.
pub const MIN_FORK_AIR: i32 = -20;
pub const MAX_FORK_AIR: i32 = 300;

/// EXT-6c F7: the landing-surface class the F7 site's probe distinguishes
/// BEFORE the computation the provider replaces. The site probes the feet
/// block (`floor(y)`) and the block below it (`floor(y − 0.2)`,
/// `Entity.getOnPosLegacy`, `unz/net/minecraft/world/entity/Entity.java:1125-1127`)
/// and classifies with first-wins precedence hay → slime → bed:
/// HayBlock.fallOn applies the 0.2 modifier
/// (`unz/net/minecraft/world/level/block/HayBlock.java:18-20`),
/// SlimeBlock.fallOn the 0.0 modifier
/// (`unz/net/minecraft/world/level/block/SlimeBlock.java:16-19`), and a bed
/// pre-multiplies the fall by (1 − `fallDistanceReduction` 0.5) through the
/// default `Block.fallOn` (`unz/net/minecraft/world/level/block/Block.java:468-472`;
/// BED property `Blocks.java:286-290`). Anything else is [`FallLanding::Plain`]
/// (default modifier 1.0, no distance reduction).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallLanding {
    Plain,
    Hay,
    Slime,
    Bed,
}

/// EXT-6c F7: the immutable fall snapshot BEFORE the landing-block
/// modifier + `calculateFallDamage` computation the provider replaces
/// (`LivingEntity.causeFallDamage` → `calculateFallDamage`,
/// `unz/net/minecraft/world/entity/LivingEntity.java:1898-1926`,
/// `:1962-1974`). `landed_fall` is the fall distance at landing (before
/// any block modifier); `safe_fall_distance` the attribute value the
/// power subtracts (base 3.0, `Attributes.java:40`; Jump Boost ADD_VALUE
/// `1.0 × (amp + 1)`, `MobEffects.java:23`); `landing` the surface class
/// above. Built by the gameplay site ONLY when the registry is non-empty
/// (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FallInput {
    pub landed_fall: f64,
    pub safe_fall_distance: f64,
    pub landing: FallLanding,
}

/// The empty F7 snapshot: consult sites that are not F7 pass it in
/// `ForkContext::fall` (a const — zero allocation, the P8 empty path;
/// the [`EMPTY_AIR`] precedent).
pub(crate) const EMPTY_FALL: FallInput = FallInput {
    landed_fall: 0.0,
    safe_fall_distance: 0.0,
    landing: FallLanding::Plain,
};

/// EXT-6d F10: the immutable fire snapshot BEFORE the damage decision
/// the provider replaces (`Entity.baseTick` burn cadence + `Entity.lavaHurt`
/// lava damage). `fire_ticks` is the mob's remaining fire ticks AFTER this
/// tick's decrement (0 = burning ends); `lava` the in-lava trigger
/// (`Entity.baseTick` :586 `!isInLava()` gate + `LavaFluid.entityInside`
/// `Entity::lavaHurt`); `burn_hit` the `% 20 == 0 && !lava` cadence hit on
/// the PRE-decrement value (the vanilla burn-damage trigger). Built by the
/// mob site ONLY when the registry is non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FireInput {
    /// Remaining fire ticks after this tick's decrement.
    pub fire_ticks: i32,
    /// The mob is in lava this tick (the vanilla lava-damage trigger).
    pub lava: bool,
    /// The `% 20 == 0` burn-cadence hit (pre-decrement), the vanilla
    /// `Entity.baseTick` burn-damage trigger.
    pub burn_hit: bool,
}

/// The empty F10 snapshot: consult sites that are not F10 pass it in
/// `ForkContext::fire` (a const — zero allocation, the P8 empty path;
/// the [`EMPTY_FALL`] precedent).
pub(crate) const EMPTY_FIRE: FireInput = FireInput {
    fire_ticks: 0,
    lava: false,
    burn_hit: false,
};

/// EXT-6g2 F10b: the immutable PLAYER hazard snapshot BEFORE the lava/
/// fire/burn damage decision the provider replaces (`sim_tick_hazards`;
/// `Entity.baseTick` `% 20` burn, `LavaFluid.entityInside` lava ignite +
/// `Entity.lavaHurt` 4.0, `LivingEntity.hurtServer` IS_FIRE fire-
/// resistance gate). `fire_ticks` is the PRE-decrement remaining at the
/// consult point; `burn_hit` the `% 20 == 0` cadence hit on that value
/// (the vanilla burn trigger); `fire_res` the player's fire-resistance
/// effect (the engine-owned per-leg gate — vanilla
/// `LivingEntity.hurtServer` `IS_FIRE && FIRE_RESISTANCE` → no damage).
/// Built by the player hazard site ONLY when the registry is non-empty
/// (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HazardInput {
    /// The player's feet/body are in lava this tick.
    pub lava: bool,
    /// The player is standing in a fire block (`in_fire && !water`).
    pub in_fire: bool,
    /// The player is in water this tick (the in_fire leg's water guard).
    pub water: bool,
    /// Remaining fire ticks BEFORE this tick's decrement (0 = not burning).
    pub fire_ticks: i32,
    /// The `% 20 == 0` burn-cadence hit (pre-decrement).
    pub burn_hit: bool,
    /// The fire-resistance effect is active (the engine-owned gate).
    pub fire_res: bool,
}

/// The empty F10b snapshot: consult sites that are not the F10b player
/// hazard site pass it in `ForkContext::hazard` (a const — zero
/// allocation, the P8 empty path; the [`EMPTY_FIRE`] precedent).
pub(crate) const EMPTY_HAZARD: HazardInput = HazardInput {
    lava: false,
    in_fire: false,
    water: false,
    fire_ticks: 0,
    burn_hit: false,
    fire_res: false,
};

/// EXT-6e P7: bound on one [`ForkPayload::Knockback`] velocity component.
/// Vanilla knockback impulses stay far below it (`LivingEntity.knockback`
/// scales by `power × (1 − KNOCKBACK_RESISTANCE)`, powers ≤ ~4 for the
/// largest environmental pushes); an oversized component is a boundary
/// validation failure (Decline + audit), never a clamp.
pub const MAX_FORK_KNOCKBACK: f64 = 1.0e6;

/// EXT-6e F1: the immutable attacker-side melee snapshot BEFORE the
/// strength-scale computation the provider replaces (`Player.attack` →
/// `baseDamageScaleFactor`: `attribute × (0.2 + s² × 0.8)`,
/// `unz/net/minecraft/world/entity/player/Player.java:919-927,
/// :1168-1172`; `getAttackStrengthScale` clamps `(ticker + 0.5) / delay`
/// to [0, 1], `:1801-1803`). `attribute` is the pre-scale ATTACK_DAMAGE
/// (item base + equipment + effect contribution, `State::attack_attribute`);
/// `scale` the strength scale. Built by the F1 site ONLY when the registry
/// is non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeleeInput {
    pub attribute: f32,
    pub scale: f32,
}

/// EXT-6e F2: the immutable armor-absorption snapshot BEFORE the
/// `CombatRules.getDamageAfterAbsorb` computation the provider replaces
/// (`unz/net/minecraft/world/damagesource/CombatRules.java:20-44`:
/// `toughness = 2 + T/4`, `realArmor = clamp(A − d/toughness, A×0.2, 20)`,
/// fraction `realArmor/25`, weapon branch `modifyArmorEffectiveness`
/// clamped [0, 1]). `breach` is the weapon's ARMOR_EFFECTIVENESS delta
/// (`None` = no weapon item — the vanilla non-weapon branch); the
/// clamps stay engine-side in the vanilla computation. Built by the F2
/// site ONLY when the registry is non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArmorInput {
    pub damage: f32,
    pub armor: f32,
    pub toughness: f32,
    pub breach: Option<f32>,
}

/// EXT-6e F3: the immutable protection snapshot BEFORE the EPF computation
/// the provider replaces (`CombatRules.getDamageAfterMagicAbsorb`:
/// `clamp(epf, 0, 20)`, `damage × (1 − epf/25)`,
/// `unz/net/minecraft/world/damagesource/CombatRules.java:46-50`, consumed
/// at `LivingEntity.getDamageAfterMagicAbsorb`
/// `unz/net/minecraft/world/entity/LivingEntity.java:2058-2078`).
/// `epf` is the summed protection EPF before the clamp. Built by the F3
/// site ONLY when the registry is non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProtectionInput {
    pub damage: f32,
    pub epf: f32,
}

/// EXT-6e F4 (resistance stage): the immutable resistance snapshot BEFORE
/// the `MobEffects.RESISTANCE` computation the provider replaces
/// (`LivingEntity.getDamageAfterMagicAbsorb`: `absorbValue = (amp + 1) ×
/// 5`, `absorb = 25 − absorbValue`, `damage = max(damage × absorb / 25, 0)`,
/// `unz/net/minecraft/world/entity/LivingEntity.java:2038-2056`).
/// `amplifier` is the effect amplifier (`None` = no Resistance — the
/// vanilla identity path). Built by the F4 resistance site ONLY when the
/// registry is non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResistanceInput {
    pub damage: f32,
    pub amplifier: Option<u8>,
}

/// EXT-6e F4 (absorption stage): the immutable absorption snapshot BEFORE
/// the golden-apple absorption computation the provider replaces
/// (`LivingEntity.actuallyHurt`: `dmg = max(dmg − absorption, 0)`, pool
/// decremented by the paid part, `unz/net/minecraft/world/entity/
/// LivingEntity.java:2087-2106`). `absorption` is the victim's pool. Built
/// by the F4 absorption site ONLY when the registry is non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AbsorptionInput {
    pub damage: f32,
    pub absorption: f32,
}

/// EXT-6e F5: the immutable damage-event snapshot BEFORE the difficulty-
/// scaled amount enters the player hurt chain (`Player.hurtServer`:
/// `scalesWithDifficulty` → PEACEFUL 0 / EASY `min(d/2 + 1, d)` / HARD
/// `d × 3/2`, `unz/net/minecraft/world/entity/player/Player.java:689-699`;
/// `DamageSource.scalesWithDifficulty` + `DamageScaling`,
/// `unz/net/minecraft/world/damagesource/DamageSource.java:100-116`).
/// `damage` is the amount the callers already difficulty-scaled (SmolMC
/// applies `GameRules.scale_damage` at each `scalesWithDifficulty` caller —
/// the scaling itself stays engine-owned; the fork replaces the amount
/// entering the chain). `causing` 0 = no causing entity. Built by the F5
/// site ONLY when the registry is non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageEventInput {
    pub damage: f32,
    pub damage_type: i32,
    pub causing: i32,
}

/// EXT-6e F15: the immutable knockback snapshot BEFORE the victim's
/// post-hit motion computation the provider replaces (`dealDefaultKnockback`
/// power `0.4000000059604645` + `causeExtraKnockback` +
/// `LivingEntity.knockback` resistance scaling and the
/// `(x/2 − vec.x, onGround ? min(0.4, y/2 + power) : y, z/2 − vec.z)`
/// motion, `unz/net/minecraft/world/entity/LivingEntity.java:1380-1400,
/// :1748-1763, :2901-2907`). `velocity` is the victim's current
/// post-travel deltaMovement; `source_pos` the attacker's (x, z) (None =
/// the vanilla no-knockback gate already rejected the hit); `on_ground`
/// the victim's grounded flag; `extra` the enchantment Knockback
/// `([dir_x, dir_z], power)` pair (None = none); `golem_push` the Iron
/// Golem vertical push; `sonic_push` the Sonic Boom unit vector (None =
/// none). Built by the F15 site ONLY when the registry is non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KnockbackInput {
    pub velocity: [f64; 3],
    pub source_pos: Option<[f64; 2]>,
    pub on_ground: bool,
    /// The enchantment Knockback pair: the `([sin, -cos]`-of-yaw direction,
    /// the f32 power) — vanilla's `getKnockback` is a float
    /// (`LivingEntity.java:1676-1685`).
    pub extra: Option<([f64; 2], f32)>,
    pub golem_push: bool,
    pub sonic_push: Option<[f64; 3]>,
}

/// EXT-6e: the bundled per-fork damage-chain snapshots. One
/// [`ForkContext`] field carries every stage input; each site fills ONLY
/// its own sub-snapshot and leaves the rest at the empty defaults (a
/// const — zero allocation, the P8 empty path; the [`EMPTY_FIRE`]
/// precedent). The bundle keeps the mechanical growth at the existing
/// F13/F14/F9/F7/F10 sites to one line each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageInput {
    pub melee: MeleeInput,
    pub armor: ArmorInput,
    pub protection: ProtectionInput,
    pub resistance: ResistanceInput,
    pub absorption: AbsorptionInput,
    pub event: DamageEventInput,
    pub knockback: KnockbackInput,
}

/// The empty damage-chain snapshot: consult sites that are not part of the
/// EXT-6e chain pass it in `ForkContext::damage`.
pub(crate) const EMPTY_DAMAGE: DamageInput = DamageInput {
    melee: MeleeInput {
        attribute: 0.0,
        scale: 0.0,
    },
    armor: ArmorInput {
        damage: 0.0,
        armor: 0.0,
        toughness: 0.0,
        breach: None,
    },
    protection: ProtectionInput {
        damage: 0.0,
        epf: 0.0,
    },
    resistance: ResistanceInput {
        damage: 0.0,
        amplifier: None,
    },
    absorption: AbsorptionInput {
        damage: 0.0,
        absorption: 0.0,
    },
    event: DamageEventInput {
        damage: 0.0,
        damage_type: 0,
        causing: 0,
    },
    knockback: KnockbackInput {
        velocity: [0.0; 3],
        source_pos: None,
        on_ground: false,
        extra: None,
        golem_push: false,
        sonic_push: None,
    },
};

/// EXT-6f F11: the immutable equipment-durability snapshot BEFORE the
/// `(int)max(1, damage / 4)` cost + `ItemStack.hurtAndBreak` →
/// `processDurabilityChange` (Unbreaking) wear computation the provider
/// replaces (`LivingEntity.doHurtEquipment`,
/// `unz/net/minecraft/world/entity/LivingEntity.java:2006-2023`: the
/// `damage > 0` gate, the per-slot `damageOnHurt && isDamageableItem &&
/// canBeHurtBy` gates and `hurtAndBreak(durabilityDamage)`;
/// `ItemStack.java:458-468` `processDurabilityChange` →
/// `EnchantmentHelper.processDurabilityChange`
/// (`EnchantmentHelper.java`) → `RemoveBinomial.process`
/// (`RemoveBinomial.java:15-34`: per-unit skip at probability `p`, the
/// `unbreaking.json` fraction — armor branch `2 + 2(L−1)` over
/// `10 + 5(L−1)`, tool branch `1 + 1(L−1)` over `2 + 1(L−1)`, both over
/// `data/minecraft/enchantment/unbreaking.json`)). `damage` is the hit
/// damage the wear derives from; `type_id` the damage-type registry id the
/// `canBeHurtBy` gate reads; `slots` the number of armor slots this event
/// visits (4 for the `5..9` armor range, 1 for the helmet-only `5..6`).
/// The per-slot gates and the break detection stay engine-owned (the F5
/// invulnerability-gate / F13 despawn-path precedents); Mending is NOT part
/// of this computation — `mending.json` carries `repair_with_xp` (multiply
/// 2.0, `unz/data/minecraft/enchantment/mending.json`), a separate XP
/// repair path the engine owns. Built by the F11 site ONLY when the
/// registry is non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DurabilityInput {
    /// The hit damage the equipment wear derives from.
    pub damage: f32,
    /// The damage-type registry id (the `canBeHurtBy` gate input).
    pub type_id: i32,
    /// Armor slots this event visits (4 = armor range, 1 = helmet only).
    pub slots: usize,
}

/// The empty F11 snapshot: consult sites that are not F11 pass it in
/// `ForkContext::durability` (a const — zero allocation, the P8 empty path;
/// the [`EMPTY_FIRE`] precedent).
pub(crate) const EMPTY_DURABILITY: DurabilityInput = DurabilityInput {
    damage: 0.0,
    type_id: 0,
    slots: 0,
};

/// EXT-6f P7: bound on the per-slot wear an [`ForkPayload::Durability`]
/// replacement may carry. The vanilla domain is the `ItemStack.
/// hurtAndBreak` int (`LivingEntity.java:2008` `(int) Math.max(1.0F,
/// damage / 4.0F)`), but the engine's wear port narrows to `u16`
/// (`protocol-777/src/items.rs` `Item::wear`, the [`ThornsProc`] wear
/// domain); above it a replacement is a boundary validation failure
/// (Decline + audit), never a clamp. Negative wear would heal a stack
/// (damage below zero) — outside the fork's semantics; also Decline + audit.
pub const MAX_FORK_DURABILITY_WEAR: i32 = u16::MAX as i32;

/// EXT-6f P4: the typed F11 equipment-durability replacement for one wear
/// event. The provider owns the replaced computation — the
/// `(int)max(1, damage / 4)` cost AND the Unbreaking `RemoveBinomial`
/// result (`process_durability`) — for every slot the vanilla gates pass:
/// `wear` replaces the per-slot wear amount (engine-owned gates stay: the
/// per-slot `damage_on_hurt` + `can_be_hurt_by` checks, the break
/// detection, the `BROKE_ARMOR` bits and the changed notification — the
/// F5 gate / F13 despawn-path precedents). When a replacement applies, the
/// Unbreaking roll is skipped for the event (the provider owns the replaced
/// computation; the `enchant.rs` `process_durability` citation in the menu
/// row is the subsumed computation, not a second consult site — the frozen
/// single-consult-per-fork rule). Boundary validation: `wear` must be
/// `0..=MAX_FORK_DURABILITY_WEAR`; the payload is a single fixed-size
/// struct (no batch, no cap — the [`FireDamageUpdate`] precedent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DurabilityUpdate {
    /// Replacement wear for every gated slot (`0..=u16::MAX`; `0` = no
    /// wear this event — `Item::wear` short-circuits on 0, the
    /// [`ThornsProc`] wear precedent).
    pub wear: i32,
}

/// EXT-6f F12: the immutable mining snapshot BEFORE the destroy-progress
/// computation the provider replaces (`BlockStateBase.getDestroyProgress` →
/// `Block.getDestroyProgress` = `Player.getDestroySpeed / hardness /
/// (hasCorrectToolForDrops ? 30 : 100)`; `Player.getDestroySpeed`,
/// `unz/net/minecraft/world/entity/player/Player.java:591-619`: the
/// Efficiency `MINING_EFFICIENCY` add only while the item speed is above
/// 1.0, the dig-speed (`hasDigSpeed`) `1 + (amp + 1) × 0.2` multiply, the
/// MINING_FATIGUE `0.3^(amp + 1)` multiply, the airborne `/ 5` penalty;
/// `unz/net/minecraft/server/level/ServerPlayerGameMode.java:158,222,250`
/// consumes the progress). `speed` is the base item speed (the
/// `Tool.getMiningSpeed` rule match, 1.0 without a tool); `efficiency` the
/// MINING_EFFICIENCY contribution; `dig_speed`/`fatigue` the effect
/// amplifiers (None = absent); `correct` the `hasCorrectToolForDrops`
/// divisor selector. Built by the F12 site ONLY when the registry is
/// non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiningInput {
    /// Base item speed (`Tool.getMiningSpeed`; 1.0 without a tool).
    pub speed: f32,
    /// The block hardness (`< 0` = unbreakable — the vanilla 0-progress
    /// guard the site keeps before the consult).
    pub hardness: f32,
    /// `hasCorrectToolForDrops` (the 30/100 divisor selector).
    pub correct: bool,
    /// The player is on the ground (the airborne `/ 5` penalty gate).
    pub grounded: bool,
    /// The dig-speed amplifier (Haste / Conduit Power max,
    /// `MobEffectUtil.getDigSpeedAmplification`; None = no dig speed).
    pub dig_speed: Option<u8>,
    /// The MINING_FATIGUE amplifier (None = none).
    pub fatigue: Option<u8>,
    /// The MINING_EFFICIENCY contribution (vanilla adds it only while the
    /// base speed is above 1.0).
    pub efficiency: f32,
}

/// The empty F12 snapshot: consult sites that are not F12 pass it in
/// `ForkContext::mining` (a const — zero allocation, the P8 empty path;
/// the [`EMPTY_FIRE`] precedent).
pub(crate) const EMPTY_MINING: MiningInput = MiningInput {
    speed: 0.0,
    hardness: 0.0,
    correct: false,
    grounded: false,
    dig_speed: None,
    fatigue: None,
    efficiency: 0.0,
};

/// EXT-6f P7: bound on one [`ForkPayload::MiningSpeed`] replacement
/// progress. The largest vanilla combination stays far below it (fastest
/// tool speed × Efficiency V × Haste II × correct-tool 30 divisor over the
/// softest hardness); an oversized or non-finite progress is a boundary
/// validation failure (Decline + audit), never a clamp. Negative progress
/// would make the block unbreakable through a "speed" replacement —
/// outside the fork's semantics; also Decline + audit.
pub const MAX_FORK_MINING_PROGRESS: f32 = 1.0e6;

/// EXT-6f P4: the typed F12 mining-progress replacement for one consult.
/// The provider owns the replaced computation — the whole
/// `getDestroySpeed / hardness / divisor` chain (the speed multiplies,
/// the airborne penalty and the 30/100 harvest divisor included):
/// `progress` replaces this block's per-tick destroy progress. Engine-
/// owned mechanisms stay (the F13 despawn-path / F7 death-attribution
/// precedents): the hardness < 0 unbreakable guard (a replaced progress on
/// an unbreakable block never runs — the site returns 0 before the
/// consult), the `>= 1.0` insta-mine / `>= 0.7` stop thresholds and the
/// stage broadcast at the callers, and the correct-tool loot gate. Boundary
/// validation: `progress` must be finite and `0.0..=MAX_FORK_MINING_PROGRESS`;
/// the payload is a single fixed-size struct (no batch, no cap — the
/// [`FireDamageUpdate`] precedent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiningSpeedUpdate {
    /// Replacement per-tick destroy progress (finite,
    /// `0.0..=MAX_FORK_MINING_PROGRESS`).
    pub progress: f32,
}

/// EXT-6g F8: the immutable hunger snapshot BEFORE the `FoodData.tick` +
/// `ServerPlayer.tickRegeneration` computation the provider replaces
/// (`unz/net/minecraft/world/food/FoodData.java:35-79`: the strict `> 4.0`
/// drain — saturation first, food only when `difficulty != PEACEFUL`; the
/// natural-regeneration heal branches at timers 10/80; the starvation
/// branch at timer 80 with the `health > 10 || HARD || (health > 1 &&
/// NORMAL)` gate; and `unz/net/minecraft/server/level/ServerPlayer.java:844-863`
/// `tickRegeneration`: the Peaceful + NATURAL_HEALTH_REGENERATION heals at
/// `% 20` / `% 10`). `food`/`saturation`/`exhaustion`/`food_timer` are the
/// pre-tick values; `health` the pre-tick health; `difficulty` the
/// difficulty read the interlock uses (0 peaceful, 1 easy, 2 normal, 3
/// hard); `natural_regeneration` the gamerule; `hurt` the vanilla
/// `player.isHurt()` state the heal branches gate on. Built by the F8 site
/// ONLY when the registry is non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HungerInput {
    pub food: i32,
    pub saturation: f32,
    pub exhaustion: f32,
    pub food_timer: i32,
    pub health: f32,
    pub difficulty: u8,
    pub natural_regeneration: bool,
    pub hurt: bool,
}

/// The empty F8 snapshot: consult sites that are not F8 pass it in
/// `ForkContext::hunger` (a const — zero allocation, the P8 empty path;
/// the [`EMPTY_MINING`] precedent).
pub(crate) const EMPTY_HUNGER: HungerInput = HungerInput {
    food: 0,
    saturation: 0.0,
    exhaustion: 0.0,
    food_timer: 0,
    health: 0.0,
    difficulty: 0,
    natural_regeneration: false,
    hurt: false,
};

/// EXT-6g F16: the immutable generated-catalog snapshot BEFORE the
/// damage-type exhaustion read the provider replaces — the single engine
/// consult where the generated table (`damage_catalog.rs:77`
/// `DAMAGE_TYPES[51]`, generated by `scripts/generate_damage_catalog.py`
/// from `unz/data/minecraft/damage_type/*.json` +
/// `unz/data/minecraft/tags/damage_type/*.json`) enters the hunger chain:
/// `Player.actuallyHurt` → `causeFoodExhaustion(source.getFoodExhaustion())`
/// (`unz/net/minecraft/world/entity/player/Player.java:756, :1548-1551` →
/// `FoodData.addExhaustion`, `FoodData.java:96-98`). `type_id` the damage
/// registry id; `exhaustion` the catalog value the site reads (0.0 for an
/// id the catalog does not know — the `map_or(0.)` default). Built by the
/// F16 site ONLY when the registry is non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CatalogInput {
    pub type_id: i32,
    pub exhaustion: f32,
}

/// The empty F16 snapshot: consult sites that are not F16 pass it in
/// `ForkContext::catalog` (a const — zero allocation, the P8 empty path;
/// the [`EMPTY_MINING`] precedent).
pub(crate) const EMPTY_CATALOG: CatalogInput = CatalogInput {
    type_id: 0,
    exhaustion: 0.0,
};

/// EXT-6g P4: the typed F8 hunger replacement for one `FoodData.tick`
/// consult. The provider owns the replaced computation — the strict `> 4.0`
/// drain, the natural-regeneration heal branches and the starvation branch
/// of `FoodData.tick` (`unz/net/minecraft/world/food/FoodData.java:35-79`)
/// plus the Peaceful `tickRegeneration` heals (`ServerPlayer.java:844-863`):
/// `health_delta` heals this tick (site clamps to `max_health`),
/// `food_delta`/`saturation_delta`/`exhaustion_delta` move the three food
/// values (site clamps: food `0..=20`, saturation `0..=food`, exhaustion
/// `0..=40` — the vanilla `FoodData.add`/`addExhaustion`/drain domains),
/// `food_timer` replaces the regen/starvation timer and `starve` the
/// starvation damage the tick returns. Engine-owned mechanisms stay (the
/// F13 despawn-path / F9 damage-type precedents): the starvation damage
/// application (`apply_survival_damage` with the engine `starve` damage
/// type — no_knockback/bypasses_effects gating), the SetHealth cadence
/// (`food_sync`), the exhaustion ACCUMULATION sources (sprint/swim/mine/
/// combat — engine inputs to the snapshot) and the death path. Boundary
/// validation: `health_delta`/`starve` finite and non-negative (a negative
/// "heal" would damage through the hurt path — outside a hunger fork's
/// semantics; the [`FallDamageUpdate`] discipline); `saturation_delta`/
/// `exhaustion_delta` finite; `food_timer` non-negative; `food_delta` any
/// `i32` (the site clamps to the vanilla `0..=20` domain — the drain's
/// `Math.max(food - 1, 0)` semantics); the payload is a single fixed-size
/// struct (no batch, no cap — the [`DrowningUpdate`] precedent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HungerUpdate {
    /// Heal for this tick (finite, `>= 0`; site clamps to `max_health`).
    pub health_delta: f32,
    /// Food-level change (site clamps to `0..=20`).
    pub food_delta: i32,
    /// Saturation change (finite; site clamps to `0..=food`).
    pub saturation_delta: f32,
    /// Exhaustion change (finite; site clamps to `0..=40`).
    pub exhaustion_delta: f32,
    /// Replacement regen/starvation timer (non-negative).
    pub food_timer: i32,
    /// Starvation damage this tick (finite, `>= 0`; the engine applies it
    /// through the `starve` damage type).
    pub starve: f32,
}

/// EXT-6g P4: the typed F16 generated-catalog replacement for one
/// damage-type exhaustion read. SCOPE RECONCILIATION (menu §E F16 deferral
/// "silent tag rewrite" vs the frozen design's "generated-table consult;
/// included last, not excluded"): the menu's F16 seam is the generated
/// table (`damage_catalog.rs:77`), and this fork replaces the catalog
/// value the single engine consult consumes — the `exhaustion` field read
/// at the `causeFoodExhaustion` site (`Player.java:756, :1548-1551`).
/// `exhaustion` replaces it for this hit (the site's `> 0.` gate and the
/// `FoodData.addExhaustion` 40-cap stay engine-owned — the vanilla
/// `causeFoodExhaustion` guards). DEFERRED (the menu §E deferral reason,
/// recorded here as the scope boundary): tag-membership rewrites — every
/// `TAG_*` consumer (bypass gates, fire resistance, aggro/panic, death
/// messages, `can_be_hurt_by`) keeps the generated table engine-owned; no
/// silent behaviour rewrite elsewhere. Boundary validation: `exhaustion`
/// finite and non-negative (a negative value would restore hunger through
/// the drain — outside a damage-catalog fork's semantics; the
/// [`FallDamageUpdate`] discipline); the payload is a single fixed-size
/// struct (no batch, no cap — the [`DrowningUpdate`] precedent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageTypeOverride {
    /// Replacement catalog exhaustion for this read (finite, `>= 0`).
    pub exhaustion: f32,
}

/// EXT-6g2 F10b P4: the typed PLAYER hazard damage replacement for one
/// `sim_tick_hazards` tick. SCOPE DECISION (documented per the frozen
/// follow-up decision): the payload replaces the WHOLE hazard damage
/// decision — all three legs — for this tick, one leg at a time:
/// `lava` replaces the lava leg's 4.0 (`Entity.lavaHurt`,
/// `unz/net/minecraft/world/entity/Entity.java:666-682` via
/// `LavaFluid.entityInside`
/// `unz/net/minecraft/world/level/material/LavaFluid.java:119-123`),
/// `in_fire` replaces the fire-block leg's 1.0 (`BaseFireBlock`
/// `entityInside`), `burn` replaces the `% 20 == 0` burn leg's 1.0
/// (`Entity.baseTick`, `Entity.java:582-592`). A `None` leg means NO
/// damage for that leg this tick (the vanilla leg is skipped, never
/// zero-pushed — the F10 mob-site `accepts_damage > 0.0` discipline);
/// a `Some(d)` leg pushes `d` with the ENGINE-OWNED damage-type catalog
/// id (lava / in_fire / on_fire — the F16 surface and the F9 damage-type
/// precedent), armor flag and sound of the vanilla leg.
/// Engine-owned mechanisms stay (the F13 despawn-path / F9 damage-type /
/// F10 fire-state precedents): the `fire_ticks` bookkeeping (the
/// in_fire ignite `max(160)`, the `% 20` per-tick decrement, the
/// exit-tick re-ignite `max(300)` sweep), the rain extinguish, the
/// fire-resistance per-leg gate (the consult itself is guarded by
/// `!fire_res` — vanilla `LivingEntity.hurtServer`
/// `IS_FIRE && FIRE_RESISTANCE` → no damage,
/// `LivingEntity.java:1259`) and the hurt path. Boundary validation:
/// every `Some` leg must be finite and non-negative (a negative
/// "damage" would heal through the damage path — outside a damage
/// fork's semantics; the [`FallDamageUpdate`] discipline); the payload
/// is a single fixed-size struct (no batch, no cap — the
/// [`DrowningUpdate`] precedent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HazardFireDamageUpdate {
    /// Lava-leg damage this tick (`None` = no lava damage).
    pub lava: Option<f32>,
    /// Fire-block-leg damage this tick (`None` = no in_fire damage).
    pub in_fire: Option<f32>,
    /// Burn-cadence-leg damage this tick (`None` = no burn damage).
    pub burn: Option<f32>,
}

/// EXT-6a: fork-site identity (menu §A inventory). F13 = XP orbs (the
/// pilot); the remaining ids are reserved for the later sub-slices (menu
/// §E ordering) — additive, no renumbering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ForkId {
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    F13,
    F14,
    F15,
    F16,
    /// EXT-6g2: the menu F10 row's player-side half (the frozen F10b
    /// split decision of 2026-12-28) — the player lava/fire/burn hazard
    /// block. Additive after F16; no renumbering (the EXT-6a discipline).
    F10B,
}

/// All 17 fork ids in scan order (registration conflict checks iterate
/// it). F10b appends last: the dense id/index ↔ bit layout invariant
/// (`ext6a_fork_bit_layout_is_additive_and_exact`) keeps holding —
/// index 17 ↔ bit 18.
pub const FORK_IDS: [ForkId; 17] = [
    ForkId::F1,
    ForkId::F2,
    ForkId::F3,
    ForkId::F4,
    ForkId::F5,
    ForkId::F6,
    ForkId::F7,
    ForkId::F8,
    ForkId::F9,
    ForkId::F10,
    ForkId::F11,
    ForkId::F12,
    ForkId::F13,
    ForkId::F14,
    ForkId::F15,
    ForkId::F16,
    ForkId::F10B,
];

impl ForkId {
    /// The capability bit granting this fork (bits 2..18 of the manifest
    /// mask, additive over the EXT-1/EXT-3 bits).
    pub const fn capability(self) -> u32 {
        match self {
            ForkId::F1 => CAP_FORK_F1,
            ForkId::F2 => CAP_FORK_F2,
            ForkId::F3 => CAP_FORK_F3,
            ForkId::F4 => CAP_FORK_F4,
            ForkId::F5 => CAP_FORK_F5,
            ForkId::F6 => CAP_FORK_F6,
            ForkId::F7 => CAP_FORK_F7,
            ForkId::F8 => CAP_FORK_F8,
            ForkId::F9 => CAP_FORK_F9,
            ForkId::F10 => CAP_FORK_F10,
            ForkId::F11 => CAP_FORK_F11,
            ForkId::F12 => CAP_FORK_F12,
            ForkId::F13 => CAP_FORK_F13,
            ForkId::F14 => CAP_FORK_F14,
            ForkId::F15 => CAP_FORK_F15,
            ForkId::F16 => CAP_FORK_F16,
            ForkId::F10B => CAP_FORK_F10B,
        }
    }
    /// Stable 1-based index for audit storage (F1 = 1 .. F16 = 16,
    /// F10B = 17).
    pub const fn index(self) -> u8 {
        match self {
            ForkId::F1 => 1,
            ForkId::F2 => 2,
            ForkId::F3 => 3,
            ForkId::F4 => 4,
            ForkId::F5 => 5,
            ForkId::F6 => 6,
            ForkId::F7 => 7,
            ForkId::F8 => 8,
            ForkId::F9 => 9,
            ForkId::F10 => 10,
            ForkId::F11 => 11,
            ForkId::F12 => 12,
            ForkId::F13 => 13,
            ForkId::F14 => 14,
            ForkId::F15 => 15,
            ForkId::F16 => 16,
            ForkId::F10B => 17,
        }
    }
}

/// EXT-6a P4: immutable input snapshot for one F13 consult — the orb batch
/// BEFORE the computation the provider replaces. Built by the replication
/// directory task ONLY when the registry is non-empty (P8: zero allocation
/// on the empty path). LIMIT: the menu site holds no instance id
/// (`InstanceDir` is instance-agnostic), so the context carries the fork
/// id + batch only; later slices widen it where their site has one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbInput {
    pub id: i32,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    /// The orb's `age` at snapshot time (before this tick's increment).
    pub lifetime: i32,
}

/// EXT-6b F14: one immutable per-slot snapshot of the victim's Thorns
/// equipment BEFORE the computation the provider replaces — the site
/// visits the six player equipment slots in `EquipmentSlot.VALUES` order
/// (`unz/net/minecraft/world/entity/EquipmentSlot.java:13`, the site's
/// `slots` array), one entry per slot. `slot` is the inventory slot index
/// the site visits; `level` is the stack's `minecraft:thorns` level
/// (`thorns.json` registry index 39; 0 = no Thorns on that stack). Built
/// by the combat directory ONLY when the registry is non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThornsInput {
    pub slot: usize,
    pub level: u8,
}

/// EXT-6b F9: the immutable air-supply snapshot BEFORE the drowning/air
/// computation the provider replaces (`LivingEntity.baseTick` eye-in-water
/// branch, `unz/net/minecraft/world/entity/LivingEntity.java:438-456`).
/// `air` is the current supply; `in_water_eye` the eye-in-water flag;
/// `water_breathing` `MobEffectUtil.hasWaterBreathing`
/// (`unz/net/minecraft/world/effect/MobEffectUtil.java:48-50`);
/// `oxygen_bonus` the helmet Respiration bonus read by
/// `decreaseAirSupply` (`LivingEntity.java:596-607`). Built by the combat
/// directory ONLY when the registry is non-empty (P8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirInput {
    pub air: i32,
    pub in_water_eye: bool,
    pub water_breathing: bool,
    pub oxygen_bonus: f32,
}

/// The empty F9 snapshot: consult sites that are not F9 pass it in
/// `ForkContext::air` (a const — zero allocation, the P8 empty path).
pub(crate) const EMPTY_AIR: AirInput = AirInput {
    air: 0,
    in_water_eye: false,
    water_breathing: false,
    oxygen_bonus: 0.0,
};

/// EXT-6a: the immutable consultation context. No `&mut` engine state
/// crosses the callback (P7, the EXT-5 D4 pattern). EXT-6b grows the
/// per-fork input snapshots additively (the design-notes "immutable typed
/// input snapshot per fork"): `thorns` carries the F14 batch (empty for
/// every other fork), `air` the F9 single snapshot (the [`EMPTY_AIR`]
/// const for every other fork). EXT-6c grows `fall` the same way: the F7
/// landing snapshot (the [`EMPTY_FALL`] const for every other fork).
/// EXT-6d grows `fire` the same way: the F10 fire snapshot (the
/// [`EMPTY_FIRE`] const for every other fork). EXT-6e grows `damage` the
/// same way: the bundled damage-chain snapshots (the [`EMPTY_DAMAGE`]
/// const for every other fork). EXT-6f grows `durability` + `mining` the
/// same way: the F11 equipment-durability snapshot (the
/// [`EMPTY_DURABILITY`] const) and the F12 mining snapshot (the
/// [`EMPTY_MINING`] const) for every other fork. EXT-6g grows `hunger` +
/// `catalog` the same way: the F8 hunger snapshot (the [`EMPTY_HUNGER`]
/// const) and the F16 generated-catalog snapshot (the [`EMPTY_CATALOG`]
/// const) for every other fork. EXT-6g2 grows `hazard` the same way: the
/// F10b player-hazard snapshot (the [`EMPTY_HAZARD`] const) for every
/// other fork — mechanical context growth only (the ext6g2 witnesses pin
/// the untouched sites). The F13 pilot's `orbs` slice is untouched.
#[derive(Clone, Copy, Debug)]
pub struct ForkContext<'a> {
    pub fork: ForkId,
    pub orbs: &'a [OrbInput],
    pub thorns: &'a [ThornsInput],
    pub air: &'a AirInput,
    pub fall: &'a FallInput,
    pub fire: &'a FireInput,
    pub hazard: &'a HazardInput,
    pub damage: &'a DamageInput,
    pub durability: &'a DurabilityInput,
    pub mining: &'a MiningInput,
    pub hunger: &'a HungerInput,
    pub catalog: &'a CatalogInput,
}

/// EXT-6a P4: one typed per-orb replacement. The provider owns the
/// replaced computation for `id`: `position`/`velocity`/`lifetime` replace
/// this tick's physics (no engine increment is applied to a replaced
/// orb's `age`; the vanilla LIFETIME threshold — `age >= 6000` discards on
/// the NEXT tick — still applies to the stored value), and `collected`
/// discards the orb this tick through the same despawn path as the
/// lifetime discard (pilot semantics: XP granting stays engine-owned —
/// the `/xp` surface is EXT-3 territory per menu §E; documented in the
/// EXT-6a REPORT).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbUpdate {
    pub id: i32,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub lifetime: i32,
    pub collected: bool,
}

/// EXT-6b P4: one typed Thorns proc replacement for the F14 site. The
/// provider owns the replaced computation for `slot`: when the validated
/// payload carries a proc for a visited slot whose Thorns level is > 0,
/// that proc's `damage` replaces the `random_chance` roll + `Mth.randomBetween(1, 5)`
/// damage (`DamageEntity.java:23-26`, `Mth.java:706-708`) and `wear`
/// replaces the `change_item_damage` 2 (`ChangeItemDamage.java:36-41`);
/// a visited slot WITHOUT a proc entry does not proc this pass (the
/// replacement replaces the whole per-slot computation, not just its
/// numbers). Procs for slots the site does not visit (or whose level is
/// 0) are ignored deterministically at the site — the F13 unknown-id
/// boundary, never a validation failure. Boundary validation: `damage`
/// must be finite and non-negative (a negative "damage" would heal
/// through the damage path — outside a damage fork's semantics); the
/// batch is capped at [`MAX_FORK_THORNS_PROCS`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThornsProc {
    /// The inventory slot index from the [`ThornsInput`] batch.
    pub slot: usize,
    /// Thorns damage at the attacker (finite, `>= 0`).
    pub damage: f32,
    /// Durability wear on the proccing stack (`Item::wear` takes `u16`;
    /// 0 is a clean no-op — `items.rs:976` `amount == 0` short-circuit).
    pub wear: u16,
}

/// EXT-6b P4: the typed F9 drowning/air replacement for one member's
/// air computation. `air` replaces this tick's decrement/regen result
/// (bounded to the vanilla domain [`MIN_FORK_AIR`, `MAX_FORK_AIR`]);
/// `drown` + `damage` replace the `air <= -20` drown trigger
/// (`LivingEntity.java:443-447`: event 67 + `hurtServer(drown, 2.0)`) —
/// the event packet, the engine-catalog drown damage type and the
/// dirty-data air sync stay engine-owned (the F13 "despawn path stays
/// engine-owned" precedent). `damage` must be finite and non-negative;
/// the payload is a single fixed-size struct (no batch, no cap).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrowningUpdate {
    /// New air supply (vanilla domain `[-20, 300]`).
    pub air: i32,
    /// Emit the drown entity event (67) + drown damage this tick.
    pub drown: bool,
    /// Drown damage amount when `drown` (finite, `>= 0`; ignored when
    /// `drown` is false — the vanilla `None` sound path is unchanged).
    pub damage: f32,
}

/// EXT-6c P4: the typed F7 fall-damage replacement for one landing. The
/// provider owns the replaced computation (the landing-block modifier +
/// `calculateFallDamage` floor, `LivingEntity.java:1962-1970`): `damage`
/// replaces this landing's `fall_damage` number. Engine-owned mechanisms
/// stay (the F13 despawn-path / F9 damage-type precedents): the
/// `pending_fall` death attribution records the VANILLA `landed_fall` +
/// fall location, the fall damage-type catalog id and the SetHealth /
/// DamageEvent emission path are unchanged. Boundary validation: `damage`
/// must be finite and non-negative (a negative "damage" would heal
/// through the damage path — outside a damage fork's semantics; the F14
/// ThornsProc discipline); the payload is a single fixed-size struct
/// (no batch, no cap — the [`DrowningUpdate`] precedent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FallDamageUpdate {
    /// Fall damage for this landing (finite, `>= 0`).
    pub damage: f32,
}

/// EXT-6d P4: the typed F10 fire/lava damage replacement for one mob's
/// fire tick. The provider owns the replaced computation — the vanilla
/// decision `lava` → 4.0 (`Entity.lavaHurt`,
/// `unz/net/minecraft/world/entity/Entity.java:666-673`) / `burn_hit` →
/// 1.0 (`Entity.baseTick`, `Entity.java:586-590`) / else none — for this
/// tick: `damage` replaces it. `0.0` is the valid lower bound (no damage
/// this tick: the site's existing `accepts_damage` `> 0.0` gate filters it
/// exactly like the vanilla `None`). Engine-owned mechanisms stay (the
/// F13 despawn-path / F9 damage-type / F7 death-attribution precedents):
/// the fire_ticks decrement/ignition/extinguish state, the on-fire shared
/// flag sync, the hurt path, the `on_fire`/`lava` damage-type catalog ids
/// and the DamageEvent emission are unchanged. Boundary validation:
/// `damage` must be finite and non-negative (a negative "damage" would
/// heal through the damage path — outside a damage fork's semantics; the
/// [`FallDamageUpdate`] discipline); the payload is a single fixed-size
/// struct (no batch, no cap — the [`DrowningUpdate`] precedent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FireDamageUpdate {
    /// Fire/lava damage for this tick (finite, `>= 0`; `0.0` = no damage).
    pub damage: f32,
}

/// EXT-6a P4: typed decision payload. Grows additively per sub-slice.
#[derive(Clone, Debug, PartialEq)]
pub enum ForkPayload {
    OrbUpdates {
        updates: Vec<OrbUpdate>,
    },
    /// EXT-6b F14: the victim's Thorns procs for this attack pass.
    ThornsProcs {
        procs: Vec<ThornsProc>,
    },
    /// EXT-6b F9: one member's air-supply replacement for this tick.
    Drowning(DrowningUpdate),
    /// EXT-6c F7: one landing's fall-damage replacement.
    FallDamage(FallDamageUpdate),
    /// EXT-6d F10: one mob's fire/lava damage replacement for this tick.
    FireDamage(FireDamageUpdate),
    /// EXT-6e F1: the melee damage replacement for this attack
    /// (`attribute × (0.2 + s² × 0.8)` replaced).
    MeleeDamage(MeleeDamageUpdate),
    /// EXT-6e F2: the armor-absorption replacement for this hit.
    ArmorAbsorb(ArmorAbsorbUpdate),
    /// EXT-6e F3: the protection-EPF replacement for this hit.
    ProtectionAbsorb(ProtectionAbsorbUpdate),
    /// EXT-6e F4 (resistance stage): the post-Resistance replacement for
    /// this hit.
    Resistance(ResistanceUpdate),
    /// EXT-6e F4 (absorption stage): the post-absorption replacement plus
    /// the absorption paid for this hit.
    Absorption(AbsorptionUpdate),
    /// EXT-6e F5: the damage amount entering the player hurt chain for
    /// this hit (post-difficulty-scaling replacement).
    DamageEvent(DamageEventUpdate),
    /// EXT-6e F15: the victim's post-hit motion replacement for this hit.
    Knockback(KnockbackUpdate),
    /// EXT-6f F11: the equipment-durability wear replacement for this
    /// wear event (`(int)max(1, dmg/4)` + Unbreaking replaced).
    Durability(DurabilityUpdate),
    /// EXT-6f F12: the mining-progress replacement for this block's
    /// destroy-speed computation.
    MiningSpeed(MiningSpeedUpdate),
    /// EXT-6g F8: the hunger drain/regen/starvation replacement for one
    /// `FoodData.tick` consult.
    Hunger(HungerUpdate),
    /// EXT-6g F16: the generated-catalog damage-type exhaustion
    /// replacement for one `causeFoodExhaustion` read.
    DamageType(DamageTypeOverride),
    /// EXT-6g2 F10b: the player hazard lava/fire/burn damage
    /// replacement for one `sim_tick_hazards` tick (all three legs,
    /// per-leg `Option`).
    HazardFireDamage(HazardFireDamageUpdate),
}

/// EXT-6e P4: the typed F1 melee-damage replacement for one attack. The
/// provider owns the replaced computation (`Player.attack` base damage ×
/// strength scale, `Player.java:919-927, :1168-1172`): `damage` replaces
/// `attribute × (0.2 + s² × 0.8)` for this attack. Engine-owned
/// mechanisms stay (the F13 despawn-path / F7 death-attribution
/// precedents): the attack-strength bookkeeping (`last_attack` advance —
/// `Player.attack`'s hit registration, not the damage computation), the
/// enchantment/crit/sweep multipliers at the callers, and the downstream
/// hurt chain. Boundary validation: `damage` must be finite and
/// non-negative (a negative "damage" would heal through the hurt path —
/// outside a damage fork's semantics; the [`FallDamageUpdate`]
/// discipline); the payload is a single fixed-size struct (no batch, no
/// cap — the [`DrowningUpdate`] precedent).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeleeDamageUpdate {
    /// Melee damage for this attack (finite, `>= 0`).
    pub damage: f32,
}

/// EXT-6e P4: the typed F2 armor-absorption replacement for one hit.
/// The provider owns the replaced computation (`CombatRules.
/// getDamageAfterAbsorb` + the Breach ARMOR_EFFECTIVENESS clamp,
/// `CombatRules.java:20-44`): `damage` replaces the post-armor amount
/// for this hit. Engine-owned mechanisms stay: the armor wear
/// (`hurtArmor` runs for any hit passing `getDamageAfterArmorAbsorb` —
/// the F11 durability territory), the iframes window, the bypass gating
/// (a `#bypasses_armor` type never reaches this stage) and the ArenaKit
/// policy gate. Boundary validation: the `damage` field must be finite
/// and non-negative (the [`FallDamageUpdate`] discipline).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArmorAbsorbUpdate {
    /// Post-armor damage for this hit (finite, `>= 0`).
    pub damage: f32,
}

/// EXT-6e P4: the typed F3 protection replacement for one hit. The
/// provider owns the replaced computation (`CombatRules.
/// getDamageAfterMagicAbsorb` EPF stage, `CombatRules.java:46-50`):
/// `damage` replaces the post-EPF amount for this hit. Engine-owned: the
/// bypass gating (`#bypasses_effects` / `#bypasses_enchantments` never
/// reach this stage), the damage-type catalog and the ArenaKit policy
/// gate. Boundary validation: `damage` finite and non-negative.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProtectionAbsorbUpdate {
    /// Post-EPF damage for this hit (finite, `>= 0`).
    pub damage: f32,
}

/// EXT-6e P4: the typed F4 resistance-stage replacement for one hit. The
/// provider owns the replaced computation (`MobEffects.RESISTANCE`
/// mitigation, `LivingEntity.java:2038-2056`): `damage` replaces the
/// post-Resistance amount for this hit (a value ABOVE the input is a
/// full-replacement outcome P4 allows — the vanilla computation only
/// reduces). Engine-owned: the (8, 31) DAMAGE_RESISTED stat (computed from
/// the replaced delta), the bypass gating and the absorption stage.
/// Boundary validation: `damage` finite and non-negative.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResistanceUpdate {
    /// Post-Resistance damage for this hit (finite, `>= 0`).
    pub damage: f32,
}

/// EXT-6e P4: the typed F4 absorption-stage replacement for one hit. The
/// provider owns the replaced computation (golden-apple absorption,
/// `LivingEntity.java:2087-2106`): `damage` replaces the post-absorption
/// amount and `absorbed` the absorption pool paid for this hit. Engine-
/// owned: the pool decrement (`absorbed` is clamped to the pool at the
/// site), the (8, 30) DAMAGE_ABSORBED stat (from the replaced `absorbed`),
/// the remaining-health reduction (`max(damage - absorbed, 0)` — so
/// `damage` is the PRE-absorption stage input and `absorbed > damage` is a
/// legitimate provider choice that clamps the remaining damage to 0) and
/// the death path. Boundary
/// validation: both finite and non-negative (a negative payment would grow
/// the pool — outside the vanilla domain; the pool relationship is the
/// provider's arithmetic against the snapshot, the engine clamps
/// `absorbed` to the pool at the site).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AbsorptionUpdate {
    /// Pre-absorption damage for this hit — the stage input the payload
    /// replaces (finite, `>= 0`).
    pub damage: f32,
    /// Absorption pool paid this hit (finite, `>= 0`; clamped to the
    /// pool at the site).
    pub absorbed: f32,
}

/// EXT-6e P4: the typed F5 chain-entry replacement for one hit. The
/// provider owns the difficulty-scaled amount entering the player hurt
/// chain (`Player.hurtServer` scaling, `Player.java:689-699`; SmolMC
/// applies `GameRules.scale_damage` at each `scalesWithDifficulty` caller
/// and the fork replaces the post-scaling amount at the shared
/// `apply_damage` entry): `damage` replaces it. Engine-owned: the
/// invulnerability gates (`isInvulnerableTo`, fire resistance, Frost
/// Walker, PvP rule), the shield block (runs on the replaced amount —
/// vanilla scales BEFORE `applyItemBlocking`), the zero-amount rejection
/// and the caller-side `scale_damage` itself. Boundary validation:
/// `damage` finite and non-negative.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageEventUpdate {
    /// Damage amount entering the chain for this hit (finite, `>= 0`).
    pub damage: f32,
}

/// EXT-6e P4: the typed F15 knockback replacement for one landed hit. The
/// provider owns the replaced computation (default knockback + enchantment
/// extra + golem/Sonic pushes + the travel step, `LivingEntity.java:
/// :1380-1400, :1748-1763, :2901-2907`): `velocity` replaces the victim's
/// post-hit motion. Engine-owned: the knockback gates (fresh hit, alive,
/// no totem save, located attacker — the fork is consulted only when
/// vanilla would knock back), the `game.velocity` assignment and the
/// motion sync/packet emission. Boundary validation: every component
/// finite and `|v| <= MAX_FORK_KNOCKBACK` (oversized, Decline + audit,
/// never a clamp — the [`ForkPayload::OrbUpdates`] finiteness
/// discipline).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KnockbackUpdate {
    /// Replacement victim motion for this hit (finite components bounded
    /// by `MAX_FORK_KNOCKBACK`).
    pub velocity: [f64; 3],
}

/// EXT-6a: a fork provider's decision for one consultation. `Decline`
/// (and absence, and a validation failure) runs the vanilla computation —
/// P6 fallback. `Replace` is validated at the boundary: an oversized batch
/// or any non-finite position/velocity component fails closed (Decline +
/// audit + counter) toward vanilla.
#[derive(Clone, Debug, PartialEq)]
pub enum ForkDecision<'a> {
    /// Refuse the replacement. `reason` is captured into the audit ring,
    /// truncated at `MAX_REASON_LEN` chars.
    Decline { reason: &'a str },
    /// Replace the computation with `payload`.
    Replace(ForkPayload),
}

/// Trusted in-process fork provider (EXT-6a). Implementations must be
/// synchronous, non-blocking and must not re-enter `Worlds` or the
/// replication directory (the callback runs on the directory task). They
/// receive immutable snapshots only and own no tasks or timers:
/// `WorldResources` accounting stays zero with providers registered.
/// Trust model (P6, the EXT-1/EXT-5 precedent): no `catch_unwind` — a
/// panicking provider unwinds the directory task; the risk is bounded by
/// the [`MAX_FORK_PROVIDERS`] cap.
pub trait ForkProvider: Send + Sync {
    fn manifest(&self) -> &ExtensionManifest;
    fn fork(&self, ctx: &ForkContext<'_>) -> ForkDecision<'_>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForkAuditOutcome {
    /// A validated [`ForkPayload::OrbUpdates`] was returned.
    Replaced { entries: usize },
    /// Provider `Decline`, or a boundary validation failure (counted as
    /// declined — P6/P7; the audit detail separates the two).
    Declined,
    /// A registered provider lacks the consulted fork's bit. Recorded only
    /// when NO grantee exists for the fork (a shadowed later claimant of
    /// an existing bit is not re-audited per consult — the conflict is
    /// audited once at registration).
    CapabilitySkipped,
    /// First-wins collision at registration (P5, the EXT-3 precedent):
    /// the later claimant of an already-claimed fork bit is admitted but
    /// shadowed until the earlier claimant unregisters.
    Conflict,
}

#[derive(Clone, Debug)]
pub struct ForkAuditEntry {
    /// Registry-local sequence; monotonic within the incarnation.
    pub sequence: u64,
    /// Registry-minted provider id (`ExtensionId.0`), monotonic from 1.
    pub provider: u64,
    /// Fork index (`ForkId::index`; F1 = 1 .. F16 = 16, F10B = 17).
    pub fork: u8,
    pub outcome: ForkAuditOutcome,
    /// Bounded diagnostic: decline reason or validation note; empty for
    /// outcomes that need none. Truncated at `MAX_REASON_LEN` chars.
    pub detail: String,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct ForkCounters {
    pub consulted: u64,
    pub replaced: u64,
    pub declined: u64,
    pub capability_skipped: u64,
    pub conflicts: u64,
}

/// EXT-6a D7: bounded observation snapshot (no wire op this stage — P7).
#[derive(Clone, Debug)]
pub struct ForkDiagnostics {
    /// Live provider registrations (including shadowed claimants).
    pub providers: usize,
    pub counters: ForkCounters,
    /// Oldest first, bounded by `AUDIT_CAPACITY`.
    pub audit: Vec<ForkAuditEntry>,
    /// EXT-4 D2: grant/revoke lifecycle, oldest first, bounded by
    /// `LIFECYCLE_CAPACITY`. Empty is the disabled identity.
    pub lifecycle: Vec<LifecycleEvent>,
}

struct ForkRegistration {
    id: ExtensionId,
    name: String,
    provider: Arc<dyn ForkProvider>,
}

#[derive(Default)]
struct ForkInner {
    entries: Vec<ForkRegistration>,
    audit: VecDeque<ForkAuditEntry>,
    sequence: u64,
    counters: ForkCounters,
    /// Monotonic provider-id mint, from 1, never reused within an
    /// incarnation; minted only for admitted registrations (a budget-
    /// rejected registration consumes none — the EXT-4 D1 pattern).
    next_id: u64,
    lifecycle: VecDeque<LifecycleEvent>,
    lifecycle_seq: u64,
}

fn fork_audit_push(
    inner: &mut ForkInner,
    provider: ExtensionId,
    fork: u8,
    outcome: ForkAuditOutcome,
    detail: &str,
) {
    inner.sequence += 1;
    inner.audit.push_back(ForkAuditEntry {
        sequence: inner.sequence,
        provider: provider.0,
        fork,
        outcome,
        detail: detail.to_owned(),
    });
    if inner.audit.len() > AUDIT_CAPACITY {
        inner.audit.pop_front();
    }
}

/// EXT-6a: the fork registry — a standalone holder (the EXT-5 D3 pattern,
/// NOT catalog-held): the replication directory task reaches it through
/// the `Arc<Metrics>` clone shared with the Service, so the catalog lock
/// is never taken on the sim path. The inner lock is held only for cheap
/// registry reads/mutations and NEVER across a provider callback.
/// Conflict resolution (P5): first-wins per fork bit at consult; shadowed
/// later claimants are audited + counted ONCE at registration and become
/// effective in registration order when an earlier claimant unregisters.
#[derive(Default)]
pub struct ForkRegistry {
    inner: std::sync::Mutex<ForkInner>,
}

impl ForkRegistry {
    /// Registers a fork provider. Shared manifest validation runs first;
    /// the cap check runs BEFORE insert (the excess fails closed with
    /// [`ExtensionError::ForkBudget`]). A registration whose manifest
    /// claims an already-claimed fork bit is still ADMITTED (shadowed) —
    /// the collision is audited + counted once here, never per consult.
    /// Admission emits the `Registered` half of the lifecycle pair
    /// (EXT-4 D2).
    pub fn register(
        &self,
        manifest: ExtensionManifest,
        provider: Arc<dyn ForkProvider>,
    ) -> Result<ExtensionId, ExtensionError> {
        validate_manifest(&manifest)?;
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.entries.len() >= MAX_FORK_PROVIDERS {
            return Err(ExtensionError::ForkBudget);
        }
        inner.next_id += 1;
        let id = ExtensionId(inner.next_id);
        // Snapshot the claimed bits BEFORE mutating counters/audit (the
        // guard deref forbids overlapping field borrows).
        let claimed: Vec<u32> = inner
            .entries
            .iter()
            .map(|e| e.provider.manifest().capabilities)
            .collect();
        for fork in FORK_IDS {
            let bit = fork.capability();
            if manifest.capabilities & bit == 0 {
                continue;
            }
            if claimed.iter().any(|c| c & bit != 0) {
                inner.counters.conflicts += 1;
                fork_audit_push(
                    &mut inner,
                    id,
                    fork.index(),
                    ForkAuditOutcome::Conflict,
                    "first registration wins",
                );
            }
        }
        {
            let fi: &mut ForkInner = &mut inner;
            push_lifecycle(
                &mut fi.lifecycle,
                &mut fi.lifecycle_seq,
                LifecycleAction::Registered,
                id.0,
                &manifest.name,
            );
        }
        inner.entries.push(ForkRegistration {
            id,
            name: manifest.name.clone(),
            provider,
        });
        Ok(id)
    }

    /// Removes a provider; future consultations skip it (and a shadowed
    /// later claimant of the same bit becomes effective — P5). Emits the
    /// `Revoked` half carrying the manifest name. An unknown id errors
    /// with no event (the positive trigger is the valid path).
    pub fn unregister(&self, id: ExtensionId) -> Result<(), ExtensionError> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match inner.entries.iter().position(|e| e.id == id) {
            Some(at) => {
                let name = inner.entries[at].name.clone();
                inner.entries.remove(at);
                {
                    let fi: &mut ForkInner = &mut inner;
                    push_lifecycle(
                        &mut fi.lifecycle,
                        &mut fi.lifecycle_seq,
                        LifecycleAction::Revoked,
                        id.0,
                        &name,
                    );
                }
                Ok(())
            }
            None => Err(ExtensionError::UnknownExtension),
        }
    }

    /// EXT-5 D6 discipline: the empty registry is the disabled identity —
    /// one len check, zero allocation, no counter movement.
    pub fn is_empty(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entries
            .is_empty()
    }

    /// Consults the FIRST registrant claiming `ctx.fork` (first-wins, P5).
    /// The provider callback runs with the registry lock RELEASED. A
    /// `Decline`, a boundary validation failure (oversized batch or
    /// non-finite component — P7) and a capability-less registration all
    /// fall back to the vanilla computation (P6), each with its own audit
    /// entry + counter. Updates for ids outside the consulted batch are
    /// ignored deterministically at the site (not a validation failure).
    pub fn consult(&self, ctx: &ForkContext<'_>) -> Option<ForkPayload> {
        let (winner, winner_id) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.entries.is_empty() {
                return None;
            }
            let bit = ctx.fork.capability();
            let winner = inner
                .entries
                .iter()
                .find(|e| e.provider.manifest().capabilities & bit != 0)
                .map(|e| (Arc::clone(&e.provider), e.id));
            match winner {
                Some((provider, id)) => {
                    inner.counters.consulted += 1;
                    (Some(provider), id)
                }
                None => {
                    // No grantee for this fork: every registrant is skipped
                    // and audited at the boundary (the EXT-1/3 skip
                    // pattern); vanilla runs (P6). Snapshot the ids BEFORE
                    // mutating counters/audit.
                    let registrants: Vec<ExtensionId> =
                        inner.entries.iter().map(|e| e.id).collect();
                    for pid in registrants {
                        inner.counters.capability_skipped += 1;
                        fork_audit_push(
                            &mut inner,
                            pid,
                            ctx.fork.index(),
                            ForkAuditOutcome::CapabilitySkipped,
                            "",
                        );
                    }
                    (None, ExtensionId(0))
                }
            }
        };
        let provider = winner?;
        match provider.fork(ctx) {
            ForkDecision::Decline { reason } => {
                let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                inner.counters.declined += 1;
                let detail = bounded_reason(reason);
                fork_audit_push(
                    &mut inner,
                    winner_id,
                    ctx.fork.index(),
                    ForkAuditOutcome::Declined,
                    &detail,
                );
                None
            }
            ForkDecision::Replace(payload) => {
                // P7 boundary validation: fail closed toward vanilla.
                // EXT-6b grows the match additively: the OrbUpdates arms
                // are untouched; ThornsProcs/Drowning carry their own
                // domain checks (the F14 batch cap + finite non-negative
                // damage; the F9 vanilla air domain + finite non-negative
                // damage). EXT-6c adds the FallDamage arm the same way
                // (finite non-negative damage; single fixed-size struct,
                // no batch cap). EXT-6d adds the FireDamage arm the same
                // way (finite non-negative damage; single fixed-size
                // struct, no batch cap — the FallDamage precedent).
                // EXT-6e adds the seven damage-chain arms the same way
                // (finite non-negative damage; the Absorption arm bounds
                // BOTH components non-finite-negative — the pool clamp and
                // the remaining clamp are site-owned; the Knockback arm
                // bounds every component by MAX_FORK_KNOCKBACK). EXT-6f
                // adds the two tooling arms the same way (the Durability
                // arm bounds wear by the engine u16 wear domain; the
                // MiningSpeed arm bounds progress by
                // MAX_FORK_MINING_PROGRESS — both finite/lower-bound
                // checked like the damage-chain arms). EXT-6g adds the
                // Hunger arm (finite non-negative heal/starve, finite
                // saturation/exhaustion deltas, non-negative timer — the
                // food clamp is site-owned, the vanilla-domain
                // discipline) and the DamageType arm (finite non-negative
                // exhaustion — the F16 catalog-read boundary). EXT-6g2
                // adds the HazardFireDamage arm the same way (each Some
                // leg finite non-negative; the None legs are the
                // no-damage outcome, never a clamp).
                let entries = match &payload {
                    ForkPayload::OrbUpdates { updates } => updates.len(),
                    ForkPayload::ThornsProcs { procs } => procs.len(),
                    ForkPayload::Drowning(_) => 1,
                    ForkPayload::FallDamage(_) => 1,
                    ForkPayload::FireDamage(_) => 1,
                    ForkPayload::MeleeDamage(_) => 1,
                    ForkPayload::ArmorAbsorb(_) => 1,
                    ForkPayload::ProtectionAbsorb(_) => 1,
                    ForkPayload::Resistance(_) => 1,
                    ForkPayload::Absorption(_) => 1,
                    ForkPayload::DamageEvent(_) => 1,
                    ForkPayload::Knockback(_) => 1,
                    ForkPayload::Durability(_) => 1,
                    ForkPayload::MiningSpeed(_) => 1,
                    ForkPayload::Hunger(_) => 1,
                    ForkPayload::DamageType(_) => 1,
                    ForkPayload::HazardFireDamage(_) => 1,
                };
                let invalid = match &payload {
                    ForkPayload::OrbUpdates { updates } => {
                        entries > MAX_FORK_ORB_UPDATES
                            || updates.iter().any(|u| {
                                !u.position
                                    .into_iter()
                                    .chain(u.velocity)
                                    .all(|v| v.is_finite())
                            })
                    }
                    ForkPayload::ThornsProcs { procs } => {
                        entries > MAX_FORK_THORNS_PROCS
                            || procs
                                .iter()
                                .any(|p| !p.damage.is_finite() || p.damage < 0.0)
                    }
                    ForkPayload::Drowning(u) => {
                        !(MIN_FORK_AIR..=MAX_FORK_AIR).contains(&u.air)
                            || !u.damage.is_finite()
                            || u.damage < 0.0
                    }
                    ForkPayload::FallDamage(u) => !u.damage.is_finite() || u.damage < 0.0,
                    ForkPayload::FireDamage(u) => !u.damage.is_finite() || u.damage < 0.0,
                    ForkPayload::MeleeDamage(u) => !u.damage.is_finite() || u.damage < 0.0,
                    ForkPayload::ArmorAbsorb(u) => !u.damage.is_finite() || u.damage < 0.0,
                    ForkPayload::ProtectionAbsorb(u) => !u.damage.is_finite() || u.damage < 0.0,
                    ForkPayload::Resistance(u) => !u.damage.is_finite() || u.damage < 0.0,
                    ForkPayload::Absorption(u) => {
                        !u.damage.is_finite()
                            || u.damage < 0.0
                            || !u.absorbed.is_finite()
                            || u.absorbed < 0.0
                    }
                    ForkPayload::DamageEvent(u) => !u.damage.is_finite() || u.damage < 0.0,
                    ForkPayload::Knockback(u) => !u
                        .velocity
                        .into_iter()
                        .all(|v| v.is_finite() && v.abs() <= MAX_FORK_KNOCKBACK),
                    ForkPayload::Durability(u) => !(0..=MAX_FORK_DURABILITY_WEAR).contains(&u.wear),
                    ForkPayload::MiningSpeed(u) => {
                        !u.progress.is_finite()
                            || u.progress < 0.0
                            || u.progress > MAX_FORK_MINING_PROGRESS
                    }
                    ForkPayload::Hunger(u) => {
                        !u.health_delta.is_finite()
                            || u.health_delta < 0.0
                            || !u.saturation_delta.is_finite()
                            || !u.exhaustion_delta.is_finite()
                            || u.food_timer < 0
                            || !u.starve.is_finite()
                            || u.starve < 0.0
                    }
                    ForkPayload::DamageType(u) => !u.exhaustion.is_finite() || u.exhaustion < 0.0,
                    ForkPayload::HazardFireDamage(u) => [u.lava, u.in_fire, u.burn]
                        .into_iter()
                        .flatten()
                        .any(|d| !d.is_finite() || d < 0.0),
                };
                let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                if invalid {
                    inner.counters.declined += 1;
                    fork_audit_push(
                        &mut inner,
                        winner_id,
                        ctx.fork.index(),
                        ForkAuditOutcome::Declined,
                        "payload oversized or non-finite",
                    );
                    return None;
                }
                inner.counters.replaced += 1;
                fork_audit_push(
                    &mut inner,
                    winner_id,
                    ctx.fork.index(),
                    ForkAuditOutcome::Replaced { entries },
                    "",
                );
                Some(payload)
            }
        }
    }

    pub fn diagnostics(&self) -> ForkDiagnostics {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        ForkDiagnostics {
            providers: inner.entries.len(),
            counters: inner.counters,
            audit: inner.audit.iter().cloned().collect(),
            lifecycle: inner.lifecycle.iter().cloned().collect(),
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

/// EXT-6a: the fork-registry witnesses — capability gate, first-wins
/// conflict + unregister promotion, boundary payload validation, the
/// provider budget and the disabled identity — independent of the
/// replication site (the site-level W1/W2/W3 witnesses live in
/// `replication/entities.rs::ext6a_site_tests`).
#[cfg(test)]
mod fork_tests {
    use super::*;
    use std::sync::Mutex as StdMutex;
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::AtomicU64;

    struct ForkProbe {
        manifest: ExtensionManifest,
        deny: AtomicBool,
        reason: &'static str,
        updates: StdMutex<Vec<OrbUpdate>>,
        calls: AtomicU64,
        last_batch: StdMutex<Vec<OrbInput>>,
    }
    impl ForkProbe {
        fn new(name: &str, capabilities: u32) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities,
                },
                deny: AtomicBool::new(false),
                reason: "probe decline",
                updates: StdMutex::new(vec![orb_update(1)]),
                calls: AtomicU64::new(0),
                last_batch: StdMutex::new(Vec::new()),
            })
        }
        fn calls(&self) -> u64 {
            self.calls.load(Ordering::Relaxed)
        }
    }
    impl ForkProvider for ForkProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn fork(&self, ctx: &ForkContext<'_>) -> ForkDecision<'_> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            *self.last_batch.lock().unwrap() = ctx.orbs.to_vec();
            if self.deny.load(Ordering::Relaxed) {
                return ForkDecision::Decline {
                    reason: self.reason,
                };
            }
            ForkDecision::Replace(ForkPayload::OrbUpdates {
                updates: self.updates.lock().unwrap().clone(),
            })
        }
    }

    fn orb_input(id: i32) -> OrbInput {
        OrbInput {
            id,
            position: [id as f64, 64., 8.],
            velocity: [0.; 3],
            lifetime: 7,
        }
    }
    fn orb_update(id: i32) -> OrbUpdate {
        OrbUpdate {
            id,
            position: [100., 70., 100.],
            velocity: [1., 2., 3.],
            lifetime: 42,
            collected: false,
        }
    }
    fn manifest(name: &str, capabilities: u32) -> ExtensionManifest {
        ExtensionManifest {
            name: name.to_string(),
            version: "1".to_string(),
            capabilities,
        }
    }
    fn f13_ctx<'a>(orbs: &'a [OrbInput]) -> ForkContext<'a> {
        ForkContext {
            fork: ForkId::F13,
            orbs,
            // EXT-6b: the context grew additively; the F13 helper passes
            // the empty per-fork snapshots (the F13 site does the same).
            thorns: &[],
            air: &EMPTY_AIR,
            // EXT-6c: mechanical growth only — the F13 helper's inputs
            // are untouched.
            fall: &EMPTY_FALL,
            // EXT-6d: mechanical growth only — the F13 helper's inputs
            // are untouched.
            fire: &EMPTY_FIRE,
            // EXT-6e: mechanical growth only — the F13 helper's inputs
            // are untouched.
            damage: &EMPTY_DAMAGE,
            // EXT-6f: mechanical growth only — the helper's inputs
            // are untouched.
            durability: &EMPTY_DURABILITY,
            mining: &EMPTY_MINING,
            // EXT-6g: mechanical context growth only — the F13 site's inputs and
            // computation are untouched (the ext6g/ext6 witnesses pin them).
            hunger: &EMPTY_HUNGER,
            catalog: &EMPTY_CATALOG,
            // EXT-6g2: mechanical context growth only — the
            // untouched sites' inputs and computation stay pinned by
            // their own witnesses (the ext6a..ext6g evidence).
            hazard: &EMPTY_HAZARD,
        }
    }
    fn register(registry: &ForkRegistry, probe: &Arc<ForkProbe>) -> ExtensionId {
        registry
            .register(
                manifest(&probe.manifest.name, probe.manifest.capabilities),
                Arc::clone(probe) as Arc<dyn ForkProvider>,
            )
            .unwrap()
    }

    /// W7 (registry half): the empty registry is the disabled identity —
    /// consult returns None with zero counter movement and an empty ring.
    /// Positive trigger: after one registration the same consult replaces.
    #[test]
    fn ext6a_empty_registry_is_the_disabled_identity() {
        let registry = ForkRegistry::default();
        let orbs = [orb_input(1)];
        assert!(registry.is_empty());
        assert!(registry.consult(&f13_ctx(&orbs)).is_none());
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.providers, 0);
        assert_eq!(diagnostics.counters, ForkCounters::default());
        assert!(diagnostics.audit.is_empty());
        assert!(diagnostics.lifecycle.is_empty());
        // Positive trigger: one registration makes the same consult replace.
        let probe = ForkProbe::new("live", CAP_FORK_F13);
        register(&registry, &probe);
        assert!(registry.consult(&f13_ctx(&orbs)).is_some());
        assert_eq!(registry.diagnostics().counters.replaced, 1);
    }

    /// P1 boundary discipline: the 17 fork bits are exactly bits 2..18 of
    /// the u32 mask (additive over bits 0/1; F10b took bit 18 in EXT-6g2),
    /// and the id/index maps are dense and exact in both directions.
    #[test]
    fn ext6a_fork_bit_layout_is_additive_and_exact() {
        assert_eq!(CAP_TERRAIN_INTERCEPT, 1 << 0);
        assert_eq!(CAP_COMMAND_PROVIDE, 1 << 1);
        assert_eq!(CAP_FORK_F1, 1 << 2);
        assert_eq!(CAP_FORK_F16, 1 << 17);
        for (position, fork) in FORK_IDS.iter().enumerate() {
            assert_eq!(fork.index() as usize, position + 1);
            assert_eq!(fork.capability(), 1 << (position + 2));
        }
        // No fork bit collides with the existing EXT-1/EXT-3 bits.
        assert!(
            FORK_IDS
                .iter()
                .all(|f| f.capability() & (CAP_TERRAIN_INTERCEPT | CAP_COMMAND_PROVIDE) == 0)
        );
    }

    /// W4: a provider without [`CAP_FORK_F13`] never runs; the skip is
    /// audited + counted and vanilla runs (P6). Positive trigger: a
    /// granted registration consulted afterwards really replaces.
    #[test]
    fn ext6a_capability_less_provider_is_skipped_and_audited() {
        let registry = ForkRegistry::default();
        let skip = ForkProbe::new("skip", CAP_TERRAIN_INTERCEPT | CAP_COMMAND_PROVIDE);
        register(&registry, &skip);
        let orbs = [orb_input(1)];
        assert!(registry.consult(&f13_ctx(&orbs)).is_none());
        assert_eq!(skip.calls(), 0, "the ungranted provider must never run");
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.consulted, 0);
        assert_eq!(diagnostics.counters.capability_skipped, 1);
        assert_eq!(diagnostics.audit.len(), 1);
        assert_eq!(diagnostics.audit[0].fork, 13);
        assert_eq!(
            diagnostics.audit[0].outcome,
            ForkAuditOutcome::CapabilitySkipped
        );
        assert_eq!(diagnostics.audit[0].provider, 1);
        // Positive trigger: the granted provider replaces on the next consult.
        let live = ForkProbe::new("live", CAP_FORK_F13);
        register(&registry, &live);
        assert!(registry.consult(&f13_ctx(&orbs)).is_some());
        assert_eq!(live.calls(), 1);
        assert_eq!(
            skip.calls(),
            0,
            "the skip stays silent once a grantee exists"
        );
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.capability_skipped, 1);
        assert_eq!(diagnostics.counters.consulted, 1);
        assert_eq!(diagnostics.counters.replaced, 1);
    }

    /// W5: first-wins per bit — the second F13 registrant is admitted but
    /// shadowed (conflict audited + counted ONCE at registration, never
    /// re-audited per consult); after unregistering the first, the second
    /// becomes effective (deterministic promotion). Negative with positive
    /// trigger: an unknown id errors with no new lifecycle event.
    #[test]
    fn ext6a_first_wins_conflict_and_unregister_promotion() {
        let registry = ForkRegistry::default();
        let first = ForkProbe::new("first", CAP_FORK_F13);
        let second = ForkProbe::new("second", CAP_FORK_F13);
        let id1 = register(&registry, &first);
        let id2 = register(&registry, &second);
        assert_ne!(id1, id2);
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.conflicts, 1);
        assert_eq!(
            diagnostics.providers, 2,
            "the shadowed claimant is admitted"
        );
        assert_eq!(diagnostics.audit.len(), 1);
        assert_eq!(diagnostics.audit[0].outcome, ForkAuditOutcome::Conflict);
        assert_eq!(diagnostics.audit[0].provider, id2.0);
        assert_eq!(diagnostics.audit[0].fork, 13);
        assert_eq!(diagnostics.audit[0].detail, "first registration wins");
        // The first registrant serves; the shadowed provider never runs.
        let orbs = [orb_input(1)];
        assert!(registry.consult(&f13_ctx(&orbs)).is_some());
        assert_eq!(first.calls(), 1);
        assert_eq!(second.calls(), 0);
        // Repeated consults do not re-audit the conflict (the ring holds
        // the one Conflict plus one Replaced per consult).
        assert!(registry.consult(&f13_ctx(&orbs)).is_some());
        let diagnostics = registry.diagnostics();
        assert_eq!(
            diagnostics
                .audit
                .iter()
                .filter(|e| e.outcome == ForkAuditOutcome::Conflict)
                .count(),
            1
        );
        assert_eq!(diagnostics.audit.len(), 3);
        // Unregister promotes the second (P5). Unknown id: no new event.
        registry.unregister(id1).unwrap();
        assert_eq!(
            registry.unregister(ExtensionId(u64::MAX)),
            Err(ExtensionError::UnknownExtension)
        );
        assert!(registry.consult(&f13_ctx(&orbs)).is_some());
        assert_eq!(second.calls(), 1);
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.providers, 1);
        assert_eq!(
            diagnostics.lifecycle,
            vec![
                lifecycle_event(1, LifecycleAction::Registered, id1.0, "first"),
                lifecycle_event(2, LifecycleAction::Registered, id2.0, "second"),
                lifecycle_event(3, LifecycleAction::Revoked, id1.0, "first"),
            ]
        );
    }

    fn lifecycle_event(seq: u64, action: LifecycleAction, id: u64, name: &str) -> LifecycleEvent {
        LifecycleEvent {
            seq,
            action,
            id,
            name: name.to_string(),
        }
    }

    /// W6: boundary validation fails closed — an oversized batch and any
    /// non-finite component are declined + audited (vanilla runs, P6/P7);
    /// the exact-max batch is valid (boundary exact in both directions).
    #[test]
    fn ext6a_payload_validation_fails_closed() {
        let registry = ForkRegistry::default();
        let probe = ForkProbe::new("validating", CAP_FORK_F13);
        register(&registry, &probe);
        let orbs = [orb_input(1)];
        // Oversized: MAX_FORK_ORB_UPDATES + 1 updates → declined.
        *probe.updates.lock().unwrap() = (0..=(MAX_FORK_ORB_UPDATES as i32))
            .map(orb_update)
            .collect();
        assert!(registry.consult(&f13_ctx(&orbs)).is_none());
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.declined, 1);
        assert_eq!(diagnostics.counters.replaced, 0);
        assert_eq!(diagnostics.audit[0].outcome, ForkAuditOutcome::Declined);
        assert_eq!(
            diagnostics.audit[0].detail,
            "payload oversized or non-finite"
        );
        // Exactly at the max is valid.
        *probe.updates.lock().unwrap() = (0..MAX_FORK_ORB_UPDATES as i32).map(orb_update).collect();
        assert!(registry.consult(&f13_ctx(&orbs)).is_some());
        assert_eq!(registry.diagnostics().counters.replaced, 1);
        // NaN velocity → declined; Inf position → declined; finite → ok.
        let mut nan = orb_update(1);
        nan.velocity[0] = f64::NAN;
        *probe.updates.lock().unwrap() = vec![nan];
        assert!(registry.consult(&f13_ctx(&orbs)).is_none());
        let mut inf = orb_update(1);
        inf.position[2] = f64::INFINITY;
        *probe.updates.lock().unwrap() = vec![inf];
        assert!(registry.consult(&f13_ctx(&orbs)).is_none());
        *probe.updates.lock().unwrap() = vec![orb_update(1)];
        assert!(registry.consult(&f13_ctx(&orbs)).is_some());
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.declined, 3);
        assert_eq!(diagnostics.counters.replaced, 2);
        assert!(
            diagnostics
                .audit
                .iter()
                .filter(|e| e.outcome == ForkAuditOutcome::Declined)
                .all(|e| e.detail == "payload oversized or non-finite")
        );
    }

    /// W3 (registry half): a Decline is counted, audited with its bounded
    /// reason, and the payload never reaches the site.
    #[test]
    fn ext6a_decline_is_counted_and_reason_bounded() {
        struct Verbose {
            manifest: ExtensionManifest,
            reason: String,
        }
        impl ForkProvider for Verbose {
            fn manifest(&self) -> &ExtensionManifest {
                &self.manifest
            }
            fn fork(&self, _ctx: &ForkContext<'_>) -> ForkDecision<'_> {
                ForkDecision::Decline {
                    reason: &self.reason,
                }
            }
        }
        let registry = ForkRegistry::default();
        let provider: Arc<dyn ForkProvider> = Arc::new(Verbose {
            manifest: manifest("verbose", CAP_FORK_F13),
            reason: "x".repeat(MAX_REASON_LEN + 64),
        });
        registry
            .register(manifest("verbose", CAP_FORK_F13), Arc::clone(&provider))
            .unwrap();
        let orbs = [orb_input(1)];
        assert!(registry.consult(&f13_ctx(&orbs)).is_none());
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.declined, 1);
        assert_eq!(diagnostics.counters.replaced, 0);
        let entry = diagnostics.audit.into_iter().next().unwrap();
        assert_eq!(entry.outcome, ForkAuditOutcome::Declined);
        assert_eq!(entry.detail.chars().count(), MAX_REASON_LEN);
    }

    /// W7/N6 (budget half): the provider cap is exact in both directions —
    /// the 16th registration is admitted, the 17th fails closed with
    /// [`ExtensionError::ForkBudget`], consumes no id and emits no
    /// lifecycle event; after one unregister the next admission reuses the
    /// dense id (no gap).
    #[test]
    fn ext6a_provider_budget_exact_boundary() {
        let registry = ForkRegistry::default();
        let mut ids = Vec::new();
        for index in 0..MAX_FORK_PROVIDERS {
            let probe = ForkProbe::new(&format!("p{index}"), CAP_FORK_F13);
            ids.push(register(&registry, &probe));
        }
        assert_eq!(registry.diagnostics().providers, MAX_FORK_PROVIDERS);
        let overflow = ForkProbe::new("overflow", CAP_FORK_F13);
        assert_eq!(
            registry.register(
                manifest("overflow", CAP_FORK_F13),
                Arc::clone(&overflow) as Arc<dyn ForkProvider>,
            ),
            Err(ExtensionError::ForkBudget)
        );
        // The rejected registration consumed no id and emitted no event.
        assert_eq!(overflow.calls(), 0);
        assert_eq!(registry.diagnostics().providers, MAX_FORK_PROVIDERS);
        assert_eq!(registry.diagnostics().lifecycle.len(), MAX_FORK_PROVIDERS);
        // After one unregister, the next admission continues the dense
        // mint: the rejected registration never consumed an id, so the
        // next admitted id is 17 (= MAX_FORK_PROVIDERS + 1), not a gap
        // left by the rejection.
        registry.unregister(ids[0]).unwrap();
        let next = ForkProbe::new("next", CAP_FORK_F13);
        let id = register(&registry, &next);
        assert_eq!(
            id,
            ExtensionId((MAX_FORK_PROVIDERS + 1) as u64),
            "the rejected id is never minted"
        );
        // Negative with positive trigger: an unknown id errors, no event.
        assert_eq!(
            registry.unregister(ExtensionId(u64::MAX)),
            Err(ExtensionError::UnknownExtension)
        );
        // 16 Registered + 1 Revoked (ids[0]) + 1 Registered (next) = 18.
        assert_eq!(registry.diagnostics().lifecycle.len(), 18);
    }

    /// Manifest validation matches the other seams exactly (single source
    /// of truth), and the audit ring stays bounded (drops oldest past
    /// [`AUDIT_CAPACITY`], keeps the newest).
    #[test]
    fn ext6a_manifest_validation_and_audit_ring_bounds() {
        let registry = ForkRegistry::default();
        let probe = ForkProbe::new("busy", CAP_FORK_F13);
        let provider = Arc::clone(&probe) as Arc<dyn ForkProvider>;
        assert_eq!(
            registry.register(manifest("", CAP_FORK_F13), Arc::clone(&provider)),
            Err(ExtensionError::EmptyName)
        );
        assert_eq!(
            registry.register(
                manifest(&"n".repeat(MAX_NAME_LEN + 1), CAP_FORK_F13),
                Arc::clone(&provider)
            ),
            Err(ExtensionError::NameTooLong)
        );
        let mut empty_version = manifest("v", CAP_FORK_F13);
        empty_version.version = String::new();
        assert_eq!(
            registry.register(empty_version, Arc::clone(&provider)),
            Err(ExtensionError::EmptyVersion)
        );
        let mut long_version = manifest("v", CAP_FORK_F13);
        long_version.version = "v".repeat(MAX_VERSION_LEN + 1);
        assert_eq!(
            registry.register(long_version, provider),
            Err(ExtensionError::VersionTooLong)
        );
        // Rejected registrations left the registry untouched.
        assert_eq!(registry.diagnostics().providers, 0);
        // The audit ring drops the oldest past AUDIT_CAPACITY (never blocks).
        let live = ForkProbe::new("busy", CAP_FORK_F13);
        live.deny.store(true, Ordering::Relaxed);
        register(&registry, &live);
        let orbs = [orb_input(1)];
        let total = AUDIT_CAPACITY + 32;
        for _ in 0..total {
            assert!(registry.consult(&f13_ctx(&orbs)).is_none());
        }
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.audit.len(), AUDIT_CAPACITY);
        assert_eq!(
            diagnostics.audit.first().unwrap().sequence,
            total as u64 - AUDIT_CAPACITY as u64 + 1
        );
        assert_eq!(diagnostics.audit.last().unwrap().sequence, total as u64);
        assert_eq!(diagnostics.counters.declined, total as u64);
    }

    /// EXT-6b: a typed probe returning the consulted fork's payload
    /// variant (F14 thorns / F9 drowning), recording each snapshot.
    /// EXT-6c grows the F7 fall arm the same way (additive); EXT-6d
    /// grows the F10 fire arm the same way (additive).
    struct TypedProbe {
        manifest: ExtensionManifest,
        calls: AtomicU64,
        procs: StdMutex<Vec<ThornsProc>>,
        drowning: StdMutex<DrowningUpdate>,
        fall: StdMutex<FallDamageUpdate>,
        fire: StdMutex<FireDamageUpdate>,
        last_thorns: StdMutex<Vec<ThornsInput>>,
        last_air: StdMutex<AirInput>,
        last_fall: StdMutex<FallInput>,
        last_fire: StdMutex<FireInput>,
    }
    impl TypedProbe {
        fn new(name: &str, capabilities: u32) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities,
                },
                calls: AtomicU64::new(0),
                procs: StdMutex::new(Vec::new()),
                drowning: StdMutex::new(DrowningUpdate {
                    air: 300,
                    drown: false,
                    damage: 0.0,
                }),
                fall: StdMutex::new(FallDamageUpdate { damage: 0.0 }),
                fire: StdMutex::new(FireDamageUpdate { damage: 0.0 }),
                last_thorns: StdMutex::new(Vec::new()),
                last_air: StdMutex::new(EMPTY_AIR),
                last_fall: StdMutex::new(EMPTY_FALL),
                last_fire: StdMutex::new(EMPTY_FIRE),
            })
        }
        fn calls(&self) -> u64 {
            self.calls.load(Ordering::Relaxed)
        }
    }
    impl ForkProvider for TypedProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn fork(&self, ctx: &ForkContext<'_>) -> ForkDecision<'_> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            match ctx.fork {
                ForkId::F14 => {
                    *self.last_thorns.lock().unwrap() = ctx.thorns.to_vec();
                    ForkDecision::Replace(ForkPayload::ThornsProcs {
                        procs: self.procs.lock().unwrap().clone(),
                    })
                }
                ForkId::F9 => {
                    *self.last_air.lock().unwrap() = *ctx.air;
                    ForkDecision::Replace(ForkPayload::Drowning(*self.drowning.lock().unwrap()))
                }
                // EXT-6c: the F7 arm is additive; the foreign-fork Decline
                // for every other fork is untouched.
                ForkId::F7 => {
                    *self.last_fall.lock().unwrap() = *ctx.fall;
                    ForkDecision::Replace(ForkPayload::FallDamage(*self.fall.lock().unwrap()))
                }
                // EXT-6d: the F10 arm is additive; the foreign-fork Decline
                // for every other fork is untouched.
                ForkId::F10 => {
                    *self.last_fire.lock().unwrap() = *ctx.fire;
                    ForkDecision::Replace(ForkPayload::FireDamage(*self.fire.lock().unwrap()))
                }
                _ => ForkDecision::Decline {
                    reason: "typed probe: foreign fork",
                },
            }
        }
    }

    fn register_typed(registry: &ForkRegistry, probe: &Arc<TypedProbe>) -> ExtensionId {
        registry
            .register(
                manifest(&probe.manifest.name, probe.manifest.capabilities),
                Arc::clone(probe) as Arc<dyn ForkProvider>,
            )
            .unwrap()
    }
    fn thorns_ctx<'a>(thorns: &'a [ThornsInput]) -> ForkContext<'a> {
        ForkContext {
            fork: ForkId::F14,
            orbs: &[],
            thorns,
            air: &EMPTY_AIR,
            // EXT-6c: mechanical growth only — the F14 helper's inputs
            // are untouched.
            fall: &EMPTY_FALL,
            // EXT-6d: mechanical growth only — the F14 helper's inputs
            // are untouched.
            fire: &EMPTY_FIRE,
            // EXT-6e: mechanical growth only — the F14 helper's inputs
            // are untouched.
            damage: &EMPTY_DAMAGE,
            // EXT-6f: mechanical growth only — the helper's inputs
            // are untouched.
            durability: &EMPTY_DURABILITY,
            mining: &EMPTY_MINING,
            // EXT-6g: mechanical context growth only — the F14 site's inputs and
            // computation are untouched (the ext6g/ext6 witnesses pin them).
            hunger: &EMPTY_HUNGER,
            catalog: &EMPTY_CATALOG,
            // EXT-6g2: mechanical context growth only — the
            // untouched sites' inputs and computation stay pinned by
            // their own witnesses (the ext6a..ext6g evidence).
            hazard: &EMPTY_HAZARD,
        }
    }
    fn air_ctx<'a>(air: &'a AirInput) -> ForkContext<'a> {
        ForkContext {
            fork: ForkId::F9,
            orbs: &[],
            thorns: &[],
            air,
            // EXT-6c: mechanical growth only — the F9 helper's inputs
            // are untouched.
            fall: &EMPTY_FALL,
            // EXT-6d: mechanical growth only — the F9 helper's inputs
            // are untouched.
            fire: &EMPTY_FIRE,
            // EXT-6e: mechanical growth only — the F9 helper's inputs
            // are untouched.
            damage: &EMPTY_DAMAGE,
            // EXT-6f: mechanical growth only — the helper's inputs
            // are untouched.
            durability: &EMPTY_DURABILITY,
            mining: &EMPTY_MINING,
            // EXT-6g: mechanical context growth only — the F9 site's inputs and
            // computation are untouched (the ext6g/ext6 witnesses pin them).
            hunger: &EMPTY_HUNGER,
            catalog: &EMPTY_CATALOG,
            // EXT-6g2: mechanical context growth only — the
            // untouched sites' inputs and computation stay pinned by
            // their own witnesses (the ext6a..ext6g evidence).
            hazard: &EMPTY_HAZARD,
        }
    }
    fn fall_ctx<'a>(fall: &'a FallInput) -> ForkContext<'a> {
        ForkContext {
            fork: ForkId::F7,
            orbs: &[],
            thorns: &[],
            air: &EMPTY_AIR,
            fall,
            // EXT-6d: mechanical growth only — the F7 helper's inputs
            // are untouched.
            fire: &EMPTY_FIRE,
            // EXT-6e: mechanical growth only — the F7 helper's inputs
            // are untouched.
            damage: &EMPTY_DAMAGE,
            // EXT-6f: mechanical growth only — the helper's inputs
            // are untouched.
            durability: &EMPTY_DURABILITY,
            mining: &EMPTY_MINING,
            // EXT-6g: mechanical context growth only — the F7 site's inputs and
            // computation are untouched (the ext6g/ext6 witnesses pin them).
            hunger: &EMPTY_HUNGER,
            catalog: &EMPTY_CATALOG,
            // EXT-6g2: mechanical context growth only — the
            // untouched sites' inputs and computation stay pinned by
            // their own witnesses (the ext6a..ext6g evidence).
            hazard: &EMPTY_HAZARD,
        }
    }
    fn fire_ctx<'a>(fire: &'a FireInput) -> ForkContext<'a> {
        ForkContext {
            fork: ForkId::F10,
            orbs: &[],
            thorns: &[],
            air: &EMPTY_AIR,
            // EXT-6d: the F10 helper passes the empty per-fork snapshots
            // (the F10 site does the same).
            fall: &EMPTY_FALL,
            fire,
            // EXT-6e: mechanical growth only — the F10 helper's inputs
            // are untouched.
            damage: &EMPTY_DAMAGE,
            // EXT-6f: mechanical growth only — the helper's inputs
            // are untouched.
            durability: &EMPTY_DURABILITY,
            mining: &EMPTY_MINING,
            // EXT-6g: mechanical context growth only — the F10 site's inputs and
            // computation are untouched (the ext6g/ext6 witnesses pin them).
            hunger: &EMPTY_HUNGER,
            catalog: &EMPTY_CATALOG,
            // EXT-6g2: mechanical context growth only — the
            // untouched sites' inputs and computation stay pinned by
            // their own witnesses (the ext6a..ext6g evidence).
            hazard: &EMPTY_HAZARD,
        }
    }
    fn thorn_input(slot: usize, level: u8) -> ThornsInput {
        ThornsInput { slot, level }
    }
    fn air_input(air: i32) -> AirInput {
        AirInput {
            air,
            in_water_eye: true,
            water_breathing: false,
            oxygen_bonus: 0.0,
        }
    }
    fn fall_input(landed_fall: f64, safe: f64, landing: FallLanding) -> FallInput {
        FallInput {
            landed_fall,
            safe_fall_distance: safe,
            landing,
        }
    }

    /// EXT-6b W6 (registry half): the F14 boundary fails closed — an
    /// oversized batch or non-finite/negative damage is Declined + audited
    /// (vanilla runs, P6/P7); the exact-max batch is valid (boundary exact
    /// in both directions). Positive trigger: a valid payload replaces
    /// after the invalid ones declined, and the snapshot reached the
    /// provider.
    #[test]
    fn ext6b_thorns_payload_validation_fails_closed() {
        let registry = ForkRegistry::default();
        let probe = TypedProbe::new("validating14", CAP_FORK_F14);
        register_typed(&registry, &probe);
        let thorns = [thorn_input(6, 3)];
        // Oversized: MAX_FORK_THORNS_PROCS + 1 procs → declined.
        *probe.procs.lock().unwrap() = (0..=(MAX_FORK_THORNS_PROCS as u8))
            .map(|i| ThornsProc {
                slot: usize::from(i),
                damage: 1.0,
                wear: 2,
            })
            .collect();
        assert!(registry.consult(&thorns_ctx(&thorns)).is_none());
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.declined, 1);
        assert_eq!(diagnostics.counters.replaced, 0);
        assert_eq!(diagnostics.audit[0].outcome, ForkAuditOutcome::Declined);
        assert_eq!(diagnostics.audit[0].fork, 14);
        assert_eq!(
            diagnostics.audit[0].detail,
            "payload oversized or non-finite"
        );
        // Exactly at the max is valid.
        *probe.procs.lock().unwrap() = (0..MAX_FORK_THORNS_PROCS as u8)
            .map(|i| ThornsProc {
                slot: usize::from(i),
                damage: 1.0,
                wear: 2,
            })
            .collect();
        assert!(registry.consult(&thorns_ctx(&thorns)).is_some());
        assert_eq!(registry.diagnostics().counters.replaced, 1);
        // NaN damage → declined; negative damage → declined.
        *probe.procs.lock().unwrap() = vec![ThornsProc {
            slot: 6,
            damage: f32::NAN,
            wear: 2,
        }];
        assert!(registry.consult(&thorns_ctx(&thorns)).is_none());
        *probe.procs.lock().unwrap() = vec![ThornsProc {
            slot: 6,
            damage: -1.0,
            wear: 2,
        }];
        assert!(registry.consult(&thorns_ctx(&thorns)).is_none());
        // Finite non-negative → ok; the snapshot reached the provider.
        *probe.procs.lock().unwrap() = vec![ThornsProc {
            slot: 6,
            damage: 2.5,
            wear: 2,
        }];
        assert!(registry.consult(&thorns_ctx(&thorns)).is_some());
        assert_eq!(*probe.last_thorns.lock().unwrap(), vec![thorn_input(6, 3)]);
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.declined, 3);
        assert_eq!(diagnostics.counters.replaced, 2);
    }

    /// EXT-6b W6 (registry half): the F9 boundary fails closed — air
    /// outside the vanilla domain [`MIN_FORK_AIR`, `MAX_FORK_AIR`] or
    /// non-finite/negative damage is Declined + audited; the domain bounds
    /// are valid in both directions.
    #[test]
    fn ext6b_drowning_payload_validation_fails_closed() {
        let registry = ForkRegistry::default();
        let probe = TypedProbe::new("validating9", CAP_FORK_F9);
        register_typed(&registry, &probe);
        let air = air_input(300);
        // Out of domain on both sides → declined.
        for bad in [MAX_FORK_AIR + 1, MIN_FORK_AIR - 1] {
            *probe.drowning.lock().unwrap() = DrowningUpdate {
                air: bad,
                drown: false,
                damage: 0.0,
            };
            assert!(
                registry.consult(&air_ctx(&air)).is_none(),
                "air {bad} must decline"
            );
        }
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.declined, 2);
        assert_eq!(diagnostics.audit[1].fork, 9);
        // The domain bounds are valid.
        for good in [MIN_FORK_AIR, MAX_FORK_AIR] {
            *probe.drowning.lock().unwrap() = DrowningUpdate {
                air: good,
                drown: true,
                damage: 2.0,
            };
            assert!(
                registry.consult(&air_ctx(&air)).is_some(),
                "air {good} must replace"
            );
        }
        // NaN damage → declined.
        *probe.drowning.lock().unwrap() = DrowningUpdate {
            air: 100,
            drown: true,
            damage: f32::NAN,
        };
        assert!(registry.consult(&air_ctx(&air)).is_none());
        assert_eq!(*probe.last_air.lock().unwrap(), air);
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.declined, 3);
        assert_eq!(diagnostics.counters.replaced, 2);
    }

    /// EXT-6b: the per-fork context snapshots are independent — the empty
    /// registry is the disabled identity for all three forks (one len
    /// check, zero counters), and a grant for one fork never consults the
    /// others (the capability-skip identity). Positive trigger: the
    /// granted fork replaces.
    #[test]
    fn ext6b_per_fork_context_snapshots_are_independent() {
        let registry = ForkRegistry::default();
        let thorns = [thorn_input(6, 3)];
        let air = air_input(299);
        // Empty registry: every fork is the disabled identity.
        for ctx in [f13_ctx(&[]), thorns_ctx(&thorns), air_ctx(&air)] {
            assert!(registry.consult(&ctx).is_none());
        }
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters, ForkCounters::default());
        assert!(diagnostics.audit.is_empty());
        // An F14-only registration replaces F14 only; F9/F13 fall to the
        // capability-skip identity (the provider never runs for them).
        let probe = TypedProbe::new("f14-only", CAP_FORK_F14);
        register_typed(&registry, &probe);
        assert!(registry.consult(&thorns_ctx(&thorns)).is_some());
        assert!(registry.consult(&air_ctx(&air)).is_none());
        assert!(registry.consult(&f13_ctx(&[])).is_none());
        assert_eq!(probe.calls(), 1, "only the granted fork consults");
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.replaced, 1);
        assert_eq!(diagnostics.counters.capability_skipped, 2);
    }

    /// EXT-6c W6 (registry half): the F7 boundary fails closed — non-
    /// finite or negative damage is Declined + audited (vanilla runs,
    /// P6/P7); zero is the valid lower bound (a provider may zero a
    /// landing). Single fixed-size struct: no batch cap applies (the
    /// [`DrowningUpdate`] precedent). Positive trigger: the valid payload
    /// replaces after the invalid ones declined, and the snapshot reached
    /// the provider.
    /// DETECTS: validation arm dropped, bound inverted, audit misattributed.
    #[test]
    fn ext6c_fall_payload_validation_fails_closed() {
        let registry = ForkRegistry::default();
        let probe = TypedProbe::new("validating7", CAP_FORK_F7);
        register_typed(&registry, &probe);
        let fall = fall_input(4.0, 3.0, FallLanding::Plain);
        // NaN damage → declined; negative damage → declined.
        for bad in [f32::NAN, f32::INFINITY, -1.0] {
            *probe.fall.lock().unwrap() = FallDamageUpdate { damage: bad };
            assert!(
                registry.consult(&fall_ctx(&fall)).is_none(),
                "damage {bad} must decline"
            );
        }
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.declined, 3);
        assert_eq!(diagnostics.counters.replaced, 0);
        for entry in &diagnostics.audit {
            assert_eq!(entry.fork, 7);
            assert_eq!(entry.outcome, ForkAuditOutcome::Declined);
            assert_eq!(entry.detail, "payload oversized or non-finite");
        }
        // Zero is valid (the exact lower bound).
        *probe.fall.lock().unwrap() = FallDamageUpdate { damage: 0.0 };
        assert!(registry.consult(&fall_ctx(&fall)).is_some());
        // Finite positive → valid; the snapshot reached the provider.
        *probe.fall.lock().unwrap() = FallDamageUpdate { damage: 5.5 };
        assert!(registry.consult(&fall_ctx(&fall)).is_some());
        assert_eq!(*probe.last_fall.lock().unwrap(), fall);
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.declined, 3);
        assert_eq!(diagnostics.counters.replaced, 2);
        assert_eq!(
            diagnostics.audit[3].outcome,
            ForkAuditOutcome::Replaced { entries: 1 }
        );
        assert_eq!(diagnostics.audit[3].fork, 7);
    }

    /// EXT-6c: the F7 context snapshot is independent — the empty registry
    /// is the disabled identity for F7 (one len check, zero counters), an
    /// F7 grant never consults F9/F13/F14, and the typed input (landed
    /// fall, safe distance, landing class) reaches the provider exactly.
    /// Positive trigger: the granted F7 fork replaces.
    /// DETECTS: context field crossed between forks, snapshot lost.
    #[test]
    fn ext6c_fall_context_snapshot_is_independent() {
        let registry = ForkRegistry::default();
        let fall = fall_input(7.5, 4.0, FallLanding::Bed);
        assert!(registry.consult(&fall_ctx(&fall)).is_none());
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters, ForkCounters::default());
        assert!(diagnostics.audit.is_empty());
        let probe = TypedProbe::new("f7-only", CAP_FORK_F7);
        register_typed(&registry, &probe);
        *probe.fall.lock().unwrap() = FallDamageUpdate { damage: 2.0 };
        assert!(registry.consult(&fall_ctx(&fall)).is_some());
        assert_eq!(
            *probe.last_fall.lock().unwrap(),
            FallInput {
                landed_fall: 7.5,
                safe_fall_distance: 4.0,
                landing: FallLanding::Bed,
            },
            "the typed F7 snapshot must reach the provider exactly"
        );
        // The same registrant never serves the other forks (capability
        // skip; the provider is not consulted for them).
        assert!(registry.consult(&f13_ctx(&[orb_input(1)])).is_none());
        assert!(
            registry
                .consult(&thorns_ctx(&[thorn_input(6, 3)]))
                .is_none()
        );
        assert!(registry.consult(&air_ctx(&air_input(300))).is_none());
        assert_eq!(probe.calls(), 1, "only the granted fork consults");
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.replaced, 1);
        assert_eq!(diagnostics.counters.capability_skipped, 3);
    }

    /// EXT-6d W6 (registry half): the F10 boundary fails closed — non-
    /// finite or negative damage is Declined + audited (vanilla runs,
    /// P6/P7); zero is the valid lower bound (a provider may zero a fire
    /// tick — the site's `accepts_damage` gate then runs no hurt, exactly
    /// like the vanilla `None`). Single fixed-size struct: no batch cap
    /// applies (the [`FallDamageUpdate`] precedent). Positive trigger: the
    /// valid payload replaces after the invalid ones declined, and the
    /// snapshot reached the provider.
    /// DETECTS: validation arm dropped, bound inverted, audit misattributed.
    #[test]
    fn ext6d_fire_payload_validation_fails_closed() {
        let registry = ForkRegistry::default();
        let probe = TypedProbe::new("validating10", CAP_FORK_F10);
        register_typed(&registry, &probe);
        let fire = fire_input(159, false, true);
        // NaN damage → declined; Inf damage → declined; negative → declined.
        for bad in [f32::NAN, f32::INFINITY, -1.0] {
            *probe.fire.lock().unwrap() = FireDamageUpdate { damage: bad };
            assert!(
                registry.consult(&fire_ctx(&fire)).is_none(),
                "damage {bad} must decline"
            );
        }
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.declined, 3);
        assert_eq!(diagnostics.counters.replaced, 0);
        for entry in &diagnostics.audit {
            assert_eq!(entry.fork, 10);
            assert_eq!(entry.outcome, ForkAuditOutcome::Declined);
            assert_eq!(entry.detail, "payload oversized or non-finite");
        }
        // Zero is valid (the exact lower bound).
        *probe.fire.lock().unwrap() = FireDamageUpdate { damage: 0.0 };
        assert!(registry.consult(&fire_ctx(&fire)).is_some());
        // Finite positive → valid; the snapshot reached the provider.
        *probe.fire.lock().unwrap() = FireDamageUpdate { damage: 4.0 };
        assert!(registry.consult(&fire_ctx(&fire)).is_some());
        assert_eq!(*probe.last_fire.lock().unwrap(), fire);
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.declined, 3);
        assert_eq!(diagnostics.counters.replaced, 2);
        assert_eq!(
            diagnostics.audit[3].outcome,
            ForkAuditOutcome::Replaced { entries: 1 }
        );
        assert_eq!(diagnostics.audit[3].fork, 10);
    }

    /// EXT-6d: the F10 context snapshot is independent — the empty
    /// registry is the disabled identity for F10 (one len check, zero
    /// counters), an F10 grant never consults F7/F9/F13/F14, and the
    /// typed input (fire ticks, lava, burn hit) reaches the provider
    /// exactly. Positive trigger: the granted F10 fork replaces.
    /// DETECTS: context field crossed between forks, snapshot lost.
    #[test]
    fn ext6d_fire_context_snapshot_is_independent() {
        let registry = ForkRegistry::default();
        let fire = fire_input(299, true, false);
        assert!(registry.consult(&fire_ctx(&fire)).is_none());
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters, ForkCounters::default());
        assert!(diagnostics.audit.is_empty());
        let probe = TypedProbe::new("f10-only", CAP_FORK_F10);
        register_typed(&registry, &probe);
        *probe.fire.lock().unwrap() = FireDamageUpdate { damage: 2.5 };
        assert!(registry.consult(&fire_ctx(&fire)).is_some());
        assert_eq!(
            *probe.last_fire.lock().unwrap(),
            FireInput {
                fire_ticks: 299,
                lava: true,
                burn_hit: false,
            },
            "the typed F10 snapshot must reach the provider exactly"
        );
        // The same registrant never serves the other forks (capability
        // skip; the provider is not consulted for them).
        assert!(registry.consult(&f13_ctx(&[orb_input(1)])).is_none());
        assert!(
            registry
                .consult(&thorns_ctx(&[thorn_input(6, 3)]))
                .is_none()
        );
        assert!(registry.consult(&air_ctx(&air_input(300))).is_none());
        assert!(
            registry
                .consult(&fall_ctx(&fall_input(4.0, 3.0, FallLanding::Plain)))
                .is_none()
        );
        assert_eq!(probe.calls(), 1, "only the granted fork consults");
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.counters.replaced, 1);
        assert_eq!(diagnostics.counters.capability_skipped, 4);
    }

    fn fire_input(fire_ticks: i32, lava: bool, burn_hit: bool) -> FireInput {
        FireInput {
            fire_ticks,
            lava,
            burn_hit,
        }
    }
}
