//! World-task side effects of committed block commands.
//!
//! VANILLA: `world/level/Level.java` `destroyBlock(pos, true)` (level event
//! 2001 with `Block.getId(state)` for every non-fire block, then
//! `Block.dropResources`), `server/players/PlayerList.java` `broadcast`
//! (64-block radius of `ServerLevel.levelEvent`), and the neighbour updates
//! of non-strict `/setblock`, `/fill` and `/clone` placements
//! (`Level.updateNeighboursOnBlockSet`, `FallingBlock.onPlace`).
//!
//! Plus the dispenser mechanism: `DispenserBlock.neighborChanged`
//! (redstone trigger, `TRIGGER_DURATION = 4`), `DispenserBlock.tick` →
//! `dispenseFrom` (`DispenserBlockEntity.getRandomSlot`, behavior
//! dispatch) and the `DispenseItemBehavior` families
//! (`ProjectileDispenseBehavior`, `DefaultDispenseItemBehavior`).
use super::*;
use smolmc_world::Material;
use std::time::Duration;

/// `ClientboundLevelEventPacket(2001, pos, stateId, false)`.
fn destroy_event(pos: [i32; 3], state: i32) -> Vec<u8> {
    level_event(2001, pos, state)
}

/// `ServerLevel.levelEvent` → `ClientboundLevelEventPacket(id, pos, data, false)`.
fn level_event(event: i32, pos: [i32; 3], data: i32) -> Vec<u8> {
    let mut out = smolmc_protocol_777::login::Encoder::new(0x2f);
    out.raw(&event.to_be_bytes());
    out.raw(&smolmc_protocol_777::play::pack_block_pos(pos).to_be_bytes());
    out.raw(&data.to_be_bytes());
    out.boolean(false);
    out.finish()
}

/// Per-position dispenser state: the `TRIGGERED` flag
/// (`DispenserBlock.neighborChanged`) and the `Items` container
/// (`DispenserBlockEntity`) that `dispenseFrom` reads.
pub(super) struct DispenserState {
    pub triggered: bool,
    /// Non-empty container entries in slot order.
    pub items: Vec<(u8, pvp::Item)>,
}

/// The six neighbour offsets (`Direction.values()`).
const DIRS: [[i32; 3]; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [-1, 0, 0],
    [1, 0, 0],
    [0, 0, -1],
    [0, 0, 1],
];

/// `PoweredBlock` (`Blocks.java:1022`): the redstone block is a signal
/// source with `ownSignal` 15, so `hasNeighborSignal` sees it. LIMIT:
/// SmolMC's command path simulates no other signal source (lever, button,
/// torch, plate and wire outputs are not modelled).
fn is_signal_source(material: Material) -> bool {
    material.block().name == "minecraft:redstone_block"
}

/// `SignalGetter.hasNeighborSignal`: any of the six neighbours emits a
/// signal.
fn has_neighbor_signal(terrain: &smolmc_world::collision::TerrainSnapshot, pos: [i32; 3]) -> bool {
    DIRS.iter()
        .any(|d| is_signal_source(terrain.block([pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]])))
}

/// `DispenserBlock.neighborChanged`: `hasNeighborSignal(pos) ||
/// hasNeighborSignal(pos.above())`.
fn should_trigger(terrain: &smolmc_world::collision::TerrainSnapshot, pos: [i32; 3]) -> bool {
    has_neighbor_signal(terrain, pos) || has_neighbor_signal(terrain, [pos[0], pos[1] + 1, pos[2]])
}

/// `Direction.getStepX/Y/Z` and `get3DDataValue` of a dispenser facing.
fn facing_step(material: Material) -> Option<([f64; 3], i32)> {
    match material.property("facing")? {
        "north" => Some(([0., 0., -1.], 2)),
        "south" => Some(([0., 0., 1.], 3)),
        "west" => Some(([-1., 0., 0.], 4)),
        "east" => Some(([1., 0., 0.], 5)),
        "up" => Some(([0., 1., 0.], 1)),
        "down" => Some(([0., -1., 0.], 0)),
        _ => None,
    }
}

/// A uniform-fraction draw (`RandomSource.nextDouble`); the world RNG is
/// not modelled, so the openssl-backed `random_below` stands in.
fn random_fraction() -> f64 {
    f64::from(entities::random_below(u32::MAX)) / f64::from(u32::MAX)
}

/// `RandomSource.triangle(0.0, scale)`: two uniform draws subtracted.
fn triangle(scale: f64) -> f64 {
    (random_fraction() - random_fraction()) * scale
}

