//! One shared, lazy lighting worker. Transactions publish blocks+lighting atomically.
use super::*;
use smolmc_world::{OverlayBudget, WorldLimits, terrain::ImportedTerrain};
use std::io;
use tokio::sync::{Notify, oneshot};

pub(crate) enum Reply {
    Client {
        sender: mpsc::Sender<crate::gameplay::Delivery>,
        closed: watch::Sender<bool>,
        wake: Arc<Notify>,
        positions: Vec<[i32; 3]>,
        sequence: i32,
        completion: Option<Box<crate::replication::items::Completion>>,
    },
    Control(oneshot::Sender<Result<(), WorldError>>),
}

pub(super) struct Job {
    at: tokio::time::Instant,
    handle: WorldHandle,
    original: InstanceOverlay,
    prepared: InstanceOverlay,
    base: Arc<ImportedTerrain>,
    positions: Vec<[i32; 3]>,
    lit_emitters: Vec<([i32; 3], u8)>,
    limits: WorldLimits,
    budget: Arc<OverlayBudget>,
    reply: Reply,
}

enum Wake {
    Job(Box<Job>),
    /// A blocking recompute finished (or failed); carries everything the
    /// commit + reply step needs. `None` never occurs while the worker owns
    /// a sender clone; treated as a no-op wake.
    Commit(Option<LightCompletion>),
    /// The job channel was closed (stop sentinel or all senders dropped):
    /// keep draining in-flight recomputes, then exit.
    Drain,
    Furnace,
}

/// Result of a detached blocking light recompute, routed back to the single
/// worker loop, which owns all commit ordering (W1).
struct LightCompletion {
    handle: WorldHandle,
    /// Overlay snapshot the commit CAS-checks against (`original`).
    original: InstanceOverlay,
    emitters_for_commit: Vec<([i32; 3], u8)>,
    at: tokio::time::Instant,
    result: Result<InstanceOverlay, WorldError>,
    reply: Reply,
}

pub(super) type Sender = mpsc::Sender<Option<Job>>;

impl Worlds {
    pub(crate) fn ensure_lighting_worker(self: &Arc<Self>) {
        let _ = self.light_sender();
    }

    pub(crate) fn start_active_furnace_lighting(self: &Arc<Self>) {
        let active = self
            .catalog
            .lock()
            .unwrap()
            .furnaces
            .values()
            .any(|(_, furnaces, _)| furnaces.has_active());
        if active {
            let _ = self.light_sender();
            self.furnace_wake.notify_one();
        }
    }

