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
    edits: Vec<([i32; 3], Material)>,
    positions: Vec<[i32; 3]>,
    lit_emitters: Vec<([i32; 3], u8)>,
    limits: WorldLimits,
    budget: Arc<OverlayBudget>,
    reply: Reply,
}

enum Wake {
    Job(Option<Box<Job>>),
    Furnace,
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
            let (tx, mut rx) = mpsc::channel::<Option<Job>>(8);
            let weak = Arc::downgrade(self);
            let furnace_wake = Arc::clone(&self.furnace_wake);
            let task = tokio::spawn(async move {
                let mut next_furnace_due: Option<tokio::time::Instant> =
                    reconcile_furnace_lights(&weak).await;
                loop {
                    let wake = tokio::select! {
                        biased;
                        job = rx.recv() => match job {
                            Some(job) => Wake::Job(job.map(Box::new)),
                            None => break,
                        },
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
                        Wake::Job(None) => break,
                        Wake::Furnace => {
                            next_furnace_due = reconcile_furnace_lights(&weak).await;
                        }
                        Wake::Job(Some(job)) => {
                            let Job {
                                at,
                                handle,
                                original,
                                prepared,
                                base,
                                edits,
                                positions,
                                lit_emitters,
                                limits,
                                budget,
                                reply,
                            } = *job;
                            let emitters_for_commit = lit_emitters.clone();
                            let compute = if smolmc_world::lighting::needs_recompute(
                                &base,
                                &original,
                                &prepared,
                                &positions,
                                &lit_emitters,
                            ) {
                                let previous = original.clone();
                                let compute_base = Arc::clone(&base);
                                let compute_emitters = lit_emitters.clone();
                                tokio::task::spawn_blocking(move || {
                                    let patch = smolmc_world::lighting::recompute_with_emitters(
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
                                .unwrap_or(Err(WorldError::WorldBudgetExceeded))
                            } else {
                                Ok(prepared)
                            };
                            if let Some(worlds) = weak.upgrade() {
                                let (result, furnaces) = {
                                    let mut c = worlds.catalog.lock().unwrap();
                                    let occupied = edits
                                        .iter()
                                        .filter(|(pos, m)| {
                                            let prev = original
                                                .override_at(*pos)
                                                .unwrap_or_else(|| base.material(*pos));
                                            let toggle = (m.is_oak_door() && prev.is_oak_door())
                                                || (m.is_oak_trapdoor() && prev.is_oak_trapdoor())
                                                || (m.is_oak_fence_gate()
                                                    && prev.is_oak_fence_gate());
                                            !m.info().boxes.is_empty() && !toggle
                                        })
                                        .any(|(pos, m)| {
                                            c.worlds
                                                .get(&handle.id)
                                                .into_iter()
                                                .flat_map(|runtime| &runtime.collision_players)
                                                .filter_map(|entity| {
                                                    c.players[entity].game.as_ref()
                                                })
                                                .any(|g| {
                                                    g.try_lock().map_or(true, |g| {
                                                        !g.dead
                                                            && g.occupies_boxes(
                                                                *pos,
                                                                m.info().boxes,
                                                            )
                                                    })
                                                })
                                        });
                                    let result = if occupied {
                                        Err(WorldError::Busy)
                                    } else {
                                        compute.and_then(|overlay| {
                                            c.manager.commit_prepared(handle, &original, overlay)
                                        })
                                    };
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
                                            runtime.terrain.send_replace(
                                                c.manager.validate(handle).unwrap().overlay.clone(),
                                            );
                                        }
                                        worlds.emit(&mut c, 5, handle, None, String::new(), None);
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
                                        if let Ok(materials) = worlds.read(handle, &positions) {
                                            let furnaces = materials
                                                .iter()
                                                .any(|m| m.is_furnace())
                                                .then_some(furnaces)
                                                .flatten();
                                            for (pos, material) in
                                                positions.into_iter().zip(materials)
                                            {
                                                let state = furnaces.as_ref().map_or_else(
                                                    || material.state(),
                                                    |f| f.rendered_state(pos, material),
                                                );
                                                packets.push(
                                                    smolmc_protocol_777::play::block_correction(
                                                        pos, state,
                                                    ),
                                                );
                                            }
                                        }
                                        packets
                                            .push(smolmc_protocol_777::play::block_ack(sequence));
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
                                next_furnace_due = reconcile_furnace_lights(&weak).await;
                            } else if let Reply::Control(tx) = reply {
                                let _ = tx.send(Err(WorldError::UnknownInstance));
                            }
                        }
                    }
                }
            });
            *self.light_task.lock().unwrap() = Some(task);
            tx
        })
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
        let original = i.overlay.clone();
        let limits = i.profile.limits;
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
        permit.send(Some(Job {
            at: tokio::time::Instant::now(),
            handle,
            original,
            prepared,
            base,
            positions: edits.iter().map(|e| e.0).collect(),
            edits,
            lit_emitters,
            limits,
            budget,
            reply,
        }));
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
