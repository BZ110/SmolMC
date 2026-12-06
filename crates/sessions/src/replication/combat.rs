//! Authoritative arena actions on the existing instance directory owner. No IO,
//! new task, idle-world iteration or blocking Java callback occurs here.
use super::*;
#[derive(Clone, Copy)]
struct DamageContext {
    source: EntitySnapshot,
    target: EntitySnapshot,
    damage_type: i32,
    kind: gameplay::AttackKind,
    secondary: bool,
}

fn delivery_bytes(event: &gameplay::Delivery) -> usize {
    std::mem::size_of::<gameplay::Delivery>()
        + match event {
            gameplay::Delivery::Packets { packets, .. }
            | gameplay::Delivery::Items { packets, .. }
            | gameplay::Delivery::TerrainCommitted { packets, .. } => packets
                .iter()
                .map(|p| p.len() + std::mem::size_of::<Vec<u8>>())
                .sum(),
            gameplay::Delivery::Batch(events) => events.iter().map(delivery_bytes).sum(),
            gameplay::Delivery::Charged { payload, .. } => delivery_bytes(payload),
            _ => 0,
        }
}
struct ShieldHit {
    target: i32,
    source_pos: [f64; 3],
    target_pose: EntitySnapshot,
    damage: f32,
    attacker_is_axe: bool,
}

struct DirectDamage {
    target: i32,
    source: i32,
    damage_type: i32,
    fresh: bool,
    velocity: Option<[f64; 3]>,
    old_inv: i32,
}