    fn light_sender(self: &Arc<Self>) -> &Sender {
        self.light_sender.get_or_init(|| {
            // M-4: up to RECOMPUTE_SLOTS concurrent `finish_lighting` calls
            // hold transient light-index charges on the shared OverlayBudget
            // at once, so a burst can hit GlobalOverlayBudgetExceeded that
            // the serialized baseline would have fit — conservative
            // direction only; committed state stays gate+CAS protected.
            /// W1 (option B): cap on concurrent in-flight blocking light
            /// recomputes. Only the recompute parallelizes: the job channel,
            /// the per-world `light_pending` gate and the CAS inside
            /// `commit_prepared` already make same-world overlap impossible,
            /// and this loop stays the single owner of commit ordering.
            /// Cross-world commits may interleave arbitrarily.
            const RECOMPUTE_SLOTS: usize = 3;
            let (tx, mut rx) = mpsc::channel::<Option<Job>>(8);
            let (ctx_tx, mut ctx_rx) = mpsc::unbounded_channel::<LightCompletion>();
            let slots = Arc::new(tokio::sync::Semaphore::new(RECOMPUTE_SLOTS));
            let inflight = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let weak = Arc::downgrade(self);
            let furnace_wake = Arc::clone(&self.furnace_wake);
            let task = tokio::spawn(async move {
                let mut next_furnace_due: Option<tokio::time::Instant> =
                    reconcile_furnace_lights(&weak).await;
                let mut draining = false;
                loop {
                    if draining && inflight.load(std::sync::atomic::Ordering::Acquire) == 0 {
                        break;
                    }
                    let wake = tokio::select! {
                        biased;
                        job = rx.recv() => match job {
                            // A `None` message is the stop sentinel; a `None`
                            // result means the channel closed. Both start the
                            // drain: in-flight recomputes still commit.
                            Some(Some(job)) => Wake::Job(Box::new(job)),
                            Some(None) | None => {
                                draining = true;
                                Wake::Drain
                            }
                        },
                        completion = ctx_rx.recv() => Wake::Commit(completion),
                        _ = furnace_wake.notified() => Wake::Furnace,
                        _ = async {
                            if let Some(due) = next_furnace_due {
                                tokio::time::sleep_until(due).await;
                            } else {
                                std::future::pending::<()>().await;
                            }
                        } => Wake::Furnace,
                    };
                    match wake {
                        Wake::Drain | Wake::Commit(None) => {}
                        Wake::Commit(Some(completion)) => {
                            // M-5: cross-world commit/reply order is no longer
                            // FIFO — completions arrive as recomputes finish.
                            // Per-world and per-member order stay preserved by
                            // the light_pending gate + each reply's own token;
                            // no vanilla or SmolMC contract dependency found
                            // (commands/blocks.rs retries Busy for <= 2 s).
                            inflight.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
                            commit_completion(&weak, completion).await;
                            next_furnace_due = reconcile_furnace_lights(&weak).await;
                        }
                        Wake::Furnace => {
                            next_furnace_due = reconcile_furnace_lights(&weak).await;
                        }
                        Wake::Job(job) => {
                            let Job {
                                at,
                                handle,
                                original,
                                prepared,
                                base,
                                positions,
                                lit_emitters,
                                limits,
                                budget,
                                reply,
                            } = *job;
                            let emitters_for_commit = lit_emitters.clone();
                            if smolmc_world::lighting::needs_recompute(
                                &base,
                                &original,
                                &prepared,
                                &positions,
                                &lit_emitters,
                            ) {
                                // W1: detach the blocking recompute (bounded by
                                // RECOMPUTE_SLOTS) instead of awaiting it inline;
                                // the commit still happens in this loop.
                                let previous = original.clone();
                                let compute_base = Arc::clone(&base);
                                let compute_emitters = lit_emitters.clone();
                                let slots = Arc::clone(&slots);
                                let ctx = ctx_tx.clone();
                                inflight.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                                tokio::spawn(async move {
                                    let Ok(_permit) = slots.acquire().await else {
                                        // Unreachable: the semaphore is never
                                        // closed while the worker holds it. The
                                        // worker's receive-side fetch_sub is the
                                        // matching decrement for the spawn-side
                                        // fetch_add — never decrement here (a
                                        // second decrement would underflow the
                                        // counter and hang the drain check).
                                        let _ = ctx.send(LightCompletion {
                                            handle,
                                            original: InstanceOverlay::new(),
                                            emitters_for_commit: Vec::new(),
                                            at,
                                            result: Err(WorldError::WorldBudgetExceeded),
                                            reply,
                                        });
                                        return;
                                    };
                                    let result = tokio::task::spawn_blocking(move || {
                                        let patch =
                                            smolmc_world::lighting::recompute_with_emitters(
                                                &compute_base,
                                                &previous,
                                                &prepared,
                                                &positions,
                                                &compute_emitters,
                                            )
                                            .map_err(|_| WorldError::WorldBudgetExceeded)?;
                                        WorldManager::finish_lighting(
                                            &compute_base,
                                            &prepared,
                                            patch,
                                            limits,
                                            &budget,
                                        )
                                    })
                                    .await
                                    .unwrap_or(Err(WorldError::WorldBudgetExceeded));
                                    let _ = ctx.send(LightCompletion {
                                        handle,
                                        original,
                                        emitters_for_commit,
                                        at,
                                        result,
                                        reply,
                                    });
                                });
                            } else {
                                // No observable light change: commit inline in
                                // this iteration exactly as before the refactor
                                // (never queue it: the drain check must not be
                                // able to break past an unprocessed completion).
                                commit_completion(
                                    &weak,
                                    LightCompletion {
                                        handle,
                                        original,
                                        emitters_for_commit,
                                        at,
                                        result: Ok(prepared),
                                        reply,
                                    },
                                )
                                .await;
                                next_furnace_due = reconcile_furnace_lights(&weak).await;
                            }
                        }
                    }
                }
            });
            *self.light_task.lock().unwrap() = Some(task);
            tx
        })
    }

    /// The single commit + reply site (W1). Runs on the worker loop; the
    /// catalog critical section is exactly the pre-refactor one.
    fn commit_light_completion(&self, completion: LightCompletion) {
        let LightCompletion {
            handle,
            original,
            emitters_for_commit,
            at,
            result,
            reply,
        } = completion;
        let (result, furnaces) = {
            let mut c = self.catalog.lock().unwrap();
            // `Level.setBlock` places unconditionally:
            // no player-occupancy rejection. A block
            // placed into a live player's head cell is
            // exactly how suffocation works
            // (`Entity.isInWall`), and the combat audit
            // rows fixture it; the collision
            // consequences are gameplay (the player
            // suffocates / is pushed out on movement).
            let result =
                result.and_then(|overlay| c.manager.commit_prepared(handle, &original, overlay));
            if c.light_pending.get(&handle.id) == Some(&handle) {
                c.light_pending.remove(&handle.id);
            }
            let furnaces = c
                .furnaces
                .get(&handle.id)
                .filter(|(h, _, _)| *h == handle)
                .map(|(_, f, _)| Arc::clone(f));
            if result.is_ok() {
                if let Some(furnaces) = &furnaces {
                    furnaces.set_published_lit(&emitters_for_commit);
                }
                if let Some(runtime) = c.worlds.get(&handle.id) {
                    runtime
                        .terrain
                        .send_replace(c.manager.validate(handle).unwrap().overlay.clone());
                }
                self.emit(&mut c, 5, handle, None, String::new(), None);
            }
            (result, furnaces)
        };
        #[cfg(test)]
        crate::perf::BLOCK_COMMIT.record(at.elapsed().as_micros() as u64);
        match reply {
            Reply::Control(tx) => {
                let _ = tx.send(result);
            }
            Reply::Client {
                sender,
                closed,
                wake,
                positions,
                sequence,
                completion,
            } => {
                if let Some(completion) = completion {
                    (*completion).finish(result.is_ok());
                }
                let mut packets = Vec::new();
                if let Ok(materials) = self.read(handle, &positions) {
                    let furnaces = materials
                        .iter()
                        .any(|m| m.is_furnace())
                        .then_some(furnaces)
                        .flatten();
                    for (pos, material) in positions.into_iter().zip(materials) {
                        let state = furnaces
                            .as_ref()
                            .map_or_else(|| material.state(), |f| f.rendered_state(pos, material));
                        packets.push(smolmc_protocol_777::play::block_correction(pos, state));
                    }
                }
                packets.push(smolmc_protocol_777::play::block_ack(sequence));
                if sender
                    .try_send(crate::gameplay::Delivery::TerrainCommitted {
                        world: handle,
                        at,
                        packets: packets.into(),
                    })
                    .is_err()
                {
                    closed.send_replace(true);
                    wake.notify_one();
                }
            }
        }
    }