/// The sim entity a registered projectile maps to.
enum ProjectileKind {
    /// `ArrowItem.asProjectile`: owner-less, `Pickup.ALLOWED`.
    Arrow(entities::ArrowPayload),
    Snowball,
    Egg,
    /// `FireChargeItem.asProjectile`: a `SmallFireball`.
    FireCharge,
    WindCharge,
    Rocket,
    /// Registered by `DispenseItemBehavior.java:70-82` but not modelled:
    /// the sim needs potion/bottle contents a bare NBT stack does not
    /// carry. The dispense is skipped whole (no spawn, shrink, sound).
    Unsupported,
}

/// `ProjectileDispenseBehavior` config per registered item
/// (`ProjectileItem.DispenseConfig` defaults: power 1.1, uncertainty 6,
/// position `getDispensePosition(source, 0.7, (0, 0.1, 0))`, event 1002
/// unless overridden).
struct ProjectileSpec {
    power: f64,
    /// Per-axis triangle scale `0.0172275 * uncertainty`.
    spread: f64,
    /// Spawn position: `center + scale * facing_step + offset`.
    scale: f64,
    offset: [f64; 3],
    event: i32,
    kind: ProjectileKind,
}

fn projectile_spec(item: &str) -> Option<ProjectileSpec> {
    let default = |kind: ProjectileKind| ProjectileSpec {
        power: 1.1,
        spread: 0.0172275 * 6.0,
        scale: 0.7,
        offset: [0.0, 0.1, 0.0],
        event: 1002,
        kind,
    };
    Some(match item {
        "minecraft:arrow" => default(ProjectileKind::Arrow(entities::ArrowPayload::None)),
        // LIMIT: a tipped arrow's effects live in the stack's components;
        // a bare NBT entry carries none, so it flies as a plain arrow.
        "minecraft:tipped_arrow" => default(ProjectileKind::Arrow(entities::ArrowPayload::None)),
        "minecraft:spectral_arrow" => {
            default(ProjectileKind::Arrow(entities::ArrowPayload::Spectral))
        }
        "minecraft:egg" | "minecraft:blue_egg" | "minecraft:brown_egg" => {
            default(ProjectileKind::Egg)
        }
        "minecraft:snowball" => default(ProjectileKind::Snowball),
        "minecraft:fire_charge" => ProjectileSpec {
            power: 1.0,
            spread: 0.0172275 * 6.6666665,
            scale: 1.0,
            offset: [0.0, 0.0, 0.0],
            event: 1018,
            kind: ProjectileKind::FireCharge,
        },
        "minecraft:wind_charge" => ProjectileSpec {
            power: 1.0,
            spread: 0.0172275 * 6.6666665,
            scale: 1.0,
            offset: [0.0, 0.0, 0.0],
            event: 1051,
            kind: ProjectileKind::WindCharge,
        },
        "minecraft:firework_rocket" => ProjectileSpec {
            power: 0.5,
            spread: 0.0172275 * 1.0,
            scale: 0.5000099999997474,
            offset: [0.0, 0.0, 0.0],
            event: 1004,
            kind: ProjectileKind::Rocket,
        },
        "minecraft:splash_potion"
        | "minecraft:lingering_potion"
        | "minecraft:experience_bottle" => default(ProjectileKind::Unsupported),
        _ => return None,
    })
}