impl InstanceDir {
    pub(super) fn flush_critical_batch(&self) {
        if let Some(batch) = self.critical_batch.take() {
            for (id, batch) in batch {
                self.critical(id, gameplay::Delivery::Batch(batch.events));
            }
        }
    }
    pub(super) fn critical(&self, id: i32, message: gameplay::Delivery) {
        if let Some(batch) = self.critical_batch.borrow_mut().as_mut() {
            let pending = batch.entry(id).or_default();
            let bytes = if let gameplay::Delivery::Packets { packets, .. } = &message {
                packets.iter().map(Vec::len).sum()
            } else {
                0
            };
            if pending.events.len() < 128 && pending.bytes + bytes <= 65536 {
                pending.bytes += bytes;
                pending.events.push(message);
            } else if let Some(m) = self.members.get(&id) {
                let open = m.critical.as_ref().is_some_and(|tx| !tx.is_closed());
                if !m.closed.send_replace(true) && open {
                    self.metrics.slow_viewers.fetch_add(1, Relaxed);
                }
                if open {
                    m.wake.notify_one();
                }
            }
            return;
        }
        let Some(member) = self.members.get(&id) else {
            return;
        };
        if *member.closed.borrow() {
            return;
        }
        let Some(tx) = &member.critical else {
            return;
        };
        if tx.is_closed() {
            member.closed.send_replace(true);
            return;
        }
        let bytes = delivery_bytes(&message);
        let Some(charge) = gameplay::PacketCharge::reserve(
            Arc::clone(&member.reliable_bytes),
            Arc::clone(&self.reliable_bytes),
            bytes,
        ) else {
            if !member.closed.send_replace(true) {
                self.metrics.slow_viewers.fetch_add(1, Relaxed);
            }
            member.wake.notify_one();
            return;
        };
        match tx.try_send(gameplay::Delivery::Charged {
            payload: Box::new(message),
            charge,
        }) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_)) => {
                if !member.closed.send_replace(true) {
                    self.metrics.slow_viewers.fetch_add(1, Relaxed);
                }
                member.wake.notify_one();
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                member.closed.send_replace(true);
            }
        }
    }

    pub(super) fn broadcast_critical(&self, id: i32, packets: Vec<Vec<u8>>, own: bool) {
        let packets: Arc<[Vec<u8>]> = packets.into();
        let at = Instant::now();
        for &viewer in &self.members[&id].viewers {
            self.critical(
                viewer,
                gameplay::Delivery::Packets {
                    entity: Some(id),
                    packets: Arc::clone(&packets),
                    at,
                },
            );
        }
        if own {
            self.critical(
                id,
                gameplay::Delivery::Packets {
                    entity: None,
                    packets,
                    at,
                },
            );
        }
    }
    fn effects(&self, id: i32, position: [f64; 3], range: f64, packets: Vec<Vec<u8>>) {
        let packets: Arc<[Vec<u8>]> = packets.into();
        let at = Instant::now();
        for recipient in self.members[&id]
            .viewers
            .iter()
            .copied()
            .chain(std::iter::once(id))
        {
            let pose = self.members[&recipient].pending.lock().unwrap().latest;
            if pose.ready
                && (0..3)
                    .map(|i| (pose.state.position[i] - position[i]).powi(2))
                    .sum::<f64>()
                    < range * range
            {
                self.critical(
                    recipient,
                    gameplay::Delivery::Packets {
                        entity: None,
                        packets: Arc::clone(&packets),
                        at,
                    },
                );
            }
        }
    }
    fn sound(&self, id: i32, name: &str, position: [f64; 3]) {
        let mut bytes = [0u8; 8];
        let seed = if openssl::rand::rand_bytes(&mut bytes).is_ok() {
            i64::from_be_bytes(bytes)
        } else {
            self.metrics.combat_attacks.load(Relaxed) as i64
        };
        self.effects(id, position, 16., vec![pvp::sound(name, position, seed)]);
    }
    fn try_block_shield(
        &mut self,
        game: &mut gameplay::State,
        hit: ShieldHit,
        now: Instant,
    ) -> bool {
        if game.dead || !game.is_blocking(now) {
            return false;
        }
        let axes = gameplay::yaw_axes(hit.target_pose.rotation[0]);
        let to_src = [
            hit.source_pos[0] - hit.target_pose.position[0],
            hit.source_pos[2] - hit.target_pose.position[2],
        ];
        if axes[0] * to_src[0] + axes[1] * to_src[1] < 0. {
            return false;
        }
        let shield_slot = match game.active_use {
            Some(u) if u.hand == 1 => 45,
            _ => 36 + game.inventory.selected as usize,
        };
        if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
            let wear = hit.damage.ceil().max(1.) as u16 + 1;
            game.inventory.slots[shield_slot].wear(wear);
            game.inventory.changed();
        }
        let mut broadcast = Vec::new();
        let mut own = vec![
            game.inventory_packet(),
            game.inventory.attributes(hit.target),
        ];
        let equip = game.inventory.equipment(hit.target);
        broadcast.push(equip);
        if hit.attacker_is_axe {
            if let Some(flags) = game.cancel_use(hit.target) {
                broadcast.push(flags);
            }
            game.shield_cooldown_until = Some(now + std::time::Duration::from_secs(5));
            own.push(pvp::cooldown("minecraft:shield", 100));
        }
        self.critical(hit.target, gameplay::Delivery::packets(None, own));
        if !broadcast.is_empty() {
            self.broadcast_critical(hit.target, broadcast, false);
        }
        self.sound(
            hit.target,
            if hit.attacker_is_axe {
                "minecraft:item.shield.break"
            } else {
                "minecraft:item.shield.block"
            },
            hit.target_pose.position,
        );
        true
    }

    fn finish_direct_damage(&mut self, shared: gameplay::Shared, info: DirectDamage) {
        let target = info.target;
        let (health, dead, health_pkt, inv_update) = {
            let mut game = shared.lock().unwrap();
            let closed_menu = if game.dead { game.close_menu() } else { None };
            let inv_changed = info.old_inv != game.inventory.revision || closed_menu.is_some();
            let inv_update = inv_changed.then(|| {
                let mut own = Vec::new();
                if let Some(w) = closed_menu {
                    own.push(pvp::close_menu(w));
                }
                own.extend([game.inventory_packet(), game.inventory.attributes(target)]);
                (game.inventory.equipment(target), own)
            });
            (game.health, game.dead, game.health_packet(), inv_update)
        };
        let mut packets = vec![pvp::metadata(target, health)];
        if let Some((equip, own)) = inv_update {
            packets.push(equip);
            self.critical(target, gameplay::Delivery::packets(None, own));
        }
        if info.fresh {
            packets.extend([
                pvp::damage(target, info.source, info.damage_type),
                pvp::hurt(target, 0.),
            ]);
            if let Some(vel) = info.velocity {
                self.critical(
                    target,
                    gameplay::Delivery::packets(
                        None,
                        vec![pvp::velocity(target, gameplay::classic_velocity(vel))],
                    ),
                );
            }
        }
        if dead {
            self.metrics.combat_deaths.fetch_add(1, Relaxed);
            packets.push(pvp::death(target));
        }
        self.broadcast_critical(target, packets, true);
        self.critical(target, gameplay::Delivery::packets(None, vec![health_pkt]));
        if dead {
            self.critical(
                target,
                gameplay::Delivery::packets(None, vec![pvp::killed(target)]),
            );
            self.critical(target, gameplay::Delivery::Died);
        }
        self.sync_block_deadline(target);
    }

    pub(super) fn apply_survival_damage(
        &mut self,
        target: i32,
        damage: f32,
        damage_type: i32,
        use_armor: bool,
    ) {
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return;
        };
        let now = Instant::now();
        let (old_inv, fresh) = {
            let mut game = shared.lock().unwrap();
            if !game.item_active {
                return;
            }
            let old_inv = game.inventory.revision;
            let Some((_, fresh)) = game.hurt_with_armor(damage, now, use_armor) else {
                return;
            };
            game.schedule_regen(now);
            (old_inv, fresh)
        };
        self.finish_direct_damage(
            shared,
            DirectDamage {
                target,
                source: 0,
                damage_type,
                fresh,
                velocity: None,
                old_inv,
            },
        );
    }

    pub(super) fn apply_arrow_hit(
        &mut self,
        shooter: i32,
        target: i32,
        hit_pos: [f64; 3],
        vel: [f64; 3],
        damage: f32,
        now: Instant,
    ) -> bool {
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return false;
        };
        let target_pose = self.members[&target].pending.lock().unwrap().latest;
        let (old_inv, dmg_type, fresh, next_vel) = {
            let mut game = shared.lock().unwrap();
            if !game.item_active {
                return false;
            }
            if self.try_block_shield(
                &mut game,
                ShieldHit {
                    target,
                    source_pos: [hit_pos[0] - vel[0], hit_pos[1], hit_pos[2] - vel[2]],
                    target_pose: target_pose.state,
                    damage,
                    attacker_is_axe: false,
                },
                now,
            ) {
                return true;
            }
            game.refresh_terrain();
            game.advance_motion(now);
            let grounded = game.motion_state().2;
            let old_inv = game.inventory.revision;
            let old_vel = game.velocity;
            let dmg_type = game.damage_types.arrow;
            let Some((_, fresh)) = game.hurt_with_armor(damage, now, true) else {
                return false;
            };
            game.schedule_regen(now);
            let resistance = if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                game.inventory.resistance()
            } else {
                0.
            };
            let next_vel = gameplay::directed_knockback(
                old_vel,
                [vel[0], vel[2]],
                grounded,
                0.4000000059604645 * (1. - resistance),
            );
            game.velocity = next_vel;
            (old_inv, dmg_type, fresh, next_vel)
        };
        self.finish_direct_damage(
            shared,
            DirectDamage {
                target,
                source: shooter,
                damage_type: dmg_type,
                fresh,
                velocity: Some(next_vel),
                old_inv,
            },
        );
        false
    }

    pub(super) fn apply_explosion_hit(
        &mut self,
        target: i32,
        center: [f64; 3],
        damage: f32,
        kb: &mut [f64; 3],
        now: Instant,
    ) -> bool {
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return false;
        };
        let target_pose = self.members[&target].pending.lock().unwrap().latest;
        let (old_inv, dmg_type, fresh) = {
            let mut game = shared.lock().unwrap();
            if !game.item_active {
                return false;
            }
            if self.try_block_shield(
                &mut game,
                ShieldHit {
                    target,
                    source_pos: center,
                    target_pose: target_pose.state,
                    damage,
                    attacker_is_axe: false,
                },
                now,
            ) {
                return true;
            }
            game.refresh_terrain();
            game.advance_motion(now);
            let old_inv = game.inventory.revision;
            let dmg_type = game.damage_types.explosion;
            let Some((_, fresh)) = game.hurt_with_armor(damage, now, true) else {
                return false;
            };
            game.schedule_regen(now);
            game.velocity = *kb;
            (old_inv, dmg_type, fresh)
        };
        self.finish_direct_damage(
            shared,
            DirectDamage {
                target,
                source: 0,
                damage_type: dmg_type,
                fresh,
                velocity: None,
                old_inv,
            },
        );
        false
    }

    pub(super) fn set_world_time(&mut self, clock_id: i32, ticks: i64) {
        self.day_time = ticks;
        let pkt =
            Arc::<[Vec<u8>]>::from([smolmc_protocol_777::play::set_time(clock_id, ticks, 0.0)]);
        let at = Instant::now();
        let members: Vec<i32> = self.members.keys().copied().collect();
        for id in members {
            self.critical(
                id,
                gameplay::Delivery::Packets {
                    entity: None,
                    packets: Arc::clone(&pkt),
                    at,
                },
            );
        }
    }

    fn damage_target(
        &mut self,
        source: i32,
        target: i32,
        damage: f32,
        context: DamageContext,
    ) -> bool {
        let now = Instant::now();
        let attacker_is_axe = self
            .members
            .get(&source)
            .and_then(|m| m.game.as_ref())
            .is_some_and(|g| g.lock().unwrap().inventory.main().is_axe());
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return false;
        };
        let mut game = shared.lock().unwrap();
        game.refresh_terrain();
        game.advance_motion(now);
        if !game.item_active {
            return false;
        }
        if !context.secondary
            && self.try_block_shield(
                &mut game,
                ShieldHit {
                    target,
                    source_pos: context.source.position,
                    target_pose: context.target,
                    damage,
                    attacker_is_axe,
                },
                now,
            )
        {
            return true;
        }
        let old_health = game.health;
        let old_inventory = game.inventory.revision;
        let old_velocity = game.velocity;
        let grounded = game.motion_state().2;
        let Some((_, fresh)) = game.hurt(damage, now) else {
            return false;
        };
        game.schedule_regen(now);
        let resistance = if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
            game.inventory.resistance()
        } else {
            0.
        };
        let closed_menu = if game.dead { game.close_menu() } else { None };
        let inventory_changed = old_inventory != game.inventory.revision || closed_menu.is_some();
        let health = game.health;
        let dead = game.dead;
        let actual = old_health - health;
        self.metrics.combat_hits.fetch_add(1, Relaxed);
        if dead {
            self.metrics.combat_deaths.fetch_add(1, Relaxed);
        }
        if let Some(notices) = &game.notices {
            let player = crate::control::PlayerSnapshot::new(
                target,
                &self.members[&target].profile,
                notices.world,
            );
            let notice = crate::control::CombatNotice {
                state: game.snapshot(),
                source,
                damage: actual,
            };
            notices
                .worlds
                .combat_event(11, notices.world, player.clone(), notice.clone());
            if dead {
                notices
                    .worlds
                    .combat_event(12, notices.world, player, notice);
            }
        }
        let mut velocity = old_velocity;
        if fresh {
            velocity = gameplay::knockback(
                velocity,
                context.source,
                EntitySnapshot {
                    on_ground: grounded,
                    ..context.target
                },
                0.4000000059604645 * (1. - resistance),
            );
        }
        let extra = if context.secondary {
            0.4000000059604645
        } else if context.kind == gameplay::AttackKind::Knockback {
            0.5
        } else {
            0.
        };
        if extra > 0. {
            velocity = gameplay::directed_knockback(
                velocity,
                gameplay::yaw_axes(context.source.rotation[0]),
                grounded,
                extra * (1. - resistance),
            );
        }
        let trace = game.trace;
        let trace_tick = game.tick(Instant::now());
        let trace_y = game.motion_state().1;
        // Vanilla's primary-player causeExtraKnockback sends combined velocity
        // and restores the captured old motion; a sweep secondary retains it.
        if context.secondary {
            game.velocity = velocity;
        }
        let health_pkt = game.health_packet();
        let inventory_update = inventory_changed.then(|| {
            let mut own = Vec::new();
            if let Some(window) = closed_menu {
                own.push(pvp::close_menu(window));
            }
            own.extend([game.inventory_packet(), game.inventory.attributes(target)]);
            (game.inventory.equipment(target), own)
        });
        drop(game);
        if trace {
            eprintln!(
                "pvp_hit tick={} source={} target={} kind={:?} health={} fresh={} client_ground={} server_ground={} client_y={} motion_y={} old={:?} impulse={:?}",
                trace_tick,
                source,
                target,
                context.kind,
                health,
                fresh,
                context.target.on_ground,
                grounded,
                context.target.position[1],
                trace_y,
                old_velocity,
                velocity
            );
        }
        let mut packets = vec![pvp::metadata(target, health)];
        if let Some((equipment, own)) = inventory_update {
            // A sweep can wear every nearby target. Piggyback equipment on its
            // existing hurt delivery instead of adding one fanout event per hit.
            packets.push(equipment);
            self.critical(target, gameplay::Delivery::packets(None, own));
        }
        if fresh {
            let yaw = ((context.source.position[2] - context.target.position[2])
                .atan2(context.source.position[0] - context.target.position[0])
                * 57.2957763671875
                - context.target.rotation[0] as f64) as f32;
            packets.extend([
                pvp::damage(target, source, context.damage_type),
                pvp::hurt(target, yaw),
            ]);
        }
        if fresh || extra > 0. {
            self.critical(
                target,
                gameplay::Delivery::packets(
                    None,
                    vec![pvp::velocity(target, gameplay::classic_velocity(velocity))],
                ),
            );
        }
        if dead {
            packets.push(pvp::death(target));
        }
        self.broadcast_critical(target, packets, true);
        self.critical(target, gameplay::Delivery::packets(None, vec![health_pkt]));
        self.sync_block_deadline(target);
        // Vanilla handles hurt/death audio from DamageEvent/EntityEvent; an
        // explicit sound here would double it on every stock client.
        if dead {
            self.critical(
                target,
                gameplay::Delivery::packets(None, vec![pvp::killed(target)]),
            );
            self.critical(target, gameplay::Delivery::Died);
        }
        if actual > 2. {
            let mut pos = context.target.position;
            pos[1] += if context.target.crouching { 0.75 } else { 0.9 };
            self.effects(
                target,
                pos,
                32.,
                vec![pvp::particles(
                    14,
                    pos,
                    [0.1, 0., 0.1],
                    0.2,
                    (actual * 0.5) as i32,
                )],
            );
        }
        true
    }
    fn sweep(
        &mut self,
        id: i32,
        primary: i32,
        source: EntitySnapshot,
        target: EntitySnapshot,
        scale: f32,
        damage_type: i32,
    ) {
        // Index padding covers the existing bounded latest-position coalescing
        // window. Exact fresh AABBs/range below still govern damage, never cells.
        let x0 = ((target.position[0] - 1.6) / 16.).floor() as i32 - 2;
        let x1 = ((target.position[0] + 1.6) / 16.).floor() as i32 + 2;
        let z0 = ((target.position[2] - 1.6) / 16.).floor() as i32 - 2;
        let z1 = ((target.position[2] + 1.6) / 16.).floor() as i32 + 2;
        let mut candidates = HashSet::new();
        for x in x0..=x1 {
            for z in z0..=z1 {
                if let Some(occupants) = self.occupants.get(&ChunkPos { x, z }) {
                    candidates.extend(occupants.iter().copied());
                }
            }
        }
        for candidate in candidates {
            if candidate == id
                || candidate == primary
                || !self.members[&id].visible.contains(&candidate)
            {
                continue;
            }
            let other = self.members[&candidate].pending.lock().unwrap().latest;
            if !other.ready || !gameplay::in_sweep(source, target, other.state) {
                continue;
            }
            // No enchantments/armor/teams exist in this arena profile: vanilla's
            // unenchanted sweeping ratio is zero, hence damage = 1 * charge.
            self.damage_target(
                id,
                candidate,
                scale,
                DamageContext {
                    source,
                    target: other.state,
                    damage_type,
                    kind: gameplay::AttackKind::Sweep,
                    secondary: true,
                },
            );
        }
        self.sound(id, gameplay::AttackKind::Sweep.sound(), source.position);
        let axes = gameplay::yaw_axes(source.rotation[0]);
        let pos = [
            source.position[0] + axes[0],
            source.position[1] + if source.crouching { 0.75 } else { 0.9 },
            source.position[2] + axes[1],
        ];
        self.effects(
            id,
            pos,
            32.,
            vec![pvp::particles(
                77,
                pos,
                [axes[0] as f32, 0., axes[1] as f32],
                0.,
                0,
            )],
        );
    }
    fn block_occupied(&self, pos: [i32; 3]) -> bool {
        self.block_occupied_boxes(pos, &[[0., 0., 0., 1., 1., 1.]])
    }

    fn block_occupied_boxes(&self, pos: [i32; 3], boxes: &[[f64; 6]]) -> bool {
        let center = ChunkPos {
            x: pos[0].div_euclid(16),
            z: pos[2].div_euclid(16),
        };
        for z in center.z - 1..=center.z + 1 {
            for x in center.x - 1..=center.x + 1 {
                if let Some(ids) = self.occupants.get(&ChunkPos { x, z }) {
                    for id in ids {
                        let pose = self.members[id].pending.lock().unwrap().latest;
                        if pose.ready {
                            let player = smolmc_world::collision::Aabb::player(
                                pose.state.position,
                                pose.state.crouching,
                            );
                            if boxes.iter().any(|b| {
                                player.intersects(smolmc_world::collision::Aabb {
                                    min: [
                                        pos[0] as f64 + b[0],
                                        pos[1] as f64 + b[1],
                                        pos[2] as f64 + b[2],
                                    ],
                                    max: [
                                        pos[0] as f64 + b[3],
                                        pos[1] as f64 + b[4],
                                        pos[2] as f64 + b[5],
                                    ],
                                })
                            }) {
                                return true;
                            }
                        }
                    }
                }
            }
        }
        false
    }
    fn block_action(
        &mut self,
        id: i32,
        action: pvp::Action,
        source: ActionSource,
        game: &mut gameplay::State,
        delayed: bool,
        retries: u8,
    ) -> Option<Vec<Vec<u8>>> {
        use smolmc_protocol_777::play;
        use smolmc_world::Material;
        let (clicked, sequence) = match action {
            pvp::Action::Dig { pos, sequence, .. } | pvp::Action::Place { pos, sequence, .. } => {
                (pos, sequence)
            }
            _ => unreachable!(),
        };
        let mining_before = game.mining;
        let mut corrections = vec![clicked];
        let mut target = clicked;
        if let pvp::Action::Place { face, .. } = action {
            let offset = [
                [0, -1, 0],
                [0, 1, 0],
                [0, 0, -1],
                [0, 0, 1],
                [-1, 0, 0],
                [1, 0, 0],
            ][face as usize];
            target = std::array::from_fn(|i| clicked[i].saturating_add(offset[i]));
        }
        if let Some(owner) = game.blocks.clone()
            && let Some(mut geometry) = game.terrain.clone()
        {
            geometry.overlay = owner.terrain.borrow().clone();
            let eye = [
                source.state.position[0],
                source.state.position[1] + if source.state.crouching { 1.27 } else { 1.62 },
                source.state.position[2],
            ];
            let distance = (0..3)
                .map(|i| {
                    let lo = clicked[i] as f64;
                    let hi = lo + 1.;
                    (eye[i] - eye[i].clamp(lo, hi)).powi(2)
                })
                .sum::<f64>();
            let subscribed = self.members[&id]
                .pending
                .lock()
                .unwrap()
                .latest
                .view
                .contains(ChunkPos {
                    x: clicked[0].div_euclid(16),
                    z: clicked[2].div_euclid(16),
                });
            let fresh = (sequence > game.block_sequence || delayed) && subscribed;
            game.block_sequence = game.block_sequence.max(sequence);
            let clicked_mat = geometry.block(clicked);
            let bypass_use = source.state.crouching
                && (game.inventory.main() != pvp::Item::Empty
                    || game.inventory.off() != pvp::Item::Empty);
            if game
                .chests
                .as_ref()
                .is_some_and(|chests| chests.contains(clicked))
                && matches!(action, pvp::Action::Place { .. })
                && !bypass_use
            {
                let mut packets = vec![
                    play::block_correction(clicked, clicked_mat.state()),
                    play::block_ack(sequence),
                ];
                if fresh
                    && distance < 30.25
                    && gameplay::block_in_reach(
                        clicked,
                        game.storage_position(),
                        source.state.crouching,
                    )
                    && !geometry
                        .block([clicked[0], clicked[1] + 1, clicked[2]])
                        .solid()
                {
                    if let Some(open) = game.open_chest(clicked) {
                        packets.extend(open);
                    } else if game.menu.is_none() {
                        packets.extend(smolmc_protocol_777::presence::system(
                            "[System] The chest is in use.",
                        ));
                    }
                }
                return Some(packets);
            }
            if game
                .furnaces
                .as_ref()
                .is_some_and(|furnaces| furnaces.contains(clicked))
                && matches!(action, pvp::Action::Place { .. })
                && !bypass_use
            {
                let mut packets = vec![
                    play::block_correction(clicked, game.rendered_block(clicked, clicked_mat)),
                    play::block_ack(sequence),
                ];
                if fresh
                    && distance < 30.25
                    && gameplay::block_in_reach(
                        clicked,
                        game.storage_position(),
                        source.state.crouching,
                    )
                {
                    if let Some(open) = game.open_furnace(clicked, Instant::now()) {
                        packets.extend(open);
                    } else if game.menu.is_none() {
                        packets.extend(smolmc_protocol_777::presence::system(
                            "[System] The furnace is in use.",
                        ));
                    }
                }
                return Some(packets);
            }
            if game.crafting
                && game.mode == 0
                && clicked_mat == Material::CraftingTable
                && matches!(action, pvp::Action::Place { .. })
                && !bypass_use
            {
                let mut packets = vec![play::block_ack(sequence)];
                if fresh
                    && gameplay::block_in_reach(clicked, game.storage_position(), false)
                    && let Some(window) = game.open_crafting(clicked)
                {
                    packets.extend(window);
                }
                return Some(packets);
            }
            let mut desired = None;
            let mut extra_edits: Vec<([i32; 3], Material)> = Vec::new();
            let mut block_sound: Option<(&'static str, [i32; 3])> = None;
            let mut toggle_action = false;
            let mut ignite_tnt: Option<(usize, [i32; 3])> = None;
            if let pvp::Action::Place { hand, .. } = action
                && !bypass_use
                && game.mode == 0
            {
                let held_slot = if hand == 0 {
                    36 + game.inventory.selected as usize
                } else {
                    45
                };
                let held = game.inventory.slots[held_slot];
                if clicked_mat == Material::Tnt && held.id() == pvp::Item::FlintAndSteel.id() {
                    if !(fresh && distance < 30.25 && geometry.base.bounds.contains(clicked)) {
                        return Some(vec![
                            play::block_correction(clicked, clicked_mat.state()),
                            play::block_ack(sequence),
                        ]);
                    }
                    target = clicked;
                    desired = Some(Material::Air);
                    toggle_action = true;
                    ignite_tnt = Some((held_slot, clicked));
                    block_sound = Some(("minecraft:entity.tnt.primed", clicked));
                } else if clicked_mat.is_oak_door() {
                    if !(fresh && distance < 30.25 && geometry.base.bounds.contains(clicked)) {
                        return Some(vec![
                            play::block_correction(clicked, clicked_mat.state()),
                            play::block_ack(sequence),
                        ]);
                    }
                    target = clicked;
                    let toggled = clicked_mat.oak_door_toggle();
                    desired = Some(toggled);
                    toggle_action = true;
                    block_sound = Some((
                        if toggled.is_oak_door_open() {
                            "minecraft:block.wooden_door.open"
                        } else {
                            "minecraft:block.wooden_door.close"
                        },
                        clicked,
                    ));
                    let dy = if clicked_mat.is_oak_door_lower() {
                        1
                    } else {
                        -1
                    };
                    let paired = [clicked[0], clicked[1] + dy, clicked[2]];
                    if geometry.base.bounds.contains(paired) && geometry.block(paired).is_oak_door()
                    {
                        extra_edits.push((paired, geometry.block(paired).oak_door_toggle()));
                    }
                } else if clicked_mat.is_oak_trapdoor() {
                    if !(fresh && distance < 30.25 && geometry.base.bounds.contains(clicked)) {
                        return Some(vec![
                            play::block_correction(clicked, clicked_mat.state()),
                            play::block_ack(sequence),
                        ]);
                    }
                    target = clicked;
                    let toggled = clicked_mat.oak_trapdoor_toggle();
                    desired = Some(toggled);
                    toggle_action = true;
                    block_sound = Some((
                        if toggled.is_oak_trapdoor_open() {
                            "minecraft:block.wooden_trapdoor.open"
                        } else {
                            "minecraft:block.wooden_trapdoor.close"
                        },
                        clicked,
                    ));
                } else if clicked_mat.is_oak_fence_gate() {
                    if !(fresh && distance < 30.25 && geometry.base.bounds.contains(clicked)) {
                        return Some(vec![
                            play::block_correction(clicked, clicked_mat.state()),
                            play::block_ack(sequence),
                        ]);
                    }
                    target = clicked;
                    let toggled = clicked_mat.oak_fence_gate_toggle();
                    desired = Some(toggled);
                    toggle_action = true;
                    block_sound = Some((
                        if toggled.is_oak_fence_gate_open() {
                            "minecraft:block.fence_gate.open"
                        } else {
                            "minecraft:block.fence_gate.close"
                        },
                        clicked,
                    ));
                } else if clicked_mat.is_white_bed() {
                    let mut packets = vec![
                        play::block_correction(clicked, clicked_mat.state()),
                        play::block_ack(sequence),
                    ];
                    if fresh && distance < 30.25 && geometry.base.bounds.contains(clicked) {
                        game.respawn_pos = Some([
                            clicked[0] as f64 + 0.5,
                            clicked[1] as f64 + 0.5625,
                            clicked[2] as f64 + 0.5,
                        ]);
                        packets.push(pvp::swing(id, hand));
                        packets.extend(smolmc_protocol_777::presence::system(
                            "[System] Respawn point set.",
                        ));
                        if (12541..23459).contains(&self.day_time) {
                            self.set_world_time(game.clock_id, 1000);
                            packets.extend(smolmc_protocol_777::presence::system(
                                "[System] Skipped to morning.",
                            ));
                        }
                        self.broadcast_critical(id, vec![pvp::swing(id, hand)], false);
                    }
                    return Some(packets);
                }
            }
            if desired.is_none() {
                match action {
                    pvp::Action::Dig { action, face, .. } => {
                        target = clicked;
                        let now = Instant::now();
                        let material = clicked_mat;
                        let item = game.inventory.main();
                        if action == 2 {
                            game.delayed_block.retain(
                                |d| !matches!(d.action,pvp::Action::Dig{pos,..}if pos==clicked),
                            );
                            if let Some(mining) = game.mining.take() {
                                self.broadcast_critical(
                                    id,
                                    vec![pvp::block_destruction(id, mining.pos, -1)],
                                    false,
                                );
                            }
                        } else if game
                            .chests
                            .as_ref()
                            .is_some_and(|chests| chests.is_anchor(clicked))
                        {
                            return Some(vec![
                                play::block_correction(clicked, clicked_mat.state()),
                                play::block_ack(sequence),
                            ]);
                        } else if action == 1 && subscribed && distance < 30.25 {
                            if let Some(mining) = &mut game.mining
                                && mining.pos == clicked
                            {
                                mining.face = face;
                            }
                        } else if game.mode == 0
                            && action != 1
                            && fresh
                            && distance < 30.25
                            && !material.air()
                        {
                            if action == 0 {
                                if let Some(old) = game.mining.filter(|old| old.pos != clicked) {
                                    self.broadcast_critical(
                                        id,
                                        vec![pvp::block_destruction(id, old.pos, -1)],
                                        false,
                                    );
                                }
                                game.mining = Some(gameplay::Mining {
                                    pos: clicked,
                                    material,
                                    item,
                                    start: game.tick(now),
                                    last_stage: -1,
                                    face,
                                    feedback_at: Some(now + std::time::Duration::from_millis(50)),
                                    feedback_count: 0,
                                });
                            } else if action == 3
                                && let Some(mining) = &mut game.mining
                                && mining.pos == clicked
                            {
                                mining.feedback_at = None;
                            }
                            if let Some(mining) = game.mining
                                && mining.pos == clicked
                                && mining.material == material
                                && mining.item.id() == item.id()
                            {
                                let progress = gameplay::mining_progress(
                                    material,
                                    item,
                                    source.state.on_ground,
                                ) * (game.tick(now).saturating_sub(mining.start) + 1)
                                    as f32;
                                if progress >= if action == 0 { 1. } else { 0.7 } {
                                    desired = Some(Material::Air);
                                    game.mining = None;
                                    self.broadcast_critical(
                                        id,
                                        vec![pvp::block_destruction(id, clicked, -1)],
                                        false,
                                    );
                                } else {
                                    let stage = (progress * 10.).clamp(0., 9.) as i32;
                                    self.broadcast_critical(
                                        id,
                                        vec![pvp::block_destruction(id, clicked, stage)],
                                        false,
                                    );
                                    if let Some(m) = &mut game.mining {
                                        m.last_stage = stage;
                                    }
                                    if action == 3 {
                                        let per_tick = gameplay::mining_progress(
                                            material,
                                            item,
                                            source.state.on_ground,
                                        );
                                        if per_tick.is_finite() && per_tick > 0. {
                                            let ticks = (1. / per_tick).ceil() as u64;
                                            let remaining = ticks
                                                .saturating_sub(
                                                    game.tick(now).saturating_sub(mining.start) + 1,
                                                )
                                                .clamp(1, 6000);
                                            if game.delayed_block.len()<8&&!game.delayed_block.iter().any(|d|matches!(d.action,pvp::Action::Dig{pos,..}if pos==clicked)) {
                                                game.delayed_block.push(gameplay::DelayedBlock {
                                                    mining: Some(mining),
                                                    at: now
                                                        + std::time::Duration::from_millis(
                                                            remaining * 50,
                                                        ),
                                                    action: pvp::Action::Dig {
                                                        pos: clicked,
                                                        face: 1,
                                                        action: 3,
                                                        sequence,
                                                    },
                                                    retries,
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    pvp::Action::Place {
                        hand, face, cursor, ..
                    } => {
                        let clicked_block = clicked_mat;
                        if clicked_block.info().replaceable {
                            target = clicked;
                        }
                        let held = if hand == 0 {
                            game.inventory.main()
                        } else {
                            game.inventory.off()
                        };
                        let facing_dir = horizontal_dir(source.state.rotation[0]);
                        let top_half = face == 0 || (face != 1 && cursor[1] > 0.5);
                        if held.id() == pvp::Item::Torch.id() {
                            if geometry.block(target).info().replaceable {
                                if target == clicked {
                                    if geometry
                                        .block([target[0], target[1] - 1, target[2]])
                                        .solid()
                                    {
                                        desired = Some(Material::Torch);
                                    }
                                } else if clicked_block.solid() {
                                    desired = match face {
                                        1 => Some(Material::Torch),
                                        2 => Some(Material::WallTorchNorth),
                                        3 => Some(Material::WallTorchSouth),
                                        4 => Some(Material::WallTorchWest),
                                        5 => Some(Material::WallTorchEast),
                                        0 if geometry
                                            .block([target[0], target[1] - 1, target[2]])
                                            .solid() =>
                                        {
                                            Some(Material::Torch)
                                        }
                                        _ => None,
                                    };
                                } else if !clicked_block.air()
                                    && geometry
                                        .block([target[0], target[1] - 1, target[2]])
                                        .solid()
                                {
                                    desired = Some(Material::Torch);
                                }
                            }
                        } else if let Some(kind) = item_slab_kind(held) {
                            let existing_clicked = clicked_mat.slab_kind();
                            let existing_target = geometry.block(target).slab_kind();
                            let can_merge =
                                |s: (smolmc_world::SlabKind, smolmc_world::SlabHalf)| {
                                    s.0 == kind
                                        && ((s.1 == smolmc_world::SlabHalf::Bottom && face == 1)
                                            || (s.1 == smolmc_world::SlabHalf::Top && face == 0)
                                            || (s.1 != smolmc_world::SlabHalf::Double
                                                && clicked_mat.info().replaceable))
                                };
                            if let Some((k, half)) = existing_clicked
                                && k == kind
                                && half != smolmc_world::SlabHalf::Double
                                && ((half == smolmc_world::SlabHalf::Bottom && face == 1)
                                    || (half == smolmc_world::SlabHalf::Top && face == 0))
                            {
                                let merged =
                                    Material::slab_state(k, smolmc_world::SlabHalf::Double);
                                if !self.block_occupied_boxes(clicked, merged.info().boxes) {
                                    target = clicked;
                                    desired = Some(merged);
                                }
                            } else if let Some(s) = existing_target
                                && can_merge(s)
                            {
                                let merged =
                                    Material::slab_state(kind, smolmc_world::SlabHalf::Double);
                                if !self.block_occupied_boxes(target, merged.info().boxes) {
                                    desired = Some(merged);
                                }
                            } else if geometry.block(target).info().replaceable
                                && !clicked_block.air()
                            {
                                let half = if top_half {
                                    smolmc_world::SlabHalf::Top
                                } else {
                                    smolmc_world::SlabHalf::Bottom
                                };
                                let slab = Material::slab_state(kind, half);
                                if !self.block_occupied_boxes(target, slab.info().boxes) {
                                    desired = Some(slab);
                                }
                            }
                        } else if held.id() == pvp::Item::OakStairs.id()
                            || held.id() == pvp::Item::CobblestoneStairs.id()
                        {
                            if geometry.block(target).info().replaceable && !clicked_block.air() {
                                let stairs = Material::stairs_state(
                                    held.id() == pvp::Item::OakStairs.id(),
                                    facing_dir,
                                    top_half,
                                );
                                if !self.block_occupied_boxes(target, stairs.info().boxes) {
                                    desired = Some(stairs);
                                }
                            }
                        } else if held.id() == pvp::Item::OakTrapdoor.id() {
                            if geometry.block(target).info().replaceable && !clicked_block.air() {
                                let trap =
                                    Material::oak_trapdoor((facing_dir + 2) & 3, top_half, false);
                                if !self.block_occupied_boxes(target, trap.info().boxes) {
                                    desired = Some(trap);
                                }
                            }
                        } else if held.id() == pvp::Item::Ladder.id() {
                            if geometry.block(target).info().replaceable && clicked_block.solid() {
                                let dir = match face {
                                    2 => Some(2),
                                    3 => Some(0),
                                    4 => Some(1),
                                    5 => Some(3),
                                    _ => None,
                                };
                                if let Some(dir) = dir {
                                    desired = Some(Material::ladder_facing(dir));
                                }
                            }
                        } else if held.id() == pvp::Item::Lantern.id() {
                            if geometry.block(target).info().replaceable && !clicked_block.air() {
                                if face == 0
                                    && geometry
                                        .block([target[0], target[1] + 1, target[2]])
                                        .solid()
                                {
                                    desired = Some(Material::HangingLantern);
                                } else if geometry
                                    .block([target[0], target[1] - 1, target[2]])
                                    .solid()
                                {
                                    desired = Some(Material::Lantern);
                                }
                            }
                        } else if held.id() == pvp::Item::OakFenceGate.id() {
                            if geometry.block(target).info().replaceable && !clicked_block.air() {
                                let gate = Material::oak_fence_gate(facing_dir, false);
                                if !self.block_occupied_boxes(target, gate.info().boxes) {
                                    desired = Some(gate);
                                }
                            }
                        } else if held.id() == pvp::Item::OakFence.id() {
                            if geometry.block(target).info().replaceable && !clicked_block.air() {
                                let fence = fence_for(&geometry, target, &[]);
                                if !self.block_occupied_boxes(target, fence.info().boxes) {
                                    desired = Some(fence);
                                }
                            }
                        } else if held.id() == pvp::Item::WhiteBed.id() {
                            let off = facing_offset(facing_dir);
                            let head = [target[0] + off[0], target[1], target[2] + off[2]];
                            if geometry.block(target).info().replaceable
                                && geometry.base.bounds.contains(head)
                                && geometry.block(head).info().replaceable
                                && !clicked_block.air()
                            {
                                let foot_mat = Material::white_bed(facing_dir, false);
                                let head_mat = Material::white_bed(facing_dir, true);
                                if !self.block_occupied_boxes(target, foot_mat.info().boxes)
                                    && !self.block_occupied_boxes(head, head_mat.info().boxes)
                                {
                                    desired = Some(foot_mat);
                                    extra_edits.push((head, head_mat));
                                }
                            }
                        } else if held.id() == pvp::Item::Chest.id() {
                            if game.chests.is_some()
                                && geometry.block(target).info().replaceable
                                && !clicked_block.air()
                                && !self.block_occupied(target)
                            {
                                desired = Some(Material::chest_facing((facing_dir + 2) & 3));
                            }
                        } else if held.id() == pvp::Item::Furnace.id() {
                            if game.furnaces.is_some()
                                && geometry.block(target).info().replaceable
                                && !clicked_block.air()
                                && !self.block_occupied(target)
                            {
                                desired = Some(Material::furnace_facing((facing_dir + 2) & 3));
                            }
                        } else if held.id() == pvp::Item::OakDoor.id() {
                            let above = [target[0], target[1] + 1, target[2]];
                            if geometry.block(target).info().replaceable
                                && geometry.base.bounds.contains(above)
                                && geometry.block(above).info().replaceable
                                && !clicked_block.air()
                                && geometry
                                    .block([target[0], target[1] - 1, target[2]])
                                    .solid()
                            {
                                let hinge = door_hinge(&geometry, target, facing_dir, cursor);
                                let lower = Material::oak_door(facing_dir, true, hinge, false);
                                let upper = Material::oak_door(facing_dir, false, hinge, false);
                                if !self.block_occupied_boxes(target, lower.info().boxes)
                                    && !self.block_occupied_boxes(above, upper.info().boxes)
                                {
                                    desired = Some(lower);
                                    extra_edits.push((above, upper));
                                }
                            }
                        } else if let Some(state) = held.block_state()
                            && let Some(material) = Material::from_state(state)
                            && (material.placeable() || held.id() == pvp::Item::Glass.id())
                            && geometry.block(target).info().replaceable
                            && !clicked_block.air()
                            && !self.block_occupied(target)
                        {
                            desired = Some(material);
                        }
                    }
                    _ => {}
                }
            }
            if fresh
                && distance < 30.25
                && geometry.base.bounds.contains(target)
                && let Some(material) = desired
                && let Some(sender) = &self.members[&id].critical
            {
                let mut edits = vec![(target, material)];
                edits.extend(extra_edits);
                let old = geometry.block(target);
                let chest = if material.is_chest()
                    || old.is_chest() && game.chests.as_ref().is_some_and(|c| c.contains(target))
                {
                    let placing = material.is_chest();
                    let mut packets = vec![
                        play::block_correction(target, old.state()),
                        play::block_ack(sequence),
                    ];
                    let Some(chests) = game.chests.as_ref().filter(|_| game.menu.is_none()) else {
                        return Some(packets);
                    };
                    let edit = match chests.begin_edit(target, placing) {
                        Ok(edit) => edit,
                        Err(crate::storage::EditError::Capacity) => {
                            packets.extend(smolmc_protocol_777::presence::system(
                                "[System] This world reached its chest limit.",
                            ));
                            return Some(packets);
                        }
                        Err(
                            crate::storage::EditError::Busy
                            | crate::storage::EditError::Unavailable,
                        ) => {
                            return Some(packets);
                        }
                    };
                    let drops = if placing {
                        Vec::new()
                    } else if let Some(drops) =
                        self.reserve_container_drops(game.item_config, pvp::Item::Chest, edit.slots)
                    {
                        drops
                    } else {
                        packets.extend(smolmc_protocol_777::presence::system(
                            "[System] Too many dropped items to break the chest safely.",
                        ));
                        return Some(packets);
                    };
                    Some(Box::new(super::items::ChestChange { edit, drops }))
                } else {
                    None
                };
                let furnace = if material.is_furnace()
                    || old.is_furnace()
                        && game.furnaces.as_ref().is_some_and(|f| f.contains(target))
                {
                    let placing = material.is_furnace();
                    let mut packets = vec![
                        play::block_correction(target, game.rendered_block(target, old)),
                        play::block_ack(sequence),
                    ];
                    let Some(furnaces) = game.furnaces.as_ref().filter(|_| {
                        game.menu.is_none()
                            && (placing || gameplay::correct_tool(old, game.inventory.main()))
                    }) else {
                        return Some(packets);
                    };
                    let edit = match furnaces.begin_edit(target, placing, Instant::now()) {
                        Ok(edit) => edit,
                        Err(crate::furnace::EditError::Capacity) => {
                            packets.extend(smolmc_protocol_777::presence::system(
                                "[System] This world reached its furnace limit.",
                            ));
                            return Some(packets);
                        }
                        Err(
                            crate::furnace::EditError::Busy
                            | crate::furnace::EditError::Unavailable,
                        ) => {
                            return Some(packets);
                        }
                    };
                    let drops = if placing {
                        Vec::new()
                    } else if let Some(drops) = self.reserve_container_drops(
                        game.item_config,
                        pvp::Item::Furnace,
                        edit.slots,
                    ) {
                        drops
                    } else {
                        packets.extend(smolmc_protocol_777::presence::system(
                            "[System] Too many dropped items to break the furnace safely.",
                        ));
                        return Some(packets);
                    };
                    Some(Box::new(super::items::FurnaceChange { edit, drops }))
                } else {
                    None
                };
                let info = old.info();
                if (info.replaceable && info.boxes.is_empty())
                    || (material.air() && old.is_oak_door())
                {
                    let dy = if info.properties.contains("half=lower") {
                        1
                    } else if info.properties.contains("half=upper") {
                        -1
                    } else {
                        0
                    };
                    if dy != 0 {
                        let paired = [target[0], target[1] + dy, target[2]];
                        if geometry.base.bounds.contains(paired)
                            && geometry.block(paired).info().name == info.name
                        {
                            edits.push((paired, Material::Air));
                        }
                    }
                }
                if material.air()
                    && old.is_white_bed()
                    && let Some(off) = old.white_bed_partner_offset()
                {
                    let paired = [target[0] + off[0], target[1] + off[1], target[2] + off[2]];
                    if geometry.base.bounds.contains(paired)
                        && geometry.block(paired).is_white_bed()
                    {
                        edits.push((paired, Material::Air));
                    }
                }
                let mut trigger_gravity = Vec::new();
                if material.is_gravity_block() {
                    trigger_gravity.push(target);
                }
                let mut extra_drops = Vec::new();
                if material.air() && ignite_tnt.is_none() {
                    for offset in [
                        [0, 1, 0],
                        [0, -1, 0],
                        [0, 0, -1],
                        [0, 0, 1],
                        [-1, 0, 0],
                        [1, 0, 0],
                    ] {
                        let adj = [
                            target[0] + offset[0],
                            target[1] + offset[1],
                            target[2] + offset[2],
                        ];
                        if !geometry.base.bounds.contains(adj) {
                            continue;
                        }
                        let adj_mat = geometry.block(adj);
                        if adj_mat.attached_offset().is_some_and(|back| {
                            [adj[0] + back[0], adj[1] + back[1], adj[2] + back[2]] == target
                        }) {
                            edits.push((adj, Material::Air));
                            if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                                let Some(r) = self.reserve_item(game.item_config) else {
                                    return Some(vec![
                                        play::block_correction(
                                            target,
                                            game.rendered_block(target, old),
                                        ),
                                        play::block_ack(sequence),
                                    ]);
                                };
                                let drop_item = match adj_mat {
                                    m if m.is_lantern() => pvp::Item::Lantern,
                                    m if m.is_ladder() => pvp::Item::Ladder,
                                    _ => pvp::Item::Torch,
                                };
                                extra_drops.push((adj, drop_item, r));
                            }
                        }
                    }
                    let above = [target[0], target[1] + 1, target[2]];
                    if geometry.base.bounds.contains(above)
                        && geometry.block(above).is_oak_door_lower()
                    {
                        edits.push((above, Material::Air));
                        let above2 = [above[0], above[1] + 1, above[2]];
                        if geometry.base.bounds.contains(above2)
                            && geometry.block(above2).is_oak_door()
                        {
                            edits.push((above2, Material::Air));
                        }
                        if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                            let Some(r) = self.reserve_item(game.item_config) else {
                                return Some(vec![
                                    play::block_correction(
                                        target,
                                        game.rendered_block(target, old),
                                    ),
                                    play::block_ack(sequence),
                                ]);
                            };
                            extra_drops.push((above, pvp::Item::OakDoor, r));
                        }
                    }
                }
                if material.air() {
                    for &(ep, _) in &edits {
                        let top = [ep[0], ep[1] + 1, ep[2]];
                        if geometry.base.bounds.contains(top)
                            && geometry.block(top).is_gravity_block()
                            && !trigger_gravity.contains(&top)
                        {
                            trigger_gravity.push(top);
                        }
                    }
                }
                let base_edits = edits.clone();
                for &(ep, _) in &base_edits {
                    for offset in [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]] {
                        let adj = [ep[0] + offset[0], ep[1] + offset[1], ep[2] + offset[2]];
                        if geometry.base.bounds.contains(adj)
                            && geometry.block(adj).is_oak_fence()
                            && !base_edits.iter().any(|&(p, _)| p == adj)
                        {
                            edits.push((adj, fence_for(&geometry, adj, &base_edits)));
                        }
                    }
                }
                edits.sort_unstable_by_key(|e| e.0);
                edits.dedup_by_key(|e| e.0);
                corrections.extend(edits.iter().map(|e| e.0));
                corrections.sort_unstable();
                corrections.dedup();
                let expected = edits.iter().map(|e| geometry.block(e.0)).collect();
                let outcome = if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                    let loot = if material.air()
                        && ignite_tnt.is_none()
                        && chest.is_none()
                        && furnace.is_none()
                    {
                        super::items::loot(geometry.block(target), game.inventory.main())
                    } else {
                        pvp::Item::Empty
                    };
                    let reservation = if loot != pvp::Item::Empty {
                        match self.reserve_item(game.item_config) {
                            Some(r) => Some(r),
                            None => {
                                return Some(vec![
                                    play::block_correction(target, geometry.block(target).state()),
                                    play::block_ack(sequence),
                                ]);
                            }
                        }
                    } else {
                        None
                    };
                    let consume = if toggle_action {
                        None
                    } else if let pvp::Action::Place { hand, .. } = action {
                        Some(if hand == 0 {
                            36 + game.inventory.selected as usize
                        } else {
                            45
                        })
                    } else {
                        None
                    };
                    let wear_slot = ignite_tnt.map(|(slot, _)| (slot, 1));
                    let cost = if !toggle_action
                        && consume.is_none()
                        && geometry.block(target).info().hardness != 0.
                    {
                        game.inventory.main().info().map_or(0, |i| i.mine_cost)
                    } else {
                        0
                    };
                    Some(super::items::Outcome {
                        pos: target,
                        loot,
                        cost,
                        consume,
                        wear_slot,
                        reservation,
                        chest,
                        furnace,
                        extra_drops,
                        block_sound,
                        trigger_gravity,
                        spawn_tnt: ignite_tnt.map(|(_, pos)| pos),
                    })
                } else if block_sound.is_some()
                    || !trigger_gravity.is_empty()
                    || ignite_tnt.is_some()
                {
                    Some(super::items::Outcome {
                        pos: target,
                        block_sound,
                        trigger_gravity,
                        spawn_tnt: ignite_tnt.map(|(_, pos)| pos),
                        ..Default::default()
                    })
                } else {
                    None
                };
                let pending = outcome.is_some();
                let completion = if let Some(outcome) = outcome {
                    match super::items::Completion::reserve(self, owner.handle.id, id, outcome) {
                        Some(c) => Some(Box::new(c)),
                        None => {
                            return Some(vec![
                                play::block_correction(target, geometry.block(target).state()),
                                play::block_ack(sequence),
                            ]);
                        }
                    }
                } else {
                    None
                };
                let reply = crate::worlds::lighting::Reply::Client {
                    completion,
                    sender: sender.clone(),
                    closed: self.members[&id].closed.clone(),
                    wake: Arc::clone(&self.members[&id].wake),
                    positions: corrections.clone(),
                    sequence,
                };
                match owner
                    .worlds
                    .submit_terrain(owner.handle, edits, true, Some(expected), reply)
                {
                    Ok(()) => {
                        game.pending_block = pending;
                        game.pending_commit = true;
                        return None;
                    }
                    Err(smolmc_world::WorldError::Busy)
                        if retries < 16 && game.delayed_block.len() < 8 =>
                    {
                        game.mining = game.mining.or(mining_before);
                        if matches!(action, pvp::Action::Dig { action: 3, .. })
                            && let Some(mining) = &mut game.mining
                        {
                            mining.feedback_at = None;
                        }
                        game.pending_block = true;
                        game.delayed_block.push(gameplay::DelayedBlock {
                            mining: game.mining,
                            at: Instant::now() + std::time::Duration::from_millis(20),
                            action,
                            retries: retries + 1,
                        });
                        return None;
                    }
                    Err(_) => {}
                }
            }
            geometry.overlay = owner.terrain.borrow().clone();
            corrections.push(target);
            corrections.sort_unstable();
            corrections.dedup();
            let mut packets: Vec<_> = corrections
                .into_iter()
                .map(|pos| {
                    play::block_correction(pos, game.rendered_block(pos, geometry.block(pos)))
                })
                .collect();
            packets.push(play::block_ack(sequence));
            game.terrain = Some(geometry);
            return Some(packets);
        }
        Some(vec![
            play::block_correction(
                clicked,
                smolmc_world::VirtualStone.block(clicked[1]).state(),
            ),
            play::block_correction(target, smolmc_world::VirtualStone.block(target[1]).state()),
            play::block_ack(sequence),
        ])
    }
    pub(super) fn sync_block_deadline(&mut self, id: i32) {
        if let Some(old) = self.block_keys.remove(&id) {
            self.block_deadlines.remove(&(old, id));
        }
        if let Some(game) = self.members.get(&id).and_then(|m| m.game.as_ref()) {
            let game = game.lock().unwrap();
            if game.item_active && !game.dead {
                let at = game
                    .delayed_block
                    .iter()
                    .map(|d| d.at)
                    .chain(game.mining.and_then(|m| m.feedback_at))
                    .chain(game.next_survival_deadline())
                    .min();
                if let Some(at) = at {
                    self.block_keys.insert(id, at);
                    self.block_deadlines.insert((at, id));
                }
            }
        }
    }
    pub(super) fn replay_deferred(&mut self, id: i32) {
        for _ in 0..16 {
            if self.members[&id]
                .game
                .as_ref()
                .unwrap()
                .lock()
                .unwrap()
                .pending_block
            {
                break;
            }
            let Some((action, source, damage_type)) =
                self.members.get_mut(&id).unwrap().deferred.pop_front()
            else {
                break;
            };
            self.process_action(id, action, source, damage_type, false);
        }
        self.sync_block_deadline(id);
    }
    pub(super) fn process_block_deadlines(&mut self, now: Instant) {
        for _ in 0..16 {
            let Some(&(at, id)) = self.block_deadlines.first() else {
                break;
            };
            if at > now {
                break;
            }
            self.block_deadlines.remove(&(at, id));
            self.block_keys.remove(&id);
            let Some(shared) = self.members.get(&id).and_then(|m| m.game.clone()) else {
                continue;
            };
            let source = self.members[&id].pending.lock().unwrap().latest;
            let mut game = shared.lock().unwrap();
            if let Some(active) = game.active_use
                && active.finish_at.is_some_and(|t| t == at)
            {
                let slot = if active.hand == 0 {
                    36 + game.inventory.selected as usize
                } else {
                    45
                };
                let held = game.inventory.slots[slot];
                game.active_use = None;
                let mut own = vec![pvp::finish_using_item(id)];
                let mut broadcast = vec![pvp::living_flags(id, 0)];
                let mut ate_pos = None;
                if !game.dead
                    && held.id() == active.item.id()
                    && let Some((nutr, sat, heal_gap)) = held.food_stats()
                {
                    if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                        game.inventory.slots[slot].take(1);
                        game.inventory.changed();
                    }
                    game.food = (game.food + nutr).min(20);
                    game.saturation = (game.saturation + sat).min(game.food as f32);
                    if heal_gap {
                        game.health = (game.health + 4.0).min(20.0);
                    }
                    game.schedule_regen(now);
                    own.push(game.health_packet());
                    own.push(game.inventory_packet());
                    own.push(game.inventory.attributes(id));
                    broadcast.push(game.inventory.equipment(id));
                    broadcast.push(pvp::metadata(id, game.health));
                    ate_pos = Some(source.state.position);
                }
                drop(game);
                self.critical(id, gameplay::Delivery::packets(None, own));
                self.broadcast_critical(id, broadcast, false);
                if let Some(pos) = ate_pos {
                    self.sound(id, "minecraft:entity.player.burp", pos);
                }
                self.sync_block_deadline(id);
                continue;
            }
            if game.regen_at.is_some_and(|t| t == at) {
                game.regen_at = None;
                enum RegenAction {
                    Heal(Vec<u8>, Vec<u8>),
                    Starve(f32, i32),
                    None,
                }
                let action = if game.survival && !game.dead {
                    if game.health < 20.
                        && ((game.food >= 20 && game.saturation > 0.) || game.food >= 18)
                    {
                        game.health = (game.health + 1.0).min(20.0);
                        game.add_exhaustion(6.0, now);
                        RegenAction::Heal(game.health_packet(), pvp::metadata(id, game.health))
                    } else if game.food == 0 && game.health > 1. {
                        let dmg = (game.health - 1.0).min(1.0);
                        RegenAction::Starve(dmg, game.damage_types.starve)
                    } else {
                        game.schedule_regen(now);
                        RegenAction::None
                    }
                } else {
                    RegenAction::None
                };
                drop(game);
                match action {
                    RegenAction::Heal(pkt, meta) => {
                        self.critical(id, gameplay::Delivery::packets(None, vec![pkt]));
                        self.broadcast_critical(id, vec![meta], false);
                    }
                    RegenAction::Starve(dmg, dtype) => {
                        self.apply_survival_damage(id, dmg, dtype, false);
                    }
                    RegenAction::None => {}
                }
                self.sync_block_deadline(id);
                continue;
            }
            if let Some(mining) = game.mining
                && mining.feedback_at == Some(at)
            {
                self.mining_feedback(id, source, &mut game, mining, now);
                drop(game);
                self.sync_block_deadline(id);
                continue;
            }
            let Some(index) = game
                .delayed_block
                .iter()
                .enumerate()
                .min_by_key(|(_, d)| d.at)
                .map(|(i, _)| i)
            else {
                continue;
            };
            if game.pending_commit {
                game.delayed_block[index].at = now + std::time::Duration::from_millis(20);
                drop(game);
                self.sync_block_deadline(id);
                continue;
            }
            let delay = game.delayed_block.remove(index);
            game.pending_block = false;
            if game.dead || !game.item_active || !source.ready {
                game.mining = None;
                continue;
            }
            let active_mining = game.mining;
            if let Some(mining) = delay.mining {
                game.mining = Some(mining);
            }
            game.advance_motion(now);
            let mut pose = source.state;
            pose.on_ground = game.motion_state().2;
            let packets = self.block_action(
                id,
                delay.action,
                ActionSource {
                    state: pose,
                    ready: source.ready,
                },
                &mut game,
                true,
                delay.retries,
            );
            if let Some(active) = active_mining
                && delay.mining.is_some_and(|m| m.pos != active.pos)
            {
                game.mining = Some(active);
            }
            drop(game);
            if let Some(packets) = packets {
                self.critical(id, gameplay::Delivery::packets(None, packets));
            }
            self.replay_deferred(id);
        }
    }

    fn mining_feedback(
        &mut self,
        id: i32,
        source: Replica,
        game: &mut gameplay::State,
        mut mining: gameplay::Mining,
        now: Instant,
    ) {
        game.refresh_terrain();
        let elapsed = game.tick(now).saturating_sub(mining.start);
        let chunk = ChunkPos {
            x: mining.pos[0].div_euclid(16),
            z: mining.pos[2].div_euclid(16),
        };
        if !source.ready
            || !game.item_active
            || game.dead
            || elapsed > 6000
            || !source.view.contains(chunk)
            || !gameplay::block_in_reach(mining.pos, source.state.position, source.state.crouching)
            || game.inventory.main().id() != mining.item.id()
            || !game
                .terrain
                .as_ref()
                .is_some_and(|terrain| terrain.block(mining.pos) == mining.material)
        {
            game.mining = None;
            self.broadcast_critical(id, vec![pvp::block_destruction(id, mining.pos, -1)], false);
            return;
        }
        game.advance_motion(now);
        let progress =
            gameplay::mining_progress(mining.material, mining.item, game.motion_state().2)
                * (elapsed + 1) as f32;
        let stage = (progress * 10.).clamp(0., 9.) as i32;
        mining.feedback_count = mining.feedback_count.wrapping_add(1);
        let hit = smolmc_protocol_777::play::mining_hit(
            mining.pos,
            mining.face,
            mining.feedback_count.is_multiple_of(4),
        );
        self.critical(id, gameplay::Delivery::packets(None, vec![hit.clone()]));
        let mut nearby = vec![hit];
        if stage != mining.last_stage {
            nearby.push(pvp::block_destruction(id, mining.pos, stage));
            mining.last_stage = stage;
        }
        self.broadcast_critical(id, nearby, false);
        mining.feedback_at = Some(now + std::time::Duration::from_millis(50));
        game.mining = Some(mining);
    }
    pub(super) fn action(
        &mut self,
        id: i32,
        action: pvp::Action,
        source: ActionSource,
        damage_type: i32,
    ) {
        self.process_action(id, action, source, damage_type, true);
        self.sync_block_deadline(id);
    }
    fn process_action(
        &mut self,
        id: i32,
        action: pvp::Action,
        mut source: ActionSource,
        damage_type: i32,
        admit: bool,
    ) {
        let now = Instant::now();
        let Some(shared) = self.members[&id].game.clone() else {
            return;
        };
        // The directory serializes mutations; a source snapshot comes directly
        // from the session, not from the coalesced movement publication queue.
        if !source.ready && !matches!(action, pvp::Action::Respawn) {
            return;
        }
        let mut game = shared.lock().unwrap();
        if !game.item_active {
            return;
        }
        game.refresh_terrain();
        let admitted = if !admit {
            true
        } else if game.blocks.is_some()
            && matches!(
                action,
                pvp::Action::Dig { .. } | pvp::Action::Place { .. } | pvp::Action::Punch
            )
        {
            game.admit_build_action(now)
        } else if matches!(
            action,
            pvp::Action::Click { .. } | pvp::Action::MenuClick { .. }
        ) {
            game.admit_menu_action(now)
        } else {
            game.admit_action(now)
        };
        if !admitted {
            self.members[&id].closed.send_replace(true);
            self.members[&id].wake.notify_one();
            return;
        }
        if matches!(action, pvp::Action::Respawn) {
            if game.dead && !game.respawn_requested {
                game.respawn_requested = true;
                drop(game);
                self.critical(id, gameplay::Delivery::Respawn);
            }
            return;
        }
        if game.dead {
            return;
        }
        if game.pending_block {
            drop(game);
            let member = self.members.get_mut(&id).unwrap();
            if member.deferred.len() < 16 {
                member.deferred.push_back((action, source, damage_type));
            } else {
                member.closed.send_replace(true);
                member.wake.notify_one();
            }
            return;
        }
        game.advance_motion(now);
        source.state.on_ground = game.motion_state().2;
        match action {
            pvp::Action::MenuClick {
                window,
                state,
                slot,
                button,
                kind,
            } => {
                let g = &mut *game;
                if !g.menu.as_ref().is_some_and(|menu| menu.id() == window) {
                    return;
                }
                let old_main = g.inventory.main();
                let mut packets = Vec::new();
                if g.menu_in_reach(source.state.crouching) {
                    g.menu
                        .as_mut()
                        .unwrap()
                        .click(&mut g.inventory, state, slot, button, kind);
                } else if let Some(window) = g.close_menu() {
                    packets.push(pvp::close_menu(window));
                }
                if g.inventory.main() != old_main {
                    g.reset_charge(now);
                }
                packets.extend([g.inventory_packet(), g.inventory.attributes(id)]);
                let equipment = g.inventory.equipment(id);
                drop(game);
                self.critical(id, gameplay::Delivery::packets(None, packets));
                self.broadcast_critical(id, vec![equipment], false);
            }
            pvp::Action::CloseMenu(window) => {
                if game.menu.as_ref().is_some_and(|menu| menu.id() == window) {
                    game.close_menu();
                    drop(game);
                    self.inventory_sync(id);
                }
            }
            pvp::Action::Click { .. } | pvp::Action::Close if game.menu.is_some() => {
                self.critical(
                    id,
                    gameplay::Delivery::packets(None, vec![game.inventory_packet()]),
                );
            }
            pvp::Action::PlaceRecipe {
                window,
                recipe,
                max,
            } => {
                use crate::crafting::Grid;
                let grid = match &game.menu {
                    None if window == 0 && game.crafting => Grid::Personal,
                    Some(gameplay::OpenMenu::Crafting(menu))
                        if window == menu.id && game.menu_in_reach(source.state.crouching) =>
                    {
                        Grid::Table
                    }
                    _ => return,
                };
                let old = game.inventory.main();
                let ghost = grid.place_recipe(&mut game.inventory, window, recipe, max);
                let changed = game.inventory.main() != old;
                if changed {
                    self.main_changed(id, &mut game, now);
                }
                let mut packets = vec![game.inventory_packet()];
                packets.extend(ghost);
                if changed {
                    packets.push(game.inventory.attributes(id));
                }
                let equipment = changed.then(|| game.inventory.equipment(id));
                drop(game);
                self.critical(id, gameplay::Delivery::packets(None, packets));
                if let Some(equipment) = equipment {
                    self.broadcast_critical(id, vec![equipment], false);
                }
            }
            pvp::Action::Dig { .. } | pvp::Action::Place { .. } => {
                let packets = self.block_action(id, action, source, &mut game, false, 0);
                drop(game);
                if let Some(packets) = packets {
                    self.critical(id, gameplay::Delivery::packets(None, packets));
                }
            }
            pvp::Action::Punch => {
                if let Some(mining) = game.mining
                    && mining.feedback_at.is_none()
                {
                    let progress = gameplay::mining_progress(
                        mining.material,
                        mining.item,
                        source.state.on_ground,
                    ) * (game.tick(now).saturating_sub(mining.start) + 1) as f32;
                    let stage = (progress * 10.).clamp(0., 9.) as i32;
                    if stage != mining.last_stage {
                        self.broadcast_critical(
                            id,
                            vec![pvp::block_destruction(id, mining.pos, stage)],
                            false,
                        );
                        game.mining.as_mut().unwrap().last_stage = stage;
                    }
                }
                game.reset_charge(now);
                drop(game);
                self.broadcast_critical(id, vec![pvp::swing(id, 0)], false);
            }
            pvp::Action::Attack(target) => {
                if !game.combat_enabled {
                    return;
                }
                self.metrics.combat_attacks.fetch_add(1, Relaxed);
                if id == target || !self.members[&id].visible.contains(&target) {
                    return;
                }
                let Some(victim) = self.members.get(&target) else {
                    return;
                };
                let target_pose = victim.pending.lock().unwrap().latest;
                if !target_pose.ready || !gameplay::in_reach(source.state, target_pose.state) {
                    return;
                }
                if victim
                    .game
                    .as_ref()
                    .is_none_or(|game| game.lock().unwrap().dead)
                {
                    return;
                }
                let kind = game.classify(source.state, now);
                let scale = game.attack_strength(now);
                let damage = game.attack_damage(now)
                    * if kind == gameplay::AttackKind::Critical {
                        1.5
                    } else {
                        1.
                    };
                drop(game);
                self.broadcast_critical(id, vec![pvp::swing(id, 0)], false);
                if kind == gameplay::AttackKind::Knockback {
                    self.sound(id, kind.sound(), source.state.position);
                }
                let hit = self.damage_target(
                    id,
                    target,
                    damage,
                    DamageContext {
                        source: source.state,
                        target: target_pose.state,
                        damage_type,
                        kind,
                        secondary: false,
                    },
                );
                if !hit {
                    self.sound(
                        id,
                        "minecraft:entity.player.attack.nodamage",
                        source.state.position,
                    );
                    return;
                }
                {
                    let mut g = shared.lock().unwrap();
                    if g.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                        let cost = g.inventory.main().info().map_or(0, |i| i.attack_cost);
                        g.inventory.wear_main(cost);
                    }
                    let hunger_pkt = g.add_exhaustion(0.1, now).then(|| g.health_packet());
                    drop(g);
                    if let Some(pkt) = hunger_pkt {
                        self.critical(id, gameplay::Delivery::packets(None, vec![pkt]));
                    }
                    self.inventory_sync(id);
                }
                if kind == gameplay::AttackKind::Knockback {
                    let mut game = shared.lock().unwrap();
                    game.refresh_terrain();
                    game.advance_motion(now);
                    game.velocity[0] *= 0.6;
                    game.velocity[2] *= 0.6;
                    drop(game);
                    self.critical(id, gameplay::Delivery::SprintStopped);
                    self.sound(
                        id,
                        gameplay::AttackKind::Strong.sound(),
                        source.state.position,
                    );
                } else if kind == gameplay::AttackKind::Sweep {
                    self.sweep(
                        id,
                        target,
                        source.state,
                        target_pose.state,
                        scale,
                        damage_type,
                    );
                } else {
                    self.sound(id, kind.sound(), source.state.position);
                    if kind == gameplay::AttackKind::Critical {
                        self.broadcast_critical(target, vec![pvp::critical(target)], true);
                    }
                }
            }
            pvp::Action::Select(_)
            | pvp::Action::Swap
            | pvp::Action::Click { .. }
            | pvp::Action::Drop { .. }
            | pvp::Action::Close => {
                let old = game.inventory.main();
                let allow = game.item_config.policy != gameplay::InventoryPolicy::ArenaKit;
                let wants_drop = match action {
                    pvp::Action::Drop { .. } => game.inventory.main() != pvp::Item::Empty,
                    pvp::Action::Click {
                        slot: -999,
                        kind: 0,
                        button,
                        ..
                    } if button <= 1 => game.inventory.cursor != pvp::Item::Empty,
                    pvp::Action::Click { slot, kind: 4, .. } => {
                        (5..46).contains(&slot)
                            && game.inventory.slots[slot as usize] != pvp::Item::Empty
                            && game.inventory.cursor == pvp::Item::Empty
                    }
                    _ => false,
                };
                let reservation = if allow && wants_drop {
                    self.reserve_item(game.item_config)
                } else {
                    None
                };
                let dropped = match action {
                    pvp::Action::Click {
                        state,
                        slot,
                        button,
                        kind: 5,
                    } if state >= 0 => {
                        let crafting = game.crafting;
                        game.inventory.quick_craft_personal(slot, button, crafting);
                        pvp::Item::Empty
                    }
                    pvp::Action::Click {
                        state,
                        slot,
                        button,
                        kind,
                    } if game.crafting && (0..5).contains(&slot) => {
                        crate::crafting::Grid::Personal.click(
                            &mut game.inventory,
                            state,
                            slot as usize,
                            button,
                            kind,
                        );
                        pvp::Item::Empty
                    }
                    pvp::Action::Close if game.crafting => {
                        game.close_menu();
                        pvp::Item::Empty
                    }
                    _ => game
                        .inventory
                        .transact(&action, allow && reservation.is_some())
                        .unwrap_or(pvp::Item::Empty),
                };
                let changed = old != game.inventory.main();
                if changed {
                    self.main_changed(id, &mut game, now);
                }
                let cancel_flag = game.active_use.and_then(|active| {
                    let s = if active.hand == 0 {
                        36 + game.inventory.selected as usize
                    } else {
                        45
                    };
                    (game.inventory.slots[s].id() != active.item.id())
                        .then(|| game.cancel_use(id))
                        .flatten()
                });
                let attributes = Some(game.inventory.attributes(id));
                let contents = game.inventory_packet();
                let equipment = game.inventory.equipment(id);
                drop(game);
                let mut own = vec![contents];
                if let Some(attributes) = attributes {
                    own.push(attributes);
                }
                self.critical(id, gameplay::Delivery::packets(None, own));
                let mut bcast = vec![equipment];
                if let Some(flag) = cancel_flag {
                    bcast.push(flag);
                }
                self.broadcast_critical(id, bcast, false);
                if dropped != pvp::Item::Empty
                    && let Some(reservation) = reservation
                {
                    let p = source.state.position;
                    let axes = gameplay::yaw_axes(source.state.rotation[0]);
                    self.item_spawn(
                        dropped,
                        [p[0], p[1] + 1.32, p[2]],
                        [axes[0] * 0.3, 0.1, axes[1] * 0.3],
                        std::time::Duration::from_secs(2),
                        reservation,
                    );
                }
            }
            pvp::Action::Interact {
                entity: target,
                hand,
                ..
            } => {
                if self.members[&id].visible.contains(&target)
                    && let Some(target) = self.members.get(&target)
                {
                    let target = target.pending.lock().unwrap().latest;
                    if gameplay::in_reach(source.state, target.state) {
                        let _ = hand; /* Supported swords have no player right-click effect. */
                    }
                }
            }
            pvp::Action::Use { hand, sequence } => {
                let index = if hand == 0 {
                    36 + game.inventory.selected as usize
                } else {
                    45
                };
                let held = game.inventory.slots[index];
                let mut equipped_armor = false;
                let mut flags_pkt = None;
                if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit
                    && let Some(slot) = held.armor_slot()
                {
                    game.inventory.slots.swap(index, slot);
                    game.inventory.changed();
                    equipped_armor = true;
                } else if held.id() == pvp::Item::Shield.id()
                    && game.shield_cooldown_until.is_none_or(|until| now >= until)
                {
                    game.active_use = Some(gameplay::ActiveUse {
                        hand,
                        item: held,
                        kind: gameplay::UseKind::Block,
                        started: now,
                        finish_at: None,
                    });
                    flags_pkt = Some(pvp::living_flags(id, if hand == 1 { 0x03 } else { 0x01 }));
                } else if held.id() == pvp::Item::Bow.id()
                    && (game.mode == 1
                        || game
                            .inventory
                            .slots
                            .iter()
                            .any(|s| s.id() == pvp::Item::Arrow.id()))
                {
                    game.active_use = Some(gameplay::ActiveUse {
                        hand,
                        item: held,
                        kind: gameplay::UseKind::DrawBow,
                        started: now,
                        finish_at: None,
                    });
                    flags_pkt = Some(pvp::living_flags(id, if hand == 1 { 0x03 } else { 0x01 }));
                } else if held.food_stats().is_some()
                    && game.survival
                    && (game.food < 20 || held.id() == pvp::Item::GoldenApple.id())
                {
                    let eat_at = now + std::time::Duration::from_millis(1600);
                    game.active_use = Some(gameplay::ActiveUse {
                        hand,
                        item: held,
                        kind: gameplay::UseKind::Eat,
                        started: now,
                        finish_at: Some(eat_at),
                    });
                    flags_pkt = Some(pvp::living_flags(id, if hand == 1 { 0x03 } else { 0x01 }));
                }
                drop(game);
                if equipped_armor {
                    self.inventory_sync(id);
                }
                if let Some(pkt) = flags_pkt {
                    self.broadcast_critical(id, vec![pkt], false);
                }
                self.critical(
                    id,
                    gameplay::Delivery::packets(
                        None,
                        vec![smolmc_protocol_777::play::block_ack(sequence)],
                    ),
                );
            }
            pvp::Action::Release => {
                let mut flags_pkt = None;
                let mut arrow_launch = None;
                let mut inv_changed = false;
                if let Some(active) = game.active_use.take() {
                    flags_pkt = Some(pvp::living_flags(id, 0));
                    if active.kind == gameplay::UseKind::DrawBow {
                        let t = now.saturating_duration_since(active.started).as_secs_f64();
                        let power = (((t * t + t * 2.0) / 3.0).min(1.0)) as f32;
                        if power >= 0.1 {
                            let arrow_slot = (game.mode != 1)
                                .then(|| {
                                    game.inventory
                                        .slots
                                        .iter()
                                        .position(|s| s.id() == pvp::Item::Arrow.id())
                                })
                                .flatten();
                            if game.mode == 1 || arrow_slot.is_some() {
                                if let Some(slot) = arrow_slot {
                                    game.inventory.slots[slot].take(1);
                                }
                                let bow_slot = if active.hand == 0 {
                                    36 + game.inventory.selected as usize
                                } else {
                                    45
                                };
                                if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                                    game.inventory.slots[bow_slot].wear(1);
                                }
                                game.inventory.changed();
                                inv_changed = true;
                                let eye_y = source.state.position[1]
                                    + if source.state.crouching { 1.27 } else { 1.62 }
                                    - 0.1;
                                let origin =
                                    [source.state.position[0], eye_y, source.state.position[2]];
                                let yr = f64::from(source.state.rotation[0]).to_radians();
                                let pr = f64::from(source.state.rotation[1]).to_radians();
                                let dir = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
                                let speed = f64::from(power) * 3.0;
                                let vel = [dir[0] * speed, dir[1] * speed, dir[2] * speed];
                                arrow_launch = Some((origin, vel, power >= 1.0));
                            }
                        }
                    }
                }
                drop(game);
                if let Some(pkt) = flags_pkt {
                    self.broadcast_critical(id, vec![pkt], false);
                }
                if inv_changed {
                    self.inventory_sync(id);
                }
                if let Some((origin, vel, crit)) = arrow_launch {
                    self.sim_spawn_arrow(id, origin, vel, 2.0, crit, now);
                    self.sound(id, "minecraft:entity.arrow.shoot", origin);
                }
            }
            pvp::Action::Respawn => unreachable!(),
        }
    }

    fn main_changed(&mut self, id: i32, game: &mut gameplay::State, now: Instant) {
        game.delayed_block.clear();
        if let Some(mining) = game.mining.take() {
            self.broadcast_critical(id, vec![pvp::block_destruction(id, mining.pos, -1)], false);
        }
        if let Some(flag) = game.cancel_use(id) {
            self.broadcast_critical(id, vec![flag], false);
        }
        game.reset_charge(now);
    }
}

fn horizontal_dir(yaw: f32) -> u8 {
    ((f64::from(yaw) * 4.0 / 360.0 + 0.5).floor() as i32).rem_euclid(4) as u8
}

fn facing_offset(dir: u8) -> [i32; 3] {
    match dir & 3 {
        0 => [0, 0, 1],
        1 => [-1, 0, 0],
        2 => [0, 0, -1],
        _ => [1, 0, 0],
    }
}

fn item_slab_kind(item: pvp::Item) -> Option<smolmc_world::SlabKind> {
    match item.id() {
        id if id == pvp::Item::OakSlab.id() => Some(smolmc_world::SlabKind::Oak),
        id if id == pvp::Item::CobblestoneSlab.id() => Some(smolmc_world::SlabKind::Cobblestone),
        id if id == pvp::Item::StoneSlab.id() => Some(smolmc_world::SlabKind::Stone),
        _ => None,
    }
}

fn fence_connects(mat: smolmc_world::Material, dx: i32, dz: i32) -> bool {
    if mat.is_oak_fence() {
        true
    } else if mat.is_oak_fence_gate() {
        mat.oak_fence_gate_connects(dx, dz)
    } else {
        mat.solid() && !mat.info().name.ends_with("_leaves")
    }
}

pub(super) fn fence_for(
    geometry: &smolmc_world::collision::TerrainSnapshot,
    pos: [i32; 3],
    overrides: &[([i32; 3], smolmc_world::Material)],
) -> smolmc_world::Material {
    let sample = |p: [i32; 3]| {
        if let Some(&(_, cm)) = overrides.iter().rfind(|&&(cp, _)| cp == p) {
            cm
        } else if geometry.base.bounds.contains(p) {
            geometry.block(p)
        } else {
            smolmc_world::Material::Air
        }
    };
    let n = fence_connects(sample([pos[0], pos[1], pos[2] - 1]), 0, -1);
    let e = fence_connects(sample([pos[0] + 1, pos[1], pos[2]]), 1, 0);
    let s = fence_connects(sample([pos[0], pos[1], pos[2] + 1]), 0, 1);
    let w = fence_connects(sample([pos[0] - 1, pos[1], pos[2]]), -1, 0);
    smolmc_world::Material::oak_fence(n, e, s, w)
}

fn door_hinge(
    geometry: &smolmc_world::collision::TerrainSnapshot,
    pos: [i32; 3],
    dir: u8,
    cursor: [f32; 3],
) -> bool {
    let left = [[1, 0, 0], [0, 0, 1], [-1, 0, 0], [0, 0, -1]][(dir & 3) as usize];
    let right = [[-1, 0, 0], [0, 0, -1], [1, 0, 0], [0, 0, 1]][(dir & 3) as usize];
    let block = |offset: [i32; 3], dy: i32| {
        let p = [pos[0] + offset[0], pos[1] + dy, pos[2] + offset[2]];
        geometry.base.bounds.contains(p).then(|| geometry.block(p))
    };
    let left_low = block(left, 0);
    let left_up = block(left, 1);
    let right_low = block(right, 0);
    let right_up = block(right, 1);
    let score = -i32::from(left_low.is_some_and(smolmc_world::Material::solid))
        - i32::from(left_up.is_some_and(smolmc_world::Material::solid))
        + i32::from(right_low.is_some_and(smolmc_world::Material::solid))
        + i32::from(right_up.is_some_and(smolmc_world::Material::solid));
    let left_door = left_low.is_some_and(smolmc_world::Material::is_oak_door_lower);
    let right_door = right_low.is_some_and(smolmc_world::Material::is_oak_door_lower);
    if (!left_door || right_door) && score <= 0 {
        if (!right_door || left_door) && score >= 0 {
            match dir & 3 {
                0 => cursor[0] < 0.5,
                1 => cursor[2] < 0.5,
                2 => cursor[0] > 0.5,
                _ => cursor[2] > 0.5,
            }
        } else {
            false
        }
    } else {
        true
    }
}