    pub(crate) fn submit_terrain(
        self: &Arc<Self>,
        handle: WorldHandle,
        edits: Vec<([i32; 3], Material)>,
        client: bool,
        expected: Option<Vec<Material>>,
        reply: Reply,
    ) -> Result<(), WorldError> {
        let sender = self.light_sender();
        let permit = sender.try_reserve().map_err(|_| WorldError::Busy)?;
        let mut c = self.catalog.lock().unwrap();
        if c.container_anchors.iter().any(|&(world, position)| {
            world == handle && edits.iter().any(|(at, _)| *at == position)
        }) {
            return Err(WorldError::FeatureDisabled);
        }
        if c.chests
            .get(&handle.id)
            .filter(|(h, _, _)| *h == handle)
            .is_some_and(|(_, chests, _)| !chests.permits_terrain(&edits, client))
        {
            return Err(WorldError::FeatureDisabled);
        }
        if c.furnaces
            .get(&handle.id)
            .filter(|(h, _, _)| *h == handle)
            .is_some_and(|(_, furnaces, _)| !furnaces.permits_terrain(&edits, client))
        {
            return Err(WorldError::FeatureDisabled);
        }
        if c.light_pending.contains_key(&handle.id) {
            return Err(WorldError::Busy);
        }
        let i = c.manager.validate(handle)?;
        if client && !i.profile.enabled(smolmc_world::Feature::BlockInteractions) {
            return Err(WorldError::FeatureDisabled);
        }
        let base = i
            .template
            .terrain
            .clone()
            .ok_or(WorldError::UnsupportedFeature)?;
        if let Some(expected) = expected
            && (edits.len() != expected.len()
                || edits.iter().zip(expected).any(|((pos, _), expected)| {
                    i.overlay
                        .override_at(*pos)
                        .unwrap_or_else(|| i.template.material(*pos))
                        != expected
                }))
        {
            return Err(WorldError::Busy);
        }
        // EXT-1 (ADR-012): client/command funnel of the terrain authority
        // boundary. Providers are consulted after every guard and the
        // optimistic-concurrency precondition, before overlay preparation;
        // a rewrite re-enters normal validation below, so lighting, budget
        // and ack invariants stay intact. The borrowed instance reference
        // must end here: clone what the job needs first.
        let original = i.overlay.clone();
        let limits = i.profile.limits;
        let edits = match c.extensions.admit(handle, client, &edits) {
            crate::extensions::Admission::Proceed => edits,
            crate::extensions::Admission::Rewrite(replacement) => replacement,
            crate::extensions::Admission::Denied => return Err(WorldError::ExtensionDenied),
        };
        let prepared = c.manager.prepare_blocks(handle, &edits)?;
        let budget = c.manager.overlay_budget();
        let lit_emitters = c
            .furnaces
            .get(&handle.id)
            .filter(|(h, _, _)| *h == handle)
            .map(|(_, furnaces, _)| {
                furnaces.lit_emitters_for(tokio::time::Instant::now(), |pos| {
                    prepared
                        .override_at(pos)
                        .unwrap_or_else(|| base.material(pos))
                        .is_furnace()
                })
            })
            .unwrap_or_default();
        c.light_pending.insert(handle.id, handle);
        // W2: `Permit::send` is infallible (returns `()`), but if the worker's
        // receiver dies between the reservation above and this send — or
        // before it processes the queue — the job is dropped silently and
        // the per-world gate is never released (world stays Busy forever).
        // Detect the closed channel, release the gate, and report Busy.
        // Residual window (M-2): if the receiver dies after `is_closed()`
        // has read false and before `rx` is dropped, the job is still
        // dropped and the gate sticks; that race needs a multi-thread
        // runtime and is strictly smaller than the pre-fix window (the
        // baseline had no check at all).
        permit.send(Some(Job {
            at: tokio::time::Instant::now(),
            handle,
            original,
            prepared,
            base,
            positions: edits.iter().map(|e| e.0).collect(),
            lit_emitters,
            limits,
            budget,
            reply,
        }));
        if sender.is_closed() {
            if c.light_pending.get(&handle.id) == Some(&handle) {
                c.light_pending.remove(&handle.id);
            }
            return Err(WorldError::Busy);
        }
        Ok(())
    }

    pub(crate) async fn edit_terrain(
        self: &Arc<Self>,
        handle: WorldHandle,
        edits: Vec<([i32; 3], Material)>,
    ) -> Result<(), WorldError> {
        let (tx, rx) = oneshot::channel();
        self.submit_terrain(handle, edits, false, None, Reply::Control(tx))?;
        rx.await.map_err(|_| WorldError::Busy)?
    }