impl InstanceDir {
    // `items` parameter type is shared with `WorldOp::CommandBlocks`.
    #[allow(clippy::type_complexity)]
    pub(super) fn command_blocks(
        &mut self,
        destroyed: &[([i32; 3], Material)],
        updated: &[([i32; 3], Material)],
        // `items` payload type is shared with `WorldOp::CommandBlocks`.
        items: &[([i32; 3], Vec<(u8, pvp::Item)>)],
        // Furnace BE placements with `RecipesUsed` and bench.
        placed: &[([i32; 3], [(u16, u32); 8], u8)],
    ) {
        let at = Instant::now();
        for &(pos, material) in destroyed {
            if !material.is_fire() {
                let packets: Arc<[Vec<u8>]> = Arc::from([destroy_event(pos, material.state())]);
                let recipients: Vec<i32> = self
                    .members
                    .iter()
                    .filter(|(_, member)| {
                        let pose = member.pending.lock().unwrap().latest;
                        pose.ready
                            && (0..3)
                                .map(|i| (pose.state.position[i] - center_of(pos)[i]).powi(2))
                                .sum::<f64>()
                                < 64.0 * 64.0
                    })
                    .map(|(&id, _)| id)
                    .collect();
                for viewer in recipients {
                    self.critical(
                        viewer,
                        gameplay::Delivery::Packets {
                            entity: None,
                            packets: Arc::clone(&packets),
                            at,
                        },
                    );
                }
            }
        }
        let Some(ctx) = self.world_ctx() else {
            return;
        };
        if ctx.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
            for &(pos, material) in destroyed {
                // `Block.popResource`: the block centre, default pickup delay.
                let stack = items::explosion_loot(material);
                if stack == pvp::Item::Empty {
                    continue;
                }
                let Some(reservation) = self.reserve_item(ctx.item_config) else {
                    break;
                };
                self.item_spawn(
                    stack,
                    center_of(pos),
                    [0.0, 0.1, 0.0],
                    Duration::from_millis(500),
                    reservation,
                );
            }
        }
        for &(pos, mat) in updated {
            // `FallingBlock.onPlace` schedules with `getDelayAfterPlace`:
            // 2 ticks, except `DragonEggBlock` (5).
            let ticks = if mat.info().name == "minecraft:dragon_egg" {
                5
            } else {
                2
            };
            self.sim.queue_gravity_delay(pos, ticks);
            self.sim
                .queue_gravity_delay([pos[0], pos[1] + 1, pos[2]], ticks);
        }
        if !updated.is_empty() {
            self.fluids.notify_neighbors_from(updated, &ctx.terrain, at);
        }
        // Furnace block entities: a command placement replaces the BE with
        // the stored `RecipesUsed` (`Level.setBlockState`); a destroyed one
        // runs `preRemoveSideEffects` — the popped experience spawns as
        // split buckets (`ExperienceOrb.awardWithDirection`) at the block
        // centre.
        if let Some(furnaces) = ctx.furnaces.clone() {
            for &(pos, material) in destroyed {
                if !material.is_furnace() {
                    continue;
                }
                let xp = furnaces.break_used_xp(pos);
                if xp > 0 {
                    let centre = [
                        pos[0] as f64 + 0.5,
                        pos[1] as f64 + 0.5,
                        pos[2] as f64 + 0.5,
                    ];
                    for value in crate::furnace::xp_split(xp) {
                        self.sim_spawn_experience_orb(centre, value, 1, 0, false, None);
                    }
                }
            }
            for (pos, used, bench) in placed {
                furnaces.place_with_used(*pos, *used, *bench);
            }
        }
        let changed: Vec<[i32; 3]> = destroyed.iter().map(|e| e.0).collect();
        self.portal_update(updated, &changed);
        self.dispenser_command_updates(&ctx, destroyed, updated, items, at);
    }

    /// `Level.setBlock` replaces the block entity, then
    /// `DispenserBlock.neighborChanged` runs on every dispenser next to a
    /// changed block: a rising edge schedules the 4-tick dispense and
    /// broadcasts `TRIGGERED=true` (`setBlock(..., 2)` = UPDATE_CLIENTS),
    /// a falling edge only clears the flag (the scheduled tick is not
    /// cancelled).
    // `items` parameter type is shared with `WorldOp::CommandBlocks`.
    #[allow(clippy::type_complexity)]
    fn dispenser_command_updates(
        &mut self,
        ctx: &entities::WorldCtx,
        destroyed: &[([i32; 3], Material)],
        updated: &[([i32; 3], Material)],
        // `items` payload type is shared with `WorldOp::CommandBlocks`.
        items: &[([i32; 3], Vec<(u8, pvp::Item)>)],
        at: Instant,
    ) {
        for &(pos, material) in destroyed {
            if material.block().name == "minecraft:dispenser" {
                self.dispensers.remove(&pos);
            }
        }
        for &(pos, material) in updated {
            if material.block().name == "minecraft:dispenser" {
                let stored = items
                    .iter()
                    .find(|(placed, _)| *placed == pos)
                    .map(|(_, stored)| stored.clone())
                    .unwrap_or_default();
                self.dispensers.insert(
                    pos,
                    DispenserState {
                        triggered: false,
                        items: stored,
                    },
                );
            } else {
                self.dispensers.remove(&pos);
            }
        }
        let mut edges: Vec<([i32; 3], bool)> = Vec::new();
        for &(pos, _) in updated {
            for d in DIRS {
                let q = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
                let Some(state) = self.dispensers.get_mut(&q) else {
                    continue;
                };
                let powered = should_trigger(&ctx.terrain, q);
                if powered && !state.triggered {
                    state.triggered = true;
                    edges.push((q, true));
                    // `scheduleTick(pos, this, 4)`: TRIGGER_DURATION = 4;
                    // a virtual tick is 50 ms.
                    self.sim.queue_dispense(q, at);
                } else if !powered && state.triggered {
                    state.triggered = false;
                    edges.push((q, false));
                }
            }
        }
        for (pos, on) in edges {
            let Some(facing) = ctx.terrain.block(pos).property("facing").map(str::to_owned) else {
                continue;
            };
            let Some(next) = Material::parse(
                "minecraft:dispenser",
                Some(&format!("facing={facing},triggered={on}")),
            ) else {
                continue;
            };
            self.broadcast_block_update(pos, next, at);
        }
    }

    /// `ChunkMap.sendChanges` for one `sendBlockUpdated`: the chunk
    /// trackers of the position receive the block update
    /// (`replication/vibration.rs` pattern).
    fn broadcast_block_update(&self, pos: [i32; 3], material: Material, at: Instant) {
        let center = center_of(pos);
        let packets: Arc<[Vec<u8>]> = Arc::from([pvp::block_update(pos, material.state())]);
        let recipients: Vec<i32> = self
            .members
            .iter()
            .filter(|(_, member)| {
                let pose = member.pending.lock().unwrap().latest;
                pose.ready && pose.tracks_entity(center, super::PLAYER_TRACKING_CHUNKS)
            })
            .map(|(&id, _)| id)
            .collect();
        for viewer in recipients {
            self.critical(
                viewer,
                gameplay::Delivery::Packets {
                    entity: None,
                    packets: Arc::clone(&packets),
                    at,
                },
            );
        }
    }

    /// `ServerLevel.levelEvent`: the 64-block `PlayerList.broadcast`
    /// (the destroy-event recipient rule above).
    fn broadcast_level_event(&self, event: i32, pos: [i32; 3], data: i32, at: Instant) {
        let center = center_of(pos);
        let packets: Arc<[Vec<u8>]> = Arc::from([level_event(event, pos, data)]);
        let recipients: Vec<i32> = self
            .members
            .iter()
            .filter(|(_, member)| {
                let pose = member.pending.lock().unwrap().latest;
                pose.ready
                    && (0..3)
                        .map(|i| (pose.state.position[i] - center[i]).powi(2))
                        .sum::<f64>()
                        < 64.0 * 64.0
            })
            .map(|(&id, _)| id)
            .collect();
        for viewer in recipients {
            self.critical(
                viewer,
                gameplay::Delivery::Packets {
                    entity: None,
                    packets: Arc::clone(&packets),
                    at,
                },
            );
        }
    }

    /// `DispenserBlock.tick` → `dispenseFrom`: the scheduled 4-tick pass
    /// fires the stored projectile or drops the stored item.
    pub(super) fn dispense_from(&mut self, ctx: &entities::WorldCtx, pos: [i32; 3], now: Instant) {
        let Some(facing) = facing_step(ctx.terrain.block(pos)) else {
            return;
        };
        // `DispenserBlockEntity.getRandomSlot`: reservoir sampling over
        // the non-empty slots (`unpackLootTable(null)` is a no-op: no
        // loot table is modelled). LIMIT: the world RNG is replaced by
        // `random_below`.
        let slot = {
            let state = match self.dispensers.get(&pos) {
                Some(state) => state,
                // `dispenseFrom` logs and ignores a missing block entity.
                None => return,
            };
            let mut replace: Option<usize> = None;
            for index in 0..state.items.len() {
                if entities::random_below(index as u32 + 1) == 0 {
                    replace = Some(index);
                }
            }
            replace
        };
        let Some(slot) = slot else {
            // `dispenseFrom`: an empty container fires `levelEvent` 1001.
            // (The `GameEvent.BLOCK_ACTIVATE` is not modelled.)
            self.broadcast_level_event(1001, pos, 0, now);
            return;
        };
        let Some(item) = self
            .dispensers
            .get(&pos)
            .and_then(|state| state.items.get(slot))
            .map(|(_, item)| *item)
        else {
            return;
        };
        let Some(name) = item.info().map(|info| info.name) else {
            return;
        };
        let Some(spec) = projectile_spec(name) else {
            self.dispense_default_item(ctx, pos, facing, item, slot, now);
            return;
        };
        if matches!(spec.kind, ProjectileKind::Unsupported) {
            return;
        }
        // `ProjectileDispenseBehavior.execute` → `Projectile.getMovementToShoot`:
        // `(normalize(dir) + triangle(0, 0.0172275 * uncertainty) per
        // axis) * power`; the facing step is already unit length.
        let center = center_of(pos);
        let position = [
            center[0] + spec.scale * facing.0[0] + spec.offset[0],
            center[1] + spec.scale * facing.0[1] + spec.offset[1],
            center[2] + spec.scale * facing.0[2] + spec.offset[2],
        ];
        let velocity = std::array::from_fn(|axis| {
            let noise = (random_fraction() - random_fraction()) * spec.spread;
            (facing.0[axis] + noise) * spec.power
        });
        // `ArrowItem.asProjectile` spawns owner-less with ALLOWED pickup;
        // the sim maps every registered projectile onto its existing spawn.
        let spawned = match spec.kind {
            ProjectileKind::Arrow(payload) => self
                .sim_spawn_arrow(0, position, velocity, 2.0, false, false, 0, 0, payload, now)
                .is_some(),
            ProjectileKind::Snowball => self.sim_spawn_throwable(
                0,
                entities::ThrowableKind::Snowball,
                position,
                velocity,
                now,
            ),
            ProjectileKind::Egg => {
                self.sim_spawn_throwable(0, entities::ThrowableKind::Egg, position, velocity, now)
            }
            ProjectileKind::FireCharge => self
                .sim_spawn_hurting(
                    entities::HurtingKind::SmallFireball,
                    position,
                    velocity,
                    None,
                    now,
                )
                .is_some(),
            ProjectileKind::WindCharge => self.sim_spawn_throwable(
                0,
                entities::ThrowableKind::WindCharge,
                position,
                velocity,
                now,
            ),
            ProjectileKind::Rocket => self.sim_spawn_rocket(0, position, velocity, 0).is_some(),
            ProjectileKind::Unsupported => false,
        };
        if !spawned {
            // The sim caps are not vanilla; a failed spawn leaves the
            // stack, the sound and the animation untouched.
            return;
        }
        // `ProjectileDispenseBehavior.execute`: `dispensed.shrink(1)`,
        // then `dispenseFrom`'s `setItem(slot, result)` (count 0 clears).
        self.shrink_dispensed(pos, slot);
        // `ProjectileDispenseBehavior.playSound` (override or 1002) and
        // `DefaultDispenseItemBehavior.playAnimation` (2000, facing 3D).
        self.broadcast_level_event(spec.event, pos, 0, now);
        self.broadcast_level_event(2000, pos, facing.1, now);
    }

    /// `DefaultDispenseItemBehavior.execute` + `spawnItem`: drop one of
    /// the stack at `getDispensePosition(source)` (center + 0.7 * facing,
    /// y - 0.15625 on a horizontal axis) with the vanilla toss, then
    /// `playSound` (1000) and `playAnimation` (2000).
    fn dispense_default_item(
        &mut self,
        ctx: &entities::WorldCtx,
        pos: [i32; 3],
        facing: ([f64; 3], i32),
        stack: pvp::Item,
        slot: usize,
        now: Instant,
    ) {
        if ctx.item_config.policy == gameplay::InventoryPolicy::ArenaKit {
            return;
        }
        let Some(reservation) = self.reserve_item(ctx.item_config) else {
            return;
        };
        let center = center_of(pos);
        let y_drop = if facing.0[1] != 0.0 { 0.125 } else { 0.15625 };
        let scale = 0.0172275 * 6.0;
        let pow = random_fraction() * 0.1 + 0.2;
        let velocity = [
            facing.0[0] * pow + triangle(scale),
            0.2 + triangle(scale),
            facing.0[2] * pow + triangle(scale),
        ];
        let position = [
            center[0] + 0.7 * facing.0[0],
            center[1] + 0.7 * facing.0[1] - y_drop,
            center[2] + 0.7 * facing.0[2],
        ];
        // `dispensed.split(1)`: the dropped stack is one item.
        self.item_spawn(
            stack.with_count(1),
            position,
            velocity,
            Duration::from_millis(500),
            reservation,
        );
        self.shrink_dispensed(pos, slot);
        self.broadcast_level_event(1000, pos, 0, now);
        self.broadcast_level_event(2000, pos, facing.1, now);
    }

    /// `Container.setItem(slot, shrunk)`: one item leaves the stack, a
    /// count of zero clears the slot.
    fn shrink_dispensed(&mut self, pos: [i32; 3], slot: usize) {
        let Some(state) = self.dispensers.get_mut(&pos) else {
            return;
        };
        let Some((_, stack)) = state.items.get_mut(slot) else {
            return;
        };
        let count = stack.count();
        if count <= 1 {
            state.items.remove(slot);
        } else {
            *stack = stack.with_count(count - 1);
        }
    }
}

/// The block centre (`Vec3.atCenterOf`).
fn center_of(pos: [i32; 3]) -> [f64; 3] {
    pos.map(|c| f64::from(c) + 0.5)
}