    pub(crate) fn try_system_edit(
        self: &Arc<Self>,
        handle: WorldHandle,
        edits: Vec<([i32; 3], Material)>,
    ) -> Result<(), WorldError> {
        let (tx, _rx) = oneshot::channel();
        self.submit_terrain(handle, edits, false, None, Reply::Control(tx))
    }

    pub(crate) async fn stop_lighting(&self) -> io::Result<()> {
        let task = self.light_task.lock().unwrap().take();
        if let Some(task) = task {
            if let Some(sender) = self.light_sender.get() {
                let _ = sender.send(None).await;
            }
            task.await.map_err(io::Error::other)?;
        }
        Ok(())
    }
}

/// Single commit + reply site shared by the inline fast path and the detached
/// recompute completions (W1): the worker loop stays the only place that
/// commits. If `Worlds` is already gone, only a control reply can still be
/// delivered.
async fn commit_completion(weak: &std::sync::Weak<Worlds>, completion: LightCompletion) {
    if let Some(worlds) = weak.upgrade() {
        worlds.commit_light_completion(completion);
    } else if let Reply::Control(tx) = completion.reply {
        let _ = tx.send(Err(WorldError::UnknownInstance));
    }
}

async fn reconcile_furnace_lights(weak: &std::sync::Weak<Worlds>) -> Option<tokio::time::Instant> {
    let worlds = weak.upgrade()?;
    let candidates: Vec<(WorldHandle, Arc<crate::furnace::Furnaces>)> = worlds
        .catalog
        .lock()
        .unwrap()
        .furnaces
        .values()
        .map(|(handle, furnaces, _)| (*handle, Arc::clone(furnaces)))
        .collect();
    let now = tokio::time::Instant::now();
    let mut next_due: Option<tokio::time::Instant> = None;
    for (handle, furnaces) in candidates {
        let setup = {
            let c = worlds.catalog.lock().unwrap();
            if c.light_pending.contains_key(&handle.id) {
                None
            } else if let Ok(i) = c.manager.validate(handle) {
                i.template.terrain.clone().map(|base| {
                    let original = i.overlay.clone();
                    let limits = i.profile.limits;
                    let budget = c.manager.overlay_budget();
                    (base, original, limits, budget)
                })
            } else {
                None
            }
        };
        let Some((base, original, limits, budget)) = setup else {
            continue;
        };
        let (changed, current_lit, world_due) = furnaces.reconcile_lit(now, |pos| {
            original
                .override_at(pos)
                .unwrap_or_else(|| base.material(pos))
                .is_furnace()
        });
        if let Some(due) = world_due {
            next_due = Some(next_due.map_or(due, |current| current.min(due)));
        }
        if changed.is_empty() {
            continue;
        }
        {
            let mut c = worlds.catalog.lock().unwrap();
            if c.light_pending.contains_key(&handle.id)
                || !c
                    .manager
                    .validate(handle)
                    .is_ok_and(|i| i.overlay.same_snapshot(&original))
            {
                continue;
            }
            c.light_pending.insert(handle.id, handle);
        }
        #[cfg(test)]
        let started = tokio::time::Instant::now();
        let emitters_for_commit = current_lit.clone();
        let snapshot = original.clone();
        let compute = tokio::task::spawn_blocking(move || {
            let block = smolmc_world::lighting::recompute_block_light(
                &base,
                &snapshot,
                &snapshot,
                &changed,
                &current_lit,
                true,
                false,
            )
            .map_err(|_| WorldError::WorldBudgetExceeded)?;
            WorldManager::finish_lighting(
                &base,
                &snapshot,
                smolmc_world::lighting::LightPatch {
                    sky: Default::default(),
                    block,
                },
                limits,
                &budget,
            )
        })
        .await
        .unwrap_or(Err(WorldError::WorldBudgetExceeded));
        let updated = {
            let mut c = worlds.catalog.lock().unwrap();
            let result =
                compute.and_then(|overlay| c.manager.commit_prepared(handle, &original, overlay));
            if c.light_pending.get(&handle.id) == Some(&handle) {
                c.light_pending.remove(&handle.id);
            }
            if result.is_ok() {
                furnaces.set_published_lit(&emitters_for_commit);
                if let Some(runtime) = c.worlds.get(&handle.id) {
                    runtime
                        .terrain
                        .send_replace(c.manager.validate(handle).unwrap().overlay.clone());
                }
                true
            } else {
                false
            }
        };
        #[cfg(test)]
        if updated {
            crate::perf::FURNACE_LIGHT.record(started.elapsed().as_micros() as u64);
        }
        if updated {
            furnaces.notify_changed();
        }
    }
    next_due
}

// ============================================================================
// Lighting-worker parity fixtures (W1/W2 refactor safety gate) + directional
// scale probe. The EXPECTED_* constants are FNV-1a/64 digests of the canonical
// serialization of the observable outcomes (emitted light section set with full
// bytes, plus per-position sky/block nibbles at fixed probes), pinned on
// UNMODIFIED code. Any W1/W2 change must reproduce them byte-identically.
// ============================================================================
#[cfg(all(test, feature = "vanilla-likeness"))]
mod parity_fixtures {
    use super::*;
    use smolmc_world::terrain::{ImportBounds, ImportedTerrain, Packed, Section, TerrainChunk};
    use std::collections::BTreeMap;
    use std::fmt::Write as _;

    /// Deterministic fixture terrain, same shape as the m1d_probe terrain
    /// fixture: bounds [-16,48,-16]..[48,96,48], section y 48..63 all Stone,
    /// everything above air, base relit (sky light computed).
    fn fixture_terrain() -> Arc<ImportedTerrain> {
        let bounds = ImportBounds {
            min: [-16, 48, -16],
            max: [48, 96, 48],
        };
        let mut chunks = BTreeMap::new();
        for pos in bounds.chunks() {
            let mut sections: Vec<Option<Section>> = (0..24).map(|_| None).collect();
            sections[7] = Some(Section {
                blocks: Packed::singleton(1, 4096),
                biomes: Packed::singleton(0, 64),
                sky: None,
                block_light: None,
            });
            chunks.insert(
                pos,
                Arc::new(TerrainChunk {
                    pos,
                    sections: sections.into_boxed_slice(),
                    light_sections: BTreeMap::new(),
                    bytes: 512,
                }),
            );
        }
        let mut base = ImportedTerrain {
            bounds,
            chunks,
            bytes: 8192,
            input_bytes: 0,
            clipped_blocks: 0,
            source_files: vec![],
            removed_palette_entries: BTreeMap::new(),
        };
        smolmc_world::lighting::relight_base(&mut base).unwrap();
        Arc::new(base)
    }

    fn hex(data: &[u8]) -> String {
        let mut s = String::with_capacity(data.len() * 2);
        for b in data {
            let _ = write!(s, "{b:02x}");
        }
        s
    }

    fn fnv1a64(s: &str) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in s.as_bytes() {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    /// Canonical observable serialization. For each world (sorted by tag):
    /// every emitted sky and block light section (sorted by key, full 2048-byte
    /// nibble dump — the section patch set itself), then the sky/block light
    /// nibbles at the fixed probe positions.
    fn canonical(
        worlds: &[(&str, &InstanceOverlay, &[[i32; 3]])],
        base: &ImportedTerrain,
    ) -> String {
        let mut out = String::new();
        for (tag, overlay, probes) in worlds {
            let mut sky: Vec<_> = overlay.light_sections().collect();
            sky.sort_by_key(|(k, _)| (k.0.x, k.0.z, k.1));
            let mut block: Vec<_> = overlay.block_light_sections().collect();
            block.sort_by_key(|(k, _)| (k.0.x, k.0.z, k.1));
            for (k, data) in sky {
                let _ = write!(out, "W{tag} S {}/{}/{} {}\n", k.1, k.0.x, k.0.z, hex(data));
            }
            for (k, data) in block {
                let _ = write!(out, "W{tag} B {}/{}/{} {}\n", k.1, k.0.x, k.0.z, hex(data));
            }
            for p in *probes {
                let _ = write!(
                    out,
                    "W{tag} P {},{},{} {}/{}\n",
                    p[0],
                    p[1],
                    p[2],
                    smolmc_world::lighting::sky(base, overlay, *p),
                    smolmc_world::lighting::block_light(base, overlay, *p),
                );
            }
        }
        out
    }

    /// Compares the canonical digest; on mismatch prints the actual digest and
    /// (with VL_FIXTURE_DUMP=1) the full canonical dump.
    fn expect_digest(name: &str, canonical: &str, expected: &str) {
        let actual = format!("{:016x}", fnv1a64(canonical));
        if actual != expected {
            eprintln!("fixture {name} digest mismatch:\nexpected {expected}\nactual   {actual}");
            if std::env::var_os("VL_FIXTURE_DUMP").is_some() {
                eprintln!("{canonical}");
            }
            panic!(
                "fixture {name} digest mismatch (expected {expected}, actual {actual}; set VL_FIXTURE_DUMP=1 for the full dump)"
            );
        }
    }

    /// Asserts the action actually happened (material edits committed) and the
    /// per-world gate is released (no `light_pending` wedge).
    fn assert_committed(
        service: &crate::Service,
        world: WorldHandle,
        edits: &[([i32; 3], Material)],
    ) {
        let positions: Vec<[i32; 3]> = edits.iter().map(|&(p, _)| p).collect();
        let expected: Vec<Material> = edits.iter().map(|&(_, m)| m).collect();
        assert_eq!(
            service.read_blocks(world, &positions).unwrap(),
            expected,
            "precondition: edits must be committed for {world:?}"
        );
        assert!(
            service
                .worlds
                .catalog
                .lock()
                .unwrap()
                .light_pending
                .is_empty(),
            "light_pending must be empty after an awaited edit for {world:?}"
        );
    }

    // Pinned on UNMODIFIED 9a67324 code (baseline-fixtures.log, 2026-12-21):
    // FNV-1a/64 of canonical(). Any change here means the refactor altered an
    // observable lighting outcome.
    const EXPECTED_INCREMENTAL: &str = "ff7c528c77a8ec84";
    /// Full canonical dump of the small incremental case (1 sky section + 7
    /// probes), captured together with EXPECTED_INCREMENTAL on unmodified code.
    const EXPECTED_INCREMENTAL_DUMP: &str = "W0 S 4/0/0 fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff0ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff
W0 P 10,64,10 15/0
W0 P 11,64,10 15/0
W0 P 10,64,11 0/0
W0 P 9,64,10 15/0
W0 P 10,63,10 0/0
W0 P 12,64,12 15/0
W0 P 10,62,10 0/0
";
    const EXPECTED_STORM: &str = "38438ff8a6560aeb";
    const EXPECTED_EMITTER: &str = "033fae3ad77a833d";
    const EXPECTED_MULTI_WORLD: &str = "dcfc114050ad4b76";
    const EXPECTED_STORM_THEN_INCREMENTAL: &str = "acae901a2541f1df";

    fn storm_edits() -> Vec<([i32; 3], Material)> {
        // 81 air->stone placements at y=64: row z=8 spans x -16..47 (64),
        // row z=9 spans x -16..0 (17). >64 dirty positions force the dense
        // block-light fallback in recompute_block_light.
        let mut edits = Vec::new();
        for x in -16..48 {
            edits.push(([x, 64, 8], Material::Stone));
        }
        for x in -16..1 {
            edits.push(([x, 64, 9], Material::Stone));
        }
        edits
    }

    /// (a) Incremental path: a few opaque placements followed by opaque
    /// removals (dirty set far below the 64-position dense threshold).
    #[tokio::test(start_paused = true)]
    async fn fixture_incremental_opaque_removals() {
        let base = fixture_terrain();
        let service = crate::Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8.5, 64.0, 8.5],
        )
        .unwrap();
        let world = service.default_world().unwrap();
        service
            .worlds
            .edit_terrain(
                world,
                vec![
                    ([10, 64, 10], Material::Stone),
                    ([11, 64, 10], Material::Stone),
                    ([10, 64, 11], Material::Stone),
                ],
            )
            .await
            .unwrap();
        service
            .worlds
            .edit_terrain(
                world,
                vec![([10, 64, 10], Material::Air), ([11, 64, 10], Material::Air)],
            )
            .await
            .unwrap();
        assert_committed(
            &service,
            world,
            &[([10, 64, 10], Material::Air), ([11, 64, 10], Material::Air)],
        );
        assert_eq!(
            service.read_blocks(world, &[[10, 64, 11]]).unwrap(),
            vec![Material::Stone]
        );
        let overlay = service.worlds.terrain_snapshot(world).unwrap();
        let probes = [
            [10, 64, 10],
            [11, 64, 10],
            [10, 64, 11],
            [9, 64, 10],
            [10, 63, 10],
            [12, 64, 12],
            [10, 62, 10],
        ];
        let canon = canonical(&[("0", &overlay, &probes)], &base);
        expect_digest("incremental", &canon, EXPECTED_INCREMENTAL);
        assert_eq!(canon, EXPECTED_INCREMENTAL_DUMP, "incremental full dump");
        if std::env::var_os("VL_FIXTURE_DUMP").is_some() {
            eprintln!("{canon}");
        }
        service.shutdown().await.unwrap();
    }

    /// (b) Opacity-change storm: 81 placements in one batch (>64 dirty
    /// positions) forcing the dense block-light fallback.
    #[tokio::test(start_paused = true)]
    async fn fixture_opacity_storm_dense_fallback() {
        let base = fixture_terrain();
        let service = crate::Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8.5, 64.0, 8.5],
        )
        .unwrap();
        let world = service.default_world().unwrap();
        let edits = storm_edits();
        service
            .worlds
            .edit_terrain(world, edits.clone())
            .await
            .unwrap();
        assert_committed(&service, world, &edits);
        let overlay = service.worlds.terrain_snapshot(world).unwrap();
        let probes = [
            [0, 64, 8],
            [0, 63, 8],
            [0, 65, 8],
            [47, 64, 8],
            [-16, 64, 9],
            [0, 64, 10],
            [20, 64, 20],
        ];
        let canon = canonical(&[("0", &overlay, &probes)], &base);
        expect_digest("storm", &canon, EXPECTED_STORM);
        if std::env::var_os("VL_FIXTURE_DUMP").is_some() {
            eprintln!("{canon}");
        }
        service.shutdown().await.unwrap();
    }

    /// (c) Emitter addition: a torch (emission 14) is placed and later
    /// removed; both the lit and the cleared observable states are pinned.
    #[tokio::test(start_paused = true)]
    async fn fixture_emitter_addition_torch() {
        let base = fixture_terrain();
        let service = crate::Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8.5, 64.0, 8.5],
        )
        .unwrap();
        let world = service.default_world().unwrap();
        service
            .worlds
            .edit_terrain(world, vec![([20, 64, 20], Material::Torch)])
            .await
            .unwrap();
        assert_committed(&service, world, &[([20, 64, 20], Material::Torch)]);
        let lit = service.worlds.terrain_snapshot(world).unwrap();
        service
            .worlds
            .edit_terrain(world, vec![([20, 64, 20], Material::Air)])
            .await
            .unwrap();
        assert_committed(&service, world, &[([20, 64, 20], Material::Air)]);
        let cleared = service.worlds.terrain_snapshot(world).unwrap();
        let probes = [
            [20, 64, 20],
            [21, 64, 20],
            [24, 64, 20],
            [33, 64, 20],
            [34, 64, 20],
            [20, 65, 20],
            [20, 64, 21],
        ];
        let canon = canonical(
            &[("lit", &lit, &probes), ("cleared", &cleared, &probes)],
            &base,
        );
        expect_digest("emitter", &canon, EXPECTED_EMITTER);
        if std::env::var_os("VL_FIXTURE_DUMP").is_some() {
            eprintln!("{canon}");
        }
        service.shutdown().await.unwrap();
    }

    /// (d) Multi-world interleaved submits: two worlds recomputed
    /// concurrently through the single worker; both final states serialized.
    #[tokio::test(start_paused = true)]
    async fn fixture_multi_world_interleaved_submits() {
        let base = fixture_terrain();
        let service = crate::Service::with_terrain_instances(
            2,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8.5, 64.0, 8.5],
        )
        .unwrap();
        let mut worlds = service.worlds.list();
        worlds.sort_by_key(|h| (h.id.0, h.generation));
        assert_eq!(worlds.len(), 2);
        let (w0, w1) = (worlds[0], worlds[1]);
        let edits0: Vec<([i32; 3], Material)> = (0..16)
            .map(|i| ([i as i32, 64, 8], Material::Stone))
            .collect();
        let mut edits1 = vec![([24, 64, 24], Material::Torch)];
        edits1.extend((0..5).map(|i| ([30 + i as i32, 64, 24], Material::Stone)));
        let (r0, r1) = tokio::join!(
            service.worlds.edit_terrain(w0, edits0.clone()),
            service.worlds.edit_terrain(w1, edits1.clone()),
        );
        r0.unwrap();
        r1.unwrap();
        assert_committed(&service, w0, &edits0);
        assert_committed(&service, w1, &edits1);
        let o0 = service.worlds.terrain_snapshot(w0).unwrap();
        let o1 = service.worlds.terrain_snapshot(w1).unwrap();
        let probes0 = [
            [0, 64, 8],
            [15, 64, 8],
            [0, 63, 8],
            [8, 64, 9],
            [20, 64, 20],
        ];
        let probes1 = [
            [24, 64, 24],
            [25, 64, 24],
            [28, 64, 24],
            [34, 64, 24],
            [24, 65, 24],
            [0, 64, 8],
        ];
        let canon = canonical(&[("0", &o0, &probes0), ("1", &o1, &probes1)], &base);
        expect_digest("multi-world", &canon, EXPECTED_MULTI_WORLD);
        if std::env::var_os("VL_FIXTURE_DUMP").is_some() {
            eprintln!("{canon}");
        }
        service.shutdown().await.unwrap();
    }

    /// Storm followed by a small removal batch inside the storm region:
    /// exercises the incremental path reading a previous overlay that already
    /// carries light sections (patch identity against a non-empty previous).
    #[tokio::test(start_paused = true)]
    async fn fixture_storm_then_incremental() {
        let base = fixture_terrain();
        let service = crate::Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8.5, 64.0, 8.5],
        )
        .unwrap();
        let world = service.default_world().unwrap();
        let storm = storm_edits();
        service.worlds.edit_terrain(world, storm).await.unwrap();
        let removals: Vec<([i32; 3], Material)> = vec![
            ([0, 64, 8], Material::Air),
            ([1, 64, 8], Material::Air),
            ([16, 64, 8], Material::Air),
            ([0, 64, 9], Material::Air),
            ([5, 64, 8], Material::Air),
        ];
        service
            .worlds
            .edit_terrain(world, removals.clone())
            .await
            .unwrap();
        assert_committed(&service, world, &removals);
        let overlay = service.worlds.terrain_snapshot(world).unwrap();
        let probes = [
            [0, 64, 8],
            [1, 64, 8],
            [16, 64, 8],
            [0, 64, 9],
            [5, 64, 8],
            [0, 63, 8],
            [2, 64, 8],
            [20, 64, 20],
        ];
        let canon = canonical(&[("0", &overlay, &probes)], &base);
        expect_digest(
            "storm-then-incremental",
            &canon,
            EXPECTED_STORM_THEN_INCREMENTAL,
        );
        if std::env::var_os("VL_FIXTURE_DUMP").is_some() {
            eprintln!("{canon}");
        }
        service.shutdown().await.unwrap();
    }

    /// Shutdown must drain an in-flight job: today buffered jobs are processed
    /// before the None sentinel, so a fire-and-forget edit is still committed
    /// when stop_lighting returns. Pins that behavior for the W1 drain logic.
    #[tokio::test(start_paused = true)]
    async fn shutdown_drains_inflight_light_job() {
        let base = fixture_terrain();
        let service = crate::Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8.5, 64.0, 8.5],
        )
        .unwrap();
        let world = service.default_world().unwrap();
        service
            .worlds
            .try_system_edit(world, vec![([5, 64, 5], Material::Stone)])
            .unwrap();
        service.worlds.stop_lighting().await.unwrap();
        assert_eq!(
            service.read_blocks(world, &[[5, 64, 5]]).unwrap(),
            vec![Material::Stone],
            "stop_lighting must drain in-flight lighting jobs before returning"
        );
        service.destroy_world(world).unwrap();
        service.shutdown().await.unwrap();
    }

    /// Per-world serialization under concurrent submits: while one job is in
    /// flight for a world, a second submit for the SAME world must be
    /// rejected Busy (the `light_pending` gate W1 relies on for same-world
    /// safety). After the first commits, the second edit succeeds and both
    /// edits are visible. Deterministic on the current-thread runtime: the
    /// first submit sets the gate synchronously before its await.
    #[tokio::test(start_paused = true)]
    async fn same_world_concurrent_submits_serialize() {
        let base = fixture_terrain();
        let service = crate::Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8.5, 64.0, 8.5],
        )
        .unwrap();
        let world = service.default_world().unwrap();
        let (tx_a, rx_a) = oneshot::channel();
        let (tx_b, _rx_b) = oneshot::channel();
        service
            .worlds
            .submit_terrain(
                world,
                vec![([5, 64, 5], Material::Stone)],
                false,
                None,
                Reply::Control(tx_a),
            )
            .unwrap();
        let second = service.worlds.submit_terrain(
            world,
            vec![([6, 64, 6], Material::Stone)],
            false,
            None,
            Reply::Control(tx_b),
        );
        assert_eq!(
            second,
            Err(WorldError::Busy),
            "same-world submit while a job is in flight must be Busy"
        );
        assert_eq!(rx_a.await.unwrap().unwrap(), ());
        // Gate released: the second edit now applies.
        service
            .worlds
            .edit_terrain(world, vec![([6, 64, 6], Material::Stone)])
            .await
            .unwrap();
        assert_committed(
            &service,
            world,
            &[([5, 64, 5], Material::Stone), ([6, 64, 6], Material::Stone)],
        );
        assert_eq!(
            service
                .read_blocks(world, &[[5, 64, 5], [6, 64, 6]])
                .unwrap(),
            vec![Material::Stone, Material::Stone]
        );
        service.shutdown().await.unwrap();
    }

    /// W2 mechanism: `Permit::send` is infallible and silently drops into a
    /// closed channel; `Sender::is_closed()` is the detection signal the
    /// submit path uses to release the per-world gate and report Busy. Pins
    /// the tokio bounded-mpsc semantics the fix relies on, plus the
    /// reserve-level guard that catches a receiver that died earlier.
    #[tokio::test]
    async fn w2_closed_receiver_detection_mechanism() {
        let (tx, rx) = mpsc::channel::<Option<Job>>(8);
        let permit = tx.try_reserve().unwrap();
        drop(rx);
        // Send after receiver death: no panic, no error value — silent drop.
        permit.send(None);
        assert!(
            tx.is_closed(),
            "is_closed must detect the dead receiver (W2's signal)"
        );
        // A receiver that died before the reserve is caught by try_reserve.
        assert!(tx.try_reserve().is_err());
    }

    /// Directional scale probe (NOT a parity gate): N submits across four
    /// worlds through submit_terrain -> commit, reported as commits/s.
    /// 256-position air->stone batches force the dense block-light path so
    /// the measurement is recompute-bound (the small-edit regime is dominated
    /// by single-threaded async glue on the current-thread runtime and shows
    /// no W1 effect). The machine is shared; treat numbers as directional
    /// only. Prints the system load average before and after.
    #[tokio::test(start_paused = true)]
    async fn scale_probe_commits_per_second() {
        const WORLDS: usize = 4;
        const SUBMITS: usize = 60;
        const PER_BATCH: usize = 256;
        // Deterministic, collision-free sweep across 4 world layers of
        // 4096 columns (64x64) at y = 64..67: air->stone every position.
        fn edits_for(world: usize, i: usize) -> Vec<([i32; 3], Material)> {
            (0..PER_BATCH)
                .map(|j| {
                    let c = world * SUBMITS * PER_BATCH + i * PER_BATCH + j;
                    (
                        [
                            -16 + (c % 64) as i32,
                            64 + (c / 4096) as i32,
                            -16 + ((c / 64) % 64) as i32,
                        ],
                        Material::Stone,
                    )
                })
                .collect()
        }
        async fn submit_world(service: &crate::Service, world: WorldHandle, world_index: usize) {
            for i in 0..SUBMITS {
                service
                    .worlds
                    .edit_terrain(world, edits_for(world_index, i))
                    .await
                    .unwrap();
            }
        }
        let loadavg = |stage: &str| {
            if let Ok(out) = std::process::Command::new("sysctl")
                .arg("-n")
                .arg("vm.loadavg")
                .output()
            {
                println!(
                    "probe loadavg {stage}: {}",
                    String::from_utf8_lossy(&out.stdout).trim()
                );
            } else {
                println!("probe loadavg {stage}: unavailable");
            }
        };
        let base = fixture_terrain();
        let service = crate::Service::with_terrain_instances(
            WORLDS,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8.5, 64.0, 8.5],
        )
        .unwrap();
        let mut worlds = service.worlds.list();
        worlds.sort_by_key(|h| (h.id.0, h.generation));
        assert_eq!(worlds.len(), WORLDS);
        loadavg("before");
        let started = std::time::Instant::now();
        tokio::join!(
            submit_world(&service, worlds[0], 0),
            submit_world(&service, worlds[1], 1),
            submit_world(&service, worlds[2], 2),
            submit_world(&service, worlds[3], 3),
        );
        let elapsed = started.elapsed().as_secs_f64();
        loadavg("after");
        let commits = (SUBMITS * WORLDS) as f64;
        println!(
            "probe commits={:.0} elapsed={:.3}s commits_per_s={:.1} (worlds={WORLDS}, submits/world={SUBMITS}, batch={PER_BATCH})",
            commits,
            elapsed,
            commits / elapsed
        );
        // Correctness floor: every submit committed and no wedge remains.
        for w in worlds {
            assert!(
                service
                    .worlds
                    .catalog
                    .lock()
                    .unwrap()
                    .light_pending
                    .is_empty(),
                "probe: light_pending must drain"
            );
            let snap = service.worlds.terrain_snapshot(w).unwrap();
            assert_eq!(
                snap.edit_count(),
                SUBMITS * PER_BATCH,
                "probe: every sweep edit must be committed for {w:?}"
            );
        }
        service.shutdown().await.unwrap();
    }
}
