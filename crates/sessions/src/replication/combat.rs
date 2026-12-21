//! Authoritative arena actions on the existing instance directory owner. No IO,
//! new task, idle-world iteration or blocking Java callback occurs here.
mod bucket;
#[cfg(test)]
mod fluid_tests;
use super::*;
use smolmc_world::Material;
#[derive(Clone, Copy)]
struct DamageContext {
    source: EntitySnapshot,
    target: EntitySnapshot,
    damage_type: i32,
    kind: gameplay::AttackKind,
    secondary: bool,
    /// `getKnockback` (Knockback enchantment) of a primary hit.
    knockback: f32,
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
    /// `DamageSource.getSourcePosition`: `None` for a position-less source
    /// (`/damage` without `at`), which `applyItemBlocking` angles at π.
    source_pos: Option<[f64; 3]>,
    target_pose: EntitySnapshot,
    damage: f32,
    attacker_is_axe: bool,
    /// The blocked hit's damage type and causing entity (0 for none), for
    /// the DamageEvent sent when the shield breaks while blocking.
    damage_type: i32,
    source: i32,
    /// The hit comes with the client's packets (melee).
    packet_phase: bool,
}

/// The outcome of [`Combat::try_block_shield`]: `None` keeps the hit
/// unblocked; [`BlockOutcome::Full`] makes `hurtServer` return false;
/// [`BlockOutcome::Partial`] continues with the remaining damage and
/// suppresses the DamageEvent (vanilla: `blocked && blocksAttacks != null`
/// → `onBlocked`, never `broadcastDamageEvent`).
enum BlockOutcome {
    Full,
    /// The damage left after the block (`hurt.damage - blocked`).
    Partial(f32),
}

/// A `blocks_attacks` damage-type holder set as encoded by
/// `commands/item_arg.rs::damage_types`: a tag name (varint 0 + string), a
/// single registry id (varint 2 + id) or a list (varint n+1 + n ids).
enum DmgSet {
    Tag(String),
    Types(Vec<i32>),
}

impl DmgSet {
    fn contains(&self, type_id: i32) -> bool {
        match self {
            DmgSet::Types(ids) => ids.contains(&type_id),
            DmgSet::Tag(name) => crate::damage::info(type_id)
                .is_some_and(|t| crate::damage::tag_bit(name).is_some_and(|bit| t.is(bit))),
        }
    }
}

/// The `minecraft:blocks_attacks` component decoded from its wire bytes
/// (the layout `commands/item_arg.rs::blocks_attacks` encodes).
struct BlocksAttacks {
    /// `disable_cooldown_scale` (the delay itself is decoded in
    /// [`gameplay::State::is_blocking`]).
    cooldown_scale: f32,
    /// (horizontal_blocking_angle degrees, type set, base, factor).
    reductions: Vec<(f32, Option<DmgSet>, f32, f32)>,
    /// `item_damage` (threshold, base, factor).
    item_damage: (f32, f32, f32),
    bypassed: Option<DmgSet>,
    block_sound: Option<String>,
    disable_sound: Option<String>,
}

struct Cur<'a> {
    b: &'a [u8],
    i: usize,
}

impl Cur<'_> {
    fn byte(&mut self) -> Option<u8> {
        let v = *self.b.get(self.i)?;
        self.i += 1;
        Some(v)
    }
    fn varint(&mut self) -> Option<i64> {
        let mut result: u64 = 0;
        for shift in (0..64).step_by(7) {
            let v = self.byte()? as u64;
            result |= (v & 0x7f) << shift;
            if v & 0x80 == 0 {
                return Some(result as i64);
            }
        }
        None
    }
    fn f32(&mut self) -> Option<f32> {
        let mut b = [0u8; 4];
        for x in b.iter_mut() {
            *x = self.byte()?;
        }
        Some(f32::from_be_bytes(b))
    }
    fn string(&mut self) -> Option<String> {
        let len = self.varint()?;
        if len < 0 || len as usize > self.b.len() - self.i {
            return None;
        }
        let s = std::str::from_utf8(self.b.get(self.i..self.i + len as usize)?).ok()?;
        self.i += len as usize;
        Some(s.to_string())
    }
}

fn decode_dmg_set(c: &mut Cur) -> Option<DmgSet> {
    match c.varint()? {
        0 => Some(DmgSet::Tag(c.string()?)),
        2 => Some(DmgSet::Types(vec![c.varint()? as i32])),
        n if n >= 3 => {
            let mut ids = Vec::with_capacity(n as usize - 1);
            for _ in 0..n - 1 {
                ids.push(c.varint()? as i32);
            }
            Some(DmgSet::Types(ids))
        }
        _ => None,
    }
}

fn decode_blocks_attacks(b: &[u8]) -> Option<BlocksAttacks> {
    let mut c = Cur { b, i: 0 };
    let _delay = c.f32()?;
    let cooldown_scale = c.f32()?;
    let count = c.varint()?;
    if !(0..=64).contains(&count) {
        return None;
    }
    let mut reductions = Vec::new();
    for _ in 0..count {
        let angle = c.f32()?;
        let set = match c.byte()? {
            0 => None,
            _ => Some(decode_dmg_set(&mut c)?),
        };
        let base = c.f32()?;
        let factor = c.f32()?;
        reductions.push((angle, set, base, factor));
    }
    let item_damage = (c.f32()?, c.f32()?, c.f32()?);
    let bypassed = match c.byte()? {
        0 => None,
        _ => Some(decode_dmg_set(&mut c)?),
    };
    let mut sound = || match c.byte()? {
        0 => None,
        _ => {
            // `SoundEvent.STREAM_CODEC`: 0, the location, no fixed range.
            c.byte()?;
            let name = c.string()?;
            c.byte()?;
            Some(name)
        }
    };
    let block_sound = sound();
    let disable_sound = sound();
    Some(BlocksAttacks {
        cooldown_scale,
        reductions,
        item_damage,
        bypassed,
        block_sound,
        disable_sound,
    })
}

/// One planned `ConsumeEffect` of a `death_protection` component
/// (`world/item/component/DeathProtection.java:18`, evaluated in list order
/// by `applyEffects`).
enum DeathProtectionEffect {
    /// `ClearAllStatusEffectsConsumeEffect` (registry id 2;
    /// `ClearAllStatusEffectsConsumeEffect.java:24-27`).
    ClearAll,
    /// `ApplyStatusEffectsConsumeEffect` (registry id 0;
    /// `ApplyStatusEffectsConsumeEffect.java:41-57`).
    Apply {
        effects: Vec<(crate::effects::EffectKind, DeathProtectionDetails)>,
        probability: f32,
    },
    /// `RemoveStatusEffectsConsumeEffect` (registry id 1;
    /// `RemoveStatusEffectsConsumeEffect.java:26-33`): removes each effect
    /// of the (direct) holder set. A tag set has no port expansion, so it
    /// removes nothing (uncovered branch, reported).
    RemoveEffects(Vec<crate::effects::EffectKind>),
    /// `teleport_randomly` (3) / `play_sound` (4): decoded per
    /// `ConsumeEffect.java:26-28`; SmolMC has no behavior for them yet
    /// (uncovered branch, reported).
    Unsupported,
}

/// The `MobEffectInstance` details an `apply_effects` entry carries
/// (`MobEffectInstance.java:393-413` `Details`; the
/// `DeathProtection.TOTEM_OF_UNDYING` instances (`DeathProtection.java:24`)
/// use the 3-arg constructor `MobEffectInstance(effect, duration,
/// amplifier)` → `MobEffectInstance.java:52-53`: ambient false, visible
/// true, showIcon visible).
struct DeathProtectionDetails {
    amplifier: u8,
    duration: i32,
    show_particles: bool,
    show_icon: bool,
    ambient: bool,
}

/// `DeathProtection.TOTEM_OF_UNDYING` (`DeathProtection.java:24`):
/// `ClearAllStatusEffectsConsumeEffect`, then one
/// `ApplyStatusEffectsConsumeEffect` (probability defaults to 1.0,
/// `ApplyStatusEffectsConsumeEffect.java:18`) of Regeneration 900 amp 1,
/// Absorption 100 amp 1, Fire Resistance 800 amp 0.
fn totem_of_undying_effects() -> Vec<DeathProtectionEffect> {
    let instance = |amplifier: u8, duration: i32| DeathProtectionDetails {
        amplifier,
        duration,
        show_particles: true,
        show_icon: true,
        ambient: false,
    };
    vec![
        DeathProtectionEffect::ClearAll,
        DeathProtectionEffect::Apply {
            effects: vec![
                (crate::effects::EffectKind::Regeneration, instance(1, 900)),
                (crate::effects::EffectKind::Absorption, instance(1, 100)),
                (crate::effects::EffectKind::FireResistance, instance(0, 800)),
            ],
            probability: 1.0,
        },
    ]
}

/// `MobEffectInstance.Details` wire bytes (`Details.STREAM_CODEC`,
/// `MobEffectInstance.java:399-405`): VarInt amplifier, VarInt duration,
/// BOOLEAN ambient, BOOLEAN showParticles, BOOLEAN showIcon, optional
/// nested hidden details (BOOL presence + recursion). The port applies the
/// top instance only, so a hidden chain is skipped.
fn skip_effect_details(c: &mut Cur) -> Option<()> {
    let _amplifier = c.varint()?;
    let _duration = c.varint()?;
    c.byte()?;
    c.byte()?;
    c.byte()?;
    if c.byte()? != 0 {
        skip_effect_details(c)?;
    }
    Some(())
}

/// A `death_protection` component's wire bytes (`DeathProtection.STREAM_CODEC`,
/// `DeathProtection.java:23`: `ByteBufCodecs.list()` of `ConsumeEffect`) —
/// VarInt count then each effect's VarInt registry id in registration order
/// (`ConsumeEffect.java:22-24,32-36`) plus its payload. `None` on malformed
/// bytes (the command encoder cannot produce them).
fn decode_death_protection(b: &[u8]) -> Option<Vec<DeathProtectionEffect>> {
    let mut c = Cur { b, i: 0 };
    let count = c.varint()?;
    if !(0..=256).contains(&count) {
        return None;
    }
    let mut out = Vec::new();
    for _ in 0..count {
        match c.varint()? {
            0 => {
                // `ApplyStatusEffectsConsumeEffect.STREAM_CODEC`
                // (`ApplyStatusEffectsConsumeEffect.java:20`): effects list,
                // FLOAT probability.
                let n = c.varint()?;
                if !(0..=256).contains(&n) {
                    return None;
                }
                let mut effects = Vec::new();
                for _ in 0..n {
                    // `MobEffectInstance.STREAM_CODEC`
                    // (`MobEffectInstance.java:34`).
                    let kind = crate::effects::EffectKind::from_id(c.varint()? as i32)?;
                    let amplifier = c.varint()?;
                    if !(0..=255).contains(&amplifier) {
                        return None;
                    }
                    let duration = c.varint()? as i32;
                    let ambient = c.byte()? != 0;
                    let show_particles = c.byte()? != 0;
                    let show_icon = c.byte()? != 0;
                    if c.byte()? != 0 {
                        skip_effect_details(&mut c)?;
                    }
                    effects.push((
                        kind,
                        DeathProtectionDetails {
                            amplifier: amplifier as u8,
                            duration,
                            show_particles,
                            show_icon,
                            ambient,
                        },
                    ));
                }
                out.push(DeathProtectionEffect::Apply {
                    effects,
                    probability: c.f32()?,
                });
            }
            1 => {
                // `ByteBufCodecs.holderSet(MOB_EFFECT)`
                // (`RemoveStatusEffectsConsumeEffect.java:10`): VarInt
                // count+1; 0 carries a tag (no port expansion → removes
                // nothing).
                match decode_dmg_set(&mut c)? {
                    DmgSet::Types(ids) => out.push(DeathProtectionEffect::RemoveEffects(
                        ids.into_iter()
                            .filter_map(|id| crate::effects::EffectKind::from_id(id))
                            .collect(),
                    )),
                    DmgSet::Tag(_) => out.push(DeathProtectionEffect::RemoveEffects(Vec::new())),
                }
            }
            2 => out.push(DeathProtectionEffect::ClearAll),
            3 => {
                // `TeleportRandomlyConsumeEffect.STREAM_CODEC`
                // (`TeleportRandomlyConsumeEffect.java:11-13`): FLOAT
                // diameter, BOOL directional_particles.
                c.f32()?;
                c.byte()?;
                out.push(DeathProtectionEffect::Unsupported);
            }
            4 => {
                // `PlaySoundConsumeEffect.STREAM_CODEC`
                // (`PlaySoundConsumeEffect.java:9-11`): SoundEvent holder —
                // 0 inline (location, optional fixed range) or a registry id.
                if c.varint()? == 0 {
                    c.string()?;
                    if c.byte()? != 0 {
                        c.f32()?;
                    }
                }
                out.push(DeathProtectionEffect::Unsupported);
            }
            _ => return None,
        }
    }
    Some(out)
}

/// `ApplyStatusEffectsConsumeEffect.apply`
/// (`ApplyStatusEffectsConsumeEffect.java:44`): `nextFloat() >= probability`
/// skips the entry. `nextFloat()` ∈ [0, 1): p ≤ 0 always skips, p ≥ 1 never
/// skips; between them a uniform draw decides (SmolMC's unseeded source —
/// no parity test pins an intermediate probability).
fn apply_probability_hits(probability: f32) -> bool {
    if probability <= 0.0 {
        return false;
    }
    if probability >= 1.0 {
        return true;
    }
    next_unit_f32() < probability
}

/// A uniform float in [0, 1) — the range of `java.util.Random.nextFloat()`
/// (`ApplyStatusEffectsConsumeEffect.java:44` calls
/// `user.getRandom().nextFloat()`) — from the same source the port uses for
/// other unseeded draws.
fn next_unit_f32() -> f32 {
    let mut bytes = [0u8; 4];
    let _ = openssl::rand::rand_bytes(&mut bytes);
    (u32::from_be_bytes(bytes) >> 8) as f32 / (1u32 << 24) as f32
}

/// What `ServerPlayer.die` sends: the victim's `PlayerCombatKill` (and the
/// combat end that `recheckStatus` sends after it), the death message for
/// system chat with its recipients, and the kill credit.
struct DeathOutcome {
    own: Vec<Vec<u8>>,
    chat: Option<(Arc<[u8]>, Vec<i32>)>,
    killer: Option<i32>,
}

struct DirectDamage {
    target: i32,
    source: i32,
    /// `ClientboundDamageEventPacket` direct entity (0 for none); normally
    /// the causing entity, but an arrow names the arrow itself.
    direct: i32,
    damage_type: i32,
    fresh: bool,
    velocity: Option<[f64; 3]>,
    old_inv: i32,
    /// A partly blocked hit: `hurtServer` ran `onBlocked`, never
    /// `broadcastDamageEvent` (LivingEntity.java:1313-1317).
    blocked: bool,
}

/// An attributed hit (`/damage`): its exact `ClientboundDamageEventPacket`
/// and `ClientboundHurtAnimationPacket` yaw, the hurt sound, and the
/// knockback (`dealDefaultKnockback`), replacing the defaults of
/// [`InstanceDir::finish_direct_damage`].
struct Attributed {
    event: Vec<u8>,
    hurt_yaw: f32,
    /// The command source's level differs from the target's world: the
    /// DamageEvent is not broadcast (see [`PlayerOp::Damage`]).
    suppress_event: bool,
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
    /// `Player.playSound` (`makeSound`): heard by every nearby player except
    /// the player itself, in `PLAYERS`, volume and pitch 1.
    fn voice(&self, id: i32, name: &str) {
        let position = self.members[&id]
            .pending
            .lock()
            .unwrap()
            .latest
            .state
            .position;
        let mut bytes = [0u8; 8];
        let _ = openssl::rand::rand_bytes(&mut bytes);
        let packets: Arc<[Vec<u8>]> = vec![pvp::player_sound(
            name,
            position,
            i64::from_be_bytes(bytes),
            1.0,
            1.0,
        )]
        .into();
        let at = Instant::now();
        for &recipient in &self.members[&id].viewers {
            let pose = self.members[&recipient].pending.lock().unwrap().latest;
            if pose.ready
                && (0..3)
                    .map(|i| (pose.state.position[i] - position[i]).powi(2))
                    .sum::<f64>()
                    < 16.0 * 16.0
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
    /// `LivingEntity.hurtServer` audio for a full-damage hit: the death sound
    /// when it killed, else `Player.getHurtSound(source)`.
    fn hurt_voice(&self, id: i32, damage_type: i32, dead: bool) {
        let name = if dead {
            "minecraft:entity.player.death"
        } else {
            // `Player.getHurtSound`: the damage type's `effects` sound.
            match crate::damage::info(damage_type).map_or(0, |t| t.effects) {
                2 => "minecraft:entity.player.hurt_drown",
                3 => "minecraft:entity.player.hurt_on_fire",
                4 => "minecraft:entity.player.hurt_sweet_berry_bush",
                5 => "minecraft:entity.player.hurt_freeze",
                _ => "minecraft:entity.player.hurt",
            }
        };
        self.voice(id, name);
        // `LivingEntity.playSecondaryHurtSound`: a `minecraft:thorns` source
        // (`source.is(DamageTypes.THORNS)`) also plays `enchant.thorns.hit`
        // through `Level.playSound(null, ...)`: `PlayerList.broadcast` with
        // `except = null` reaches every player in range INCLUDING the victim
        // (PLAYERS, volume 1, pitch 1, at the hurt entity). Both the lethal
        // (`makeSound(getDeathSound())` then the secondary) and the survived
        // (`playHurtSound` then the secondary) branches run it.
        if crate::damage::info(damage_type).is_some_and(|t| t.name == "thorns") {
            let position = self.members[&id]
                .pending
                .lock()
                .unwrap()
                .latest
                .state
                .position;
            let mut bytes = [0u8; 8];
            let _ = openssl::rand::rand_bytes(&mut bytes);
            self.effects(
                id,
                position,
                16.,
                vec![pvp::player_sound(
                    "minecraft:enchant.thorns.hit",
                    position,
                    i64::from_be_bytes(bytes),
                    1.0,
                    1.0,
                )],
            );
        }
    }
    /// A `PLAYERS` sound with `volume` and pitch `0.8 + random * 0.4`.
    fn sound_with(&self, id: i32, name: &str, position: [f64; 3], volume: f32) {
        let mut bytes = [0u8; 12];
        let _ = openssl::rand::rand_bytes(&mut bytes);
        let seed = i64::from_be_bytes(bytes[..8].try_into().unwrap());
        let fraction =
            (u32::from_be_bytes(bytes[8..].try_into().unwrap()) >> 8) as f32 / (1u32 << 24) as f32;
        self.effects(
            id,
            position,
            16.,
            vec![pvp::player_sound(
                name,
                position,
                seed,
                volume,
                0.8 + fraction * 0.4,
            )],
        );
    }
    /// `Entity.igniteForTicks` (Fire Aspect): the burn runs in the hazard
    /// tick. `LivingEntity.igniteForTicks` (`LivingEntity.java:4342-4344`)
    /// scales the duration by the victim's `BURNING_TIME` attribute
    /// (Fire Protection's `add_multiplied_base` on worn armor) with `ceil`.
    pub(crate) fn ignite_player(&self, target: i32, ticks: i32) {
        if let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) {
            let mut game = shared.lock().unwrap();
            if !game.dead {
                let multiplier =
                    crate::enchant::burning_time_multiplier(&game.inventory.slots[5..9]);
                let ticks = (ticks as f32 * multiplier).ceil() as i32;
                if game.fire_ticks < ticks {
                    game.fire_ticks = ticks;
                }
            }
        }
    }

    /// `WitherSkeleton.doHurtTarget`: a landed melee hit applies `WITHER`
    /// (amp 0, 200 ticks) via `addEffect` — the `UpdateMobEffect` goes to
    /// the victim and its trackers. The survival deadline re-arm makes the
    /// periodic ticks fire (as `apply_potion_effect` ends with).
    pub(crate) fn apply_wither_effect(&mut self, target: i32, now: Instant) {
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return;
        };
        {
            let mut game = shared.lock().unwrap();
            if !game.dead
                && let Some(pkt) = game
                    .effects
                    .apply(
                        target,
                        crate::effects::EffectKind::Wither,
                        0,
                        200,
                        true,
                        true,
                        false,
                        now,
                    )
                    .packet
            {
                self.broadcast_critical(target, vec![pkt], true);
            }
        }
        self.sync_block_deadline(target);
    }

    /// `Husk.doHurtTarget`: the `HUNGER` instance of a landed empty-hand
    /// hit, added via `addEffect` — even a 0-tick instance (EASY) is
    /// added and sent, then removed by the next effect tick.
    pub(crate) fn apply_hunger_effect(&mut self, target: i32, duration_ticks: i32, now: Instant) {
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return;
        };
        {
            let mut game = shared.lock().unwrap();
            if !game.dead
                && let Some(pkt) = game
                    .effects
                    .apply(
                        target,
                        crate::effects::EffectKind::Hunger,
                        0,
                        duration_ticks,
                        true,
                        true,
                        false,
                        now,
                    )
                    .packet
            {
                self.broadcast_critical(target, vec![pkt], true);
            }
        }
        self.sync_block_deadline(target);
    }

    /// `Guardian.hurtServer`: `damageSources().thorns(this)` — 2.0 at
    /// the direct entity. Armor applies (no `BYPASSES_ARMOR` tag) and
    /// the difficulty scaling runs inside `apply_damage` (thorns
    /// catalog scaling `when_caused_by_living_non_player`).
    fn apply_thorns_reflection(&mut self, guardian: i32, attacker: i32, dtype: i32, now: Instant) {
        // `Player.hurtServer` scales `when_caused_by_living_non_player`
        // damage by the world difficulty — the cause here is always the
        // guardian mob.
        let amount = self.rules.scale_damage(2.0);
        self.apply_damage(
            attacker,
            amount,
            gameplay::HitSource {
                damage_type: dtype,
                causing: guardian,
                direct: guardian,
                by_player: false,
                living: true,
            },
            true,
            false,
            now,
        );
    }

    /// `RandomSource.nextFloat` precision (24 bits), like the sound seeds.
    fn rand_f24(&self) -> f32 {
        let mut bytes = [0u8; 4];
        if openssl::rand::rand_bytes(&mut bytes).is_ok() {
            (u32::from_be_bytes(bytes) >> 8) as f32 / (1u32 << 24) as f32
        } else {
            ((self.metrics.combat_attacks.load(Relaxed) as u32) >> 8) as f32 / (1u32 << 24) as f32
        }
    }

    /// `data/minecraft/enchantment/thorns.json` — registry index 39
    /// (alphabetical `minecraft:enchantment` order), `max_level` 3.
    const ENCH_THORNS: u8 = 39;

    /// `Player.attack` → `itemAttackInteraction` →
    /// `EnchantmentHelper.doPostAttackEffectsWithItemSourceOnBreak`: the
    /// victim's equipment `post_attack` effects with `enchanted: victim`
    /// (Thorns) run before the attacker's own weapon effects.
    /// `runIterationOnEquipment` visits every `EquipmentSlot.VALUES` stack
    /// (a player: MAINHAND, OFFHAND, FEET, LEGS, CHEST, HEAD), so a held
    /// Thorns item procs too (`slots: ["any"]`); each stack rolls its own
    /// `random_chance` (`linear(0.15, 0.15)` × level = `0.15 × level`).
    /// A proc is `all_of[damage_entity, change_item_damage]`:
    /// `Mth.randomBetween(1, 5)` `minecraft:thorns` damage at the attacker
    /// with `DamageSource(thorns, item.owner())` — cause = the victim; the
    /// recoil runs the plain hurt path, which never runs post-attack
    /// effects, so Thorns never reflects Thorns — then +2 durability on
    /// that exact stack (`hurtAndBreak`).
    fn post_attack_thorns(&mut self, victim: i32, attacker: i32) {
        let shared = match self.members.get(&victim).and_then(|m| m.game.clone()) {
            Some(shared) => shared,
            None => return,
        };
        let (thorns_dtype, slots) = {
            let game = shared.lock().unwrap();
            let inv = &game.inventory;
            // `EquipmentSlot.VALUES` order: main hand, off hand, feet,
            // legs, chest, head (a player has no BODY/SADDLE slot).
            let slots = [
                (36 + inv.selected as usize, 47u8),
                (45, 48),
                (8, 52),
                (7, 51),
                (6, 50),
                (5, 49),
            ];
            (game.damage_types.thorns, slots)
        };
        let victim_pose = self.members[&victim].pending.lock().unwrap().latest.state;
        let attacker_pose = self.members[&attacker].pending.lock().unwrap().latest.state;
        for (slot, break_code) in slots {
            let level = {
                let game = shared.lock().unwrap();
                game.inventory.slots[slot].enchantment_level(Self::ENCH_THORNS)
            };
            if level == 0 {
                continue;
            }
            // `LootItemRandomChanceCondition.test`:
            // `random.nextFloat() < linear(0.15, 0.15).calculate(level)`.
            if self.rand_f24() >= 0.15 * f32::from(level) {
                continue;
            }
            // `DamageEntity.apply`: `Mth.randomBetween(random, 1.0, 5.0)`.
            let damage = self.rand_f24() * 4.0 + 1.0;
            self.damage_target(
                victim,
                attacker,
                damage,
                DamageContext {
                    source: victim_pose,
                    target: attacker_pose,
                    damage_type: thorns_dtype,
                    kind: gameplay::AttackKind::Weak,
                    secondary: false,
                    knockback: 0.,
                },
            );
            // `ChangeItemDamage.apply`: `hurtAndBreak(2)` on the proccing
            // stack; the break entity event codes are `EntityEvent` 47-52
            // (main hand, off hand, head, chest, legs, feet).
            let broke = {
                let mut game = shared.lock().unwrap();
                let item = &mut game.inventory.slots[slot];
                let broke = item.wear(2);
                game.inventory.changed();
                broke
            };
            if broke {
                // Every other `take_broken` consumer broadcasts the break
                // entity event to the victim's trackers.
                self.broadcast_critical(victim, vec![pvp::entity_event(victim, break_code)], true);
            }
            self.inventory_sync(victim);
        }
    }

    /// `data/minecraft/enchantment/lunge.json` — registry index 21
    /// (alphabetical `minecraft:enchantment` order), `max_level` 3.
    const ENCH_LUNGE: u8 = 21;

    /// `Player.attack` → `postPiercingAttack()` runs after the hurt attempt
    /// regardless of `wasHurt` (the nodamage branch included) →
    /// `LivingEntity.postPiercingAttack` (ServerLevel only) →
    /// `EnchantmentHelper.doPostPiercingAttackEffects`:
    /// `runIterationOnItem(getWeaponItem(), MAINHAND, ...)` — the MAINHAND
    /// weapon stack only, no supported-item check. `lunge.json`
    /// `post_piercing_attack` requirements, `all_of` order: not `vehicle`,
    /// `is_fall_flying` false, `is_in_water` false, and (`any_of`) not a
    /// player, creative, or `food.level >= 7`. Effects, list order:
    /// `change_item_damage` 1 (`ItemStack.hurtAndBreak`;
    /// `processDurabilityChange` is 0 for `hasInfiniteMaterials`),
    /// `apply_exhaustion` `linear(4, 4)` (`Player.causeFoodExhaustion`;
    /// vanilla skips it while `abilities.invulnerable`), `apply_impulse`
    /// (`ApplyEntityImpulse.apply`: the look quaternion rotates (0, 0, 1) —
    /// `Entity.calculateViewVector(xRot, yRot)` — `coordinate_scale`
    /// (1, 0, 1) zeroes y, magnitude `linear(0.458, 0.458)` added to the
    /// delta movement, then `ClientboundSetEntityMotionPacket` to the
    /// player itself), and `play_sound` [`item.spear.lunge_1..3`] at index
    /// `clamp(level - 1, 0, 2)`, at `user.position()`, source PLAYERS,
    /// volume 1, pitch 1.
    /// `MoveCheck` state (`movecheck.rs`) is unreachable from this
    /// directory; `is_fall_flying` is read from the synced elytra state
    /// (`State.fall_flying`). `is_in_water` approximates
    /// `Entity.isInWater` with the attacker's feet block (`State.in_water`,
    /// refreshed by `refresh_terrain` at packet handling). The post-impulse
    /// grace (`applyPostImpulseGraceTime(10)`) is not modelled.
    fn post_piercing_attack(&mut self, id: i32, pose: EntitySnapshot, now: Instant) {
        let Some(shared) = self.members.get(&id).and_then(|m| m.game.clone()) else {
            return;
        };
        let level = {
            let game = shared.lock().unwrap();
            // `minecraft:vehicle` (inverted): a rider has no Lunge.
            if game.vehicle.is_some() {
                return;
            }
            // `minecraft:flags {is_fall_flying: false}` (inverted) — synced
            // by the elytra lane (`State.fall_flying`, shared flag 7).
            if game.fall_flying {
                return;
            }
            // `minecraft:flags {is_in_water: false}` (inverted).
            if game.in_water {
                return;
            }
            // `any_of`: not a player (`Player.attack` — always a player),
            // creative, or food level >= 7.
            if game.mode != 1 && game.food < 7 {
                return;
            }
            // `doPostPiercingAttackEffects` iterates only the main hand.
            game.inventory.main().enchantment_level(Self::ENCH_LUNGE)
        };
        if level == 0 {
            return;
        }
        // `LevelBasedValue.Linear.calculate`: `base + per * (float)(level
        // - 1)`, in f32 like the JSON values.
        let per_level = f32::from(level - 1);
        let (breaks, hunger_pkt, vel) = {
            let mut game = shared.lock().unwrap();
            // `ChangeItemDamage.apply`: `hurtAndBreak(1)` on the weapon
            // stack; the wear gates mirror the hit branch (`hurtAndBreak`
            // skips infinite materials; the arena-kit policy disables wear).
            let mut breaks = vec![];
            if game.mode != 1 && game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                game.inventory.wear_main(1);
                breaks = game
                    .inventory
                    .take_broken()
                    .map(|code| pvp::entity_event(id, code))
                    .collect();
            }
            // `ApplyExhaustion.apply`: `causeFoodExhaustion(linear(4, 4))`.
            let hunger_pkt = game
                .add_exhaustion(4.0f32 + 4.0f32 * per_level, now)
                .then(|| game.health_packet());
            // `ApplyEntityImpulse.apply`: `addDeltaMovement(look ·
            // coordinate_scale · magnitude)`; y scales by 0.
            let look = Self::view_vector(pose.rotation[0], pose.rotation[1]);
            let magnitude = 0.458f32 + 0.458f32 * per_level;
            game.velocity[0] += look[0] * f64::from(magnitude);
            game.velocity[2] += look[2] * f64::from(magnitude);
            (breaks, hunger_pkt, game.velocity)
        };
        if !breaks.is_empty() {
            self.broadcast_critical(id, breaks, true);
        }
        self.inventory_sync(id);
        if let Some(pkt) = hunger_pkt {
            self.critical(id, gameplay::Delivery::packets(None, vec![pkt]));
        }
        // `ApplyEntityImpulse.apply`: `ClientboundSetEntityMotionPacket`
        // (packet 0x67) to the player itself. LIMIT: the vanilla
        // `syncVelocity = false` suppression has no counterpart — players
        // get no periodic motion packets to suppress.
        let mut out = smolmc_protocol_777::login::Encoder::new(0x67);
        out.varint(id);
        pvp::write_lp(&mut out, vel);
        self.critical(id, gameplay::Delivery::packets(None, vec![out.finish()]));
        // `PlaySoundEffect.apply`: `clamp(level - 1, 0, size - 1)` indexes
        // the three lunge sounds; heard by every nearby player (PLAYERS,
        // volume 1, pitch 1) at the user's position.
        let name = format!("minecraft:item.spear.lunge_{}", level.clamp(1, 3));
        self.sound(id, &name, pose.position);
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

    /// A positioned `PLAYERS` sound with an explicit pitch
    /// (`BowItem.releaseUsing`'s ARROW_SHOOT formula).
    fn sound_pitched(&self, id: i32, name: &str, position: [f64; 3], pitch: f32) {
        let mut bytes = [0u8; 8];
        let seed = if openssl::rand::rand_bytes(&mut bytes).is_ok() {
            i64::from_be_bytes(bytes)
        } else {
            self.metrics.combat_attacks.load(Relaxed) as i64
        };
        self.effects(
            id,
            position,
            16.,
            vec![pvp::player_sound(name, position, seed, 1.0, pitch)],
        );
    }
    /// A `PLAYERS` sound with explicit volume and pitch
    /// (`CrossbowItem.onUseTick` charge sounds).
    fn sound_player(&self, id: i32, name: &str, position: [f64; 3], volume: f32, pitch: f32) {
        let mut bytes = [0u8; 8];
        let seed = if openssl::rand::rand_bytes(&mut bytes).is_ok() {
            i64::from_be_bytes(bytes)
        } else {
            self.metrics.combat_attacks.load(Relaxed) as i64
        };
        self.effects(
            id,
            position,
            16.,
            vec![pvp::player_sound(name, position, seed, volume, pitch)],
        );
    }
    fn try_block_shield(
        &mut self,
        game: &mut gameplay::State,
        hit: ShieldHit,
        now: Instant,
    ) -> Option<BlockOutcome> {
        if game.dead || !game.is_blocking(now) {
            return None;
        }
        let using = game.active_use?;
        let Some(bytes) = using
            .item
            .patch()
            .and_then(|p| p.get(smolmc_protocol_777::components::ty::BLOCKS_ATTACKS))
        else {
            return self.block_with_shield(game, hit, now);
        };
        let ba = decode_blocks_attacks(bytes)?;
        // `applyItemBlocking`: `bypassed_by` containing the source type
        // returns 0 before any angle check.
        if ba
            .bypassed
            .as_ref()
            .is_some_and(|s| s.contains(hit.damage_type))
        {
            return None;
        }
        // The angle: `acos` of the dot product of the horizontal unit
        // vector to the source and `calculateViewVector(0, yHeadRot)`; a
        // position-less source uses `3.1415927410125732D`.
        let angle = hit.source_pos.map_or(std::f64::consts::PI, |s| {
            let axes = gameplay::yaw_axes(hit.target_pose.rotation[0]);
            let dx = s[0] - hit.target_pose.position[0];
            let dz = s[2] - hit.target_pose.position[2];
            let len = (dx * dx + dz * dz).sqrt();
            if len <= f64::EPSILON {
                std::f64::consts::PI
            } else {
                let dot = (axes[0] * dx + axes[1] * dz) / len;
                dot.clamp(-1.0, 1.0).acos()
            }
        });
        // `resolveBlockedDamage`: every reduction within its angle and type
        // set contributes `clamp(base + factor * dealt, 0, dealt)`; the sum
        // clamps to `[0, dealt]`.
        let mut blocked = 0.0f32;
        for &(reduction_angle, ref set, base, factor) in &ba.reductions {
            if angle > f64::from(reduction_angle * 0.017453292_f32) {
                continue;
            }
            if let Some(set) = set
                && !set.contains(hit.damage_type)
            {
                continue;
            }
            blocked += (base + factor * hit.damage).clamp(0.0, hit.damage);
        }
        let blocked = blocked.clamp(0.0, hit.damage);
        if blocked <= 0.0 {
            return None;
        }
        // `hurtBlockingItem`: `item_damage.apply(blocked)` wears the
        // blocking stack (`damage < threshold ? 0 : floor(base + factor *
        // damage)`).
        let slot = match using.hand {
            1 => 45,
            _ => 36 + game.inventory.selected as usize,
        };
        let (threshold, base, factor) = ba.item_damage;
        if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit && blocked >= threshold {
            let wear = (base + factor * blocked).floor().min(u16::MAX as f32) as u16;
            // `BlocksAttacks.hurtBlockingItem` → `hurtAndBreak` →
            // `processDurabilityChange` (Unbreaking).
            let wear = crate::enchant::process_durability(game.inventory.slots[slot], wear);
            if wear > 0 && game.inventory.slots[slot].wear(wear) {
                game.inventory.broken |= if slot == 45 {
                    crate::inventory::BROKE_OFFHAND
                } else {
                    crate::inventory::BROKE_MAINHAND
                };
            }
            game.inventory.changed();
        }
        let full = blocked >= hit.damage;
        // `blockUsingItem` → `Player.blockedByItem`/`disable`: an axe
        // disables the blocking stack on any blocked hit (fully blocked or
        // not), with the component's cooldown scale and disable sound.
        let mut broadcast = Vec::new();
        let mut disable_own: Vec<Vec<u8>> = Vec::new();
        if hit.attacker_is_axe && ba.cooldown_scale > 0.0 {
            if let Some(flags) = game.cancel_use(hit.target) {
                broadcast.push(flags);
            }
            game.shield_cooldown_until =
                Some(now + std::time::Duration::from_secs_f32(5.0 * ba.cooldown_scale));
            let item_name = game.inventory.slots[slot]
                .info()
                .map_or("minecraft:air", |i| i.name);
            let ticks = (100.0 * ba.cooldown_scale).round() as i32;
            if ticks > 0 {
                // `ItemCooldowns.addCooldown` sends the group cooldown to
                // the user only.
                disable_own.push(pvp::cooldown(item_name, ticks));
            }
            if let Some(name) = &ba.disable_sound {
                self.sound_with(hit.target, name, hit.target_pose.position, 0.8);
            }
        }
        let mut own = vec![
            game.inventory_packet(),
            game.inventory.attributes(hit.target),
        ];
        own.extend(disable_own);
        broadcast.push(game.inventory.equipment(hit.target));
        if !full {
            // `onBlocked` runs in `hurtServer`'s first-hit branch, before
            // `playHurtSound`: the component's block sound at volume 1.
            if let Some(name) = &ba.block_sound {
                self.sound_with(hit.target, name, hit.target_pose.position, 1.0);
            }
            self.critical(hit.target, gameplay::Delivery::packets(None, own));
            self.broadcast_critical(hit.target, broadcast, false);
            return Some(BlockOutcome::Partial(hit.damage - blocked));
        }
        // Full block: the `hurtServer` tail (damage cooldown decides
        // whether it took full damage), as the shield path.
        let broke = game.inventory.broken != 0;
        let breaks: Vec<Vec<u8>> = game
            .inventory
            .take_broken()
            .map(|code| pvp::entity_event(hit.target, code))
            .collect();
        let took_full = game.blocked_hit(now, hit.packet_phase);
        self.critical(hit.target, gameplay::Delivery::packets(None, own));
        self.broadcast_critical(hit.target, broadcast, false);
        if !breaks.is_empty() {
            self.broadcast_critical(hit.target, breaks, true);
        }
        if took_full {
            if broke {
                // The use-item stack is empty now, so it has no
                // `blocks_attacks`: `broadcastDamageEvent` instead.
                self.broadcast_critical(
                    hit.target,
                    vec![pvp::damage(hit.target, hit.source, hit.damage_type)],
                    true,
                );
                self.hurt_voice(hit.target, hit.damage_type, false);
            } else {
                // `onBlocked` (the component's block sound) runs before
                // `playHurtSound`, which a survived blocked hit still plays.
                if let Some(name) = &ba.block_sound {
                    self.sound_with(hit.target, name, hit.target_pose.position, 1.0);
                }
                self.hurt_voice(hit.target, hit.damage_type, false);
            }
        }
        Some(BlockOutcome::Full)
    }

    /// The plain `minecraft:shield` path (no component patch): every
    /// non-`#bypasses_shield` type is fully stopped when the arc faces the
    /// source.
    fn block_with_shield(
        &mut self,
        game: &mut gameplay::State,
        hit: ShieldHit,
        now: Instant,
    ) -> Option<BlockOutcome> {
        let axes = gameplay::yaw_axes(hit.target_pose.rotation[0]);
        let to_src = [
            hit.source_pos?[0] - hit.target_pose.position[0],
            hit.source_pos?[2] - hit.target_pose.position[2],
        ];
        if axes[0] * to_src[0] + axes[1] * to_src[1] < 0. {
            return None;
        }
        let shield_slot = match game.active_use {
            Some(u) if u.hand == 1 => 45,
            _ => 36 + game.inventory.selected as usize,
        };
        // `Items.SHIELD` item damage function (threshold 3, base 1,
        // factor 1): no wear below 3, else `floor(1 + damage)`.
        if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit && hit.damage >= 3. {
            let wear = (1. + hit.damage).floor().min(u16::MAX as f32) as u16;
            // `Items.SHIELD` damage function → `hurtAndBreak` →
            // `processDurabilityChange` (Unbreaking).
            let wear = crate::enchant::process_durability(game.inventory.slots[shield_slot], wear);
            if game.inventory.slots[shield_slot].wear(wear) {
                game.inventory.broken |= if shield_slot == 45 {
                    crate::inventory::BROKE_OFFHAND
                } else {
                    crate::inventory::BROKE_MAINHAND
                };
            }
            game.inventory.changed();
        }
        let broke = game.inventory.broken != 0;
        let mut broadcast = Vec::new();
        let mut own = vec![
            game.inventory_packet(),
            game.inventory.attributes(hit.target),
        ];
        broadcast.push(game.inventory.equipment(hit.target));
        let breaks: Vec<Vec<u8>> = game
            .inventory
            .take_broken()
            .map(|code| pvp::entity_event(hit.target, code))
            .collect();
        if hit.attacker_is_axe {
            if let Some(flags) = game.cancel_use(hit.target) {
                broadcast.push(flags);
            }
            game.shield_cooldown_until = Some(now + std::time::Duration::from_secs(5));
            own.push(pvp::cooldown("minecraft:shield", 100));
        }
        // `hurtServer` goes on with the blocked amount 0: the damage
        // cooldown decides whether it took full damage.
        let took_full = game.blocked_hit(now, hit.packet_phase);
        self.critical(hit.target, gameplay::Delivery::packets(None, own));
        self.broadcast_critical(hit.target, broadcast, false);
        if !breaks.is_empty() {
            self.broadcast_critical(hit.target, breaks, true);
        }
        // `BlocksAttacks.disable` (in `applyItemBlocking`): volume 0.8;
        // `onBlocked` after the damage cooldown: volume 1; both with pitch
        // `0.8 + random * 0.4`.
        if hit.attacker_is_axe {
            self.sound_with(
                hit.target,
                "minecraft:item.shield.break",
                hit.target_pose.position,
                0.8,
            );
        }
        if took_full {
            if broke {
                // The use-item stack is empty now, so it has no
                // `blocks_attacks`: `broadcastDamageEvent` instead.
                self.broadcast_critical(
                    hit.target,
                    vec![pvp::damage(hit.target, hit.source, hit.damage_type)],
                    true,
                );
                self.hurt_voice(hit.target, hit.damage_type, false);
            } else {
                self.sound_with(
                    hit.target,
                    "minecraft:item.shield.block",
                    hit.target_pose.position,
                    1.0,
                );
            }
        }
        Some(BlockOutcome::Full)
    }

    fn finish_direct_damage(&mut self, shared: gameplay::Shared, info: DirectDamage) {
        self.finish_damage(shared, info, None);
    }

    fn finish_damage(
        &mut self,
        shared: gameplay::Shared,
        info: DirectDamage,
        attributed: Option<Attributed>,
    ) {
        let target = info.target;
        // `LivingEntity.hurtServer`: a sleeping victim wakes first.
        if self.sleepers.contains_key(&target) {
            self.stop_sleeping(target, true);
        }
        let (health, dead, health_pkt, inv_update, cleared, scores, combat_own, death, breaks) = {
            let mut game = shared.lock().unwrap();
            let combat_own = take_combat_packets(&mut game);
            let death = game.dead.then(|| self.death_outcome(target, &mut game));
            // `Player.die` closes nothing: the open menu survives death and
            // `Player.remove` (corpse removal, the connection loop) closes it
            // silently — no ContainerClose packet (doCloseContainer).
            let inv_changed = info.old_inv != game.inventory.revision;
            let inv_update = inv_changed.then(|| {
                let own = vec![game.inventory_packet(), game.inventory.attributes(target)];
                (game.inventory.equipment(target), own)
            });
            let breaks: Vec<Vec<u8>> = game
                .inventory
                .take_broken()
                .map(|code| pvp::entity_event(target, code))
                .collect();
            let cleared = if game.dead {
                let ids = game.effects.clear();
                game.fire_ticks = 0;
                game.on_fire_flag = false;
                Some((ids, game.speed_packet(target)))
            } else {
                None
            };
            // The tracker sends absorption entity data on the next tick.
            if game.effects.absorption != game.last_synced_absorption && !game.dead {
                game.defer_absorption_sync(Instant::now());
            }
            // `ServerPlayer.doTick` sends SetHealth only for a changed value.
            let health_changed = game.health != game.health_before_hit;
            (
                game.health,
                game.dead,
                health_changed.then(|| game.health_packet()),
                inv_update,
                cleared,
                game.scores.clone().filter(|_| game.dead),
                combat_own,
                death,
                breaks,
            )
        };
        if !combat_own.is_empty() {
            self.critical(target, gameplay::Delivery::packets(None, combat_own));
        }
        let mut packets = Vec::new();
        let mut hurt_pkt = None;
        if health_pkt.is_some() {
            packets.push(pvp::metadata(target, health));
        }
        if let Some((equip, own)) = inv_update {
            packets.push(equip);
            self.critical(target, gameplay::Delivery::packets(None, own));
        }
        packets.extend(breaks);
        if let Some((ids, speed_pkt)) = cleared {
            let mut own = vec![speed_pkt];
            if !ids.is_empty() {
                packets.push(pvp::effect_particles(target, &[], false));
            }
            for eid in ids {
                own.push(smolmc_protocol_777::ui::remove_mob_effect(target, eid));
            }
            self.critical(target, gameplay::Delivery::packets(None, own));
            packets.push(pvp::entity_shared_flags(target, 0));
        }
        let (event, hurt_yaw, suppress_event) = match attributed {
            Some(a) => (a.event, a.hurt_yaw, a.suppress_event),
            None => (
                pvp::damage_from(target, info.damage_type, info.source, info.direct),
                0.,
                false,
            ),
        };
        if info.fresh && !info.blocked {
            // A command run in another level broadcasts its DamageEvent on
            // that level's ChunkMap, which does not track the moved player:
            // nobody receives it (health and knockback are unaffected).
            if !suppress_event {
                packets.push(event);
            }
            // `ServerPlayer.indicateDamage` (from `dealDefaultKnockback`)
            // goes to the player only; a blocked hit skips it.
            if !crate::death::no_knockback(info.damage_type) {
                hurt_pkt = Some(pvp::hurt(target, hurt_yaw));
            }
        }
        if info.fresh {
            if let Some(vel) = info.velocity {
                self.critical(
                    target,
                    gameplay::Delivery::packets(None, vec![pvp::velocity(target, vel)]),
                );
            }
        }
        if dead {
            self.metrics.combat_deaths.fetch_add(1, Relaxed);
            packets.push(pvp::death(target));
        }
        if !packets.is_empty() {
            self.broadcast_critical(target, packets, true);
        }
        if let Some(pkt) = hurt_pkt {
            self.critical(target, gameplay::Delivery::packets(None, vec![pkt]));
        }
        if info.fresh {
            self.hurt_voice(target, info.damage_type, dead);
        }
        if let Some(pkt) = health_pkt {
            self.critical(target, gameplay::Delivery::packets(None, vec![pkt]));
        }
        if let Some(death) = death {
            let killer = death.killer;
            self.drop_death_loot(target);
            self.deliver_death(target, death);
            self.critical(target, gameplay::Delivery::Died);
            self.score_death(target, killer, scores);
        }
        self.sync_block_deadline(target);
    }

    /// `ServerPlayer.die` scoreboard criteria: the victim's death count
    /// and, for a player killer, its kill and team-kill criteria.
    fn score_death(
        &self,
        target: i32,
        source: Option<i32>,
        scores: Option<Arc<crate::commands::scoreboard::Board>>,
    ) {
        let (Some(board), Some(victim)) = (scores, self.members.get(&target)) else {
            return;
        };
        let killer = source
            .filter(|s| *s != target)
            .and_then(|s| self.members.get(&s))
            .map(|m| (m.profile.name.as_str(), m.profile.uuid));
        board.player_died((victim.profile.name.as_str(), victim.profile.uuid), killer);
    }

    /// Damage from the environment (no entity), in the server tick.
    pub(super) fn apply_survival_damage(
        &mut self,
        target: i32,
        damage: f32,
        damage_type: i32,
        use_armor: bool,
    ) {
        self.apply_damage(
            target,
            damage,
            gameplay::HitSource::environment(damage_type),
            use_armor,
            false,
            Instant::now(),
        );
    }

    /// Damage with a causing/direct entity, in the server tick. Returns
    /// whether the hit proceeded far enough to apply its follow-up effects.
    pub(super) fn apply_damage_from(
        &mut self,
        target: i32,
        damage: f32,
        source: gameplay::HitSource,
        use_armor: bool,
    ) -> bool {
        self.apply_damage(target, damage, source, use_armor, false, Instant::now())
    }

    /// `LivingEntity.hurtServer` for a player. `packet_phase`: the hit is
    /// handled with the client's packets (fall damage from a move packet).
    /// `LivingEntity.checkTotemDeathProtection` (`DeathProtection`): a
    /// lethal hit whose damage type does not bypass invulnerability is
    /// survived when a hand's stack carries the `minecraft:death_protection`
    /// data component — main hand first, then offhand (`InteractionHand
    /// .values()`, `LivingEntity.java:1516-1529`). The hand's stack is
    /// `copy`d and `shrink(1)`-ed (`LivingEntity.java:1526-1527`: a stack of
    /// 2 leaves 1), health becomes 1.0, then the component's `ConsumeEffect`
    /// list runs in order (`DeathProtection.applyEffects`,
    /// `DeathProtection.java:26-35`): `ClearAllStatusEffectsConsumeEffect`
    /// clears every effect before later applies, and
    /// `ApplyStatusEffectsConsumeEffect` skips when
    /// `nextFloat() >= probability`
    /// (`ApplyStatusEffectsConsumeEffect.java:44`). Entity event 35
    /// broadcasts after the effects. Returns the packets to deliver to the
    /// victim's trackers.
    fn totem_death_protection(
        target: i32,
        game: &mut gameplay::State,
        damage_type: i32,
        now: Instant,
    ) -> Vec<Vec<u8>> {
        if !game.dead
            || crate::damage::info(damage_type)
                .is_some_and(|t| t.is(crate::damage::TAG_BYPASSES_INVULNERABILITY))
        {
            return Vec::new();
        }
        // `InteractionHand.values()`: MAIN_HAND first, then OFF_HAND.
        let Some((hand, plan)) = [36 + game.inventory.selected as usize, 45]
            .into_iter()
            .find_map(|s| {
                Self::death_protection_plan(game.inventory.slots[s]).map(|plan| (s, plan))
            })
        else {
            return Vec::new();
        };
        let mut totem_pkts: Vec<Vec<u8>> = Vec::new();
        // `checkTotemDeathProtection` (`LivingEntity.java:1526-1527`):
        // `protectionItem = itemStack.copy(); itemStack.shrink(1);` — the
        // hand's stack loses exactly one item.
        let item = game.inventory.slots[hand];
        game.inventory.slots[hand] = if item.count() > 1 {
            pvp::Item::with_components(
                item.id(),
                item.count() - 1,
                item.damage(),
                item.patch_handle(),
            )
            .unwrap_or(pvp::Item::Empty)
        } else {
            pvp::Item::Empty
        };
        game.inventory.changed();
        let old_health = game.health;
        game.health = 1.0;
        game.dead = false;
        game.death_loc = None;
        // `ServerPlayer.doTick` (`ServerPlayer.java:774-778`) sends a changed
        // health on the next tick, after effects ran. The pop defers its
        // SetHealth to that tick (the health entity data follows the same
        // tick via `ServerEntity.sendChanges`).
        if game.health != old_health {
            game.pending_pop_health = Some(game.health);
            game.pending_pop_health_at = Some(now + std::time::Duration::from_millis(50));
        }
        // `DeathProtection.applyEffects` (`DeathProtection.java:26-35`):
        // every `ConsumeEffect` of the component, in list order.
        for effect in plan {
            match effect {
                // `ClearAllStatusEffectsConsumeEffect.apply`:
                // `removeAllEffects` (an empty set emits nothing).
                DeathProtectionEffect::ClearAll => {
                    for eid in game.effects.clear() {
                        totem_pkts.push(smolmc_protocol_777::ui::remove_mob_effect(target, eid));
                    }
                }
                DeathProtectionEffect::Apply {
                    effects,
                    probability,
                } => {
                    // `ApplyStatusEffectsConsumeEffect.apply`:
                    // `nextFloat() >= probability` skips the whole entry.
                    if !apply_probability_hits(probability) {
                        continue;
                    }
                    for (kind, details) in effects {
                        let res = game.effects.apply(
                            target,
                            kind,
                            details.amplifier,
                            details.duration,
                            details.show_particles,
                            details.show_icon,
                            details.ambient,
                            now,
                        );
                        if let Some(pkt) = res.packet {
                            totem_pkts.push(pkt);
                        }
                        if res.absorption_changed {
                            game.defer_absorption_sync(now);
                        }
                    }
                }
                DeathProtectionEffect::RemoveEffects(kinds) => {
                    for kind in kinds {
                        if game.effects.remove(kind) {
                            totem_pkts.push(smolmc_protocol_777::ui::remove_mob_effect(
                                target,
                                kind.id(),
                            ));
                        }
                    }
                }
                // `teleport_randomly` / `play_sound`: decoded per
                // `ConsumeEffect.java:26-28`; SmolMC has no behavior for
                // them yet (uncovered branch, reported).
                DeathProtectionEffect::Unsupported => {}
            }
        }
        totem_pkts.push(pvp::entity_event(target, 35));
        // `LivingEntity.onEffectAdded`/`onEffectsRemoved` mark the entity
        // dirty; the next `updateDataBeforeSync` runs
        // `updateSynchronizedMobEffectParticles` (`LivingEntity.java:935-940`),
        // syncing index 10 (visible-effect particles) and index 11
        // (`areAllEffectsAmbient`). The empty branch of
        // `updateInvisibilityStatus` does not refresh index 11, so nothing
        // is pushed when no effects remain.
        if !game.effects.entries.is_empty() {
            totem_pkts.push(pvp::effect_particles(
                target,
                &game.effects.particle_colors(),
                game.effects.all_effects_ambient(),
            ));
        }
        totem_pkts
    }

    /// `LivingEntity.checkTotemDeathProtection` (`LivingEntity.java:1519-1529`)
    /// reads `itemStack.get(DataComponents.DEATH_PROTECTION)` — protection
    /// keys on the effective `minecraft:death_protection` data component,
    /// not the item id. The base default is carried only by
    /// `totem_of_undying` (`Items.java:1769`
    /// `.component(DataComponents.DEATH_PROTECTION, DeathProtection
    /// .TOTEM_OF_UNDYING)`); a component patch adds it to any stack
    /// (`stick[death_protection={}]`) or removes it
    /// (`totem_of_undying[!death_protection]`). A stack protects exactly
    /// when the patch does not remove the component and either adds a
    /// decodable value or the base item default carries it.
    fn death_protection_plan(item: pvp::Item) -> Option<Vec<DeathProtectionEffect>> {
        let ty = smolmc_protocol_777::components::type_id("death_protection")?;
        if let Some(patch) = item.patch() {
            if patch.is_removed(ty) {
                return None;
            }
            if let Some(bytes) = patch.get(ty) {
                return decode_death_protection(bytes);
            }
        }
        // Base default: only `totem_of_undying` registers DEATH_PROTECTION.
        if item.id()
            == smolmc_protocol_777::items::item_id("minecraft:totem_of_undying").unwrap_or(-1)
        {
            return Some(totem_of_undying_effects());
        }
        None
    }

    /// `LivingEntity.isInvulnerableTo` → `EnchantmentHelper.isImmuneToDamage`
    /// (`EnchantmentHelper.java:189-196`): `runIterationOnEquipment` visits
    /// every equipment slot, and `runIterationOnItem` only invokes the
    /// visitor when `Enchantment.matchingSlot(slot)` holds —
    /// `enchantment/frost_walker.json` lists only `feet`, so the stack must
    /// sit in the feet slot (`inventory.slots[8]`; a held stack does not
    /// count). `Enchantment.isImmuneToDamage` (`Enchantment.java:178-193`)
    /// matches the effect's requirement against the damage source:
    /// `#minecraft:burn_from_stepping` expected true,
    /// `#minecraft:bypasses_invulnerability` expected false
    /// (`frost_walker.json` effects; the tags are DAMAGE_TYPE tags under
    /// `data/minecraft/tags/damage_type/`). Refactor proposal: move to
    /// `enchant::is_immune_to_damage` with a `FROST_WALKER` id const once
    /// `enchant.rs` is editable.
    fn frost_walker_immune(game: &gameplay::State, damage_type: i32) -> bool {
        // Synced registry index of `minecraft:frost_walker`
        // (`protocol-777/src/components.rs` `ENCHANTMENTS`, alphabetical).
        const FROST_WALKER: u8 = 14;
        let Some(t) = crate::damage::info(damage_type) else {
            return false;
        };
        t.is(crate::damage::TAG_BURN_FROM_STEPPING)
            && !t.is(crate::damage::TAG_BYPASSES_INVULNERABILITY)
            && game.inventory.slots[8].enchantment_level(FROST_WALKER) > 0
    }

    pub(super) fn apply_damage(
        &mut self,
        target: i32,
        damage: f32,
        source: gameplay::HitSource,
        use_armor: bool,
        packet_phase: bool,
        now: Instant,
    ) -> bool {
        let damage_type = source.damage_type;
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return false;
        };
        let target_pose = self.members[&target].pending.lock().unwrap().latest.state;
        let mob_source_pos = self
            .mobs
            .entities
            .get(&source.causing)
            .map(|mob| mob.position);
        // `BlocksAttacks.disable`: a mob swinging an axe disables the shield.
        let mob_is_axe = self
            .mobs
            .entities
            .get(&source.causing)
            .and_then(|mob| mob.equipment)
            .and_then(|e| e.info())
            .is_some_and(|i| i.name.ends_with("_axe"));
        // `Mob.causeExtraKnockback`: the weapon's Knockback enchantment.
        // Production `away` convention is the negated look vector, so the
        // extra direction is `(-Mth.sin, Mth.cos)` of the attacker yaw.
        let mob_extra_knockback = self.mobs.entities.get(&source.causing).and_then(|mob| {
            let eq = mob.equipment?;
            let extra = crate::enchant::knockback(eq);
            (extra > 0.).then(|| {
                let r = gameplay::yaw_rad(mob.yaw);
                (
                    [
                        -f64::from(gameplay::mth_sin(r)),
                        f64::from(gameplay::mth_cos(r)),
                    ],
                    extra,
                )
            })
        });
        // `IronGolem.doHurtTarget`: a landed hit pushes the victim
        // vertically by `0.4 * (1 - knockback_resistance)` (the push
        // lands after the default/extra knockback, before the travel
        // step — `edge_mobcfg_support::mob_hit_motion`'s `push_y`).
        let golem_push = self
            .mobs
            .entities
            .get(&source.causing)
            .is_some_and(|m| m.kind == crate::replication::mobs::MobKind::IronGolem);
        // `SonicBoom.tick`: a landed boom pushes the victim along the unit
        // vector from the warden's chest (attachment (0, 1.6, 0)) to the
        // victim's eye (1.62).
        let sonic_push = if damage_type == crate::damage::id("minecraft:sonic_boom").unwrap_or(-2)
            && self
                .mobs
                .entities
                .get(&source.causing)
                .is_some_and(|m| m.kind == crate::replication::mobs::MobKind::Warden)
            && let Some(chest) = self
                .mobs
                .entities
                .get(&source.causing)
                .map(|m| [m.position[0], m.position[1] + 1.6, m.position[2]])
        {
            let eye = [
                target_pose.position[0],
                target_pose.position[1] + 1.62,
                target_pose.position[2],
            ];
            let d = [eye[0] - chest[0], eye[1] - chest[1], eye[2] - chest[2]];
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            (len > 1e-6).then(|| [d[0] / len, d[1] / len, d[2] / len])
        } else {
            None
        };
        let mut blocked = false;
        let (old_inv, fresh, velocity, totem_pkts) = {
            let mut game = shared.lock().unwrap();
            if !game.item_active {
                return false;
            }
            // `Player.isInvulnerableTo`: `fall_damage`, `fire_damage`,
            // `drowning_damage` and `freeze_damage` reject their tags.
            if game
                .rules
                .blocks_damage(game.damage_types.class(damage_type))
            {
                return false;
            }
            // `LivingEntity.hurtServer` checks `isInvulnerableTo` first:
            // Frost Walker's `damage_immunity` (feet slot only) rejects a
            // `#burn_from_stepping` type that does not bypass
            // invulnerability — no DamageEvent, no health change.
            if Self::frost_walker_immune(&game, damage_type) {
                return false;
            }
            // `Player.isInvulnerableTo`: fire resistance rejects
            // `#is_fire` types (`Player.hurtServer` checks invulnerability
            // before `applyItemBlocking`).
            if crate::damage::info(damage_type).is_some_and(|t| t.is(crate::damage::TAG_IS_FIRE))
                && game.effects.has_fire_resistance()
            {
                return false;
            }
            // `LivingEntity.hurtServer` calls `applyItemBlocking` before the
            // damage window. Only the mob-melee path uses this helper; its
            // `mob_attack` type is not in `#bypasses_shield`.
            let mut damage = damage;
            if damage_type == game.damage_types.mob_attack
                && let Some(outcome) = self.try_block_shield(
                    &mut game,
                    ShieldHit {
                        target,
                        source_pos: mob_source_pos,
                        target_pose,
                        damage,
                        attacker_is_axe: mob_is_axe,
                        damage_type,
                        source: source.causing,
                        packet_phase: false,
                    },
                    now,
                )
            {
                match outcome {
                    // `hurtServer` returns false for a fully blocked hit
                    // (`!blocked || damage > 0`): `Mob.doHurtTarget` skips
                    // the follow-up, and `fullyBlocked` skips
                    // `dealDefaultKnockback` — no knockback packet.
                    BlockOutcome::Full => return false,
                    // A partly blocked hit continues with the remaining
                    // damage and no DamageEvent.
                    BlockOutcome::Partial(remaining) => {
                        blocked = true;
                        damage = remaining;
                    }
                }
            }
            let old_inv = game.inventory.revision;
            let Some((_, fresh)) = game.hurt_in_phase(damage, now, use_armor, packet_phase, source)
            else {
                return false;
            };
            game.schedule_regen(now);
            // `LivingEntity.checkTotemDeathProtection` runs on the shared
            // lethal path too (fall, environment, drowning), not only the
            // melee hit.
            let totem_pkts = Self::totem_death_protection(target, &mut game, damage_type, now);
            // `dealDefaultKnockback` + `causeExtraKnockback` + the victim's
            // own travel step (`ServerPlayer.doTick`): the motion the next
            // `ChunkMap` pass syncs after a landed hit. `game.velocity` is
            // the victim's post-travel deltaMovement (a resting grounded
            // player carries `(0 - 0.08) * 0.98`). Only a located attacker
            // knocks back (environmental hits never did).
            let velocity =
                (fresh && !game.dead && totem_pkts.is_empty() && mob_source_pos.is_some()).then(
                    || {
                        let away = mob_source_pos.map_or([0., 0.], |s| {
                            [
                                target_pose.position[0] - s[0],
                                target_pose.position[2] - s[2],
                            ]
                        });
                        let mut v = gameplay::directed_knockback(
                            game.velocity,
                            away,
                            target_pose.on_ground,
                            0.4000000059604645,
                        );
                        if let Some((dir, extra)) = mob_extra_knockback {
                            v = gameplay::directed_knockback(
                                v,
                                dir,
                                target_pose.on_ground,
                                f64::from(extra),
                            );
                        }
                        if golem_push {
                            let resistance =
                                if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                                    game.inventory.resistance()
                                } else {
                                    0.
                                };
                            v[1] += 0.4000000059604645 * (1. - resistance);
                        }
                        if let Some(n) = sonic_push {
                            let resistance =
                                if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                                    game.inventory.resistance()
                                } else {
                                    0.
                                };
                            v[0] += n[0] * 2.5 * (1. - resistance);
                            v[1] += n[1] * 0.5 * (1. - resistance);
                            v[2] += n[2] * 2.5 * (1. - resistance);
                        }
                        let v = gameplay::grounded_player_travel(v);
                        game.velocity = v;
                        v
                    },
                );
            (old_inv, fresh, velocity, totem_pkts)
        };
        if !totem_pkts.is_empty() {
            self.critical(target, gameplay::Delivery::packets(None, totem_pkts));
        }
        self.finish_direct_damage(
            shared,
            DirectDamage {
                target,
                source: source.causing,
                direct: source.direct,
                damage_type,
                fresh,
                velocity,
                old_inv,
                blocked: blocked,
            },
        );
        true
    }

    /// `/damage <target> <amount> <type> [at <pos> | by <entity> [from
    /// <cause>]]` on a player: `Player.hurtServer` → `LivingEntity.
    /// hurtServer` → `actuallyHurt`, in vanilla's order. Returns
    /// `hurtServer`'s result.
    pub(super) fn apply_command_damage(
        &mut self,
        target: i32,
        amount: f32,
        cause: crate::damage::Cause,
        at: Option<[f64; 3]>,
        suppress_event: bool,
        now: Instant,
    ) -> bool {
        use crate::damage as dmg;
        let Some(t) = dmg::info(cause.type_id) else {
            return false;
        };
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return false;
        };
        // `getLocalizedDeathMessage` reads the causing living entity's main
        // hand (`held.getDisplayName()` when it has `custom_name`); SmolMC
        // captures it with the hit.
        let mut cause = cause;
        if let Some(c) = cause.causing.as_mut()
            && let Some(g) = self.members.get(&c.entity).and_then(|m| m.game.clone())
        {
            let main = g.lock().unwrap().inventory.main();
            c.held_name = main.custom_name().map(|_| {
                let id = main.info().map_or("minecraft:air", |i| i.name);
                crate::commands::stack_display(id, main)
            });
        }
        let pose_of = |id: i32| {
            self.members
                .get(&id)
                .map(|m| m.pending.lock().unwrap().latest.state)
        };
        let Some(target_pose) = pose_of(target) else {
            return false;
        };
        // `DamageSource.getSourcePosition`: the direct entity's position,
        // else the explicit `at` location.
        let source_pos = match cause.direct.as_ref() {
            Some(d) => pose_of(d.entity).map(|p| p.position),
            None => at,
        };
        let rules = Arc::clone(&self.rules);
        let mut blocked = false;
        let (old_inv, fresh, velocity) = {
            let mut game = shared.lock().unwrap();
            if !game.item_active || game.dead {
                return false;
            }
            let bypass_invulnerability = t.is(dmg::TAG_BYPASSES_INVULNERABILITY);
            // `Player.isInvulnerableTo`: the game-rule tags.
            let class = if t.is(dmg::TAG_IS_DROWNING) {
                crate::gamerules::DamageClass::Drowning
            } else if t.is(dmg::TAG_IS_FALL) {
                crate::gamerules::DamageClass::Fall
            } else if t.is(dmg::TAG_IS_FIRE) {
                crate::gamerules::DamageClass::Fire
            } else if t.is(dmg::TAG_IS_FREEZING) {
                crate::gamerules::DamageClass::Freezing
            } else {
                crate::gamerules::DamageClass::Other
            };
            if game.rules.blocks_damage(class) {
                return false;
            }
            // `Player.hurtServer` checks `isInvulnerableTo` before
            // `abilities.invulnerable`: Frost Walker immunity (feet slot,
            // `#burn_from_stepping` minus `#bypasses_invulnerability`)
            // rejects the hit, so `/damage` reports invulnerable and no
            // DamageEvent goes out.
            if Self::frost_walker_immune(&game, cause.type_id) {
                return false;
            }
            // `abilities.invulnerable` (creative and spectator).
            if (game.mode == 1 || game.mode == 3) && !bypass_invulnerability {
                return false;
            }
            // `ServerPlayer.isInvulnerableTo`: `!hasClientLoaded()`.
            if !game.client_loaded(now) {
                return false;
            }
            // `ServerPlayer.isInvulnerableTo`: `isChangingDimension() &&
            // !source.is(DamageTypes.ENDER_PEARL)` — a direct registry-key
            // check (`DamageTypes.java:23`), not a tag.
            if game.changing_dimension && Some(cause.type_id) != dmg::id("minecraft:ender_pearl") {
                return false;
            }
            // `ServerPlayer.hurtServer` → `canHarmPlayer`: while the PvP rule
            // is off, damage caused by (or directed through) a player is
            // rejected — including `/damage ... by <player>`.
            if !rules.bool(crate::gamerules::Rule::Pvp)
                && [
                    cause.causing.as_ref().map(|c| c.entity),
                    cause.direct.as_ref().map(|d| d.entity),
                ]
                .into_iter()
                .flatten()
                .any(|e| self.members.contains_key(&e))
            {
                return false;
            }
            let mut amount = amount;
            if cause.scales_with_difficulty() {
                amount = rules.scale_damage(amount);
            }
            if amount == 0. {
                return false;
            }
            if t.is(dmg::TAG_IS_FIRE) && game.effects.has_fire_resistance() {
                return false;
            }
            let mut amount = amount.max(0.);
            // `ServerPlayer.hurtServer` shield block: a damage type without
            // `#bypasses_shield` is stopped by a raised `blocks_attacks`
            // stack whose arc faces the source (a position-less source
            // angles at π). A full block makes `hurtServer` return false
            // (the `/damage` command then reports invulnerable); a partial
            // one continues with the remaining damage.
            if !t.is(dmg::TAG_BYPASSES_SHIELD)
                && let Some(outcome) = self.try_block_shield(
                    &mut game,
                    ShieldHit {
                        target,
                        source_pos,
                        target_pose,
                        damage: amount,
                        attacker_is_axe: false,
                        damage_type: cause.type_id,
                        source: 0,
                        packet_phase: true,
                    },
                    now,
                )
            {
                match outcome {
                    BlockOutcome::Full => return false,
                    BlockOutcome::Partial(remaining) => {
                        blocked = true;
                        amount = remaining;
                    }
                }
            }
            let amount =
                if t.is(dmg::TAG_DAMAGES_HELMET) && game.inventory.slots[5] != pvp::Item::Empty {
                    if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                        game.inventory.hurt_helmet(amount, cause.type_id);
                    }
                    amount * 0.75
                } else {
                    amount
                };
            let amount = if amount.is_finite() { amount } else { f32::MAX };
            game.refresh_terrain();
            game.advance_motion(now);
            let grounded = game.motion_state().2;
            let old_inv = game.inventory.revision;
            let spec = gameplay::Hurt {
                bypass_armor: t.is(dmg::TAG_BYPASSES_ARMOR),
                bypass_effects: t.is(dmg::TAG_BYPASSES_EFFECTS),
                bypass_resistance: t.is(dmg::TAG_BYPASSES_RESISTANCE),
                bypass_cooldown: t.is(dmg::TAG_BYPASSES_COOLDOWN),
                weapon: None,
            };
            // The combat tracker records the source and
            // `resolvePlayerResponsibleForDamage` keeps the kill credit. A
            // mob `by` is living but not a player: `lastHurtByMob`, never
            // `lastHurtByPlayer`.
            let causing = cause.causing.as_ref().map_or(0, |c| c.entity);
            let source = gameplay::HitSource {
                damage_type: cause.type_id,
                causing,
                direct: cause.direct.as_ref().map_or(0, |d| d.entity),
                by_player: self.members.contains_key(&causing),
                living: causing != 0,
            };
            let Some((_, fresh)) = game.hurt_by(amount, now, spec, source) else {
                return false;
            };
            // The causing player's held item name for a `.item` message.
            game.last_cause = cause
                .causing
                .as_ref()
                .is_some_and(|c| c.held_name.is_some())
                .then(|| Box::new(cause.clone()));
            game.schedule_regen(now);
            // `hurtServer`: a `#no_impact` type sends no motion at all; any
            // other fresh hit marks hurt and `sendChanges` sends the motion —
            // `dealDefaultKnockback` only runs when the type is not in
            // `#no_knockback`, so those hits broadcast the UNCHANGED motion
            // (resting velocity for a grounded target).
            let velocity = (fresh && !t.is(dmg::TAG_NO_IMPACT) && !game.dead).then(|| {
                if t.is(dmg::TAG_NO_KNOCKBACK) {
                    return game.velocity;
                }
                let away = source_pos.map_or([0., 0.], |s| {
                    [
                        target_pose.position[0] - s[0],
                        target_pose.position[2] - s[2],
                    ]
                });
                let resistance = if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                    game.inventory.resistance()
                } else {
                    0.
                };
                let v = gameplay::directed_knockback(
                    game.velocity,
                    away,
                    grounded,
                    0.4000000059604645 * (1. - resistance),
                );
                game.velocity = v;
                v
            });
            (old_inv, fresh, velocity)
        };
        let causing = cause.causing.as_ref().map(|c| c.entity);
        let direct = cause.direct.as_ref().map(|d| d.entity);
        // `ServerPlayer.indicateDamage`.
        let hurt_yaw = match source_pos {
            Some(s) if !t.is(dmg::TAG_NO_KNOCKBACK) => {
                let (xd, zd) = (
                    s[0] - target_pose.position[0],
                    s[2] - target_pose.position[2],
                );
                (zd.atan2(xd) * 57.2957763671875 - f64::from(target_pose.rotation[0])) as f32
            }
            _ => 0.,
        };
        self.finish_damage(
            shared,
            DirectDamage {
                target,
                source: causing.unwrap_or(0),
                direct: direct.unwrap_or(0),
                damage_type: cause.type_id,
                fresh,
                velocity,
                old_inv,
                blocked,
            },
            Some(Attributed {
                event: pvp::damage_event(
                    target,
                    cause.type_id,
                    causing,
                    direct,
                    if direct.is_none() { at } else { None },
                ),
                hurt_yaw,
                suppress_event,
            }),
        );
        true
    }

    /// `/damage <mob> <amount> <type> by <entity>` (`DamageCommand` on a
    /// non-player target): the hub resolves the target and causing mob
    /// kinds to entity ids, then `hurtServer` applies the amount unscaled
    /// (difficulty scaling is player-only), records the causing entity as
    /// the kill credit and broadcasts the fresh hit's DamageEvent.
    pub(super) fn apply_command_damage_mob(
        &mut self,
        target_kind: super::mobs::MobKind,
        by: Option<super::DamageBy>,
        amount: f32,
        type_id: i32,
        now: Instant,
    ) -> bool {
        use crate::damage as dmg;
        if dmg::info(type_id).is_none() || amount <= 0.0 {
            return false;
        }
        // `EntitySelectorOptions` type filter: the first living match.
        let Some((&target, _)) = self
            .mobs
            .entities
            .iter()
            .find(|(_, m)| m.kind == target_kind && m.is_alive())
        else {
            return false;
        };
        // `new DamageSource(type, entity)`: `by <entity>` is direct and
        // causing alike; a sourceless `/damage` (no `by`) has neither;
        // `from <cause>` is not modelled for mob targets.
        let player_caused = matches!(by, Some(super::DamageBy::Player(_)));
        let causing: Option<i32> = match by {
            Some(super::DamageBy::Player(p)) => Some(p.entity),
            Some(super::DamageBy::Mob(kind)) => self
                .mobs
                .entities
                .iter()
                .find(|(_, m)| m.kind == kind && m.is_alive())
                .map(|(&id, _)| id),
            None => None,
        };
        // `WitherBoss.hurtServer` (unz .../WitherBoss.java:457-489): a
        // wither takes no damage at all from `#wither_immune_to` types
        // (drown) and none from another wither.
        if target_kind == super::mobs::MobKind::WitherBoss {
            let immune =
                dmg::info(type_id).is_some_and(|i| i.is(crate::damage::TAG_WITHER_IMMUNE_TO));
            let from_wither = causing.is_some_and(|c| {
                self.mobs
                    .entities
                    .get(&c)
                    .is_some_and(|m| m.kind == super::mobs::MobKind::WitherBoss)
            });
            if immune || from_wither {
                return false;
            }
        }
        // `SulfurCube.hurtServer`: a sulfur cube carrying a swallowed block
        // (body slot) takes no damage from `#sulfur_cube_with_block_immune_to`
        // types — but `hurtServer` still reports acceptance, so the `/damage`
        // command succeeds while no DamageEvent is broadcast and health is
        // unchanged.
        if target_kind == super::mobs::MobKind::SulfurCube
            && self
                .mobs
                .entities
                .get(&target)
                .is_some_and(|m| m.body.is_some())
            && dmg::info(type_id)
                .is_some_and(|i| i.is(crate::damage::TAG_SULFUR_CUBE_WITH_BLOCK_IMMUNE_TO))
        {
            return true;
        }
        // `EnderDragon.hurt` (EnderDragon.java:484-512): only a player
        // cause or `#always_hurts_ender_dragons` reaches `reallyHurt`;
        // body hits take `d / 4 + min(d, 1)`. A non-matching source still
        // returns true (the `/damage` command succeeds) with no damage.
        let amount = if target_kind == super::mobs::MobKind::EnderDragon {
            let reaches = player_caused
                || dmg::info(type_id)
                    .is_some_and(|i| i.is(crate::damage::TAG_ALWAYS_HURTS_ENDER_DRAGONS));
            if reaches {
                amount / 4.0 + amount.min(1.0)
            } else {
                return true;
            }
        } else {
            amount
        };
        let attribution = (type_id, causing.unwrap_or(0), causing.unwrap_or(0));
        // Knockback from the causing entity's position (`hurtServer`'s
        // `dealDefaultKnockback`), zero when the sources coincide or the
        // source is none.
        let impulse = if let (Some(cp), Some(tp)) = (
            causing
                .and_then(|c| self.mobs.entities.get(&c))
                .map(|m| m.position),
            self.mobs.entities.get(&target).map(|m| m.position),
        ) {
            let h = (cp[0] - tp[0]).powi(2) + (cp[2] - tp[2]).powi(2);
            if h > 1e-6 {
                let h = h.sqrt();
                [(tp[0] - cp[0]) / h * 0.4, 0.35, (tp[2] - cp[2]) / h * 0.4]
            } else {
                [0.0; 3]
            }
        } else {
            [0.0; 3]
        };
        let hurt = self.mob_hurt_attribution(target, amount, impulse, attribution, now);
        // `Warden.hurtServer`: a direct hit raises anger (+100) and, while
        // no attack target is set, `setAttackTarget` (the attacker is a
        // living player and the source is direct) — erasing the roar
        // target and starting the 200-tick sonic-boom cooldown. The boom
        // lands 234 ticks out: 200 cooldown + 34 charge ticks.
        if hurt
            && target_kind == super::mobs::MobKind::Warden
            && self
                .mobs
                .entities
                .get(&target)
                .is_some_and(|m| m.anger_target.is_none())
            && let Some(causing) = causing
            && self.members.contains_key(&causing)
            && let Some(mob) = self.mobs.entities.get_mut(&target)
        {
            mob.anger_target = Some((causing, now + std::time::Duration::from_secs(3600)));
            mob.sonic_boom_at = Some(now + std::time::Duration::from_millis(234 * 50));
        }
        // `Guardian.hurtServer`: a stationary guardian reflects 2.0 thorns
        // at the direct living attacker unless the damage type avoids
        // `#avoids_guardian_thorns` — thorns itself carries that tag, so
        // the one check covers both vanilla gates.
        if hurt
            && self
                .mobs
                .entities
                .get(&target)
                .is_some_and(|m| m.kind == super::mobs::MobKind::Guardian)
            && dmg::info(type_id)
                .is_none_or(|t| t.tags & crate::damage::TAG_AVOIDS_GUARDIAN_THORNS == 0)
            && let Some(causing) = causing
        {
            let dtype = self
                .members
                .get(&causing)
                .and_then(|m| m.game.clone())
                .map(|g| g.lock().unwrap().damage_types.thorns);
            if let Some(dtype) = dtype {
                self.apply_thorns_reflection(target, causing, dtype, now);
            }
        }
        hurt
    }

    /// The main-hand stack's `getDisplayName` when it carries
    /// `DataComponents.CUSTOM_NAME` (`ItemStack.has`), else `None` — the
    /// `.item` death-message gate (`DamageSource.java:82-92`,
    /// `CombatTracker.java:58-70` read the causing entity's main hand at
    /// message time).
    fn main_hand_display(game: &gameplay::State) -> Option<smolmc_protocol_777::text::Component> {
        let main = game.inventory.main();
        main.custom_name().map(|_| {
            let id = main.info().map_or("minecraft:air", |i| i.name);
            crate::commands::stack_display(id, main)
        })
    }

    /// `Entity.getDisplayName` for a death message: a player's team-
    /// formatted name, or a mob's type name. `held_custom_name` is the
    /// entity's live main-hand display name when it carries a custom
    /// name — `DamageSource.getLocalizedDeathMessage` and
    /// `CombatTracker.getMessageForAssistedFall` read the main hand at
    /// message time, not at hit time. `borrowed` is the victim's
    /// already-locked state (`death_outcome`'s caller holds its
    /// non-reentrant `Mutex`), so naming the victim never re-locks it.
    fn death_name(
        &self,
        entity: i32,
        board: Option<&crate::commands::scoreboard::Board>,
        borrowed: Option<(i32, &gameplay::State)>,
    ) -> Option<crate::death::Named> {
        use smolmc_protocol_777::text::Component;
        if let Some(m) = self.members.get(&entity) {
            let (name, uuid) = (m.profile.name.as_str(), m.profile.uuid);
            let name = match board {
                Some(b) => b.read(|st| st.player_name(name, uuid, false)),
                None => crate::commands::ops::display_name(name, uuid),
            };
            let held_custom_name = match borrowed {
                Some((id, state)) if id == entity => Self::main_hand_display(state),
                _ => m
                    .game
                    .as_ref()
                    .and_then(|g| Self::main_hand_display(&g.lock().unwrap())),
            };
            return Some(crate::death::Named {
                name,
                held_custom_name,
            });
        }
        self.mobs
            .entities
            .get(&entity)
            .map(|mob| crate::death::Named {
                name: Component::translatable(
                    format!("entity.minecraft.{}", mob_type_name(mob.kind)),
                    Vec::new(),
                ),
                // `CombatTracker.getDeathMessage` reads the attacker's
                // main hand at message time; `.item` only when the stack
                // carries `custom_name`.
                held_custom_name: mob
                    .equipment
                    .filter(|it| it.custom_name().is_some())
                    .map(|it| {
                        let id = it.info().map_or("minecraft:air", |i| i.name);
                        crate::commands::stack_display(id, it)
                    }),
            })
    }

    /// `ServerPlayer.die`: the death message (`CombatTracker.getDeathMessage`)
    /// to the victim and, by the team's death-message visibility, to the
    /// other players; `CommonComponents.EMPTY` while `show_death_messages`
    /// is off. Then `recheckStatus` ends combat.
    fn death_outcome(&mut self, target: i32, game: &mut gameplay::State) -> DeathOutcome {
        let pos = game.last_hit_pos;
        let killer = game.kill_credit(pos);
        let board = game.scores.clone();
        let mut own = Vec::with_capacity(2);
        let mut chat = None;
        // `ServerPlayer.die`: FORGIVE_DEAD_PLAYERS → `tellNeutralMobsThatIDied`
        // (block position ±32/10/32): neutral mobs angry at the victim calm
        // down (`NeutralMob.playerDied` → `stopBeingAngry`, anger end time
        // -1). The rule is re-checked inside `playerDied` in vanilla; the
        // outer gate is what decides whether the sweep runs at all.
        if self.rules.bool(crate::gamerules::Rule::ForgiveDeadPlayers) {
            self.forgive_dead_player(target);
        }
        if self.rules.bool(crate::gamerules::Rule::ShowDeathMessages)
            && let Some(victim) = self.members.get(&target)
        {
            let (name, uuid) = (victim.profile.name.as_str(), victim.profile.uuid);
            // The victim's game state is already locked by this function's
            // caller; pass it through so naming the victim (or a self-caused
            // entry) never re-locks the non-reentrant `Mutex`.
            let borrowed = Some((target, &*game));
            let victim_name = self
                .death_name(target, board.as_deref(), borrowed)
                .map(|n| n.name)
                .unwrap_or_else(|| crate::commands::ops::display_name(name, uuid));
            let credit = killer.and_then(|k| self.death_name(k, board.as_deref(), borrowed));
            // `getMessageForAssistedFall` / `getLocalizedDeathMessage` read
            // the entity's main hand at message time — `death_name` does
            // that live read, so no hit-time capture is needed.
            let name_of = |e: i32| self.death_name(e, board.as_deref(), borrowed);
            let message = crate::death::death_message(&game.combat, &victim_name, credit, &name_of);
            own.push(pvp::killed_component(target, &message));
            // `PlayerList.broadcastSystemMessage` / `broadcastSystemToTeam` /
            // `broadcastSystemToAllExceptTeam`.
            let listed = self.listed();
            let team = board
                .as_deref()
                .and_then(|b| b.read(|st| st.team_of(name).map(|t| (t, st.team(t).death_message))));
            let team_of = |id: i32| {
                let b = board.as_deref()?;
                let m = self.members.get(&id)?;
                b.read(|st| st.team_of(&m.profile.name))
            };
            let recipients: Vec<i32> = match team {
                Some((_, 1)) => Vec::new(),
                Some((t, 2)) => listed
                    .into_iter()
                    .filter(|&id| id != target && team_of(id) == Some(t))
                    .collect(),
                Some((t, 3)) => listed
                    .into_iter()
                    .filter(|&id| team_of(id) != Some(t))
                    .collect(),
                _ => listed,
            };
            if let Ok(packet) = smolmc_protocol_777::text::system_chat(&message, false)
                && !recipients.is_empty()
            {
                chat = Some((Arc::<[u8]>::from(packet), recipients));
            }
        } else {
            own.push(pvp::killed_message(target, ""));
        }
        if let Some(duration) = game.combat.recheck(game.tick(Instant::now()), false) {
            own.push(pvp::combat_end(duration));
        }
        game.combat_change = crate::death::Change::default();
        DeathOutcome { own, chat, killer }
    }

    fn deliver_death(&self, target: i32, death: DeathOutcome) {
        self.critical(target, gameplay::Delivery::packets(None, death.own));
        if let Some((packet, recipients)) = death.chat {
            for id in recipients {
                self.deliver(id, Arc::clone(&packet));
            }
        }
    }

    /// `ServerPlayer.die` → `dropAllDeathLoot`: `dropEquipment` (unless
    /// KEEP_INVENTORY: `destroyVanishingCursedItems` destroys
    /// PREVENT_EQUIPMENT_DROP stacks, then `Inventory.dropAll` drops every
    /// non-empty slot) and `dropExperience` (`isAlwaysExperienceDropper` —
    /// always for players; MOB_DROPS gates only the loot table, which
    /// players do not have). The award is `min(level * 7, 100)` split by
    /// `ExperienceOrb.getExperienceValue`; each stack spawns at
    /// `(x, eyeY - 0.3, z)` with a 0.2 vertical toss and a horizontal
    /// speed below 0.5. Spectators drop nothing (`!isSpectator`).
    fn drop_death_loot(&mut self, target: i32) {
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return;
        };
        let Some(pos) = self
            .members
            .get(&target)
            .map(|m| m.pending.lock().unwrap().latest.state.position)
        else {
            return;
        };
        let viewers: Vec<i32> = self.members[&target].viewers.iter().copied().collect();
        if viewers.is_empty() {
            return;
        }
        let (drops, orbs) = {
            let mut game = shared.lock().unwrap();
            if game.mode == 3 || self.rules.bool(crate::gamerules::Rule::KeepInventory) {
                return;
            }
            let mut drops = Vec::new();
            for slot in game.inventory.slots.iter_mut() {
                if slot.count() == 0 {
                    continue;
                }
                // `destroyVanishingCursedItems`: the cursed stack is
                // destroyed, not dropped.
                if slot.enchantment_level(crate::enchant::VANISHING_CURSE) > 0 {
                    *slot = pvp::Item::Empty;
                    continue;
                }
                drops.push(*slot);
                *slot = pvp::Item::Empty;
            }
            // `getBaseExperienceReward` caps at 100; `award` resets the
            // dropper's experience.
            let reward = (game.player.xp.level * 7).min(100);
            game.player.xp = crate::commands::player::Experience::default();
            let mut orbs = Vec::new();
            let mut rem = reward;
            for t in [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3, 1] {
                while rem >= t {
                    orbs.push(t);
                    rem -= t;
                }
            }
            (drops, orbs)
        };
        // `createItemStackToDrop`: origin (x, eyeY − 0.3, z) of the
        // standing victim, toss (−sin(dir)·pow, 0.2, cos(dir)·pow) with
        // pow < 0.5; DATA_ITEM/DATA_VALUE are entity data index 8.
        let origin = [
            pos[0],
            pos[1] + f64::from(1.62f32) - 0.30000001192092896,
            pos[2],
        ];
        let mut pkts: Vec<Vec<u8>> = Vec::new();
        for stack in drops {
            let Some(id) = super::entities::alloc_sim_id() else {
                continue;
            };
            pkts.push(pvp::spawn_entity(
                id,
                pvp::ENTITY_ITEM,
                origin,
                [0.0, 0.2, 0.25],
                0,
                0,
                0,
            ));
            pkts.push(pvp::entity_data_stack(id, 8, stack));
        }
        for value in orbs {
            let Some(id) = super::entities::alloc_sim_id() else {
                continue;
            };
            pkts.push(pvp::spawn_entity(
                id,
                pvp::ENTITY_EXPERIENCE_ORB,
                origin,
                [0.0; 3],
                0,
                0,
                0,
            ));
            pkts.push(pvp::entity_data_int(id, 8, value));
        }
        if !pkts.is_empty() {
            for viewer in viewers {
                self.critical(viewer, gameplay::Delivery::packets(None, pkts.clone()));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// Returns `(blocked, damaged)`: `blocked` is a full shield block;
    /// `damaged` says `hurtOrSimulate` succeeded (the arrow is then
    /// discarded at pierce 0 — `AbstractArrow.onHitEntity`). A
    /// non-damaging hit takes the `projectileReceivesSideEffectsOnHit`
    /// else-branch: REVERSE deflection, the arrow survives.
    pub(super) fn apply_arrow_hit(
        &mut self,
        shooter: i32,
        arrow_id: i32,
        target: i32,
        hit_pos: [f64; 3],
        vel: [f64; 3],
        damage: f32,
        trident: bool,
        payload: super::entities::ArrowPayload,
        pierce: u8,
        punch: u8,
        now: Instant,
    ) -> (bool, bool) {
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return (false, false);
        };
        // `ServerPlayer.hurtServer` → `canHarmPlayer`: while the PvP rule is
        // off, a player-caused arrow is rejected.
        if !self.rules.bool(crate::gamerules::Rule::Pvp) && self.members.contains_key(&shooter) {
            return (false, false);
        }
        // `Player.isInvulnerableTo`: a creative player takes no arrow
        // damage; `hitTargetOrDeflectSelf` still deflects it (the caller
        // reverses the surviving arrow).
        if shared.lock().unwrap().mode == 1 {
            return (false, false);
        }
        // `arrow` scales `when_caused_by_living_non_player`: a mob's shot.
        let damage = if self.mobs.entities.contains_key(&shooter) {
            self.rules.scale_damage(damage)
        } else {
            damage
        };
        if damage <= 0.0 {
            return (false, false);
        }
        let target_pose = self.members[&target].pending.lock().unwrap().latest;
        let mut blocked = false;
        let (old_inv, dmg_type, fresh, next_vel) = {
            let mut game = shared.lock().unwrap();
            if !game.item_active {
                return (false, false);
            }
            let arrow_type = if trident {
                game.damage_types.trident
            } else {
                game.damage_types.arrow
            };
            let mut damage = damage;
            // `LivingEntity.applyItemBlocking`: a direct `AbstractArrow`
            // with `getPierceLevel() > 0` blocks nothing — the shield is
            // bypassed.
            if pierce == 0
                && let Some(outcome) = self.try_block_shield(
                    &mut game,
                    ShieldHit {
                        target,
                        source_pos: Some([hit_pos[0] - vel[0], hit_pos[1], hit_pos[2] - vel[2]]),
                        target_pose: target_pose.state,
                        damage,
                        attacker_is_axe: false,
                        damage_type: arrow_type,
                        source: shooter,
                        packet_phase: false,
                    },
                    now,
                )
            {
                match outcome {
                    BlockOutcome::Full => return (true, false),
                    BlockOutcome::Partial(remaining) => {
                        blocked = true;
                        damage = remaining;
                    }
                }
            }
            game.refresh_terrain();
            // `MinecraftServer.tickChildren`: the arrow hits in the level
            // phase, BEFORE the victim's player tick runs `travelInAir` —
            // the hit-time state reflects travel up to the previous tick,
            // and the victim's travel for the hit tick is the single
            // post-knockback step below.
            let prev_deadline = game.tick_deadline(game.tick(now).saturating_sub(1));
            game.advance_motion(prev_deadline);
            let grounded = game.motion_state().2;
            let old_inv = game.inventory.revision;
            let old_vel = game.velocity;
            let dmg_type = arrow_type;
            // `DamageSources.arrow(arrow, owner)`: the shooter causes it and
            // the arrow entity is the direct source.
            let hit_source = gameplay::HitSource {
                damage_type: dmg_type,
                causing: shooter,
                direct: arrow_id,
                by_player: self.members.contains_key(&shooter),
                living: self.members.contains_key(&shooter)
                    || self.mobs.entities.contains_key(&shooter),
            };
            let Some((_, fresh)) = game.hurt_with_armor(damage, now, true, hit_source) else {
                return (false, false);
            };
            game.schedule_regen(now);
            let resistance = if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                game.inventory.resistance()
            } else {
                0.
            };
            let mut next_vel = gameplay::directed_knockback(
                old_vel,
                [vel[0], vel[2]],
                grounded,
                0.4000000059604645 * (1. - resistance),
            );
            // `AbstractArrow.doKnockback` (only inside the successful
            // `hurtOrSimulate` branch — this path): `punch.json`'s
            // `minecraft:knockback` of the firing bow (`firedFromWeapon`,
            // level from `linear(1, +1/level)`): push the arrow's
            // normalized horizontal motion by `level * 0.6 *
            // max(0, 1 - KNOCKBACK_RESISTANCE)` plus 0.1 vertically
            // (`Entity.push` adds to the delta movement). A level-0
            // arrow skips the push entirely.
            if punch > 0 {
                let h = (vel[0] * vel[0] + vel[2] * vel[2]).sqrt();
                if h > 0. {
                    let scale = f64::from(punch as f32) * 0.6 * (1. - resistance).max(0.);
                    next_vel[0] += vel[0] / h * scale;
                    next_vel[2] += vel[2] / h * scale;
                    next_vel[1] += 0.1;
                }
            }
            // The victim's own player tick then runs `LivingEntity
            // .travelInAir` exactly once before the next
            // `ServerEntity.sendChanges` syncs the motion: grass friction
            // 0.6F times air drag 0.91F horizontally (an airborne victim
            // uses block friction 1.0F, so drag 0.91F only), gravity 0.08
            // then 0.98F vertically. The first SetEntityMotion is the
            // post-travel velocity, not the raw knockback.
            let friction = if grounded {
                f64::from(0.6_f32 * 0.91_f32)
            } else {
                f64::from(0.91_f32)
            };
            let next_vel = [
                next_vel[0] * friction,
                (next_vel[1] - 0.08) * f64::from(0.98_f32),
                next_vel[2] * friction,
            ];
            game.velocity = next_vel;
            (old_inv, dmg_type, fresh, next_vel)
        };
        self.finish_direct_damage(
            shared,
            DirectDamage {
                target,
                source: shooter,
                direct: arrow_id,
                damage_type: dmg_type,
                fresh,
                velocity: Some(next_vel),
                old_inv,
                blocked,
            },
        );
        // `AbstractArrow.doPostHurtEffects`: the payload applies only to a
        // hit that dealt damage.
        self.apply_arrow_payload(target, payload, now);
        // `AbstractArrow.onHitEntity`: the victim's synced arrow count
        // grows — only for a non-piercing arrow (`pierceLevel <= 0`).
        if pierce == 0 {
            let count = {
                let n = self.arrow_counts.entry(target).or_insert(0);
                *n += 1;
                *n
            };
            let pkt = pvp::entity_data_int(target, 12, count);
            self.critical(target, gameplay::Delivery::packets(None, vec![pkt.clone()]));
            let observers: Vec<i32> = self
                .members
                .iter()
                .filter(|(mid, m)| **mid != target && m.visible.contains(&target))
                .map(|(mid, _)| *mid)
                .collect();
            for mid in observers {
                self.critical(mid, gameplay::Delivery::packets(None, vec![pkt.clone()]));
            }
        }
        // `AbstractArrow.onHitEntity`: `PLAY_ARROW_HIT_SOUND` (game event
        // 6) goes to the owner when a player shoots a different player.
        if shooter != target && self.members.contains_key(&shooter) {
            let pkt = pvp::game_event(6, 0.0);
            self.critical(shooter, gameplay::Delivery::packets(None, vec![pkt]));
        }
        (blocked, true)
    }

    /// `AbstractArrow.doPostHurtEffects`: a tipped arrow applies its
    /// potion's effects at scale 0.125 (`getPotionDurationScale`), a
    /// spectral arrow `GLOWING` for 200 ticks.
    fn apply_arrow_payload(
        &mut self,
        target: i32,
        payload: super::entities::ArrowPayload,
        now: Instant,
    ) {
        match payload {
            super::entities::ArrowPayload::None => {}
            super::entities::ArrowPayload::Poison(kind) => {
                for spec in crate::effects::potion_effects(kind) {
                    let dur = ((spec.duration_ticks as f32) * 0.125).floor().max(1.0) as i32;
                    self.apply_potion_effect(target, spec.kind, spec.amplifier, dur, now);
                }
            }
            super::entities::ArrowPayload::Spectral => {
                self.apply_potion_effect(target, crate::effects::EffectKind::Glowing, 0, 200, now);
            }
            super::entities::ArrowPayload::Flame => {
                // `AbstractArrow.onHitEntity`: `igniteForSeconds(5.0F)` —
                // the burn flag flushes through the hazard tick.
                self.ignite_player(target, 100);
            }
        }
    }

    /// `FireworkRocketEntity.dealExplosionDamage` → `target.hurtServer`:
    /// `minecraft:fireworks` with the shooter as the cause and the rocket
    /// as the direct entity; no knockback. The PvP rule rejects a
    /// player-caused hit (`canHarmPlayer`).
    pub(super) fn apply_firework_damage(
        &mut self,
        shooter: i32,
        rocket_id: i32,
        target: i32,
        pos: [f64; 3],
        vel: [f64; 3],
        damage: f32,
        now: Instant,
    ) {
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return;
        };
        if !self.rules.bool(crate::gamerules::Rule::Pvp) && self.members.contains_key(&shooter) {
            return;
        }
        // `ServerPlayer.hurtServer`: the causing entity (the shooter) must
        // be able to harm the target (`canHarmPlayer`), and a creative
        // target is invulnerable (`Player.hurtServer` → `isInvulnerableTo`).
        let team_of = |pid: i32| {
            self.members
                .get(&pid)
                .and_then(|m| m.game.as_ref())
                .and_then(|g| {
                    g.lock()
                        .unwrap()
                        .team_cell
                        .as_ref()
                        .map(|c| c.team.load(Relaxed))
                })
        };
        let can = team_of(shooter).map_or(true, |s| {
            crate::commands::scoreboard::word::can_harm(s, team_of(target).unwrap_or(0))
        });
        let hurttable = self
            .members
            .get(&target)
            .and_then(|m| m.game.as_ref())
            .is_some_and(|g| {
                let g = g.lock().unwrap();
                !g.dead && g.mode != 1
            });
        if !can || !hurttable {
            return;
        }
        let target_pose = self.members[&target].pending.lock().unwrap().latest;
        let mut blocked = false;
        let (old_inv, dmg_type, fresh) = {
            let mut game = shared.lock().unwrap();
            if !game.item_active {
                return;
            }
            let dmg_type = game.damage_types.fireworks;
            let mut damage = damage;
            if let Some(outcome) = self.try_block_shield(
                &mut game,
                ShieldHit {
                    target,
                    source_pos: Some([pos[0] - vel[0], pos[1], pos[2] - vel[2]]),
                    target_pose: target_pose.state,
                    damage,
                    attacker_is_axe: false,
                    damage_type: dmg_type,
                    source: shooter,
                    packet_phase: false,
                },
                now,
            ) {
                match outcome {
                    BlockOutcome::Full => return,
                    BlockOutcome::Partial(remaining) => {
                        blocked = true;
                        damage = remaining;
                    }
                }
            }
            game.refresh_terrain();
            game.advance_motion(now);
            let old_inv = game.inventory.revision;
            let hit_source = gameplay::HitSource {
                damage_type: dmg_type,
                causing: shooter,
                direct: rocket_id,
                by_player: self.members.contains_key(&shooter),
                living: self.members.contains_key(&shooter)
                    || self.mobs.entities.contains_key(&shooter),
            };
            let Some((_, fresh)) = game.hurt_with_armor(damage, now, true, hit_source) else {
                return;
            };
            game.schedule_regen(now);
            (old_inv, dmg_type, fresh)
        };
        self.finish_direct_damage(
            shared,
            DirectDamage {
                target,
                source: shooter,
                direct: rocket_id,
                damage_type: dmg_type,
                fresh,
                velocity: None,
                old_inv,
                blocked,
            },
        );
    }

    /// `SmallFireball.onHitEntity` / `WitherSkull.onHitEntity` direct hit on
    /// a player: an owned projectile scales like `when_caused_by_living_non_player`
    /// and attributes `fireball`/`wither_skull` (cause = the owner mob,
    /// direct = the projectile); an unowned fireball attributes
    /// `unattributed_fireball` (cause = direct = the projectile) and an
    /// unowned skull `magic` (no cause, no direct), both unscaled at base
    /// damage. A landed skull additionally applies `WITHER` (amplifier 1,
    /// 200 ticks on NORMAL / 800 on HARD; never on EASY — vanilla
    /// `WitherSkull.onHitEntity` leaves `witherSeconds` 0 otherwise), and a
    /// landed fireball ignites the victim for 5 s (`igniteForSeconds(5.0)`
    /// → 100 fire ticks → exactly 4 accepted 1.0 fire ticks).
    pub(super) fn apply_hurting_projectile_hit(
        &mut self,
        kind: super::entities::HurtingKind,
        owner: Option<i32>,
        proj_id: i32,
        target: i32,
        hit_pos: [f64; 3],
        vel: [f64; 3],
        now: Instant,
    ) {
        use super::entities::HurtingKind;
        let skull = kind == HurtingKind::WitherSkull;
        let spit = kind == HurtingKind::LlamaSpit;
        let owned = owner.is_some();
        // `LlamaSpit.onHitEntity`: the damage happens only when the owner
        // is a `LivingEntity` — an owner-less spit hurts nobody.
        if spit && !owned {
            return;
        }
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return;
        };
        // `ServerPlayer.hurtServer` → `canHarmPlayer`: a mob-owned projectile
        // is never player-caused, so this only fires for a member owner;
        // mirrors `apply_firework_damage`.
        if let Some(o) = owner
            && !self.rules.bool(crate::gamerules::Rule::Pvp)
            && self.members.contains_key(&o)
        {
            return;
        }
        // `SmallFireball` 5.0 / `WitherSkull` 8.0 / `LlamaSpit` 1.0; a
        // mob's owned shot scales, an unowned shot does not.
        let base = if skull {
            8.0f32
        } else if spit {
            1.0
        } else {
            5.0
        };
        let damage = if owned {
            self.rules.scale_damage(base)
        } else {
            base
        };
        if damage <= 0.0 {
            return;
        }
        // `DamageSources.fireball/witherSkull/spit(projectile, owner)` vs
        // `magic()`: 0 encodes "none" on the wire (→ −1).
        let causing = if owned {
            owner.unwrap_or(0)
        } else if skull {
            0
        } else {
            proj_id
        };
        let direct = if owned || !skull { proj_id } else { 0 };
        let target_pose = self.members[&target].pending.lock().unwrap().latest;
        let mut blocked = false;
        let (old_inv, dmg_type, fresh) = {
            let mut game = shared.lock().unwrap();
            if !game.item_active {
                return;
            }
            let dmg_type = if spit {
                crate::damage::id("minecraft:spit").unwrap_or(0)
            } else {
                match (skull, owned) {
                    (true, true) => game.damage_types.wither_skull,
                    (true, false) => game.damage_types.magic,
                    (false, true) => game.damage_types.fireball,
                    (false, false) => game.damage_types.unattributed_fireball,
                }
            };
            let mut damage = damage;
            if let Some(outcome) = self.try_block_shield(
                &mut game,
                ShieldHit {
                    target,
                    source_pos: Some([hit_pos[0] - vel[0], hit_pos[1], hit_pos[2] - vel[2]]),
                    target_pose: target_pose.state,
                    damage,
                    attacker_is_axe: false,
                    damage_type: dmg_type,
                    source: causing,
                    packet_phase: false,
                },
                now,
            ) {
                match outcome {
                    BlockOutcome::Full => return,
                    BlockOutcome::Partial(remaining) => {
                        blocked = true;
                        damage = remaining;
                    }
                }
            }
            game.refresh_terrain();
            game.advance_motion(now);
            let old_inv = game.inventory.revision;
            let hit_source = gameplay::HitSource {
                damage_type: dmg_type,
                causing,
                direct,
                by_player: false,
                living: owned,
            };
            let Some((_, fresh)) = game.hurt_with_armor(damage, now, true, hit_source) else {
                return;
            };
            game.schedule_regen(now);
            (old_inv, dmg_type, fresh)
        };
        self.finish_direct_damage(
            shared,
            DirectDamage {
                target,
                source: causing,
                direct,
                damage_type: dmg_type,
                fresh,
                velocity: None,
                old_inv,
                blocked,
            },
        );
        // The effects apply only to a landed hit (vanilla restores the fire
        // ticks when the hurt fails; the wither effect requires `wasHurt` —
        // `WitherSkull.onHitEntity` applies it for the unowned `magic` hit
        // too, at NORMAL/HARD durations only).
        if !skull {
            self.ignite_player(target, 100);
        } else {
            let dur = match self.rules.difficulty() {
                2 => 200,
                3 => 800,
                _ => return,
            };
            self.apply_potion_effect(target, crate::effects::EffectKind::Wither, 1, dur, now);
        }
    }

    /// `EvokerFangs.dealDamageTo`: the fangs' single damage instance at
    /// `warmup == -8`. An owned fang (a fixed-`UUID` evoker) attributes
    /// `indirect_magic` (direct = fangs, cause = evoker) and scales 6.0
    /// (`when_caused_by_living_non_player`); an unowned fang attributes
    /// `magic` (no cause, no direct) unscaled. The owner itself is never
    /// hit.
    pub(super) fn apply_fangs_hit(
        &mut self,
        owner: Option<i32>,
        fang_id: i32,
        target: i32,
        now: Instant,
    ) {
        if owner == Some(target) {
            return;
        }
        let owned = owner.is_some();
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return;
        };
        let damage = if owned {
            self.rules.scale_damage(6.0)
        } else {
            6.0
        };
        if damage <= 0.0 {
            return;
        }
        // `DamageSources.indirectMagic(fangs, evoker)` vs `magic()`: 0
        // encodes "none" on the wire (→ −1).
        let causing = owner.unwrap_or(0);
        let direct = if owned { fang_id } else { 0 };
        let (old_inv, dmg_type, fresh) = {
            let mut game = shared.lock().unwrap();
            if !game.item_active {
                return;
            }
            let dmg_type = if owned {
                game.damage_types.indirect_magic
            } else {
                game.damage_types.magic
            };
            game.refresh_terrain();
            game.advance_motion(now);
            let old_inv = game.inventory.revision;
            let hit_source = gameplay::HitSource {
                damage_type: dmg_type,
                causing,
                direct,
                by_player: false,
                living: owned,
            };
            // `indirect_magic`/`magic` ∈ `#bypasses_armor`: vanilla skips
            // armor for both.
            let Some((_, fresh)) = game.hurt_with_armor(damage, now, false, hit_source) else {
                return;
            };
            game.schedule_regen(now);
            (old_inv, dmg_type, fresh)
        };
        self.finish_direct_damage(
            shared,
            DirectDamage {
                target,
                source: causing,
                direct,
                damage_type: dmg_type,
                fresh,
                velocity: None,
                old_inv,
                blocked: false,
            },
        );
    }

    /// `ShulkerBullet.onHitEntity`: `mobProjectile(this, livingOwner)` +
    /// `hurtOrSimulate(source, 4.0F)` — `mob_projectile` scales
    /// `when_caused_by_living_non_player`, so an owned bullet (the shulker
    /// cause) scales and an owner-less bullet never does; the cause is the
    /// living owner or none, direct is always the bullet. A landed hit
    /// levitates the victim 200 ticks (amplifier 0).
    pub(super) fn apply_shulker_bullet_hit(
        &mut self,
        owner: Option<i32>,
        bullet_id: i32,
        target: i32,
        now: Instant,
    ) {
        let owned = owner.is_some();
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return;
        };
        let damage = if owned {
            self.rules.scale_damage(4.0)
        } else {
            4.0
        };
        if damage <= 0.0 {
            return;
        }
        // `DamageSources.mobProjectile(bullet, livingOwner)`: 0 encodes
        // "none" on the wire (→ −1).
        let causing = owner.unwrap_or(0);
        let direct = bullet_id;
        let (old_inv, dmg_type, fresh) = {
            let mut game = shared.lock().unwrap();
            if !game.item_active {
                return;
            }
            let dmg_type = crate::damage::id("minecraft:mob_projectile").unwrap_or(0);
            game.refresh_terrain();
            game.advance_motion(now);
            let old_inv = game.inventory.revision;
            let hit_source = gameplay::HitSource {
                damage_type: dmg_type,
                causing,
                direct,
                by_player: false,
                living: owned,
            };
            // `mob_projectile` ∉ `#bypasses_armor`: armor applies.
            let Some((_, fresh)) = game.hurt_with_armor(damage, now, true, hit_source) else {
                return;
            };
            game.schedule_regen(now);
            (old_inv, dmg_type, fresh)
        };
        self.finish_direct_damage(
            shared,
            DirectDamage {
                target,
                source: causing,
                direct,
                damage_type: dmg_type,
                fresh,
                velocity: None,
                old_inv,
                blocked: false,
            },
        );
        // `onHitEntity`: levitation 200 (amplifier 0) only on a landed hit.
        self.apply_potion_effect(target, crate::effects::EffectKind::Levitation, 0, 200, now);
    }

    /// `GuardianAttackGoal` beam magic part: `indirectMagic(guardian,
    /// guardian)` — direct = causing = the guardian — scaled for the
    /// living non-player cause. Lands before `doHurtTarget` in the same
    /// tick, so its DamageEvent opens the hurt window the melee part
    /// lands inside.
    pub(super) fn apply_beam_magic_hit(
        &mut self,
        source: i32,
        target: i32,
        damage: f32,
        now: Instant,
    ) {
        let damage = self.rules.scale_damage(damage);
        if damage <= 0.0 {
            return;
        }
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return;
        };
        let (old_inv, dmg_type, fresh) = {
            let mut game = shared.lock().unwrap();
            if !game.item_active {
                return;
            }
            let dmg_type = game.damage_types.indirect_magic;
            game.refresh_terrain();
            game.advance_motion(now);
            let old_inv = game.inventory.revision;
            let hit_source = gameplay::HitSource {
                damage_type: dmg_type,
                causing: source,
                direct: source,
                by_player: false,
                living: true,
            };
            // `indirect_magic` ∈ `#bypasses_armor`: vanilla skips armor.
            let Some((_, fresh)) = game.hurt_with_armor(damage, now, false, hit_source) else {
                return;
            };
            game.schedule_regen(now);
            (old_inv, dmg_type, fresh)
        };
        self.finish_direct_damage(
            shared,
            DirectDamage {
                target,
                source,
                direct: source,
                damage_type: dmg_type,
                fresh,
                velocity: None,
                old_inv,
                blocked: false,
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_explosion_hit(
        &mut self,
        target: i32,
        center: [f64; 3],
        damage: f32,
        kb: &mut [f64; 3],
        now: Instant,
        dmg_type: Option<i32>,
        attribution: Option<(i32, i32)>,
    ) -> bool {
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return false;
        };
        let target_pose = self.members[&target].pending.lock().unwrap().latest;
        let mut blocked = false;
        let (old_inv, dmg_type, fresh) = {
            let mut game = shared.lock().unwrap();
            if !game.item_active {
                return false;
            }
            // `Player.hurtServer`: explosion types scale with difficulty
            // (`scaling: always`); a zero amount (PEACEFUL) returns before
            // the hurt — no DamageEvent, no health change.
            let mut damage = game.rules.scale_damage(damage);
            if damage == 0. {
                return false;
            }
            let explosion_type = dmg_type.unwrap_or(if attribution.is_some() {
                game.damage_types.player_explosion
            } else {
                game.damage_types.explosion
            });
            if let Some(outcome) = self.try_block_shield(
                &mut game,
                ShieldHit {
                    target,
                    source_pos: Some(center),
                    target_pose: target_pose.state,
                    damage,
                    attacker_is_axe: false,
                    damage_type: explosion_type,
                    source: attribution.map_or(0, |(cause, _)| cause),
                    packet_phase: false,
                },
                now,
            ) {
                match outcome {
                    BlockOutcome::Full => return true,
                    BlockOutcome::Partial(remaining) => {
                        blocked = true;
                        damage = remaining;
                    }
                }
            }
            game.refresh_terrain();
            game.advance_motion(now);
            let old_inv = game.inventory.revision;
            let hit_source = match attribution {
                Some((cause, direct)) => gameplay::HitSource {
                    damage_type: explosion_type,
                    causing: cause,
                    direct,
                    by_player: self.members.contains_key(&cause),
                    living: true,
                },
                None => gameplay::HitSource::environment(explosion_type),
            };
            let Some((_, fresh)) = game.hurt_with_armor(damage, now, true, hit_source) else {
                return false;
            };
            game.schedule_regen(now);
            game.velocity = *kb;
            (old_inv, explosion_type, fresh)
        };
        self.finish_direct_damage(
            shared,
            DirectDamage {
                target,
                source: attribution.map_or(0, |(cause, _)| cause),
                direct: attribution.map_or(0, |(_, direct)| direct),
                damage_type: dmg_type,
                fresh,
                velocity: None,
                old_inv,
                blocked,
            },
        );
        false
    }

    pub(super) fn current_game_time(&self, now: Instant) -> i64 {
        let elapsed_ticks = (now
            .saturating_duration_since(self.time_anchor)
            .as_secs_f64()
            * 20.0)
            .floor() as i64;
        self.game_time.saturating_add(elapsed_ticks)
    }

    /// The overworld clock as a [`super::ClockCell`].
    pub(super) fn overworld_clock(&self) -> super::ClockCell {
        super::ClockCell {
            total: self.day_time,
            partial: self.time_partial,
            anchor: self.time_anchor,
            rate: self.time_rate,
            paused: self.time_paused,
        }
    }

    pub(super) fn current_day_time(&self, now: Instant) -> i64 {
        self.overworld_clock().at(now, self.time_frozen).0
    }

    /// Folds the elapsed ticks into `day_time` (rate, pause and
    /// `advance_time` changes).
    pub(super) fn rebase_overworld_clock(&mut self, now: Instant) {
        let mut c = self.overworld_clock();
        c.rebase(now, self.time_frozen);
        // `current_game_time` shares the anchor.
        self.game_time = self.current_game_time(now);
        self.day_time = c.total;
        self.time_partial = c.partial;
        self.time_anchor = now;
    }

    /// Gives the End clock its own state before either clock changes.
    pub(super) fn split_end_clock(&mut self, now: Instant) -> &mut super::ClockCell {
        if self.end_clock.is_none() {
            let mut c = self.overworld_clock();
            c.rebase(now, self.time_frozen);
            self.end_clock = Some(c);
        }
        self.end_clock.as_mut().unwrap()
    }

    /// Publishes the clocks to the world's environment (joins, saves).
    pub(super) fn publish_clocks(&self, now: Instant) {
        if let Some(env) = &self.env {
            let mut overworld = self.overworld_clock();
            overworld.rebase(now, self.time_frozen);
            let end = self.end_clock.map(|mut c| {
                c.rebase(now, self.time_frozen);
                c
            });
            env.publish_clocks(crate::env::LiveClocks {
                game_time: self.current_game_time(now),
                anchor: now,
                overworld,
                end,
            });
        }
    }

    /// `(total, partial, network rate)` of the End clock.
    pub(super) fn end_clock_state(&self, now: Instant) -> (i64, f64, f32) {
        let c = self.end_clock.unwrap_or_else(|| self.overworld_clock());
        let (t, p) = c.at(now, self.time_frozen);
        (t, p, c.net_rate(self.time_frozen))
    }

    /// `ServerClockManager.createFullSyncPacket`: both clocks.
    pub(super) fn clock_full_sync(&self, now: Instant) -> Vec<u8> {
        let ow = self.overworld_clock();
        let mut clocks = vec![(
            self.clock_id,
            ow.at(now, self.time_frozen).0,
            ow.net_rate(self.time_frozen),
        )];
        if let Some(end) = crate::env::world_clock_id("minecraft:the_end") {
            let (t, _, r) = self.end_clock_state(now);
            clocks.push((end, t, r));
        }
        crate::env::clock_full_sync(self.current_game_time(now), &clocks)
    }

    pub(super) fn broadcast_clock_packet(&self, packet: Vec<u8>, at: Instant) {
        let pkt = Arc::<[Vec<u8>]>::from([packet]);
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

    /// `modifyClock` for the End clock: broadcasts only that clock.
    pub(super) fn broadcast_end_clock(&self, now: Instant) {
        let Some(end) = crate::env::world_clock_id("minecraft:the_end") else {
            return;
        };
        let (t, p, r) = self.end_clock_state(now);
        self.broadcast_clock_packet(
            smolmc_protocol_777::play::set_time_full(
                self.current_game_time(now),
                end,
                t,
                p as f32,
                r,
            ),
            now,
        );
    }

    pub(super) fn sync_shared_clock(&self, ticks: i64, explicit: bool) {
        if let Some(clock) = &self.shared_clock {
            let mut guard = clock.lock().unwrap();
            guard.0 = ticks;
            guard.1 = self.time_paused;
            if explicit {
                guard.2 = true;
            }
        }
    }

    fn broadcast_world_time(
        &mut self,
        game_time: i64,
        clock_id: i32,
        ticks: i64,
        rate: f32,
        at: Instant,
    ) {
        let pkt = Arc::<[Vec<u8>]>::from([smolmc_protocol_777::play::set_time_full(
            game_time, clock_id, ticks, 0.0, rate,
        )]);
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

    pub(super) fn set_world_time(&mut self, clock_id: i32, ticks: i64) {
        let now = Instant::now();
        self.game_time = self.current_game_time(now);
        self.day_time = ticks.max(0);
        self.time_partial = 0.0;
        self.time_anchor = now;
        self.clock_id = clock_id;
        self.sync_shared_clock(self.day_time, true);
        // `ServerClockInstance.packNetworkState`: rate 0 while paused or
        // while `advance_time` is false.
        let rate = if self.time_paused || self.time_frozen {
            0.0
        } else {
            self.time_rate
        };
        self.broadcast_world_time(self.game_time, clock_id, self.day_time, rate, now);
        self.publish_clocks(now);
    }

    /// `LivingEntity.updateUsingItem` runs for a spear in use, so the
    /// instance keeps its 50 ms tick while any member holds one.
    pub(super) fn has_active_spear_use(&self) -> bool {
        self.members.values().any(|m| {
            m.game.as_ref().is_some_and(|g| {
                g.lock()
                    .unwrap()
                    .active_use
                    .as_ref()
                    .is_some_and(|u| u.kind == gameplay::UseKind::Spear)
            })
        })
    }

    /// `Player.hurtServer` → `removeEntitiesOnShoulder` queued by
    /// `hurt_phase`: the instance must keep ticking to evaluate the
    /// `timeEntitySatOnShoulder + 20 < gameTime` window, even though the
    /// sitting parrot is no longer in the mob list.
    pub(super) fn has_pending_shoulder_drop(&self) -> bool {
        self.members.values().any(|m| {
            m.game
                .as_ref()
                .is_some_and(|g| g.lock().unwrap().shoulder_drop_pending)
        })
    }

    pub(super) fn has_active_hazards(&self) -> bool {
        if self.members.is_empty() {
            return false;
        }
        let Some(ctx) = self.world_ctx() else {
            return false;
        };
        for member in self.members.values() {
            let Some(shared) = &member.game else {
                continue;
            };
            let game = shared.lock().unwrap();
            // `Entity.checkBelowWorld` ticks every living entity,
            // Creative included (`out_of_world` bypasses invulnerability):
            // the instance must keep ticking while a player is below the
            // world.
            if game.item_active
                && !game.dead
                && member.pending.lock().unwrap().latest.state.position[1]
                    < f64::from(ctx.terrain.base.bounds.min[1]) - 64.0
            {
                return true;
            }
            if !game.survival || game.dead || !game.item_active {
                continue;
            }
            if game.air_supply < 300
                || game.fire_ticks > 0
                || game.on_fire_flag
                || game.ticks_frozen > 0
            {
                return true;
            }
            let pose = member.pending.lock().unwrap().latest.state;
            if self.border_damage(pose.position).is_some() {
                return true;
            }
            let (_, lava, fire) = hazard_contact(&ctx.terrain, pose);
            let hz = block_hazards(&ctx.terrain, pose);
            if lava
                || fire
                || eyes_in_water(&ctx.terrain, pose)
                || hz.cactus
                || hz.powder_snow
                || hz.sweet_berry
                || hz.magma
                || hz.in_wall
                || hz.campfire > 0.
            {
                return true;
            }
        }
        false
    }

    pub(super) fn sim_tick_hazards(&mut self, now: Instant) {
        if self.members.is_empty() {
            return;
        }
        let Some(ctx) = self.world_ctx() else {
            return;
        };
        let raining = self.env_raining();
        let ids: Vec<i32> = self.members.keys().copied().collect();
        for id in ids {
            let Some(member) = self.members.get(&id) else {
                continue;
            };
            let Some(shared) = member.game.clone() else {
                continue;
            };
            let pose = member.pending.lock().unwrap().latest.state;
            let p = pose.position;
            let (water, lava, in_fire) = hazard_contact(&ctx.terrain, pose);
            let in_water_eye = eyes_in_water(&ctx.terrain, pose);
            let hz = block_hazards(&ctx.terrain, pose);
            self.sync_fluid_hazards(id, p, water, lava, now);

            // `Entity.baseTick` -> `checkBelowWorld` runs for every living
            // entity, Creative included (the type is in
            // `bypasses_invulnerability`): below minY - 64 the player
            // takes `out_of_world` 4.0 — armor, invulnerability and
            // resistance bypassed, the totem check skips it.
            if p[1] < f64::from(ctx.terrain.base.bounds.min[1]) - 64.0
                && !shared.lock().unwrap().dead
            {
                let dtype = crate::damage::id("minecraft:out_of_world").unwrap_or(0);
                self.apply_survival_damage(id, 4.0, dtype, false);
            }

            let mut own_pkts: Vec<Vec<u8>> = Vec::new();
            let mut bcast_pkts: Vec<Vec<u8>> = Vec::new();
            let mut damages: Vec<(f32, i32, bool, Option<&'static str>)> = Vec::new();
            let mut vitals = None;
            let mut spin_contact: Option<i32> = None;
            let mut spin_dtype = 0;
            let mut game_spin_dmg = 0.;

            {
                let mut game = shared.lock().unwrap();
                if !game.survival || game.dead || !game.item_active {
                    continue;
                }

                // A spin that ended on an earlier tick publishes its flag
                // clear now (`sendChanges` lags the value change one tick).
                if game.spin_clear_pending {
                    bcast_pkts.push(pvp::living_flags(id, 0));
                    game.spin_clear_pending = false;
                }

                // `LivingEntity.aiStep` → `checkAutoSpinAttack`: the Riptide
                // spin counts down one player tick at a time; the first
                // LivingEntity inside the movement box is attacked
                // (`doAutoAttackOnTouch` → `Player.attack`, the spin damage),
                // the spin ends (ticks = 0, delta × −0.2).
                if game.auto_spin_ticks > 0 {
                    game.auto_spin_ticks -= 1;
                    spin_dtype = game.damage_types.player_attack;
                    game_spin_dmg = game.auto_spin_dmg;
                    // `checkAutoSpinAttack` moves the attacker's own box by
                    // the per-tick movement. The reported pose is the anchor
                    // (the client owns the position; a scripted client that
                    // does not move keeps it at the launch spot, which is
                    // exactly where a contacting target is placed).
                    let from = p;
                    let to = [
                        from[0] + game.velocity[0],
                        from[1] + game.velocity[1],
                        from[2] + game.velocity[2],
                    ];
                    // `checkAutoSpinAttack`: the attacker's own box
                    // (0.6 wide, 1.8 tall) moved by the per-tick movement,
                    // intersected with each target's box. Both boxes share
                    // the ±0.3 half-width and the 1.8 height.
                    let smin = [from[0].min(to[0]), from[1].min(to[1]), from[2].min(to[2])];
                    let smax = [from[0].max(to[0]), from[1].max(to[1]), from[2].max(to[2])];
                    for (other, m) in &self.members {
                        if *other == id {
                            continue;
                        }
                        let op = m.pending.lock().unwrap().latest.state;
                        let q = op.position;
                        // x/z: centre distance under 0.6 over the sweep.
                        let xz = q[0] > smin[0] - 0.3
                            && q[0] < smax[0] + 0.3
                            && q[2] > smin[2] - 0.3
                            && q[2] < smax[2] + 0.3;
                        // y: the two 1.8-tall boxes overlap.
                        let y = q[1] < smax[1] + 1.8 && q[1] + 1.8 > smin[1];
                        if xz && y {
                            spin_contact = Some(*other);
                            break;
                        }
                    }
                    if spin_contact.is_some() {
                        // `doAutoAttackOnTouch`: tick 0, delta × −0.2.
                        game.auto_spin_ticks = 0;
                        game.velocity = [
                            game.velocity[0] * -0.2,
                            game.velocity[1] * -0.2,
                            game.velocity[2] * -0.2,
                        ];
                    } else if let Some(terrain) = &game.terrain {
                        // `horizontalCollision`: a wall in the launch path
                        // ends the spin (no delta change).
                        let blocked = smolmc_world::collision::resolve(
                            from,
                            [game.velocity[0], 0., game.velocity[2]],
                            false,
                            false,
                            |p| terrain.block(p),
                        )
                        .is_some_and(|r| {
                            (r.delta[0] - game.velocity[0]).abs() > 1e-7
                                || (r.delta[2] - game.velocity[2]).abs() > 1e-7
                        });
                        if blocked {
                            game.auto_spin_ticks = 0;
                        }
                    }
                    if game.auto_spin_ticks == 0 {
                        // `aiStep`: ticks <= 0 clears the flag; the clear
                        // publishes on the next tick's sendChanges.
                        game.spin_clear_pending = true;
                    }
                }

                // Drowning / air supply
                if in_water_eye && !game.effects.has_water_breathing() {
                    // `LivingEntity.decreaseAirSupply` (`LivingEntity.java:596-607`):
                    // the oxygen bonus (Respiration's `oxygen_bonus` on the
                    // helmet) skips the decrement while
                    // `nextDouble() >= 1 / (bonus + 1)` — III → 0.25 chance.
                    let bonus = crate::enchant::oxygen_bonus(&game.inventory.slots[5]);
                    if bonus <= 0. || crate::enchant::rand_unit() < 1. / (bonus + 1.) {
                        game.air_supply -= 1;
                    }
                    if game.air_supply <= -20 {
                        game.air_supply = 0;
                        damages.push((
                            2.0,
                            game.damage_types.drown,
                            false,
                            // The hurt sound follows the damage type.
                            None,
                        ));
                    }
                } else if game.air_supply < 300 {
                    game.air_supply = (game.air_supply + 4).min(300);
                }
                if (game.last_synced_air - game.air_supply).abs() >= 10
                    || (game.last_synced_air < 300 && game.air_supply == 300)
                    || (game.last_synced_air > 0 && game.air_supply <= 0)
                {
                    game.last_synced_air = game.air_supply;
                    own_pkts.push(pvp::entity_air_supply(id, game.air_supply.max(0)));
                }

                let fire_res = game.effects.has_fire_resistance();
                if lava {
                    if !fire_res {
                        damages.push((
                            4.0,
                            game.damage_types.lava,
                            true,
                            Some("minecraft:entity.generic.burn"),
                        ));
                    }
                } else if in_fire && !water {
                    game.fire_ticks = game.fire_ticks.max(160);
                    if !fire_res {
                        damages.push((1.0, game.damage_types.in_fire, true, None));
                    }
                } else if game.fire_ticks > 0 {
                    // `Entity.baseTick`: the `% 20` damage check sees the
                    // CURRENT remaining (ignition tick included), then the
                    // decrement runs.
                    if !fire_res && game.fire_ticks % 20 == 0 {
                        damages.push((1.0, game.damage_types.on_fire, false, None));
                    }
                    game.fire_ticks -= 1;
                }
                // `Entity.applyEffectsFromBlocks`: `isInRain` -> `clearFire`.
                if game.fire_ticks > 0
                    && raining
                    && super::environment::entity_in_rain(
                        &ctx.terrain,
                        p,
                        if pose.crouching { 1.5 } else { 1.8 },
                    )
                {
                    game.fire_ticks = 0;
                }

                // `LivingEntity.baseTick`: outside the border beyond the
                // safe zone (`minecraft:outside_border` bypasses armor).
                if let Some(amount) = self.border_damage(p)
                    && let Some(kind) = crate::env::outside_border_damage_type()
                {
                    damages.push((amount, kind, false, None));
                }

                // `Entity.applyEffectsFromBlocks` / `LivingEntity.baseTick`
                // block hazards: cactus contact, magma stepOn, in-wall
                // suffocation, powder-snow freezing, sweet berry bush.
                if hz.cactus {
                    // `CactusBlock.entityInside`: 1.0, armor applies.
                    damages.push((1.0, game.damage_types.cactus, true, None));
                }
                if hz.magma && !pose.crouching && !fire_res {
                    // `MagmaBlock.stepOn`: 1.0 hot_floor (IS_FIRE).
                    damages.push((1.0, game.damage_types.hot_floor, true, None));
                }
                if hz.in_wall {
                    damages.push((1.0, game.damage_types.in_wall, false, None));
                }
                if hz.campfire > 0. {
                    // `CampfireBlock.entityInside`: lit and a LivingEntity
                    // → `hurt(campfire(), fireDamage)`; the burning effects
                    // sound (`hurt_on_fire`) follows the type's effects.
                    damages.push((hz.campfire, game.damage_types.campfire, true, None));
                }
                game.hazard_tick += 1;
                // `InsideBlockEffectType.FREEZE` + `LivingEntity.aiStep`:
                // +1/tick capped at 140 while frozen-capable, -2/tick
                // outside, 1.0 freeze damage every 40 ticks at 140.
                if hz.powder_snow {
                    game.is_in_powder_snow = true;
                    if can_freeze(&game.inventory) {
                        game.ticks_frozen = (game.ticks_frozen + 1).min(140);
                        if game.hazard_tick % 40 == 0
                            && game.ticks_frozen >= 140
                            && !game
                                .rules
                                .blocks_damage(game.damage_types.class(game.damage_types.freeze))
                        {
                            damages.push((1.0, game.damage_types.freeze, false, None));
                        }
                    }
                } else {
                    game.is_in_powder_snow = false;
                    game.ticks_frozen = (game.ticks_frozen - 2).max(0);
                }
                if game.ticks_frozen != game.last_synced_frozen {
                    game.last_synced_frozen = game.ticks_frozen;
                    own_pkts.push(pvp::entity_data_int(id, 7, game.ticks_frozen));
                }
                // `SweetBerryBushBlock.entityInside`: AGE != 0 and a
                // horizontal movement of at least 0.003.
                if hz.sweet_berry
                    && hz.bush_age != "0"
                    && game.hazard_prev_pos.is_some_and(|q| {
                        (p[0] - q[0]).abs() >= 0.003 || (p[2] - q[2]).abs() >= 0.003
                    })
                {
                    damages.push((1.0, game.damage_types.sweet_berry_bush, true, None));
                }
                // `LivingEntity.pushEntities` cramming: the rule enabled and
                // more pushable entities than `max_entity_cramming - 1` share
                // this cell — every fourth tick the player takes 6.0
                // `cramming` damage (bypasses armor). LIMIT: no push
                // separation (coincident centres push nothing below 0.01).
                let cramming = self.rules.get(crate::gamerules::Rule::MaxEntityCramming);
                if cramming > 0 {
                    let body = smolmc_world::collision::Aabb::player(p, false);
                    let count = self
                        .mobs
                        .entities
                        .values()
                        .filter(|m| m.is_alive() && m.aabb().intersects(body))
                        .count();
                    if count as i32 > cramming - 1 {
                        let mut seed = [0u8; 4];
                        let _ = openssl::rand::rand_bytes(&mut seed);
                        if u32::from_le_bytes(seed) % 4 == 0 {
                            damages.push((6.0, game.damage_types.cramming, false, None));
                        }
                    }
                }
                game.hazard_prev_pos = Some(p);

                // `Entity.data()` marks the shared flags dirty and the
                // `ChunkMap` pass flushes them on the NEXT tick: apply a
                // transition marked earlier, then mark this tick's change.
                if let Some(pending) = game.fire_flag_pending.take()
                    && pending != game.on_fire_flag
                {
                    game.on_fire_flag = pending;
                    bcast_pkts.push(pvp::entity_shared_flags(id, game.shared_flags()));
                }
                let burning = game.fire_ticks > 0;
                if burning != game.on_fire_flag {
                    game.fire_flag_pending = Some(burning);
                }

                // `ServerPlayer.doTick` criteria: compare every tick, reach
                // the scoreboard only for a change it has objectives for.
                let mask = game.scores.as_ref().map_or(0, |b| b.vitals_mask());
                let health = game.health + game.effects.absorption;
                let (food, air) = (game.food, game.air_supply);
                let armor = game.inventory.armor().0.floor() as i32;
                let (changes, n) = game.vitals.record(health, food, air, armor, mask);
                if n > 0
                    && let Some(board) = game.scores.clone()
                {
                    vitals = Some((board, changes, n));
                }
            }
            if let Some((board, changes, n)) = vitals.take() {
                let profile = &self.members[&id].profile;
                for &(criteria, value) in &changes[..n] {
                    board.update_vital(&profile.name, profile.uuid, criteria, value);
                }
            }

            if !own_pkts.is_empty() {
                self.critical(id, gameplay::Delivery::packets(None, own_pkts));
            }
            if !bcast_pkts.is_empty() {
                self.broadcast_critical(id, bcast_pkts, true);
            }
            for (dmg, dtype, use_armor, sound) in damages {
                if self.apply_damage(
                    id,
                    dmg,
                    gameplay::HitSource::environment(dtype),
                    use_armor,
                    false,
                    now,
                ) && let Some(sound) = sound
                {
                    if sound == "minecraft:entity.generic.burn" {
                        self.fluid_fire_sound(id, sound, p, true);
                    } else {
                        self.sound(id, sound, p);
                    }
                }
            }
            if let Some(target) = spin_contact {
                // `doAutoAttackOnTouch` → `Player.attack` with the spin
                // damage (8), full enchantment boost, `player_attack` type.
                let tgt_pose = self
                    .members
                    .get(&target)
                    .map(|m| m.pending.lock().unwrap().latest.state)
                    .unwrap_or(pose);
                let hit = self.damage_target(
                    id,
                    target,
                    game_spin_dmg,
                    DamageContext {
                        source: pose,
                        target: tgt_pose,
                        damage_type: spin_dtype,
                        kind: gameplay::AttackKind::Weak,
                        secondary: false,
                        knockback: 0.,
                    },
                );
                // A successful contact wears the trident one more
                // (`Player.attack` → `hurtAndBreak`); the PvP rule that
                // rejects the hit also skips the wear.
                if hit && let Some(shared) = self.members.get(&id).and_then(|m| m.game.clone()) {
                    let mut game = shared.lock().unwrap();
                    if game.mode != 1
                        && game.item_config.policy != gameplay::InventoryPolicy::ArenaKit
                    {
                        let slot = 36 + game.inventory.selected as usize;
                        // `Player.attack` → `hurtAndBreak` →
                        // `processDurabilityChange` (Unbreaking).
                        let wear =
                            crate::enchant::process_durability(game.inventory.slots[slot], 1);
                        game.inventory.slots[slot].wear(wear);
                        game.inventory.changed();
                    }
                }
            }
        }
    }

    pub(super) fn sim_player_fluid_contact(&mut self, id: i32, pose: EntitySnapshot) {
        if let Some(ctx) = self.world_ctx() {
            let (water, lava, _) = hazard_contact(&ctx.terrain, pose);
            self.sync_fluid_hazards(id, pose.position, water, lava, Instant::now());
        }
    }

    fn sync_fluid_hazards(
        &mut self,
        id: i32,
        position: [f64; 3],
        water: bool,
        lava: bool,
        now: Instant,
    ) {
        let Some(shared) = self.members.get(&id).and_then(|m| m.game.clone()) else {
            return;
        };
        let mut game = shared.lock().unwrap();
        if !game.survival || game.dead || !game.item_active {
            return;
        }
        let extinguished = game.fire_ticks > 0 && water;
        let entered_lava = lava && !game.in_lava && !game.effects.has_fire_resistance();
        let lava_type = game.damage_types.lava;
        if water {
            game.fire_ticks = 0;
        } else if lava {
            game.fire_ticks = game.fire_ticks.max(300);
        }
        game.in_lava = lava;
        // The hazard block owns the shared-flag dirty mark (apply-then-mark
        // per tick); this path only updates `fire_ticks`/`in_lava`.
        drop(game);

        // Clients generate their own bubble and splash particles on water entry.
        if extinguished {
            self.fluid_fire_sound(
                id,
                "minecraft:entity.generic.extinguish_fire",
                position,
                false,
            );
        }
        if entered_lava
            && self.apply_damage(
                id,
                4.0,
                gameplay::HitSource::environment(lava_type),
                true,
                false,
                now,
            )
        {
            self.fluid_fire_sound(id, "minecraft:entity.generic.burn", position, true);
        }
    }

    fn fluid_fire_sound(&self, id: i32, sound: &str, position: [f64; 3], lava: bool) {
        let mut random = [0u8; 8];
        let _ = openssl::rand::rand_bytes(&mut random);
        let a = f32::from(random[0]) / 256.0;
        let b = f32::from(random[1]) / 256.0;
        let (volume, pitch) = if lava {
            (0.4, 2.0 + a * 0.4)
        } else {
            (0.7, 1.6 + (a - b) * 0.4)
        };
        self.effects(
            id,
            position,
            16.0,
            vec![pvp::player_sound(
                sound,
                position,
                i64::from_be_bytes(random),
                volume,
                pitch,
            )],
        );
    }

    /// `LivingEntity.addEffect` (commands, the control API, food). Instant
    /// effects tick on the next server tick.
    pub(super) fn apply_effect(
        &mut self,
        id: i32,
        kind: crate::effects::EffectKind,
        amplifier: u8,
        duration_ticks: i32,
        show_particles: bool,
        show_icon: bool,
        now: Instant,
    ) {
        self.apply_effect_with(
            id,
            kind,
            amplifier,
            duration_ticks,
            show_particles,
            show_icon,
            now,
            false,
            false,
        );
    }

    /// A potion's effects (`PotionContents.applyToLivingEntity`): instant
    /// effects apply at once (`applyInstantenousEffect`), the others are
    /// added as with [`Self::apply_effect`].
    pub(super) fn apply_potion_effect(
        &mut self,
        id: i32,
        kind: crate::effects::EffectKind,
        amplifier: u8,
        duration_ticks: i32,
        now: Instant,
    ) {
        self.apply_effect_with(
            id,
            kind,
            amplifier,
            duration_ticks,
            true,
            true,
            now,
            true,
            false,
        );
    }

    /// `ThrownSplashPotion.onHitAsPotion` application of one effect at the
    /// computed distance `scale`: instantaneous effects round
    /// `(int)(scale * amount + 0.5)` — harm goes through `indirectMagic`
    /// with the thrower as causing entity and the projectile as direct
    /// source; lasting effects scale the duration by the same rounding and
    /// drop it when it would end within 20 ticks
    /// (`MobEffectInstance.endsWithin`).
    pub(super) fn apply_splash_scaled(
        &mut self,
        id: i32,
        kind: crate::effects::EffectKind,
        amplifier: u8,
        duration_ticks: i32,
        scale: f64,
        thrower: i32,
        projectile: i32,
        now: Instant,
    ) {
        if !kind.is_instant() {
            let dur = (duration_ticks as f64 * scale + 0.5) as i32;
            if dur > 20 {
                self.apply_effect_with(id, kind, amplifier, dur, true, true, now, false, true);
            }
            return;
        }
        let Some(shared) = self.members.get(&id).and_then(|m| m.game.clone()) else {
            return;
        };
        let mut own = Vec::new();
        let mut bcast = Vec::new();
        let mut dmg = None;
        {
            let mut game = shared.lock().unwrap();
            if game.dead || !game.item_active {
                return;
            }
            let (heal, harm) = kind.instant_amounts(amplifier);
            let heal_amt = (heal as f64 * scale + 0.5) as i32;
            let max = game.max_health();
            if heal_amt > 0 && game.health < max {
                game.health = (game.health + heal_amt as f32).min(max);
                own.push(game.health_packet());
                bcast.push(pvp::metadata(id, game.health));
            }
            let harm_amt = (harm as f64 * scale + 0.5) as i32;
            if harm_amt > 0 {
                dmg = Some((harm_amt as f32, game.damage_types.indirect_magic));
            }
        }
        if !own.is_empty() {
            self.critical(id, gameplay::Delivery::packets(None, own));
        }
        if !bcast.is_empty() {
            self.broadcast_critical(id, bcast, true);
        }
        if let Some((amount, dtype)) = dmg {
            self.apply_damage(
                id,
                amount,
                gameplay::HitSource {
                    damage_type: dtype,
                    causing: thrower,
                    direct: projectile,
                    by_player: thrower != 0,
                    living: thrower != 0,
                },
                false,
                false,
                now,
            );
        }
        self.sync_block_deadline(id);
    }

    fn apply_effect_with(
        &mut self,
        id: i32,
        kind: crate::effects::EffectKind,
        amplifier: u8,
        duration_ticks: i32,
        show_particles: bool,
        show_icon: bool,
        now: Instant,
        immediate_instant: bool,
        splash: bool,
    ) {
        let Some(shared) = self.members.get(&id).and_then(|m| m.game.clone()) else {
            return;
        };
        let mut own = Vec::new();
        let mut bcast = Vec::new();
        let mut dmg = None;
        {
            let mut game = shared.lock().unwrap();
            if game.dead || !game.item_active {
                return;
            }
            if immediate_instant && kind.is_instant() {
                let (heal, harm) = kind.instant_amounts(amplifier);
                let max = game.max_health();
                if heal > 0.0 && game.health < max {
                    game.health = (game.health + heal).min(max);
                    own.push(game.health_packet());
                    bcast.push(pvp::metadata(id, game.health));
                }
                if harm != 0.0 {
                    // `applyInstantaneousEffect`: no source → `magic`, a
                    // source (splash impact) → `indirectMagic`.
                    let dtype = if splash {
                        game.damage_types.indirect_magic
                    } else {
                        game.damage_types.magic
                    };
                    dmg = Some((harm, dtype));
                }
            } else {
                let res = game.effects.apply(
                    id,
                    kind,
                    amplifier,
                    duration_ticks,
                    show_particles,
                    show_icon,
                    false,
                    now,
                );
                if let Some(pkt) = res.packet {
                    own.push(pkt);
                }
                if res.absorption_changed {
                    game.defer_absorption_sync(now);
                }
                if res.speed_changed {
                    own.push(game.speed_packet(id));
                }
                if res.flags_changed {
                    bcast.push(pvp::entity_shared_flags(id, game.shared_flags()));
                }
                if res.particles_changed {
                    bcast.push(pvp::effect_particles(
                        id,
                        &game.effects.particle_colors(),
                        false,
                    ));
                }
            }
        }
        if !own.is_empty() {
            self.critical(id, gameplay::Delivery::packets(None, own));
        }
        if !bcast.is_empty() {
            self.broadcast_critical(id, bcast, true);
        }
        if let Some((amount, dtype)) = dmg {
            self.apply_effect_damage(id, amount, dtype, now);
        }
        self.sync_block_deadline(id);
    }

    /// Effect damage through `Player.hurtServer`: a raw 0 does nothing, a
    /// negative amount is clamped to a 0 hit, anything else is a normal
    /// armor-bypassing hit.
    fn apply_effect_damage(&mut self, id: i32, amount: f32, damage_type: i32, now: Instant) {
        if amount == 0.0 {
            return;
        }
        if amount > 0.0 {
            self.apply_damage(
                id,
                amount,
                gameplay::HitSource::environment(damage_type),
                false,
                false,
                now,
            );
            return;
        }
        let Some(shared) = self.members.get(&id).and_then(|m| m.game.clone()) else {
            return;
        };
        let hit = {
            let mut game = shared.lock().unwrap();
            game.item_active
                && !game
                    .rules
                    .blocks_damage(game.damage_types.class(damage_type))
                && game.hurt_zero(now)
        };
        if hit {
            self.broadcast_critical(id, vec![pvp::damage(id, 0, damage_type)], true);
        }
    }

    #[allow(dead_code)]
    pub(super) fn clear_effects(&mut self, id: i32) {
        let Some(shared) = self.members.get(&id).and_then(|m| m.game.clone()) else {
            return;
        };
        let (ids, speed_pkt, abs_pkt, flags_pkt) = {
            let mut game = shared.lock().unwrap();
            let ids = game.effects.clear();
            let abs_pkt = (game.last_synced_absorption != 0.0).then(|| {
                game.last_synced_absorption = 0.0;
                pvp::player_absorption(id, 0.0)
            });
            (
                ids,
                game.speed_packet(id),
                abs_pkt,
                pvp::entity_shared_flags(id, game.shared_flags()),
            )
        };
        let mut own = vec![speed_pkt];
        let mut bcast = vec![flags_pkt];
        if !ids.is_empty() {
            bcast.push(pvp::effect_particles(id, &[], false));
        }
        for eid in ids {
            own.push(smolmc_protocol_777::ui::remove_mob_effect(id, eid));
        }
        self.critical(id, gameplay::Delivery::packets(None, own));
        if let Some(pkt) = abs_pkt {
            bcast.push(pkt);
        }
        self.broadcast_critical(id, bcast, true);
        self.sync_block_deadline(id);
    }

    fn damage_target(
        &mut self,
        source: i32,
        target: i32,
        damage: f32,
        context: DamageContext,
    ) -> bool {
        let now = Instant::now();
        // `ServerPlayer.hurtServer` → `canHarmPlayer` → `isPvpAllowed`
        // (`GameRules.PVP`): a player-caused hit on a player does nothing.
        if !self.rules.bool(crate::gamerules::Rule::Pvp) && self.members.contains_key(&source) {
            return false;
        }
        let (attacker_is_axe, attacker_team, attacker_weapon) = self
            .members
            .get(&source)
            .and_then(|m| m.game.as_ref())
            .map_or((false, None, None), |g| {
                let g = g.lock().unwrap();
                // `getSecondsToDisableBlocking`: only while the axe is the
                // active item (not while using, e.g., its own shield).
                // `DamageSource.getWeaponItem` (DamageSource.java:65-67):
                // the direct entity's main hand reaches
                // `CombatRules.getDamageAfterAbsorb` (Breach).
                (
                    g.inventory.main().is_axe() && g.active_use.is_none(),
                    g.team_cell.as_ref().map(|c| c.team.load(Relaxed)),
                    Some(g.inventory.main()),
                )
            });
        let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) else {
            return false;
        };
        let mut game = shared.lock().unwrap();
        game.refresh_terrain();
        game.advance_motion(now);
        // `Player.isInvulnerableTo`: creative and spectator abilities are
        // invulnerable to every damage type that does not bypass it.
        if !game.item_active || matches!(game.mode, 1 | 3) {
            return false;
        }
        // `ServerPlayer.isInvulnerableTo`: `!hasClientLoaded()` — a player
        // that has not sent `ServerboundPlayerLoaded` (or respawned within
        // the 60-tick window) is invulnerable to every damage source.
        if !game.client_loaded(now) {
            return false;
        }
        // `ServerPlayer.hurtServer`: `canHarmPlayer` (same team without
        // friendly fire) rejects the hit before shields or armor.
        if let Some(attacker) = attacker_team
            && source != target
            && !crate::commands::scoreboard::word::can_harm(
                attacker,
                game.team_cell.as_ref().map_or(0, |c| c.team.load(Relaxed)),
            )
        {
            return false;
        }
        let mut blocked = false;
        let mut damage = damage;
        if !context.secondary
            && let Some(outcome) = self.try_block_shield(
                &mut game,
                ShieldHit {
                    target,
                    source_pos: Some(context.source.position),
                    target_pose: context.target,
                    damage,
                    attacker_is_axe,
                    damage_type: context.damage_type,
                    source,
                    packet_phase: true,
                },
                now,
            )
        {
            match outcome {
                // `hurtServer` returns `!blocked || damage > 0`: a fully
                // blocked hit is a miss for `Player.attack` (no-damage
                // sound, no wear).
                BlockOutcome::Full => return false,
                // A partly blocked hit continues with the remaining damage
                // and no DamageEvent (`onBlocked` instead).
                BlockOutcome::Partial(remaining) => {
                    blocked = true;
                    damage = remaining;
                }
            }
        }
        let old_health = game.health;
        let old_inventory = game.inventory.revision;
        let old_velocity = game.velocity;
        // `Player.tick` clears `onGround` for passengers: a ridden victim
        // whose ride completed a player tick knocks back as airborne.
        let grounded = game.motion_state().2 && !game.ride_cleared_ground(now);
        let hit_source = gameplay::HitSource {
            damage_type: context.damage_type,
            causing: source,
            direct: source,
            by_player: true,
            living: true,
        };
        let Some((_, fresh)) = game.hurt_melee(damage, now, hit_source, attacker_weapon) else {
            return false;
        };
        // `LivingEntity.resolveMobResponsibleForDamage` sets `lastHurtByMob`
        // on the victim; `OwnerHurtByTargetGoal` then makes a tamed wolf
        // target whoever hurt its owner. Mirrored here: every wolf owned by
        // the victim goes angry at the attacker.
        for mob in self.mobs.entities.values_mut() {
            if mob.kind == crate::replication::mobs::MobKind::Wolf && mob.owner == Some(target) {
                mob.anger_target = Some((source, now + std::time::Duration::from_secs(60)));
            }
        }
        game.schedule_regen(now);
        // `LivingEntity.checkTotemDeathProtection` — shared with the
        // generic lethal path (`totem_death_protection`).
        let totem_pkts = Self::totem_death_protection(target, &mut game, context.damage_type, now);
        let resistance = if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
            // `Attributes.KNOCKBACK_RESISTANCE`: the `/attribute` base
            // replacement plus the equipment's modifiers.
            game.attribute_base(crate::item_attrs::ATTR_KNOCKBACK_RESISTANCE)
                + game.inventory.resistance()
        } else {
            0.
        };
        // `Player.die` closes nothing; corpse removal closes the menu
        // silently (the connection loop's corpse block).
        let inventory_changed = old_inventory != game.inventory.revision;
        let health = game.health;
        let dead = game.dead;
        let death_scores = game.scores.clone().filter(|_| dead);
        let combat_own = take_combat_packets(&mut game);
        let death = dead.then(|| self.death_outcome(target, &mut game));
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
            // `dealDefaultKnockback` only runs when the damage type is not
            // in `#no_knockback`; a spear hit leaves the base motion and
            // lets `causeExtraKnockback` (the extra path below) decide.
            if !crate::death::no_knockback(context.damage_type) {
                // `positionRider`: a ridden victim travels with its vehicle,
                // so the knockback direction leaves the vehicle's position.
                let mut knockback_target = context.target;
                if let Some(veh) = game.vehicle
                    && let Some(mob) = self.mobs.entities.get(&veh)
                {
                    knockback_target.position = mob.position;
                }
                velocity = gameplay::knockback(
                    velocity,
                    context.source,
                    EntitySnapshot {
                        on_ground: grounded,
                        ..knockback_target
                    },
                    0.4000000059604645 * (1. - resistance),
                );
            }
        }
        let extra = if context.secondary {
            0.4000000059604645
        } else {
            f64::from(
                context.knockback
                    + if context.kind == gameplay::AttackKind::Knockback {
                        0.5
                    } else {
                        0.
                    },
            )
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
        // `ServerPlayer.doTick` sends SetHealth only for a changed value, and
        // only AFTER `super.tick()` has run the effects. A totem pop defers
        // the first SetHealth (and the paired health entity data, which
        // `ServerEntity.sendChanges` also batches to the tick) to the next
        // player tick, where Regeneration II (`900 % 25 == 0`, +1.0) heals
        // 1.0 -> 2.0 before the `lastSentHealth` compare sends. So the first
        // synced health after a pop reads 2.0, never 1.0 or 0.0.
        let health_pkt =
            (health != old_health && totem_pkts.is_empty()).then(|| game.health_packet());
        // `Player.DATA_PLAYER_ABSORPTION_ID` changed in `actuallyHurt`; the
        // tracker sends it on the next tick.
        if game.effects.absorption != game.last_synced_absorption && !dead {
            game.defer_absorption_sync(now);
        }
        let inventory_update = inventory_changed.then(|| {
            let own = vec![game.inventory_packet(), game.inventory.attributes(target)];
            (game.inventory.equipment(target), own)
        });
        let breaks: Vec<Vec<u8>> = game
            .inventory
            .take_broken()
            .map(|code| pvp::entity_event(target, code))
            .collect();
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
        // `LivingEntity.hurtServer`: a sleeping victim wakes first.
        if self.sleepers.contains_key(&target) {
            self.stop_sleeping(target, true);
        }
        let mut packets = Vec::new();
        let mut hurt_pkt = None;
        if health_pkt.is_some() {
            packets.push(pvp::metadata(target, health));
        }
        if let Some((equipment, own)) = inventory_update {
            // A sweep can wear every nearby target. Piggyback equipment on its
            // existing hurt delivery instead of adding one fanout event per hit.
            packets.push(equipment);
            self.critical(target, gameplay::Delivery::packets(None, own));
        }
        packets.extend(breaks);
        packets.extend(totem_pkts);
        if fresh && !blocked {
            let yaw = ((context.source.position[2] - context.target.position[2])
                .atan2(context.source.position[0] - context.target.position[0])
                * 57.2957763671875
                - context.target.rotation[0] as f64) as f32;
            packets.push(pvp::damage(target, source, context.damage_type));
            // `ServerPlayer.indicateDamage`: the hurt direction, to the
            // victim only; a blocked hit skips it.
            if !crate::death::no_knockback(context.damage_type) {
                hurt_pkt = Some(pvp::hurt(target, yaw));
            }
        }
        if fresh || extra > 0. {
            self.critical(
                target,
                gameplay::Delivery::packets(None, vec![pvp::velocity(target, velocity)]),
            );
        }
        if dead {
            packets.push(pvp::death(target));
        }
        if !packets.is_empty() {
            self.broadcast_critical(target, packets, true);
        }
        if let Some(pkt) = hurt_pkt {
            self.critical(target, gameplay::Delivery::packets(None, vec![pkt]));
        }
        if fresh {
            self.hurt_voice(target, context.damage_type, dead);
        }
        if let Some(pkt) = health_pkt {
            self.critical(target, gameplay::Delivery::packets(None, vec![pkt]));
        }
        self.sync_block_deadline(target);
        if !combat_own.is_empty() {
            self.critical(target, gameplay::Delivery::packets(None, combat_own));
        }
        if let Some(death) = death {
            let killer = death.killer;
            self.drop_death_loot(target);
            self.deliver_death(target, death);
            self.critical(target, gameplay::Delivery::Died);
            self.score_death(target, killer, death_scores);
        }
        if actual > 2. {
            let mut pos = context.target.position;
            // `getY(0.5)`: half the float bounding-box height.
            pos[1] += f64::from(if context.target.crouching {
                1.5f32
            } else {
                1.8f32
            }) * 0.5;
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
    #[allow(clippy::too_many_arguments)]
    fn sweep(
        &mut self,
        id: i32,
        primary: i32,
        source: EntitySnapshot,
        target: EntitySnapshot,
        scale: f32,
        damage_type: i32,
        base: f32,
        weapon: pvp::Item,
    ) {
        // `doSweepAttack`: `1 + sweeping_damage_ratio * baseDamage`, then the
        // weapon's damage enchantments, times the attack strength. The ratio
        // is the SWEEPING_DAMAGE_RATIO attribute: the enchantment's
        // contribution plus the equipment's component modifiers.
        let ratio = crate::enchant::sweeping_ratio(weapon)
            + self
                .members
                .get(&id)
                .and_then(|m| m.game.as_ref())
                .map(|g| {
                    g.lock()
                        .unwrap()
                        .inventory
                        .equipment_bonus(crate::item_attrs::ATTR_SWEEPING_DAMAGE_RATIO)
                })
                .unwrap_or(0.) as f32;
        let sweep_damage = 1. + ratio * base;
        let damage =
            crate::enchant::modify_damage(weapon, crate::enchant::Victim::default(), sweep_damage)
                * scale;
        let fire = crate::enchant::fire_aspect_ticks(weapon);
        // Index padding covers the existing bounded latest-position coalescing
        // window. Exact fresh AABBs/range below still govern damage, never cells.
        let x0 = ((target.position[0] - 1.6) / 16.).floor() as i32 - 2;
        let x1 = ((target.position[0] + 1.6) / 16.).floor() as i32 + 2;
        let z0 = ((target.position[2] - 1.6) / 16.).floor() as i32 - 2;
        let z1 = ((target.position[2] + 1.6) / 16.).floor() as i32 + 2;
        let attacker_team = self.team_word(id);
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
            // `Player.doSweepAttack` skips `isAlliedTo` entities.
            if attacker_team != 0
                && crate::commands::scoreboard::word::allied(
                    attacker_team,
                    self.team_word(candidate),
                )
            {
                continue;
            }
            let hurt = self.damage_target(
                id,
                candidate,
                damage,
                DamageContext {
                    source,
                    target: other.state,
                    damage_type,
                    kind: gameplay::AttackKind::Sweep,
                    secondary: true,
                    knockback: 0.,
                },
            );
            // `EnchantmentHelper.doPostAttackEffects` for each swept entity:
            // the swept entity's own equipment `post_attack` effects (Thorns)
            // run before the attacker's weapon effects (Fire Aspect).
            if hurt {
                self.post_attack_thorns(candidate, id);
            }
            if hurt && fire > 0 {
                self.ignite_player(candidate, fire);
            }
        }
        // `doSweepAttack` iterates every LivingEntity in the box — mobs
        // too. The bonus and the post-attack effects follow the bystander's
        // own type (`getEnchantedDamage(nearby, ...)` +
        // `doPostAttackEffects`), so each candidate gets its own victim.
        let mob_ids: Vec<i32> = self
            .mobs
            .entities
            .keys()
            .copied()
            .filter(|m| *m != id && *m != primary)
            .collect();
        let sweep_now = Instant::now();
        for candidate in mob_ids {
            let Some(mob) = self.mobs.entities.get(&candidate) else {
                continue;
            };
            if mob.dying() || !mob.viewers.contains(&id) {
                continue;
            }
            let other = EntitySnapshot {
                position: mob.position,
                rotation: [0.0; 2],
                on_ground: mob.on_ground,
                crouching: false,
                sprinting: false,
            };
            if !gameplay::in_sweep(source, target, other) {
                continue;
            }
            let victim = crate::enchant::Victim {
                undead: mob.kind.undead(),
                arthropod: mob.kind.is_arthropod(),
            };
            let dmg = crate::enchant::modify_damage(weapon, victim, sweep_damage) * scale;
            // No knockback on a swept bystander (`doSweepAttack` hurts with
            // the source only); the DamageEvent and health metadata follow
            // the generic mob-hurt broadcast.
            let hurt = self.hurt_mob(
                candidate,
                dmg,
                true,
                sweep_now,
                Some((damage_type, id, 1)),
                |m, _fresh| (m.velocity, Vec::new()),
            );
            if hurt {
                let bane = weapon.enchantment_level(crate::enchant::BANE_OF_ARTHROPODS);
                if bane > 0 && victim.arthropod {
                    self.apply_bane_slowness(candidate, bane, sweep_now);
                }
                if fire > 0 {
                    self.ignite_mob(candidate, fire, sweep_now);
                }
            }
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
    /// A member's scoreboard team word (0 without a team).
    fn team_word(&self, id: i32) -> u64 {
        self.members
            .get(&id)
            .and_then(|m| m.game.as_ref())
            .and_then(|g| {
                g.lock()
                    .unwrap()
                    .team_cell
                    .as_ref()
                    .map(|c| c.team.load(Relaxed))
            })
            .unwrap_or(0)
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
    /// `ServerExplosion.hurtEntities` knockback for a player at `pos` from a
    /// radius-3.5, full-exposure explosion at `center` (Wind Burst).
    fn mace_burst_knockback(center: [f64; 3], pos: [f64; 3], multiplier: f64) -> [f64; 3] {
        let dx = pos[0] - center[0];
        let dy = pos[1] - center[1];
        let dz = pos[2] - center[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt() / 7.0;
        // `f64::from(1.62f32)` — the packet must carry the f32-rounded eye
        // offset exactly.
        let eye = [dx, pos[1] + f64::from(1.62f32) - center[1], dz];
        let len = (eye[0] * eye[0] + eye[1] * eye[1] + eye[2] * eye[2])
            .sqrt()
            .max(1e-9);
        let power = (1.0 - dist) * multiplier;
        [
            eye[0] / len * power,
            eye[1] / len * power,
            eye[2] / len * power,
        ]
    }
    /// `MaceItem.getKnockbackPower` smash push: unallied players within 3.5
    /// of the victim receive `(radius - dist) * 0.7`, doubled above a
    /// 5-block fall and scaled by netherite knockback resistance (0.1 per
    /// piece); no damage. LIMIT: players only (the rows exclude mobs).
    fn mace_bystander_push(&self, attacker: i32, victim: i32, vpos: [f64; 3], fall: f64) {
        let heavy = fall > 5.0;
        let attacker_team = self.team_word(attacker);
        let candidates: Vec<i32> = self.members.keys().copied().collect();
        for pid in candidates {
            if pid == attacker || pid == victim {
                continue;
            }
            let Some(shared) = self.members.get(&pid).and_then(|m| m.game.clone()) else {
                continue;
            };
            let pose = self.members[&pid].pending.lock().unwrap().latest;
            if !pose.ready {
                continue;
            }
            if attacker_team != 0
                && crate::commands::scoreboard::word::allied(attacker_team, self.team_word(pid))
            {
                continue;
            }
            let p = pose.state.position;
            let dx = p[0] - vpos[0];
            let dy = p[1] - vpos[1];
            let dz = p[2] - vpos[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist > 3.5 {
                continue;
            }
            let resistance = shared.lock().unwrap().inventory.slots[5..9]
                .iter()
                .filter(|s| s.info().is_some_and(|i| i.name.contains("netherite")))
                .count() as f64
                * 0.1;
            let horiz = (dx * dx + dz * dz).sqrt().max(1e-6);
            let power = (3.5 - dist) * 0.7 * if heavy { 2.0 } else { 1.0 } * (1.0 - resistance);
            let v = [dx / horiz * power, -0.08 * 0.98 + 0.7, dz / horiz * power];
            self.critical(
                pid,
                gameplay::Delivery::packets(None, vec![pvp::velocity(pid, v)]),
            );
        }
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
        // `isUnderSpawnProtection` comes first, then `ServerLevel.mayInteract`
        // (the border), then the spectator restriction
        // (`handleBlockBreakAction`, `handleUseItemOn`).
        if let Some(packets) =
            self.spawn_protection_refusal(id, &action, clicked, target, sequence, game)
        {
            return Some(packets);
        }
        if let Some(packets) = self.border_refusal(&action, clicked, target, sequence, game) {
            return Some(packets);
        }
        if game.mode == 3
            && let Some(geometry) = game.terrain.clone()
        {
            // Spectators cannot break or use blocks
            // (`Player.blockActionRestricted`, `ServerPlayerGameMode.useItemOn`):
            // the clicked and adjacent blocks are resent and the sequence acked.
            let mut packets: Vec<_> = [clicked, target]
                .into_iter()
                .map(|pos| {
                    play::block_correction(pos, game.rendered_block(pos, geometry.block(pos)))
                })
                .collect();
            packets.dedup();
            packets.push(play::block_ack(sequence));
            return Some(packets);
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
                let partner = clicked_mat
                    .chest_partner_offset()
                    .map(|off| {
                        [
                            clicked[0] + off[0],
                            clicked[1] + off[1],
                            clicked[2] + off[2],
                        ]
                    })
                    .filter(|&p| {
                        geometry.base.bounds.contains(p)
                            && geometry.block(p).chest_type_dir().is_some_and(|(pd, pt)| {
                                clicked_mat
                                    .chest_type_dir()
                                    .is_some_and(|(cd, ct)| cd == pd && ct + pt == 3)
                                    && game.chests.as_ref().is_some_and(|c| c.contains(p))
                            })
                    });
                let partner_blocked =
                    partner.is_some_and(|p| geometry.block([p[0], p[1] + 1, p[2]]).solid());
                let left_first = clicked_mat.chest_type_dir().is_none_or(|(_, ty)| ty != 1);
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
                    && !partner_blocked
                {
                    if let Some(open) = game.open_chest_with(clicked, partner, left_first) {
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
            let mut hand_swing = None;
            let mut toggle_action = false;
            let mut ignite_tnt: Option<([i32; 3], Option<i32>)> = None;
            let mut anchor_boom: Option<([f64; 3], i32)> = None;
            let mut wear_slot: Option<(usize, u16)> = None;
            let mut held_slot_used = 36 + game.inventory.selected as usize;
            // `AbstractBedBlock.useWithoutItem` (any mode that may use
            // blocks; spectators were refused above).
            if let pvp::Action::Place { hand, .. } = action
                && !bypass_use
                && clicked_mat.bed().is_some()
            {
                let mut packets = Vec::new();
                if fresh
                    && distance < 30.25
                    && geometry.base.bounds.contains(clicked)
                    && let Some(out) = self.bed_use(
                        id,
                        clicked,
                        &geometry,
                        game,
                        source.state.position,
                        Instant::now(),
                    )
                {
                    packets.extend(out);
                    // `InteractionResult.SUCCESS_SERVER`: the swing reaches
                    // the player and its trackers.
                    packets.push(pvp::swing(id, hand));
                    self.broadcast_critical(id, vec![pvp::swing(id, hand)], false);
                }
                packets.push(play::block_correction(
                    clicked,
                    game.rendered_block(clicked, clicked_mat),
                ));
                packets.push(play::block_ack(sequence));
                return Some(packets);
            }
            // `RespawnAnchorBlock.useWithoutItem`: CHARGE 0 → PASS;
            // `canSetSpawn` = the environment attribute
            // `RESPAWN_ANCHOR_WORKS` (overworld false, nether true) → else
            // explode (`badRespawnPointExplosion`, entityless, power 5.0,
            // block centre, BLOCK interaction). Nether: set the non-forced
            // dimension-aware config (`RespawnData.of(level.dimension(), pos,
            // 0, 0)`) with `block.minecraft.set_spawn` and
            // `RESPAWN_ANCHOR_SET_SPAWN` (BLOCKS, 1.0, 1.0) at the block
            // centre; the same position → silent CONSUME.
            if !bypass_use
                && clicked_mat.is_respawn_anchor()
                && clicked_mat
                    .property("charges")
                    .and_then(|v| v.parse::<i32>().ok())
                    .unwrap_or(0)
                    > 0
            {
                // The clicked block is known terrain: the immutable base or
                // a command-lane overlay override (the nether arena is
                // built above the base bounds and force-loaded).
                let known = geometry.base.bounds.contains(clicked)
                    || geometry.overlay.override_at(clicked).is_some();
                if !(fresh && distance < 30.25 && known) {
                    return Some(vec![
                        play::block_correction(clicked, clicked_mat.state()),
                        play::block_ack(sequence),
                    ]);
                }
                let works_here = game.blocks.as_ref().is_some_and(|owner| {
                    owner
                        .worlds
                        .template_dimension_key(owner.handle)
                        .is_ok_and(|key| key == game.nether_dim_key)
                });
                if works_here {
                    let mut out = Vec::new();
                    // `setRespawnPosition(config, true)`: the message only for
                    // a new spot; `isSamePosition` compares dimension + pos.
                    let same = (game.respawn_pos.is_some_and(|p| {
                        game.respawn_dim == 1
                            && [
                                p[0].floor() as i32,
                                p[1].floor() as i32,
                                p[2].floor() as i32,
                            ] == clicked
                    })) || game
                        .player
                        .spawn
                        .is_some_and(|s| s.dimension == 1 && s.pos == clicked);
                    if !same {
                        out.push(
                            smolmc_protocol_777::text::system_chat(
                                &smolmc_protocol_777::text::Component::translatable(
                                    "block.minecraft.set_spawn",
                                    vec![],
                                ),
                                false,
                            )
                            .unwrap_or_default(),
                        );
                        game.respawn_pos = Some(clicked.map(|coord| f64::from(coord) + 0.5));
                        game.respawn_dim = 1;
                        game.respawn_yaw = 0.0;
                        // `playSound(null, pos+0.5, SET_SPAWN, BLOCKS, 1, 1)`
                        // to everyone within hearing (the items.rs
                        // `block_sound` recipient filter).
                        let mut seed = [0; 8];
                        let _ = openssl::rand::rand_bytes(&mut seed);
                        let pkt = smolmc_protocol_777::pvp::block_sound(
                            "minecraft:block.respawn_anchor.set_spawn",
                            clicked,
                            i64::from_be_bytes(seed),
                            1.0,
                        );
                        let center = clicked.map(|coord| f64::from(coord) + 0.5);
                        let at = Instant::now();
                        let recipients: Vec<_> = self
                            .members
                            .iter()
                            .filter(|(_, member)| {
                                let pose = member.pending.lock().unwrap().latest;
                                pose.ready
                                    && (0..3)
                                        .map(|i| (pose.state.position[i] - center[i]).powi(2))
                                        .sum::<f64>()
                                        < 256.
                            })
                            .map(|(&rid, _)| rid)
                            .collect();
                        for viewer in recipients {
                            self.critical(
                                viewer,
                                gameplay::Delivery::Packets {
                                    entity: None,
                                    packets: Arc::from([pkt.clone()]),
                                    at,
                                },
                            );
                        }
                    }
                    // `InteractionResult.SUCCESS_SERVER`: the swing reaches
                    // the player and its trackers (the bed-use pattern).
                    if let pvp::Action::Place { hand, .. } = action {
                        out.push(pvp::swing(id, hand));
                        self.broadcast_critical(id, vec![pvp::swing(id, hand)], false);
                    }
                    out.push(play::block_correction(clicked, clicked_mat.state()));
                    out.push(play::block_ack(sequence));
                    return Some(out);
                }
                target = clicked;
                desired = Some(Material::Air);
                toggle_action = true;
                block_sound = Some(("minecraft:entity.generic.explode", clicked));
                anchor_boom = Some((
                    [
                        f64::from(clicked[0]) + 0.5,
                        f64::from(clicked[1]) + 0.5,
                        f64::from(clicked[2]) + 0.5,
                    ],
                    game.damage_types.bad_respawn_point,
                ));
            }
            if let pvp::Action::Place { hand, face, .. } = action
                && !bypass_use
                && (game.mode == 0 || game.mode == 1)
            {
                let held_slot = if hand == 0 {
                    36 + game.inventory.selected as usize
                } else {
                    45
                };
                held_slot_used = held_slot;
                let held = game.inventory.slots[held_slot];
                if game.mode == 0
                    && clicked_mat == Material::Tnt
                    && held.id() == pvp::Item::FlintAndSteel.id()
                {
                    if !(fresh && distance < 30.25 && geometry.base.bounds.contains(clicked)) {
                        return Some(vec![
                            play::block_correction(clicked, clicked_mat.state()),
                            play::block_ack(sequence),
                        ]);
                    }
                    target = clicked;
                    desired = Some(Material::Air);
                    toggle_action = true;
                    ignite_tnt = Some((clicked, Some(id)));
                    wear_slot = Some((held_slot, 1));
                    block_sound = Some(("minecraft:entity.tnt.primed", clicked));
                } else if game.mode == 0 && clicked_mat.is_oak_door() {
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
                } else if game.mode == 0 && clicked_mat.is_oak_trapdoor() {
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
                } else if game.mode == 0 && clicked_mat.is_oak_fence_gate() {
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
                } else if held.id() == pvp::Item::BoneMeal.id()
                    && clicked_mat.wheat_age().is_some_and(|age| age < 7)
                {
                    if fresh && distance < 30.25 && geometry.base.bounds.contains(clicked) {
                        let age = clicked_mat.wheat_age().unwrap_or(0);
                        let mut b = [0u8; 1];
                        let _ = openssl::rand::rand_bytes(&mut b);
                        target = clicked;
                        desired = Some(Material::wheat((age + 2 + (b[0] % 4)).min(7)));
                        block_sound = Some(("minecraft:item.bone_meal.use", clicked));
                        hand_swing = Some(hand);
                        if game.mode != 0
                            || game.item_config.policy == gameplay::InventoryPolicy::ArenaKit
                        {
                            toggle_action = true;
                        }
                    }
                } else if held.id() == pvp::Item::BoneMeal.id()
                    && clicked_mat == Material::OakSapling
                {
                    if fresh && distance < 30.25 && geometry.base.bounds.contains(clicked) {
                        target = clicked;
                        desired = Some(Material::OakLog);
                        extra_edits.extend(grow_oak_tree(&geometry, clicked));
                        block_sound = Some(("minecraft:item.bone_meal.use", clicked));
                        hand_swing = Some(hand);
                        if game.mode != 0
                            || game.item_config.policy == gameplay::InventoryPolicy::ArenaKit
                        {
                            toggle_action = true;
                        }
                    }
                } else if held.is_hoe()
                    && face != 0
                    && matches!(clicked_mat, Material::Dirt | Material::GrassBlock)
                    && geometry.base.bounds.contains(clicked)
                    && geometry
                        .block([clicked[0], clicked[1] + 1, clicked[2]])
                        .info()
                        .replaceable
                    && fresh
                    && distance < 30.25
                {
                    target = clicked;
                    desired = Some(if has_nearby_water(&geometry, clicked) {
                        Material::FarmlandWet
                    } else {
                        Material::FarmlandDry
                    });
                    toggle_action = true;
                    if game.mode == 0 {
                        wear_slot = Some((held_slot, 1));
                    }
                    block_sound = Some(("minecraft:item.hoe.till", clicked));
                }
            }
            if desired.is_none() {
                match action {
                    pvp::Action::Dig { action, face, .. } => {
                        target = clicked;
                        let now = Instant::now();
                        // One instance tick count per packet: START, STOP and the
                        // delayed destroy all use the tick phase of this packet.
                        let tick = game.tick(now);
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
                                if material == Material::Fire
                                    && game.mode == 0
                                    && fresh
                                    && distance < 30.25
                                {
                                    desired = Some(Material::Air);
                                    toggle_action = true;
                                    block_sound =
                                        Some(("minecraft:block.fire.extinguish", clicked));
                                }
                                if let Some(old) = game.mining.filter(|old| old.pos != clicked) {
                                    self.broadcast_critical(
                                        id,
                                        vec![pvp::block_destruction(id, old.pos, -1)],
                                        false,
                                    );
                                }
                                // VANILLA ServerPlayerGameMode.handleBlockBreakAction:
                                // START records `destroyProgressStart = gameTicks`;
                                // the per-tick stage update runs in `tick()` at the
                                // next instance tick boundary.
                                game.mining = Some(gameplay::Mining {
                                    pos: clicked,
                                    material,
                                    item,
                                    start: tick,
                                    last_stage: -1,
                                    face,
                                    feedback_at: Some(game.tick_deadline(tick + 1)),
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
                                ) * (tick.saturating_sub(mining.start) + 1) as f32;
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
                                                    tick.saturating_sub(mining.start) + 1,
                                                )
                                                .clamp(1, 6000);
                                            // VANILLA ServerPlayerGameMode: the delayed
                                            // destroy completes inside `tick()` of tick
                                            // `tick + remaining`, which runs after that
                                            // tick's `ServerChunkCache.broadcastChangedChunks`
                                            // (ServerLevel.tick: chunk source before entity
                                            // ticks), so clients see it at the next boundary.
                                            let at = game.tick_deadline(tick + remaining + 1);
                                            if game.delayed_block.len()<8&&!game.delayed_block.iter().any(|d|matches!(d.action,pvp::Action::Dig{pos,..}if pos==clicked)) {
                                                game.delayed_block.push(gameplay::DelayedBlock {
                                                    mining: Some(mining),
                                                    at,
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
                                let slab = if geometry.block(target).water_level() == Some(0) {
                                    slab.waterlog_slab().unwrap_or(slab)
                                } else {
                                    slab
                                };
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
                                let dir = (facing_dir + 2) & 3;
                                let mut mat = Material::chest_facing(dir);
                                let candidates = if source.state.crouching {
                                    // A sneak-place on the side of a single chest adopts its facing.
                                    if (2..=5).contains(&face) {
                                        clicked_block
                                            .chest_type_dir()
                                            .filter(|&(_, ty)| ty == 0)
                                            .map(|(dir, _)| [(dir, 1), (dir, 2)])
                                    } else {
                                        None
                                    }
                                } else {
                                    Some([(dir, 1), (dir, 2)])
                                };
                                for (dir, ty) in candidates.into_iter().flatten() {
                                    let paired = Material::chest_with_type(dir, ty);
                                    let offset = paired.chest_partner_offset().unwrap();
                                    let neighbor = std::array::from_fn(|i| target[i] + offset[i]);
                                    if (!source.state.crouching || neighbor == clicked)
                                        && geometry.base.bounds.contains(neighbor)
                                        && geometry.block(neighbor).chest_type_dir()
                                            == Some((dir, 0))
                                        && game
                                            .chests
                                            .as_ref()
                                            .is_some_and(|c| c.contains(neighbor))
                                    {
                                        mat = paired;
                                        extra_edits.push((
                                            neighbor,
                                            Material::chest_with_type(dir, 3 - ty),
                                        ));
                                        break;
                                    }
                                }
                                desired = Some(mat);
                            }
                        } else if held.id() == pvp::Item::FlintAndSteel.id() {
                            let supported = geometry
                                .block([target[0], target[1] - 1, target[2]])
                                .solid()
                                || [[0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0], [0, 1, 0]]
                                    .iter()
                                    .any(|o| {
                                        geometry
                                            .block([
                                                target[0] + o[0],
                                                target[1] + o[1],
                                                target[2] + o[2],
                                            ])
                                            .solid()
                                    });
                            if geometry.block(target).info().replaceable
                                && !clicked_block.air()
                                && supported
                            {
                                desired = Some(Material::Fire);
                                // `BaseFireBlock.onPlace`: the fire lights an
                                // empty obsidian frame instead.
                                if let Some(cells) = super::portal::ignite(&geometry, target) {
                                    for (pos, m) in cells {
                                        if pos == target {
                                            desired = Some(m);
                                        } else {
                                            extra_edits.push((pos, m));
                                        }
                                    }
                                }
                                toggle_action = true;
                                if game.mode == 0 {
                                    wear_slot = Some((held_slot_used, 1));
                                }
                                block_sound = Some(("minecraft:item.flintandsteel.use", target));
                            }
                        } else if held.id() == pvp::Item::WheatSeeds.id() {
                            if face == 1
                                && matches!(
                                    clicked_block,
                                    Material::FarmlandDry | Material::FarmlandWet
                                )
                                && geometry.block(target).info().replaceable
                            {
                                desired = Some(Material::wheat(0));
                                block_sound = Some(("minecraft:item.crop.plant", target));
                                if let pvp::Action::Place { hand, .. } = action {
                                    hand_swing = Some(hand);
                                }
                            }
                        } else if let Some(entity_type) = held.spawn_egg_entity()
                            && let Some(kind) = super::mobs::MobKind::from_entity_type(entity_type)
                        {
                            if fresh
                                && distance < 30.25
                                && geometry.base.bounds.contains(target)
                                && !clicked_block.air()
                            {
                                let pos = [
                                    target[0] as f64 + 0.5,
                                    target[1] as f64,
                                    target[2] as f64 + 0.5,
                                ];
                                let now = Instant::now();
                                let spawned =
                                    self.sim_spawn_mob(kind, pos, None, None, now).is_some();
                                let mut packets = vec![
                                    play::block_correction(
                                        target,
                                        game.rendered_block(target, geometry.block(target)),
                                    ),
                                    play::block_ack(sequence),
                                ];
                                if spawned
                                    && game.mode == 0
                                    && game.item_config.policy
                                        != gameplay::InventoryPolicy::ArenaKit
                                {
                                    game.inventory.slots[held_slot_used].take(1);
                                    game.inventory.changed();
                                    packets.push(game.inventory_packet());
                                    packets.push(game.inventory.attributes(id));
                                    let equip = game.inventory.equipment(id);
                                    self.broadcast_critical(id, vec![equip], false);
                                }
                                return Some(packets);
                            }
                        } else if held.id() == pvp::Item::OakSapling.id() {
                            if face == 1
                                && matches!(
                                    clicked_block,
                                    Material::Dirt
                                        | Material::GrassBlock
                                        | Material::FarmlandDry
                                        | Material::FarmlandWet
                                )
                                && geometry.block(target).info().replaceable
                            {
                                desired = Some(Material::OakSapling);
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
                let old = geometry.block(target);
                let replacement = if material.air() && old.drain_slab().is_some() {
                    Material::water(0)
                } else {
                    material
                };
                let mut edits = vec![(target, replacement)];
                edits.extend(extra_edits);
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
                if material.air()
                    && let Some((dir, ty)) = old.chest_type_dir()
                    && ty != 0
                    && let Some(off) = old.chest_partner_offset()
                {
                    let partner = [target[0] + off[0], target[1] + off[1], target[2] + off[2]];
                    if geometry.base.bounds.contains(partner) && geometry.block(partner).is_chest()
                    {
                        edits.push((partner, Material::chest_facing(dir)));
                    }
                }
                if material.air() {
                    let removed: Vec<[i32; 3]> = edits.iter().map(|e| e.0).collect();
                    for pos in super::portal::broken(&geometry, &removed, &removed) {
                        if !edits.iter().any(|e| e.0 == pos) {
                            edits.push((pos, Material::Air));
                        }
                    }
                }
                let mut trigger_gravity = Vec::new();
                if material.is_gravity_block() {
                    trigger_gravity.push(target);
                }
                let mut extra_drops = Vec::new();
                if material.air()
                    && old.wheat_age() == Some(7)
                    && game.item_config.policy != gameplay::InventoryPolicy::ArenaKit
                {
                    let Some(r) = self.reserve_item(game.item_config) else {
                        return Some(vec![
                            play::block_correction(target, game.rendered_block(target, old)),
                            play::block_ack(sequence),
                        ]);
                    };
                    let mut roll = [0u8; 1];
                    let _ = openssl::rand::rand_bytes(&mut roll);
                    extra_drops.push((
                        target,
                        pvp::Item::WheatSeeds.with_count(1 + (roll[0] & 1)),
                        r,
                    ));
                }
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
                        // `Block.dropResources` / `popResource`: `block_drops`.
                        && self.rules.bool(crate::gamerules::Rule::BlockDrops)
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
                    let consume = if toggle_action || wear_slot.is_some() {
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
                    let cost = if !toggle_action
                        && consume.is_none()
                        && wear_slot.is_none()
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
                        hand_swing,
                        trigger_gravity,
                        anchor_boom,
                        spawn_tnt: ignite_tnt,
                        replace_slot: None,
                        bucket: None,
                        notify_fluids: edits.clone(),
                    })
                } else {
                    Some(super::items::Outcome {
                        pos: target,
                        block_sound,
                        hand_swing,
                        trigger_gravity,
                        anchor_boom,
                        spawn_tnt: ignite_tnt,
                        notify_fluids: edits.clone(),
                        ..Default::default()
                    })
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
            let Some((action, source, damage_type, movement)) =
                self.members.get_mut(&id).unwrap().deferred.pop_front()
            else {
                break;
            };
            self.process_action(id, action, source, damage_type, false, movement);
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
                let potion_kind = game.inventory.potion_kinds[slot];
                game.active_use = None;
                let mut own = vec![pvp::finish_using_item(id)];
                let mut broadcast = vec![pvp::living_flags(id, 0)];
                let mut consumed_sound = None;
                let mut drank_milk = false;
                let mut post_effects: Vec<(crate::effects::EffectKind, u8, i32)> = Vec::new();
                if !game.dead && held.id() == active.item.id() {
                    if held.id() == pvp::Item::MilkBucket.id() {
                        if game.mode != 1
                            && game.item_config.policy != gameplay::InventoryPolicy::ArenaKit
                        {
                            game.inventory.slots[slot] = pvp::Item::Bucket;
                            game.inventory.potion_kinds[slot] = 0;
                            game.inventory.changed();
                        }
                        drank_milk = true;
                        own.push(game.inventory_packet());
                        broadcast.push(game.inventory.equipment(id));
                    } else if held.id() == pvp::Item::Potion.id() {
                        if game.mode == 0
                            && game.item_config.policy != gameplay::InventoryPolicy::ArenaKit
                        {
                            game.inventory.slots[slot].take(1);
                            game.inventory.potion_kinds[slot] = 0;
                            game.inventory.changed();
                        }
                        for spec in crate::effects::potion_effects(potion_kind) {
                            post_effects.push((spec.kind, spec.amplifier, spec.duration_ticks));
                        }
                        own.push(game.inventory_packet());
                        own.push(game.inventory.attributes(id));
                        broadcast.push(game.inventory.equipment(id));
                        consumed_sound =
                            Some(("minecraft:entity.generic.drink", source.state.position));
                    } else if let Some((nutr, sat, _)) = held.food_stats() {
                        if game.mode == 0
                            && game.item_config.policy != gameplay::InventoryPolicy::ArenaKit
                        {
                            game.inventory.slots[slot].take(1);
                            game.inventory.changed();
                        }
                        game.food = (game.food + nutr).min(20);
                        game.saturation = (game.saturation + sat).min(game.food as f32);
                        if held.id() == pvp::Item::GoldenApple.id() {
                            post_effects.push((crate::effects::EffectKind::Regeneration, 1, 100));
                            post_effects.push((crate::effects::EffectKind::Absorption, 0, 2400));
                        } else if held.id() == pvp::Item::EnchantedGoldenApple.id() {
                            post_effects.push((crate::effects::EffectKind::Regeneration, 1, 400));
                            post_effects.push((crate::effects::EffectKind::Absorption, 3, 2400));
                            post_effects.push((crate::effects::EffectKind::Resistance, 0, 6000));
                            post_effects.push((
                                crate::effects::EffectKind::FireResistance,
                                0,
                                6000,
                            ));
                        } else if held.id() == pvp::Item::RottenFlesh.id() {
                            let mut roll = [0u8; 1];
                            let _ = openssl::rand::rand_bytes(&mut roll);
                            if roll[0] < 204 {
                                post_effects.push((crate::effects::EffectKind::Hunger, 0, 600));
                            }
                        }
                        game.schedule_regen(now);
                        own.push(game.health_packet());
                        own.push(game.inventory_packet());
                        own.push(game.inventory.attributes(id));
                        broadcast.push(game.inventory.equipment(id));
                        broadcast.push(pvp::metadata(id, game.health));
                        consumed_sound =
                            Some(("minecraft:entity.player.burp", source.state.position));
                    }
                }
                drop(game);
                self.critical(id, gameplay::Delivery::packets(None, own));
                self.broadcast_critical(id, broadcast, false);
                if drank_milk {
                    self.clear_effects(id);
                }
                for (ek, amp, dur) in post_effects {
                    self.apply_potion_effect(id, ek, amp, dur, now);
                }
                if let Some((sfx, pos)) = consumed_sound {
                    self.sound(id, sfx, pos);
                }
                self.sync_block_deadline(id);
                continue;
            }
            // `ServerItemCooldowns.onCooldownEnded`: a zero-tick cooldown
            // packet tells the owner the shield group is usable again.
            if game.shield_cooldown_until.is_some_and(|t| t <= now) {
                game.shield_cooldown_until = None;
                drop(game);
                self.critical(
                    id,
                    gameplay::Delivery::packets(None, vec![pvp::cooldown("minecraft:shield", 0)]),
                );
                self.sync_block_deadline(id);
                continue;
            }
            if game.effects.next_due().is_some_and(|t| t <= now) {
                let mut own = Vec::new();
                let mut bcast = Vec::new();
                let mut hits: Vec<(f32, i32)> = Vec::new();
                let tick = game.effects.tick(id, now);
                for eid in &tick.expired_ids {
                    own.push(smolmc_protocol_777::ui::remove_mob_effect(id, *eid));
                }
                own.extend(tick.updated);
                if tick.health_boost_changed {
                    // `LivingEntity.onAttributeUpdated(MAX_HEALTH)` clamps.
                    let max = game.max_health();
                    if game.health > max {
                        game.health = max;
                        own.push(game.health_packet());
                        bcast.push(pvp::metadata(id, game.health));
                    }
                }
                let max = game.max_health();
                if !game.dead && tick.heal > 0.0 && game.health < max {
                    game.health = (game.health + tick.heal).min(max);
                    own.push(game.health_packet());
                    bcast.push(pvp::metadata(id, game.health));
                }
                // `PoisonMobEffect`: `if (getHealth() > 1.0F) hurtServer(magic, 1)`.
                if !game.dead && tick.poison_damage > 0.0 && game.health > 1.0 {
                    hits.push((tick.poison_damage, game.damage_types.magic));
                }
                if !game.dead && tick.wither_damage > 0.0 {
                    hits.push((tick.wither_damage, game.damage_types.wither));
                }
                for &harm in &tick.harm {
                    hits.push((harm, game.damage_types.magic));
                }
                let mut food_dirty = false;
                if tick.exhaustion > 0.0 {
                    food_dirty |= game.add_exhaustion(tick.exhaustion, now);
                }
                if tick.saturation_food > 0 {
                    let prev = (game.food, game.saturation);
                    game.food = (game.food + tick.saturation_food).min(20);
                    game.saturation =
                        (game.saturation + tick.saturation_food as f32 * 2.0).min(game.food as f32);
                    food_dirty |= prev != (game.food, game.saturation);
                }
                if food_dirty {
                    own.push(game.health_packet());
                }
                if tick.absorption_changed {
                    game.defer_absorption_sync(now);
                }
                if tick.speed_changed {
                    own.push(game.speed_packet(id));
                }
                if tick.flags_changed {
                    bcast.push(pvp::entity_shared_flags(id, game.shared_flags()));
                }
                if !tick.expired_ids.is_empty() {
                    bcast.push(pvp::effect_particles(
                        id,
                        &game.effects.particle_colors(),
                        false,
                    ));
                }
                drop(game);
                if !own.is_empty() {
                    self.critical(id, gameplay::Delivery::packets(None, own));
                }
                if !bcast.is_empty() {
                    self.broadcast_critical(id, bcast, true);
                }
                for (d, dtype) in hits {
                    self.apply_effect_damage(id, d, dtype, now);
                }
                self.sync_block_deadline(id);
                continue;
            }
            // `ServerPlayer.doTick` (`ServerPlayer.java:774-778`): after
            // `super.tick()` ran the effects, a changed health value is
            // sent. A totem pop defers its SetHealth to the next tick; when
            // the health still equals the pop value (no Regeneration heal
            // pushed a changed one first), this is the tick that sends it.
            if game.pending_pop_health_at.is_some_and(|t| t <= now) {
                let unchanged = game.pending_pop_health == Some(game.health);
                game.pending_pop_health = None;
                game.pending_pop_health_at = None;
                if unchanged && !game.dead {
                    let pkt = game.health_packet();
                    let meta = pvp::metadata(id, game.health);
                    drop(game);
                    self.critical(id, gameplay::Delivery::packets(None, vec![pkt]));
                    self.broadcast_critical(id, vec![meta], false);
                    self.sync_block_deadline(id);
                    continue;
                }
            }
            // `ServerPlayer.tick`: `recheckStatus` every 20 ticks ends combat.
            if game.combat_recheck_at().is_some_and(|t| t <= now) {
                let tick = game.tick(now);
                let alive = !game.dead;
                let ended = game.combat.recheck(tick, alive);
                drop(game);
                if let Some(duration) = ended {
                    self.critical(
                        id,
                        gameplay::Delivery::packets(None, vec![pvp::combat_end(duration)]),
                    );
                }
                self.sync_block_deadline(id);
                continue;
            }
            if game.absorption_sync_at.is_some_and(|t| t <= now) {
                game.absorption_sync_at = None;
                let pkt = (game.effects.absorption != game.last_synced_absorption).then(|| {
                    game.last_synced_absorption = game.effects.absorption;
                    pvp::player_absorption(id, game.effects.absorption)
                });
                drop(game);
                if let Some(pkt) = pkt {
                    self.broadcast_critical(id, vec![pkt], true);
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
                    if game.health < game.max_health()
                        && game.natural_regeneration()
                        && ((game.food >= 20 && game.saturation > 0.) || game.food >= 18)
                    {
                        game.health = (game.health + 1.0).min(game.max_health());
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
        // Next `ServerPlayerGameMode.tick()` stage update, on the instance
        // tick boundary rather than 50 ms after this (possibly late) wake-up.
        mining.feedback_at = Some(game.tick_deadline(game.tick(now) + 1));
        game.mining = Some(mining);
    }
    pub(super) fn action(
        &mut self,
        id: i32,
        action: pvp::Action,
        source: ActionSource,
        damage_type: i32,
    ) {
        self.process_action(id, action, source, damage_type, true, None);
        self.sync_block_deadline(id);
    }
    /// [`action`] for a packet handled by the connection loop: `movement` is
    /// the actor's `ServerPlayer.knownMovement` captured at that packet's
    /// handling time (see [`gameplay::State::classify_with`]).
    pub(super) fn action_movement(
        &mut self,
        id: i32,
        action: pvp::Action,
        source: ActionSource,
        damage_type: i32,
        movement: [f64; 3],
    ) {
        self.process_action(id, action, source, damage_type, true, Some(movement));
        self.sync_block_deadline(id);
    }
    /// `Player.attack` against `ArmorStand`: `hurtServer` decides everything
    /// (no DamageEvent, no knockback, no hurt animation); its `true` result
    /// gates the post-hurt pipeline (sound, wear, exhaustion). LIMIT: no
    /// sweep area damage, no extra knockback, no exhaustion packet ordering
    /// beyond the mob-attack model.
    fn stand_attacked(
        &mut self,
        id: i32,
        target: i32,
        attacker: EntitySnapshot,
        shared: gameplay::Shared,
        now: Instant,
    ) {
        let Some(mob) = self.mobs.entities.get(&target) else {
            return;
        };
        let (invisible, marker, invulnerable, viewers) = (
            mob.stand_invisible,
            mob.stand_marker,
            mob.stand_invulnerable,
            mob.viewers.clone(),
        );
        let (kind, refused, post) = {
            let mut game = shared.lock().unwrap();
            let reach = if game.mode == 1 { 8.0 } else { 6.0 };
            if !viewers.contains(&id)
                || !self
                    .mobs
                    .entities
                    .get(&target)
                    .is_some_and(|m| m.can_be_hit(attacker, game.terrain.as_ref(), reach))
            {
                return;
            }
            let kind = game.classify(attacker, now);
            // `ArmorStand.hurtServer` B-gates: invisible/marker stands refuse
            // every hit; `Invulnerable` refuses non-creative sources (B7b's
            // `isCreativePlayer` exempts creative); an adventure attacker
            // (`mayBuild` false) cannot break (B7a).
            let refused = invisible || marker || (invulnerable && game.mode != 1) || game.mode == 2;
            // `Player.attack` registers the hit either way: the
            // attack-strength cooldown advances (the next punch inside
            // 5 ticks classifies weak).
            let _base = game.attack_damage(now);
            let post = if refused {
                None
            } else {
                // `postHurtEnemy` wear + `causeFoodExhaustion(0.1)` run on
                // `true`.
                if game.mode == 0 && game.item_config.policy != gameplay::InventoryPolicy::ArenaKit
                {
                    let cost = game.inventory.main().info().map_or(0, |i| i.attack_cost);
                    game.inventory.wear_main(cost);
                }
                let hunger = game.add_exhaustion(0.1, now).then(|| game.health_packet());
                Some((game.item_config, game.mode == 1, hunger))
            };
            (kind, refused, post)
        };
        if refused {
            self.sound(
                id,
                "minecraft:entity.player.attack.nodamage",
                attacker.position,
            );
            return;
        }
        let (config, creative, hunger) = post.unwrap();
        self.inventory_sync(id);
        if let Some(pkt) = hunger {
            self.critical(id, gameplay::Delivery::packets(None, vec![pkt]));
        }
        if creative {
            // B7b: a creative player breaks the stand at once (sound +
            // particles, no item, no wobble).
            if let Some(mob) = self.mobs.entities.remove(&target) {
                self.break_stand(target, mob.position, mob.viewers, false, true, config);
            }
        } else {
            let game_time = self.current_game_time(now);
            let last_hit = self
                .mobs
                .entities
                .get(&target)
                .map_or(i64::MIN, |m| m.last_hit);
            if game_time.saturating_sub(last_hit) > 5 {
                // B7c: wobble — event 32 to viewers, `lastHit` advances.
                if let Some(m) = self.mobs.entities.get_mut(&target) {
                    m.last_hit = game_time;
                }
                self.broadcast_mob(&viewers, vec![pvp::entity_event(target, 32)]);
            } else if let Some(mob) = self.mobs.entities.remove(&target) {
                // B7d: `brokenByPlayer` — item + sound + particles + kill.
                self.break_stand(target, mob.position, mob.viewers, true, true, config);
            }
        }
        if kind == gameplay::AttackKind::Critical {
            // `ServerPlayer.crit`: the CRITICAL_HIT animation to trackers.
            self.broadcast_mob(&viewers, vec![pvp::critical(target)]);
        }
        self.sound(id, kind.sound(), attacker.position);
    }

    /// `Player.attack` against a `BlockAttachedEntity`: the hit is consumed
    /// inside `skipAttackInteraction` — no attack sound, no wear, no
    /// exhaustion. `Invulnerable` (against a non-creative source) and fixed
    /// frames in survival refuse with NODAMAGE. LIMIT: no `mayInteract`
    /// (adventure) gate — the fixtures are survival/creative.
    fn hanging_attacked(
        &mut self,
        id: i32,
        target: i32,
        attacker: EntitySnapshot,
        shared: gameplay::Shared,
        _now: Instant,
    ) {
        use crate::replication::mobs::MobKind;
        let Some(mob) = self.mobs.entities.get(&target) else {
            return;
        };
        let (kind, position, viewers, content, fixed, invulnerable) = (
            mob.kind,
            mob.position,
            mob.viewers.clone(),
            mob.hang_item,
            mob.hang_fixed,
            mob.hang_invulnerable,
        );
        let (creative, config) = {
            let game = shared.lock().unwrap();
            let reach = if game.mode == 1 { 8.0 } else { 6.0 };
            if !viewers.contains(&id)
                // `Player.attack` gates on distance only (`distanceToSqr`
                // ≤ 36/64); no line-of-sight check — a leash knot's own
                // support block must not shield it.
                || !self
                    .mobs
                    .entities
                    .get(&target)
                    .is_some_and(|m| m.can_be_hit(attacker, None, reach))
            {
                return;
            }
            (game.mode == 1, game.item_config)
        };
        // `Entity.isInvulnerableToBase`: `Invulnerable` blocks a non-creative
        // source in the skip check and again in `Player.attack`.
        if invulnerable && !creative {
            self.sound(
                id,
                "minecraft:entity.player.attack.nodamage",
                attacker.position,
            );
            return;
        }
        match kind {
            MobKind::ItemFrame | MobKind::GlowItemFrame => {
                let prefix = if kind == MobKind::ItemFrame {
                    "item_frame"
                } else {
                    "glow_item_frame"
                };
                if fixed {
                    if creative {
                        // super.hurtServer → kill + dropItem (a fixed frame
                        // drops nothing, not even its content).
                        if self.mobs.entities.remove(&target).is_some() {
                            self.break_hanging(
                                target, kind, position, viewers, content, true, false, config,
                            );
                        }
                    } else {
                        // `canHurtWhenFixed` false → NODAMAGE.
                        self.sound(
                            id,
                            "minecraft:entity.player.attack.nodamage",
                            attacker.position,
                        );
                    }
                    return;
                }
                if let Some(content) = content {
                    // `ItemFrame.hurtServer`: a non-explosion source knocks
                    // the content out — the frame stays, `DATA_ITEM` clears,
                    // remove-item sound; creative loses the item.
                    if !creative && let Some(reservation) = self.reserve_item(config) {
                        self.item_spawn(
                            content,
                            position,
                            [0.0; 3],
                            std::time::Duration::from_secs(2),
                            reservation,
                        );
                    }
                    self.broadcast_mob(
                        &viewers,
                        vec![smolmc_protocol_777::items::metadata_at(
                            target,
                            9,
                            pvp::Item::Empty,
                        )],
                    );
                    if let Some(m) = self.mobs.entities.get_mut(&target) {
                        m.hang_item = None;
                    }
                    self.sim_sound_near(
                        position,
                        &format!("minecraft:entity.{prefix}.remove_item"),
                        1.0,
                    );
                    return;
                }
                // Empty frame: break with its item.
                if self.mobs.entities.remove(&target).is_some() {
                    self.break_hanging(
                        target, kind, position, viewers, None, false, !creative, config,
                    );
                }
            }
            MobKind::Painting | MobKind::LeashKnot
                if self.mobs.entities.remove(&target).is_some() =>
            {
                self.break_hanging(
                    target, kind, position, viewers, content, false, !creative, config,
                );
            }
            _ => {}
        }
    }

    /// `Player.attack` against a `VehicleEntity`: `hurtServer` replaces the
    /// damage pipeline — no DamageEvent, no wear, no exhaustion. The crit
    /// gate (`canCriticalAttack`: LivingEntity) removes the ×1.5 and the
    /// crit animation; a sprinting hit plays the knockback sound first,
    /// pushes the hull (`Entity.push`, k = 0.5) and stops the sprint.
    /// `Invulnerable` refuses non-creative sources; creative `discard()`s
    /// the hull without a drop; `damage > 40` destroys it with its item.
    /// LIMIT: no adventure/`mayBuild` gate (fixtures are survival/creative).
    pub(super) fn vehicle_attacked(
        &mut self,
        id: i32,
        target: i32,
        attacker: EntitySnapshot,
        shared: gameplay::Shared,
        now: Instant,
    ) {
        use crate::replication::mobs::MobKind;
        let Some(mob) = self.mobs.entities.get(&target) else {
            return;
        };
        let (kind, invulnerable) = (mob.kind, mob.veh_invulnerable);
        let viewers = mob.viewers.clone();
        let (mode, config, attack_kind, total, extra, refused) = {
            let mut game = shared.lock().unwrap();
            let reach = if game.mode == 1 { 8.0 } else { 6.0 };
            if !viewers.contains(&id)
                // `Player.attack` gates on distance only — no LOS check.
                || !self
                    .mobs
                    .entities
                    .get(&target)
                    .is_some_and(|m| m.can_be_hit(attacker, None, reach))
            {
                return;
            }
            let mut attack_kind = game.classify(attacker, now);
            if attack_kind == gameplay::AttackKind::Critical {
                attack_kind = gameplay::AttackKind::Strong;
            }
            // `Player.attack` registers the hit either way: the
            // attack-strength cooldown advances.
            let base = game.attack_damage(now);
            let weapon = game.inventory.main();
            let attr = game.attack_attribute();
            let scale = game.attack_strength(now);
            let magic = scale
                * (crate::enchant::modify_damage(weapon, crate::enchant::Victim::default(), attr)
                    - attr);
            let extra = crate::enchant::knockback(weapon)
                + if attack_kind == gameplay::AttackKind::Knockback {
                    0.5
                } else {
                    0.0
                };
            (
                game.mode,
                game.item_config,
                attack_kind,
                base + magic,
                extra,
                invulnerable && game.mode != 1,
            )
        };
        if refused {
            self.sound(
                id,
                "minecraft:entity.player.attack.nodamage",
                attacker.position,
            );
            return;
        }
        if attack_kind == gameplay::AttackKind::Knockback {
            // `Player.attack`: the knockback sound plays before the damage.
            self.sound(
                id,
                "minecraft:entity.player.attack.knockback",
                attacker.position,
            );
        }
        // `VehicleEntity.hurtServer`: flip hurtDir, hurtTime = 10,
        // `damage += damage * 10` — the synched data (8/9/10) goes out
        // before this tick's decay.
        let destroyed = {
            let game = shared.lock().unwrap();
            let Some(mob) = self.mobs.entities.get_mut(&target) else {
                return;
            };
            mob.veh_hurt_dir = -mob.veh_hurt_dir;
            mob.veh_hurt_time = 10;
            mob.veh_damage += total * 10.0;
            // The tick's batched send: `ChunkMap.sendChanges` runs after
            // the entity tick and this action phase, so the hit merges
            // with the decay into one value per index.
            let sync = self.veh_pending.entry(target).or_default();
            sync.viewers = mob.viewers.clone();
            sync.hurt = Some(mob.veh_hurt_time);
            sync.dir = Some(mob.veh_hurt_dir);
            sync.damage = Some(mob.veh_damage);
            if extra > 0.0 {
                // `causeExtraKnockback` → `Entity.push` on a non-living
                // target: `(-sin(yaw)·k, 0.1, cos(yaw)·k)` added to the
                // resting motion; `markHurt`'s `syncVelocity` sends the
                // post-push motion.
                let r = gameplay::yaw_rad(attacker.rotation[0]);
                let sin_k = (gameplay::mth_sin(r) * extra) as f64;
                let cos_k = (gameplay::mth_cos(r) * extra) as f64;
                mob.velocity[0] -= sin_k;
                mob.velocity[1] += 0.1;
                mob.velocity[2] += cos_k;
                sync.velocity = Some(pvp::velocity(target, mob.velocity));
            }
            // creative `discard()` (no drop) vs `damage > 40` → `destroy`.
            game.mode != 1 && mob.veh_damage > 40.0
        };
        if extra > 0.0 {
            // `causeExtraKnockback`: attacker motion ×(0.6, 1, 0.6) and
            // `setSprinting(false)`.
            let mut game = shared.lock().unwrap();
            game.velocity[0] *= 0.6;
            game.velocity[2] *= 0.6;
            drop(game);
            self.critical(id, gameplay::Delivery::SprintStopped);
        }
        if destroyed {
            // `destroy`: kill + `spawnAtLocation(getDropItem())` under
            // `entity_drops` (LIMIT: no gamerule model; the reserve gate
            // applies).
            let item = match kind {
                MobKind::Minecart => pvp::Item::Minecart,
                _ => pvp::Item::OakBoat,
            };
            if let Some(reservation) = self.reserve_item(config) {
                self.item_spawn(
                    item,
                    self.mobs
                        .entities
                        .get(&target)
                        .map_or([0.0; 3], |m| m.position),
                    [0.0; 3],
                    std::time::Duration::from_secs(2),
                    reservation,
                );
            }
        }
        // `discard`/`destroy` both remove; a surviving hull stays. The
        // removal runs `stopRiding`: every rider gets `SetPassengers([], )`.
        let removed = if destroyed || mode == 1 {
            self.eject_passengers(target);
            self.mobs.entities.remove(&target).is_some()
        } else {
            false
        };
        if removed {
            // creative discard emits no break sound and no drop; `destroy`
            // likewise has no sound of its own (the item just lands).
            self.mob_despawn(target, viewers);
        }
        // `attackVisualEffects`: no crit, no sweep suppression beyond
        // `kind`; the knockback kind already played its sound.
        let visual = if attack_kind == gameplay::AttackKind::Knockback {
            gameplay::AttackKind::Strong
        } else {
            attack_kind
        };
        self.sound(id, visual.sound(), attacker.position);
    }

    /// `EnderDragonPart.hurtServer` → `EnderDragon.hurt(level, part, source,
    /// damage)`: head/neck take the full amount, every other part takes
    /// `d/4 + min(d, 1)`; the player cause reaches `reallyHurt` on the
    /// dragon (LivingEntity damage pipeline). The attack computation
    /// mirrors the mob-melee branch (`Player.attack`); LIMIT: no sweep
    /// area damage (the fixture has no other nearby living entities) and
    /// no `handleKillingBlow` phase (200 health, ≤ 2.75 per hit here).
    fn dragon_part_attacked(
        &mut self,
        attacker: i32,
        part: i32,
        pose: EntitySnapshot,
        damage_type: i32,
        shared: gameplay::Shared,
        now: Instant,
    ) {
        let Some(&dragon) = self.dragon_parts.get(&part) else {
            return;
        };
        if !self.mobs.entities.contains_key(&dragon) {
            return;
        }
        // Part boxes at the origin (`NoAI` never runs `tickPart`):
        // head 1×1, neck 3×3, body 5×3, tail×3 2×2, wing×2 4×2.
        let index = part - dragon;
        let (hw, h) = match index {
            1 => (0.5, 1.0),
            2 => (1.5, 3.0),
            3 => (2.5, 3.0),
            4 | 5 | 6 => (1.0, 2.0),
            _ => (2.0, 2.0),
        };
        let mut game = shared.lock().unwrap();
        let reach = if game.mode == 1 { 8.0 } else { 6.0 };
        let eye = [
            pose.position[0],
            pose.position[1] + f64::from(if pose.crouching { 1.27f32 } else { 1.62f32 }),
            pose.position[2],
        ];
        let closest = [
            eye[0].clamp(-hw, hw),
            eye[1].clamp(0.0, h),
            eye[2].clamp(-hw, hw),
        ];
        let d2: f64 = (0..3).map(|i| (eye[i] - closest[i]).powi(2)).sum();
        if d2 > reach * reach {
            return;
        }
        let victim = crate::enchant::Victim {
            undead: false,
            arthropod: false,
        };
        let mut pose = pose;
        if game.ride_cleared_ground(now) {
            pose.on_ground = false;
        }
        let mut kind = game.classify(pose, now);
        if kind == gameplay::AttackKind::Critical
            && game.terrain.as_ref().is_some_and(|terrain| {
                gameplay::fluid_depths(terrain, pose.position, 0.3, 1.8)
                    .into_iter()
                    .any(|depth| depth > 0.0)
            })
        {
            kind = gameplay::AttackKind::Strong;
        }
        let weapon = game.inventory.main();
        let attr = game.attack_attribute();
        let scale = game.attack_strength(now);
        let magic = scale * (crate::enchant::modify_damage(weapon, victim, attr) - attr);
        let knockback = crate::enchant::knockback(weapon)
            + ((game.attribute_base(crate::item_attrs::ATTR_ATTACK_KNOCKBACK)
                + game
                    .inventory
                    .equipment_bonus(crate::item_attrs::ATTR_ATTACK_KNOCKBACK))
                / 2.0) as f32;
        let damage = game.attack_damage(now)
            * if kind == gameplay::AttackKind::Critical {
                1.5
            } else {
                1.0
            }
            + magic;
        drop(game);
        if damage <= 0. {
            return;
        }
        let extra = knockback
            + if kind == gameplay::AttackKind::Knockback {
                0.5
            } else {
                0.
            };
        // `EnderDragon.hurt`: the part factor, then the `< 0.01` refusal.
        let mut dealt = damage;
        if index != 1 && index != 2 {
            dealt = damage / 4.0 + damage.min(1.0);
        }
        if dealt < 0.01 {
            self.sound(
                attacker,
                "minecraft:entity.player.attack.nodamage",
                pose.position,
            );
            return;
        }
        let hurt = self.hurt_mob(dragon, dealt, true, now, None, |mob, fresh| {
            let mut velocity = mob.velocity;
            if fresh {
                velocity = gameplay::directed_knockback(
                    velocity,
                    [
                        mob.position[0] - pose.position[0],
                        mob.position[2] - pose.position[2],
                    ],
                    mob.on_ground,
                    f64::from(0.4_f32),
                );
            }
            if extra > 0. {
                velocity = gameplay::directed_knockback(
                    velocity,
                    gameplay::yaw_axes(pose.rotation[0]),
                    mob.on_ground,
                    f64::from(extra),
                );
            }
            let mut effects = Vec::new();
            if fresh {
                effects.push(pvp::damage(dragon, attacker, damage_type));
            }
            (velocity, effects)
        });
        if !hurt {
            return;
        }
        let mut game = shared.lock().unwrap();
        if extra > 0. {
            game.velocity[0] *= 0.6;
            game.velocity[2] *= 0.6;
        }
        if game.mode == 0 && game.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
            let cost = game.inventory.main().info().map_or(0, |i| i.attack_cost);
            game.inventory.wear_main(cost);
        }
        let hunger_pkt = game.add_exhaustion(0.1, now).then(|| game.health_packet());
        let breaks: Vec<Vec<u8>> = game
            .inventory
            .take_broken()
            .map(|code| pvp::entity_event(dragon, code))
            .collect();
        drop(game);
        if !breaks.is_empty() {
            self.broadcast_critical(attacker, breaks, true);
        }
        self.inventory_sync(attacker);
        if let Some(pkt) = hunger_pkt {
            self.critical(attacker, gameplay::Delivery::packets(None, vec![pkt]));
        }
        self.sound(attacker, kind.sound(), pose.position);
        if extra > 0. {
            self.critical(attacker, gameplay::Delivery::SprintStopped);
        }
    }

    /// `Entity.calculateViewVector(xRot=pitch, yRot=yaw)`: the AIM_DEFLECT
    /// direction. Production uses `std` trig; the SetEntityMotion LpVec3
    /// wire quantisation (1/32766) absorbs the sub-ulp difference from the
    /// `Mth.sin` table the parity rows port.
    fn view_vector(yaw: f32, pitch: f32) -> [f64; 3] {
        let rx = f64::from(pitch * 0.017453292f32);
        let ry = f64::from(-yaw * 0.017453292f32);
        let xc = rx.cos();
        [ry.sin() * xc, -rx.sin(), ry.cos() * xc]
    }

    /// `Player.attack` on a sim entity (a hurting projectile or a special
    /// entity): `deflectProjectile` first (the `#redirectable_projectile`
    /// tag: fireball, wind_charge, breeze_wind_charge), then `hurtServer`
    /// semantics. Returns `true` when the attack was consumed; `false` when
    /// the target is not a sim entity (the caller falls through to the
    /// player path) or the entity declines the hit without a sound
    /// (`end_crystal`, still pending its explosion slice).
    fn sim_entity_attacked(
        &mut self,
        attacker: i32,
        target: i32,
        pose: EntitySnapshot,
        reach: f64,
        now: Instant,
    ) -> bool {
        use crate::replication::entities::{HurtingKind, SpecialKind};
        // Classify with Copy fields, then release the borrow before acting.
        enum T {
            Hurting(HurtingKind),
            Special(SpecialKind),
        }
        let (found, position, half_w, height, redirectable, grace, response) =
            if let Some(h) = self.sim.hurting.get(&target) {
                (
                    T::Hurting(h.kind),
                    h.position,
                    0.125,
                    0.25,
                    h.kind.redirectable(),
                    false,
                    true,
                )
            } else if let Some(s) = self.sim.specials.get(&target) {
                let (hw, h) = s.kind.box_size();
                (
                    T::Special(s.kind),
                    s.position,
                    hw,
                    h,
                    s.kind.redirectable(),
                    s.kind == SpecialKind::WindCharge && s.no_deflect_ticks > 0,
                    s.response,
                )
            } else {
                return false;
            };
        // `ServerGamePacketListenerImpl.handleAttack`: the target must be
        // within attack range (eye-to-box, like `Mob::can_be_hit`).
        let eye = [
            pose.position[0],
            pose.position[1] + f64::from(if pose.crouching { 1.27f32 } else { 1.62f32 }),
            pose.position[2],
        ];
        let closest = [
            eye[0].clamp(position[0] - half_w, position[0] + half_w),
            eye[1].clamp(position[1], position[1] + height),
            eye[2].clamp(position[2] - half_w, position[2] + half_w),
        ];
        let d2: f64 = (0..3).map(|i| (eye[i] - closest[i]).powi(2)).sum();
        if d2 > reach * reach {
            return false;
        }
        match found {
            T::Hurting(_k) if redirectable => {
                // AIM_DEFLECT: motion = the attacker's look angle, new owner.
                self.deflect_sim(target, attacker, pose);
                self.sound(
                    attacker,
                    "minecraft:entity.player.attack.nodamage",
                    pose.position,
                );
                true
            }
            T::Hurting(_) => {
                // `AbstractHurtingProjectile.hurtServer` → false → NODAMAGE.
                self.sound(
                    attacker,
                    "minecraft:entity.player.attack.nodamage",
                    pose.position,
                );
                true
            }
            T::Special(k) => match k {
                SpecialKind::WindCharge | SpecialKind::BreezeWindCharge => {
                    if grace {
                        // `WindCharge.deflect` refuses while noDeflectTicks > 0;
                        // falls through to `hurtServer` → false → NODAMAGE.
                        self.sound(
                            attacker,
                            "minecraft:entity.player.attack.nodamage",
                            pose.position,
                        );
                    } else {
                        self.deflect_sim(target, attacker, pose);
                        self.sound(
                            attacker,
                            "minecraft:entity.player.attack.nodamage",
                            pose.position,
                        );
                    }
                    true
                }
                SpecialKind::ShulkerBullet => {
                    // `ShulkerBullet.hurtServer`: hurt sound, CRIT ×15,
                    // discard, true → `[strong]`.
                    let seed = self.metrics.combat_attacks.load(Relaxed) as i64;
                    self.effects(
                        attacker,
                        position,
                        16.,
                        vec![
                            pvp::sound("minecraft:entity.shulker_bullet.hurt", position, seed),
                            pvp::particles(pvp::PARTICLE_CRIT, position, [0.2, 0.2, 0.2], 0.0, 15),
                        ],
                    );
                    if let Some(s) = self.sim.specials.remove(&target) {
                        self.sim_despawn(target, s.viewers);
                    }
                    self.sound(
                        attacker,
                        "minecraft:entity.player.attack.strong",
                        pose.position,
                    );
                    true
                }
                SpecialKind::BlockDisplay
                | SpecialKind::ItemDisplay
                | SpecialKind::TextDisplay
                | SpecialKind::Marker => {
                    // `Display.hurtServer` / `Marker`: final false → NODAMAGE.
                    self.sound(
                        attacker,
                        "minecraft:entity.player.attack.nodamage",
                        pose.position,
                    );
                    true
                }
                SpecialKind::Interaction => {
                    // `Interaction.skipAttackInteraction`: a `response:0b`
                    // interaction records the attacker and consumes the hit
                    // silently; otherwise `hurtServer` → false → NODAMAGE.
                    if !response {
                        let uuid = self.members[&attacker].profile.uuid;
                        if let Some(s) = self.sim.specials.get_mut(&target) {
                            s.attack = Some((uuid, 0));
                        }
                        true
                    } else {
                        self.sound(
                            attacker,
                            "minecraft:entity.player.attack.nodamage",
                            pose.position,
                        );
                        true
                    }
                }
                // `EndCrystal.hurtServer`: an `Invulnerable` crystal is
                // `isInvulnerableToBase` → false → NODAMAGE; otherwise the
                // crystal is removed and explodes (power 6, `player_explosion`,
                // direct crystal, cause attacker) → true → `[strong]`.
                SpecialKind::EndCrystal { invulnerable } => {
                    if invulnerable {
                        self.sound(
                            attacker,
                            "minecraft:entity.player.attack.nodamage",
                            pose.position,
                        );
                        true
                    } else {
                        if let Some(s) = self.sim.specials.remove(&target) {
                            self.sim_despawn(target, s.viewers);
                        }
                        self.sim_crystal_explode(attacker, target, position, now);
                        self.sound(
                            attacker,
                            "minecraft:entity.player.attack.strong",
                            pose.position,
                        );
                        true
                    }
                }
            },
        }
    }

    /// `Projectile.deflect(AIM_DEFLECT, ...)`: set the motion to the
    /// attacker's look angle (×1.0) and re-own; the SetEntityMotion goes
    /// out on the next tick's velocity sync (`needsSync`).
    fn deflect_sim(&mut self, target: i32, attacker: i32, pose: EntitySnapshot) {
        let look = Self::view_vector(pose.rotation[0], pose.rotation[1]);
        if let Some(h) = self.sim.hurting.get_mut(&target) {
            h.velocity = look;
            h.owner = Some(attacker);
        } else if let Some(s) = self.sim.specials.get_mut(&target) {
            s.velocity = look;
        }
    }

    fn process_action(
        &mut self,
        id: i32,
        action: pvp::Action,
        mut source: ActionSource,
        damage_type: i32,
        admit: bool,
        packet_movement: Option<[f64; 3]>,
    ) {
        if matches!(action, pvp::Action::ClientCommand) {
            return;
        }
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
            pvp::Action::Click { .. }
                | pvp::Action::MenuClick { .. }
                | pvp::Action::CreativeSlot { .. }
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
                member
                    .deferred
                    .push_back((action, source, damage_type, packet_movement));
            } else {
                member.closed.send_replace(true);
                member.wake.notify_one();
            }
            return;
        }
        game.advance_motion(now);
        source.state.on_ground = game.motion_state().2;
        match action {
            pvp::Action::CreativeSlot { slot, item } => {
                if game.mode != 1 {
                    return;
                }
                let index = slot as usize;
                if let Some(item) = item {
                    if slot < 0 && item != pvp::Item::Empty {
                        if let Some(reservation) = self.reserve_item(game.item_config) {
                            let origin = game.motion_state().0;
                            let yaw = f64::from(source.state.rotation[0]).to_radians();
                            self.item_spawn(
                                item,
                                [origin[0], origin[1] + 1.2, origin[2]],
                                [-yaw.sin() * 0.3, 0.1, yaw.cos() * 0.3],
                                std::time::Duration::from_secs(2),
                                reservation,
                            );
                        }
                        return;
                    }
                    if (9..46).contains(&index)
                        || ((5..9).contains(&index)
                            && (item == pvp::Item::Empty || item.armor_slot() == Some(index)))
                    {
                        let main = game.inventory.main();
                        // `ItemStack` retains its `potion_contents` component:
                        // drinking and throwing read `potion_kinds[slot]`, so
                        // a creative-slot potion must carry its kind through.
                        let potion_kind = potion_kind_from_item(item);
                        game.inventory.slots[index] = item;
                        game.inventory.potion_kinds[index] = potion_kind;
                        game.inventory.changed();
                        if main != game.inventory.main() {
                            self.main_changed(id, &mut game, now, main);
                        }
                        drop(game);
                        self.inventory_sync(id);
                        return;
                    }
                }
                let packet = game.inventory_packet();
                drop(game);
                self.critical(id, gameplay::Delivery::packets(None, vec![packet]));
            }
            pvp::Action::Click { .. } if game.mode == 3 && game.menu.is_none() => {
                // `handleContainerClick`: a spectator's click only resends the
                // menu (`containerMenu.sendAllDataToRemote`).
                let packet = game.inventory_packet();
                drop(game);
                self.critical(id, gameplay::Delivery::packets(None, vec![packet]));
            }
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
                    self.main_changed(id, &mut game, now, old);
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
                // `ServerGamePacketListenerImpl.handleInteract`: a spectator's
                // attack only selects a camera target, it never hits.
                if game.mode == 3 {
                    return;
                }
                let mob = self.mobs.entities.get(&target);
                // The arena PvP switch gates player targets. Mobs can still be
                // attacked in build worlds with PvP disabled.
                // PvP off (`--pvp off`): `ServerPlayer.hurtServer` rejects a
                // player's hit (`canHarmPlayer`), so `Player.attack` plays
                // the no-damage sound.
                if mob.is_none() && !game.combat_enabled {
                    if target != id && self.members[&id].visible.contains(&target) {
                        game.attack_damage(now);
                        drop(game);
                        self.sound(
                            id,
                            "minecraft:entity.player.attack.nodamage",
                            source.state.position,
                        );
                    }
                    return;
                }
                // `handleAttack`: a `piercing_weapon` attacks only by STAB.
                if is_spear(game.inventory.main()) {
                    return;
                }
                self.metrics.combat_attacks.fetch_add(1, Relaxed);
                if id == target {
                    return;
                }
                // `ServerGamePacketListenerImpl.handleAttack` resolves an
                // `EnderDragonPart` id like any registered entity; the hit
                // redirects through `EnderDragon.hurt(level, part, source,
                // damage)`. The parts are never tracked, so the visibility
                // checks below would reject them — handle before.
                if self.dragon_parts.contains_key(&target) {
                    let pend = self.members[&id].pending.lock().unwrap().latest;
                    drop(game);
                    self.dragon_part_attacked(
                        id,
                        target,
                        source.state,
                        damage_type,
                        shared.clone(),
                        now,
                    );
                    return;
                }
                // `ServerGamePacketListenerImpl.handleAttack`: targets whose
                // block position lies outside the border are ignored.
                let target_pos = mob.map(|m| m.position).or_else(|| {
                    self.members
                        .get(&target)
                        .map(|m| m.pending.lock().unwrap().latest.state.position)
                });
                if let (Some(p), Some(border)) = (
                    target_pos,
                    self.env.as_ref().and_then(|e| e.border_box.view()),
                ) && !border.contains(p[0].floor(), p[2].floor())
                {
                    return;
                }
                let is_stand =
                    mob.is_some_and(|m| m.kind == crate::replication::mobs::MobKind::ArmorStand);
                if is_stand {
                    // `ArmorStand.hurtServer` replaces the whole damage
                    // pipeline: no DamageEvent, no knockback, no wear of
                    // the generic mob path. `stand_attacked` re-locks the
                    // state itself, so release this guard first.
                    drop(game);
                    self.stand_attacked(id, target, source.state, shared.clone(), now);
                    return;
                }
                let is_hanging = mob.is_some_and(|m| m.kind.is_hanging());
                if is_hanging {
                    // `BlockAttachedEntity.skipAttackInteraction` consumes
                    // the hit: no attack sound, wear or exhaustion.
                    drop(game);
                    self.hanging_attacked(id, target, source.state, shared.clone(), now);
                    return;
                }
                let is_vehicle = mob.is_some_and(|m| m.kind.is_vehicle());
                if is_vehicle {
                    // `VehicleEntity.hurtServer` replaces the whole damage
                    // pipeline. `tickChildren` handles packets after the
                    // entity ticks and `ChunkMap.sendChanges` batches the
                    // synched data once per tick — the hit joins the next
                    // world tick's action phase (after its decay) and its
                    // flush.
                    drop(game);
                    self.pending_vehicle_hits
                        .push(crate::replication::mobs::PendingVehHit {
                            attacker: id,
                            target,
                            state: source.state,
                            ready: source.ready,
                        });
                    return;
                }
                if let Some(mob) = mob {
                    let reach = if game.mode == 1 { 8.0 } else { 6.0 };
                    if !mob.viewers.contains(&id)
                        || !mob.can_be_hit(source.state, game.terrain.as_ref(), reach)
                    {
                        return;
                    }
                    let victim = crate::enchant::Victim {
                        undead: mob.kind.undead(),
                        arthropod: mob.kind.is_arthropod(),
                    };
                    // The primary's pose for the swept-box test (mobs have
                    // no crouch/sprint state; `in_sweep` reads position and
                    // crouching only).
                    let mob_pose = EntitySnapshot {
                        position: mob.position,
                        rotation: [0.0; 2],
                        on_ground: mob.on_ground,
                        crouching: false,
                        sprinting: false,
                    };
                    // `Player.tick` clears `onGround` for passengers: a ride
                    // older than one player tick is never on ground.
                    let mut pose = source.state;
                    if game.ride_cleared_ground(now) {
                        pose.on_ground = false;
                    }
                    let mut kind = game.classify_with(
                        pose,
                        now,
                        packet_movement.unwrap_or(game.known_movement),
                    );
                    if kind == gameplay::AttackKind::Critical
                        && (game.effects.has(crate::effects::EffectKind::Blindness)
                            || game.terrain.as_ref().is_some_and(|terrain| {
                                feet_climbable(terrain, pose.position)
                                    || gameplay::fluid_depths(
                                        terrain,
                                        source.state.position,
                                        0.3,
                                        1.8,
                                    )
                                    .into_iter()
                                    .any(|depth| depth > 0.0)
                            }))
                    {
                        kind = gameplay::AttackKind::Strong;
                    }
                    let weapon = game.inventory.main();
                    let attr = game.attack_attribute();
                    let scale = game.attack_strength(now);
                    // `Player.attack`'s base damage for the sweep ratio; the
                    // crit multiplier and magic bonus apply on top.
                    let base = game.attack_damage(now);
                    // `Player.attack`: `magicBoost` from the damage
                    // enchantments, scaled by the attack strength only.
                    let magic =
                        scale * (crate::enchant::modify_damage(weapon, victim, attr) - attr);
                    // `causeExtraKnockback(getKnockback())`: the ATTACK_KNOCKBACK
                    // attribute (halved) + enchantment.
                    let knockback = crate::enchant::knockback(weapon)
                        + ((game.attribute_base(crate::item_attrs::ATTR_ATTACK_KNOCKBACK)
                            + game
                                .inventory
                                .equipment_bonus(crate::item_attrs::ATTR_ATTACK_KNOCKBACK))
                            / 2.0) as f32;
                    let fire = crate::enchant::fire_aspect_ticks(weapon);
                    let damage =
                        base * if kind == gameplay::AttackKind::Critical {
                            1.5
                        } else {
                            1.0
                        } + magic;
                    drop(game);
                    // The arm swing comes from the client's own swing packet.
                    if damage <= 0. {
                        return;
                    }
                    let extra = knockback
                        + if kind == gameplay::AttackKind::Knockback {
                            0.5
                        } else {
                            0.
                        };
                    if self.mob_melee(target, id, source.state, damage, damage_type, kind, extra) {
                        // `Guardian.hurtServer`: a stationary guardian
                        // reflects 2.0 thorns damage at the direct living
                        // attacker unless the damage type avoids
                        // `#avoids_guardian_thorns` — thorns itself
                        // carries that tag, so the one check covers both
                        // vanilla gates (`!is(AVOIDS)` and `!is(THORNS)`).
                        if self
                            .mobs
                            .entities
                            .get(&target)
                            .is_some_and(|m| m.kind == crate::replication::mobs::MobKind::Guardian)
                            && crate::damage::info(damage_type).is_none_or(|t| {
                                t.tags & crate::damage::TAG_AVOIDS_GUARDIAN_THORNS == 0
                            })
                        {
                            let dtype = shared.lock().unwrap().damage_types.thorns;
                            self.apply_thorns_reflection(target, id, dtype, now);
                        }
                        if magic > 0. {
                            self.broadcast_critical(id, vec![pvp::magic_critical(target)], true);
                        }
                        if fire > 0 {
                            // `EntityTypes` `fireImmune()`: the ignite
                            // never lands on blaze / wither skeletons.
                            let immune = self
                                .mobs
                                .entities
                                .get(&target)
                                .is_some_and(|m| m.kind.fire_immune());
                            if !immune {
                                self.ignite_mob(target, fire, now);
                            }
                        }
                        // `EnchantmentHelper.doPostAttackEffects` after a
                        // landed direct hit: Bane's slowness on its
                        // `#sensitive_to_bane_of_arthropods` victims.
                        let bane = weapon.enchantment_level(crate::enchant::BANE_OF_ARTHROPODS);
                        if bane > 0 && victim.arthropod {
                            self.apply_bane_slowness(target, bane, now);
                        }
                        let mut game = shared.lock().unwrap();
                        if extra > 0. {
                            game.velocity[0] *= 0.6;
                            game.velocity[2] *= 0.6;
                        }
                        if game.mode == 0
                            && game.item_config.policy != gameplay::InventoryPolicy::ArenaKit
                        {
                            let cost = game.inventory.main().info().map_or(0, |i| i.attack_cost);
                            game.inventory.wear_main(cost);
                        }
                        let hunger_pkt =
                            game.add_exhaustion(0.1, now).then(|| game.health_packet());
                        let breaks: Vec<Vec<u8>> = game
                            .inventory
                            .take_broken()
                            .map(|code| pvp::entity_event(id, code))
                            .collect();
                        drop(game);
                        if !breaks.is_empty() {
                            self.broadcast_critical(id, breaks, true);
                        }
                        self.inventory_sync(id);
                        if let Some(pkt) = hunger_pkt {
                            self.critical(id, gameplay::Delivery::packets(None, vec![pkt]));
                        }
                        if kind == gameplay::AttackKind::Sweep {
                            self.sweep(
                                id,
                                target,
                                source.state,
                                mob_pose,
                                scale,
                                damage_type,
                                base,
                                weapon,
                            );
                        } else {
                            self.sound(id, kind.sound(), source.state.position);
                        }
                        if extra > 0. {
                            self.critical(id, gameplay::Delivery::SprintStopped);
                        }
                    } else {
                        // `Player.attack`: `hurtOrSimulate` false (the mob's
                        // damage-cooldown window rejects the hit) plays
                        // PLAYER_ATTACK_NODAMAGE — the sweep/strong sound of
                        // an earlier hit must not remain the last one.
                        self.sound(
                            id,
                            "minecraft:entity.player.attack.nodamage",
                            source.state.position,
                        );
                    }
                    return;
                }
                // `Player.attack` on a sim entity (hurting projectile or
                // special): `deflectProjectile` then `hurtServer` semantics.
                // Release the guard so the helper can take `&mut self`, then
                // re-acquire it for the player fall-through (the directory
                // serializes mutations, so nothing interleaves).
                let is_sim = self.sim.hurting.contains_key(&target)
                    || self.sim.specials.contains_key(&target);
                let pose = source.state;
                let reach = if game.mode == 1 { 8.0 } else { 6.0 };
                drop(game);
                if is_sim && self.sim_entity_attacked(id, target, pose, reach, now) {
                    return;
                }
                let mut game = shared.lock().unwrap();
                if !self.members[&id].visible.contains(&target) {
                    return;
                }
                let Some(victim) = self.members.get(&target) else {
                    return;
                };
                let target_pose = victim.pending.lock().unwrap().latest;
                // Creative players have `entity_interaction_range` 5.
                // `AttackRange.defaultFor`: the reach is the ENTITY_INTERACTION_RANGE
                // attribute (base 3 + the equipment's group-matched component
                // modifiers) plus the 3.0 margin `in_attack_range` adds.
                let range = if game.mode == 1 {
                    5.0
                } else {
                    3.0 + game
                        .inventory
                        .equipment_bonus(crate::item_attrs::ATTR_ENTITY_INTERACTION_RANGE)
                };
                if !target_pose.ready
                    || !gameplay::in_attack_range(source.state, target_pose.state, range)
                {
                    return;
                }
                // `ServerGamePacketListenerImpl.handleAttack`: the
                // `minimum_attack_charge` gate (tolerance 5) returns before
                // `Player.attack` — no sound at all.
                if game.cannot_attack_with_item(now, 5) {
                    return;
                }
                if victim.game.is_none() {
                    return;
                }
                // A dying player (`isDeadOrDying`) rejects the hit:
                // `Player.attack` plays the no-damage sound.
                if victim
                    .game
                    .as_ref()
                    .is_some_and(|game| game.lock().unwrap().dead)
                {
                    game.attack_damage(now);
                    drop(game);
                    self.sound(
                        id,
                        "minecraft:entity.player.attack.nodamage",
                        source.state.position,
                    );
                    // `Player.attack`: `postPiercingAttack()` runs after the
                    // rejected hurt attempt too.
                    self.post_piercing_attack(id, source.state, now);
                    return;
                }
                // `Player.tick` clears `onGround` for passengers: a ride
                // older than one player tick is never on ground.
                let mut pose = source.state;
                if game.ride_cleared_ground(now) {
                    pose.on_ground = false;
                }
                let mut kind =
                    game.classify_with(pose, now, packet_movement.unwrap_or(game.known_movement));
                // `Player.canCriticalAttack`'s remaining gates:
                // `!isMobilityRestricted()` (BLINDNESS, `MobEffects`) and
                // `!onClimbable()` (the feet block in `#minecraft:climbable`).
                if kind == gameplay::AttackKind::Critical
                    && (game.effects.has(crate::effects::EffectKind::Blindness)
                        || game
                            .terrain
                            .as_ref()
                            .is_some_and(|terrain| feet_climbable(terrain, pose.position)))
                {
                    kind = gameplay::AttackKind::Strong;
                }
                let scale = game.attack_strength(now);
                let weapon = game.inventory.main();
                let attr = game.attack_attribute();
                // `Player.attack`: `magicBoost` from the damage enchantments,
                // scaled by the attack strength only.
                let magic = scale
                    * (crate::enchant::modify_damage(
                        weapon,
                        crate::enchant::Victim::default(),
                        attr,
                    ) - attr);
                // `causeExtraKnockback(getKnockback())`: the ATTACK_KNOCKBACK
                // attribute (halved) — `/attribute` base replacement plus the
                // equipment's component modifiers — merged with the Knockback
                // enchantment's contribution.
                let knockback = crate::enchant::knockback(weapon)
                    + ((game.attribute_base(crate::item_attrs::ATTR_ATTACK_KNOCKBACK)
                        + game
                            .inventory
                            .equipment_bonus(crate::item_attrs::ATTR_ATTACK_KNOCKBACK))
                        / 2.0) as f32;
                let fire = crate::enchant::fire_aspect_ticks(weapon);
                let base = game.attack_damage(now);
                // `MaceItem.getAttackDamageBonus` / `canSmashAttack`: a mace
                // swung while falling more than 1.5 blocks adds a fall-distance
                // bonus before the critical multiplier and switches the damage
                // source to `minecraft:mace_smash`.
                let mace_id = smolmc_protocol_777::items::item_id("minecraft:mace");
                let fall = game.effective_fall_distance(now);
                let smashing = weapon.id() == mace_id.unwrap_or(-1) && fall > 1.5;
                let mace_bonus: f32 = if !smashing {
                    0.0
                } else {
                    let tier = if fall <= 3.0 {
                        4.0 * fall
                    } else if fall <= 8.0 {
                        12.0 + 2.0 * (fall - 3.0)
                    } else {
                        22.0 + (fall - 8.0)
                    };
                    // Density adds 0.5 per level per block fallen.
                    (tier + f64::from(crate::enchant::density_per_block(weapon)) * fall) as f32
                };
                let dmg_type = if smashing {
                    game.damage_types.mace_smash
                } else {
                    damage_type
                };
                let damage = (base + mace_bonus)
                    * if kind == gameplay::AttackKind::Critical {
                        1.5
                    } else {
                        1.
                    }
                    + magic;
                drop(game);
                // The arm swing comes from the client's own swing packet
                // (`handleAnimate`), not from the attack.
                // `Player.attack`: with no base damage (and no enchantment
                // boost) nothing past `onAttack` happens: no sound, no hit.
                if damage <= 0. {
                    return;
                }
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
                        damage_type: dmg_type,
                        kind,
                        secondary: false,
                        knockback,
                    },
                );
                if !hit {
                    self.sound(
                        id,
                        "minecraft:entity.player.attack.nodamage",
                        source.state.position,
                    );
                    // `Player.attack`: `postPiercingAttack()` runs after the
                    // rejected hurt attempt too (the nodamage branch
                    // includes it).
                    self.post_piercing_attack(id, source.state, now);
                    return;
                }
                {
                    let mut g = shared.lock().unwrap();
                    if smashing {
                        // `MaceItem.postHurtEnemy`: a landed smash resets the
                        // attacker's fall distance, so the landing takes no
                        // fall damage.
                        g.fall_distance = 0.;
                    }
                    // `hurtAndBreak` skips players with infinite materials.
                    if g.mode != 1 && g.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                        let cost = g.inventory.main().info().map_or(0, |i| i.attack_cost);
                        g.inventory.wear_main(cost);
                    }
                    let hunger_pkt = g.add_exhaustion(0.1, now).then(|| g.health_packet());
                    let breaks: Vec<Vec<u8>> = g
                        .inventory
                        .take_broken()
                        .map(|code| pvp::entity_event(id, code))
                        .collect();
                    drop(g);
                    if !breaks.is_empty() {
                        self.broadcast_critical(id, breaks, true);
                    }
                    if let Some(pkt) = hunger_pkt {
                        self.critical(id, gameplay::Delivery::packets(None, vec![pkt]));
                    }
                    self.inventory_sync(id);
                }
                // `MaceItem.hurtEnemy` Wind Burst: a landed attack at
                // fall_distance >= 1.5 (inclusive — `fall_one_and_a_half`
                // bursts without smashes) bursts for each level. LIMIT: the
                // launch impulse is not modelled (packets only), matching
                // the wind-charge slice's fall-damage guard gap.
                let wind_mult = f64::from(crate::enchant::wind_burst_multiplier(weapon));
                if wind_mult > 0. && fall >= 1.5 {
                    let center = source.state.position;
                    self.critical(
                        id,
                        gameplay::Delivery::packets(
                            None,
                            vec![pvp::explode_gust(center, 3.5, Some([0.0, wind_mult, 0.0]))],
                        ),
                    );
                    let vkb =
                        Self::mace_burst_knockback(center, target_pose.state.position, wind_mult);
                    self.critical(
                        target,
                        gameplay::Delivery::packets(
                            None,
                            vec![pvp::explode_gust(center, 3.5, Some(vkb))],
                        ),
                    );
                }
                // `MaceItem.getKnockbackPower`: a landed smash pushes
                // unallied players near the victim; no damage.
                if smashing {
                    self.mace_bystander_push(id, target, target_pose.state.position, fall);
                }
                // `causeExtraKnockback`: any extra knockback slows the
                // attacker and stops its sprint.
                if kind == gameplay::AttackKind::Knockback || knockback > 0. {
                    let mut game = shared.lock().unwrap();
                    game.refresh_terrain();
                    game.advance_motion(now);
                    game.velocity[0] *= 0.6;
                    game.velocity[2] *= 0.6;
                    drop(game);
                    self.critical(id, gameplay::Delivery::SprintStopped);
                }
                if kind == gameplay::AttackKind::Knockback {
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
                        base,
                        weapon,
                    );
                } else {
                    self.sound(id, kind.sound(), source.state.position);
                    if kind == gameplay::AttackKind::Critical {
                        self.broadcast_critical(target, vec![pvp::critical(target)], true);
                    }
                }
                // `ServerPlayer.magicCrit`: to the attacker and its trackers.
                if magic > 0. {
                    self.broadcast_critical(id, vec![pvp::magic_critical(target)], true);
                }
                // `Player.attack` → `itemAttackInteraction`: the victim's
                // equipment `post_attack` effects (Thorns, `enchanted:
                // victim`) run before the attacker's own weapon effects.
                self.post_attack_thorns(target, id);
                // Fire Aspect (`post_attack` `ignite`).
                if fire > 0 {
                    self.ignite_player(target, fire);
                }
                // `Player.attack`: `postPiercingAttack()` after the hurt
                // attempt and `itemAttackInteraction`.
                self.post_piercing_attack(id, source.state, now);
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
                    self.main_changed(id, &mut game, now, old);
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
                // Mounting a `VehicleEntity`: a non-sneaking right-click
                // rides it (`startRiding` — the held item is irrelevant)
                // and resets the attack ticker
                // (`swingAndResetAttackStrength`); a forced `/ride` mount
                // does not.
                let mount = game.vehicle.is_none()
                    && !source.state.crouching
                    && self
                        .mobs
                        .entities
                        .get(&target)
                        .is_some_and(|m| m.kind.is_vehicle() && !m.passengers.contains(&id));
                if mount {
                    if let Some(m) = self.mobs.entities.get_mut(&target) {
                        m.passengers.push(id);
                    }
                    // The `SetPassengers` joins the next tick's flush.
                    self.ride_sync_pending.push((id, target));
                    game.vehicle = Some(target);
                    game.mounted_at = Some(now);
                    game.reset_charge(now);
                } else {
                    let old_main = game.inventory.main();
                    if self.mob_interact(id, target, hand, source.state, &mut game) {
                        if old_main != game.inventory.main() {
                            self.main_changed(id, &mut game, now, old_main);
                        }
                        drop(game);
                        self.inventory_sync(id);
                    }
                }
            }
            pvp::Action::Use {
                hand,
                sequence,
                rotation,
            } => {
                let index = if hand == 0 {
                    36 + game.inventory.selected as usize
                } else {
                    45
                };
                let held = game.inventory.slots[index];
                if bucket::is_bucket(held) {
                    let use_item = bucket::BucketUse {
                        slot: index,
                        sequence,
                        rotation,
                    };
                    self.use_bucket(id, &mut game, source.state, use_item);
                    return;
                }
                let mut equipped_armor = false;
                let mut flags_pkt = None;
                let mut use_snd: Option<&str> = None;
                if game.item_config.policy != gameplay::InventoryPolicy::ArenaKit
                    && let Some(slot) = held.use_equip_slot()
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
                        || game.inventory.slots.iter().any(|s| {
                            s.id() == pvp::Item::Arrow.id()
                                || s.id() == pvp::Item::TippedArrow.id()
                                || s.id() == pvp::Item::SpectralArrow.id()
                        }))
                {
                    game.active_use = Some(gameplay::ActiveUse {
                        hand,
                        item: held,
                        kind: gameplay::UseKind::DrawBow,
                        started: now,
                        finish_at: None,
                    });
                    flags_pkt = Some(pvp::living_flags(id, if hand == 1 { 0x03 } else { 0x01 }));
                } else if held.id()
                    == smolmc_protocol_777::items::item_id("minecraft:crossbow").unwrap_or(-1)
                    && (game.mode == 1
                        || game.crossbow_charged
                        || game.inventory.slots.iter().any(|s| {
                            s.id() == pvp::Item::Arrow.id()
                                || s.id() == pvp::Item::TippedArrow.id()
                                || s.id() == pvp::Item::SpectralArrow.id()
                                || s.id() == pvp::Item::FireworkRocket.id()
                        }))
                {
                    // `CrossbowItem.releaseUsing`: a charged crossbow fires on
                    // the next use press; an uncharged one starts the load.
                    if game.crossbow_charged {
                        game.crossbow_charged = false;
                        // `CrossbowItem.performShooting`: the loaded stack
                        // decides the projectile (`ChargedProjectiles`).
                        let loaded = game.crossbow_loaded.take();
                        let rocket =
                            loaded.is_some_and(|l| l.item == pvp::Item::FireworkRocket.id());
                        let payload = match loaded {
                            Some(l) if l.item == pvp::Item::TippedArrow.id() => {
                                super::entities::ArrowPayload::Poison(l.potion_kind)
                            }
                            Some(l) if l.item == pvp::Item::SpectralArrow.id() => {
                                super::entities::ArrowPayload::Spectral
                            }
                            _ => super::entities::ArrowPayload::None,
                        };
                        let bow_slot = if hand == 0 {
                            36 + game.inventory.selected as usize
                        } else {
                            45
                        };
                        // `ProjectileWeaponItem.shoot`: the wear applies
                        // per launched projectile — a rocket costs 3,
                        // Multishot launches 3 arrows, a plain arrow 1;
                        // creative takes no wear.
                        let multi_id =
                            smolmc_protocol_777::components::enchantment_id("minecraft:multishot")
                                .unwrap_or(u8::MAX);
                        let multi = game.inventory.slots[bow_slot]
                            .enchantment_level(multi_id)
                            .min(1);
                        let wear = if rocket {
                            3
                        } else if multi > 0 {
                            3
                        } else {
                            1
                        };
                        if game.mode != 1
                            && game.item_config.policy != gameplay::InventoryPolicy::ArenaKit
                        {
                            // `BowItem`/`CrossbowItem` release →
                            // `hurtAndBreak` → `processDurabilityChange`.
                            let wear = crate::enchant::process_durability(
                                game.inventory.slots[bow_slot],
                                wear,
                            );
                            game.inventory.slots[bow_slot].wear(wear);
                            game.inventory.changed();
                        }
                        // `ChargedProjectiles.clear`: the crossbow keeps
                        // the component as an empty list.
                        let mut patch = smolmc_protocol_777::components::Builder::from_patch(
                            game.inventory.slots[bow_slot].patch(),
                        );
                        if patch
                            .set(
                                smolmc_protocol_777::components::ty::CHARGED_PROJECTILES,
                                vec![0],
                            )
                            .is_ok()
                            && let Some(handle) =
                                smolmc_protocol_777::components::intern(patch.build())
                            && let Some(stack) = pvp::Item::with_components(
                                game.inventory.slots[bow_slot].id(),
                                game.inventory.slots[bow_slot].count(),
                                game.inventory.slots[bow_slot].damage(),
                                handle,
                            )
                        {
                            game.inventory.slots[bow_slot] = stack;
                            game.inventory.changed();
                        }
                        // `AbstractArrow` constructor: `getPiercingCount`
                        // reads the weapon's `piercing` level (max 4).
                        let pierce_id =
                            smolmc_protocol_777::components::enchantment_id("minecraft:piercing")
                                .unwrap_or(u8::MAX);
                        let pierce = game.inventory.slots[bow_slot]
                            .enchantment_level(pierce_id)
                            .min(4);
                        let eye_y = source.state.position[1]
                            + if source.state.crouching { 1.27 } else { 1.62 }
                            - 0.1;
                        let origin = [source.state.position[0], eye_y, source.state.position[2]];
                        let yr = f64::from(source.state.rotation[0]).to_radians();
                        let pr = f64::from(source.state.rotation[1]).to_radians();
                        let dir = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
                        // `CrossbowItem.getShootingPower`: a rocket fires at
                        // 1.6 (shot at an angle), arrows at the crossbow
                        // power 3.15 (`CrossbowItem.SHOOTING_POWER`).
                        let speed = if rocket { 1.6 } else { 3.15 };
                        let vel = [dir[0] * speed, dir[1] * speed, dir[2] * speed];
                        drop(game);
                        if rocket {
                            self.sim_spawn_rocket(
                                id,
                                origin,
                                vel,
                                loaded.map_or(0, |l| l.explosions),
                            );
                        } else {
                            // `CrossbowItem.performShooting`: a player
                            // shooter's arrow is a critical hit.
                            // `ProjectileWeaponItem.shoot`: Multishot
                            // fans the arrows ±10° around the view vector
                            // (centre, +step, -step).
                            if multi > 0 {
                                for deg in [0.0_f64, 10.0, -10.0] {
                                    let t = deg.to_radians();
                                    let v = [
                                        vel[0] * t.cos() - vel[2] * t.sin(),
                                        vel[1],
                                        vel[0] * t.sin() + vel[2] * t.cos(),
                                    ];
                                    self.sim_spawn_arrow(
                                        id, origin, v, 2.0, true, false, 0, pierce, payload, now,
                                    );
                                }
                            } else {
                                self.sim_spawn_arrow(
                                    id, origin, vel, 2.0, true, false, 0, pierce, payload, now,
                                );
                            }
                        }
                        self.sound(id, "minecraft:item.crossbow.shoot", origin);
                        self.critical(
                            id,
                            gameplay::Delivery::packets(
                                None,
                                vec![smolmc_protocol_777::play::block_ack(sequence)],
                            ),
                        );
                        return;
                    }
                    // `CrossbowItem.releaseUsing`: the load completes on
                    // release, never on a server timer — while the player
                    // keeps holding, the use (and its flag) persists.
                    game.active_use = Some(gameplay::ActiveUse {
                        hand,
                        item: held,
                        kind: gameplay::UseKind::Crossbow,
                        started: now,
                        finish_at: None,
                    });
                    // `ClientboundPlayerActionPacket`/entity flags: loading
                    // the crossbow shows the item-in-use flag to viewers,
                    // like every other use.
                    flags_pkt = Some(pvp::living_flags(id, if hand == 1 { 0x03 } else { 0x01 }));
                } else if held.id() == smolmc_protocol_777::items::item_id("minecraft:trident").unwrap_or(-1)
                    // `ItemStack.nextDamageWillBreak`: a trident one use from
                    // breaking never enters use.
                    && held.damage() < held.max_damage().saturating_sub(1)
                    // `TridentItem.use`: a Riptide trident only begins use
                    // while in water or rain (`isInWaterOrRain`).
                    && (held.enchantment_level(crate::enchant::RIPTIDE) == 0
                        || game
                            .terrain
                            .as_ref()
                            .is_some_and(|t| {
                                in_water_or_rain(t, source.state, self.env_raining())
                            }))
                {
                    // `TridentItem.use`: charge state only; the throw happens
                    // on release at `>= THROW_THRESHOLD_TIME` (10 ticks).
                    game.active_use = Some(gameplay::ActiveUse {
                        hand,
                        item: held,
                        kind: gameplay::UseKind::Trident,
                        started: now,
                        finish_at: None,
                    });
                    flags_pkt = Some(pvp::living_flags(id, if hand == 1 { 0x03 } else { 0x01 }));
                } else if held.id() == pvp::Item::Potion.id()
                    || (held.id() == pvp::Item::MilkBucket.id()
                        && game.crafting
                        && matches!(game.mode, 0..=2))
                {
                    let drink_at = now + std::time::Duration::from_millis(1600);
                    game.active_use = Some(gameplay::ActiveUse {
                        hand,
                        item: held,
                        kind: gameplay::UseKind::Eat,
                        started: now,
                        finish_at: Some(drink_at),
                    });
                    flags_pkt = Some(pvp::living_flags(id, if hand == 1 { 0x03 } else { 0x01 }));
                } else if held.id() == pvp::Item::SplashPotion.id()
                    || held.id()
                        == smolmc_protocol_777::items::item_id("minecraft:lingering_potion")
                            .unwrap_or(-1)
                    || held.id() == pvp::Item::Snowball.id()
                    || held.id() == pvp::Item::Egg.id()
                    || held.id() == pvp::Item::FireCharge.id()
                    || held.id()
                        == smolmc_protocol_777::items::item_id("minecraft:wind_charge")
                            .unwrap_or(-1)
                    || (held.id() == pvp::Item::EnderPearl.id()
                        && game
                            .ender_pearl_cooldown_until
                            .is_none_or(|until| now >= until))
                {
                    let potion_kind = game.inventory.potion_kinds[index];
                    let tkind = if held.id() == pvp::Item::EnderPearl.id() {
                        crate::replication::entities::ThrowableKind::EnderPearl
                    } else if held.id() == pvp::Item::Snowball.id() {
                        crate::replication::entities::ThrowableKind::Snowball
                    } else if held.id() == pvp::Item::Egg.id() {
                        crate::replication::entities::ThrowableKind::Egg
                    } else if held.id() == pvp::Item::SplashPotion.id() {
                        crate::replication::entities::ThrowableKind::SplashPotion(potion_kind)
                    } else if held.id()
                        == smolmc_protocol_777::items::item_id("minecraft:lingering_potion")
                            .unwrap_or(-1)
                    {
                        crate::replication::entities::ThrowableKind::LingeringPotion(potion_kind)
                    } else if held.id()
                        == smolmc_protocol_777::items::item_id("minecraft:wind_charge")
                            .unwrap_or(-1)
                    {
                        crate::replication::entities::ThrowableKind::WindCharge
                    } else {
                        crate::replication::entities::ThrowableKind::FireCharge
                    };
                    let mut own_pkts = vec![smolmc_protocol_777::play::block_ack(sequence)];
                    if game.mode == 0
                        && game.item_config.policy != gameplay::InventoryPolicy::ArenaKit
                    {
                        game.inventory.slots[index].take(1);
                        game.inventory.changed();
                        own_pkts.push(game.inventory_packet());
                        own_pkts.push(game.inventory.attributes(id));
                    }
                    if held.id() == pvp::Item::EnderPearl.id() {
                        game.ender_pearl_cooldown_until =
                            Some(now + std::time::Duration::from_secs(1));
                        own_pkts.push(pvp::cooldown("minecraft:ender_pearl", 20));
                    }
                    let bcast_equip = game.inventory.equipment(id);
                    let eye_y = source.state.position[1]
                        + if source.state.crouching { 1.27 } else { 1.62 }
                        - 0.1;
                    let origin = [source.state.position[0], eye_y, source.state.position[2]];
                    let yr = f64::from(source.state.rotation[0]).to_radians();
                    let pr = f64::from(source.state.rotation[1]).to_radians();
                    let dir = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
                    let speed = match tkind {
                        crate::replication::entities::ThrowableKind::SplashPotion(_)
                        | crate::replication::entities::ThrowableKind::LingeringPotion(_) => 0.5,
                        crate::replication::entities::ThrowableKind::FireCharge => 1.1,
                        _ => 1.5,
                    };
                    let vel = [dir[0] * speed, dir[1] * speed, dir[2] * speed];
                    drop(game);
                    self.sim_spawn_throwable(id, tkind, origin, vel, now);
                    let throw_sfx = match tkind {
                        crate::replication::entities::ThrowableKind::EnderPearl => {
                            "minecraft:entity.ender_pearl.throw"
                        }
                        crate::replication::entities::ThrowableKind::Snowball => {
                            "minecraft:entity.snowball.throw"
                        }
                        crate::replication::entities::ThrowableKind::Egg => {
                            "minecraft:entity.egg.throw"
                        }
                        crate::replication::entities::ThrowableKind::SplashPotion(_) => {
                            "minecraft:entity.splash_potion.throw"
                        }
                        crate::replication::entities::ThrowableKind::LingeringPotion(_) => {
                            "minecraft:entity.lingering_potion.throw"
                        }
                        crate::replication::entities::ThrowableKind::FireCharge => {
                            "minecraft:entity.blaze.shoot"
                        }
                        crate::replication::entities::ThrowableKind::WindCharge => {
                            "minecraft:entity.wind_charge.throw"
                        }
                    };
                    self.sound(id, throw_sfx, origin);
                    self.critical(id, gameplay::Delivery::packets(None, own_pkts));
                    self.broadcast_critical(id, vec![bcast_equip], false);
                    return;
                } else if held.id() == pvp::Item::FishingRod.id() {
                    let eye_y = source.state.position[1]
                        + if source.state.crouching { 1.27 } else { 1.62 }
                        - 0.1;
                    let origin = [source.state.position[0], eye_y, source.state.position[2]];
                    let yr = f64::from(source.state.rotation[0]).to_radians();
                    let pr = f64::from(source.state.rotation[1]).to_radians();
                    let dir = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
                    let vel = [dir[0] * 1.1, dir[1] * 1.1 + 0.1, dir[2] * 1.1];
                    drop(game);
                    let reeled = self.sim_toggle_bobber(id, origin, vel, now);
                    let mut own_pkts = vec![smolmc_protocol_777::play::block_ack(sequence)];
                    if reeled {
                        let mut g = self.members[&id].game.as_ref().unwrap().lock().unwrap();
                        if g.mode == 0
                            && g.item_config.policy != gameplay::InventoryPolicy::ArenaKit
                        {
                            // `FishingHook.retrieve` returns 5 for a hooked
                            // non-item entity; `FishingRodItem.use` applies
                            // it via `hurtAndBreak` →
                            // `processDurabilityChange` (Unbreaking).
                            let wear =
                                crate::enchant::process_durability(g.inventory.slots[index], 5);
                            g.inventory.slots[index].wear(wear);
                            g.inventory.changed();
                            own_pkts.push(g.inventory_packet());
                            own_pkts.push(g.inventory.attributes(id));
                        }
                    }
                    self.critical(id, gameplay::Delivery::packets(None, own_pkts));
                    return;
                } else if is_spear(held) {
                    // `Item.spear` / `KineticWeapon`: the use tick starts the
                    // windup; the contact conditions run while the use is
                    // held (the tick loop resolves `damageEntities`).
                    // `KineticWeapon.useSound`: the material use sound.
                    use_snd = Some(
                        if held
                            .info()
                            .is_some_and(|i| i.name.ends_with("wooden_spear"))
                        {
                            "minecraft:item.spear_wood.use"
                        } else {
                            "minecraft:item.spear.use"
                        },
                    );
                    game.active_use = Some(gameplay::ActiveUse {
                        hand,
                        item: held,
                        kind: gameplay::UseKind::Spear,
                        started: now,
                        finish_at: None,
                    });
                    flags_pkt = Some(pvp::living_flags(id, if hand == 1 { 0x03 } else { 0x01 }));
                } else if held.patch().is_some_and(|p| {
                    p.get(smolmc_protocol_777::components::ty::BLOCKS_ATTACKS)
                        .is_some()
                }) {
                    // `Item.use`: any stack with the BLOCKS_ATTACKS
                    // component starts using (72000 duration, BLOCK
                    // animation) — shields included, but the shield
                    // branch above already claimed those.
                    game.active_use = Some(gameplay::ActiveUse {
                        hand,
                        item: held,
                        kind: gameplay::UseKind::Block,
                        started: now,
                        finish_at: None,
                    });
                    flags_pkt = Some(pvp::living_flags(id, if hand == 1 { 0x03 } else { 0x01 }));
                } else if held.food_stats().is_some()
                    && game.survival
                    && (game.food < 20
                        || held.id() == pvp::Item::GoldenApple.id()
                        || held.id() == pvp::Item::EnchantedGoldenApple.id())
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
                if let Some(snd) = use_snd {
                    self.sound(id, snd, source.state.position);
                }
                self.critical(
                    id,
                    gameplay::Delivery::packets(
                        None,
                        vec![smolmc_protocol_777::play::block_ack(sequence)],
                    ),
                );
            }
            pvp::Action::Stab => {
                // `ServerGamePacketListenerImpl.handlePlayerAction` STAB.
                let main = game.inventory.main();
                if game.mode == 3 || !game.combat_enabled || !is_spear(main) {
                    return;
                }
                // `cannotAttackWithItem(item, 5)`: spears need a full charge.
                if game.below_full_charge(now, 5) {
                    return;
                }
                let creative = game.mode == 1;
                let movement = game.known_movement;
                // `PiercingWeapon.attack`: the attack damage attribute,
                // scaled by `baseDamageScaleFactor` (`onAttack` resets it).
                let damage = game.attack_damage(now);
                drop(game);
                self.stab(id, source.state, movement, creative, damage, main, now);
            }
            pvp::Action::MoveVehicle { pos, on_ground, .. } => {
                // `ServerGamePacketListenerImpl.handleMoveVehicle`: a
                // vehicle the player controls snaps to the reported
                // position and its delta becomes the player's known
                // movement (`handlePlayerKnownMovement`). LIMIT: no
                // "moved too quickly/wrongly" teleport corrections and no
                // vehicle rotation sync.
                let veh = game.vehicle;
                if game.mode == 3 || veh.is_none() {
                    return;
                }
                let veh = veh.unwrap();
                let Some(old) = self.mobs.entities.get(&veh).map(|m| m.position) else {
                    return;
                };
                let delta = [pos[0] - old[0], pos[1] - old[1], pos[2] - old[2]];
                drop(game);
                if let Some(mob) = self.mobs.entities.get_mut(&veh) {
                    mob.position = pos;
                    mob.velocity = delta;
                }
                if let Some(shared) = self.members.get(&id).and_then(|m| m.game.clone()) {
                    shared.lock().unwrap().vehicle_motion = delta;
                }
                let d4096: [i16; 3] = delta.map(|v| (v * 4096.0).round() as i16);
                let pkt = pvp::move_entity_pos(veh, d4096, on_ground);
                let mut recipients: Vec<i32> = self
                    .mobs
                    .entities
                    .get(&veh)
                    .map_or_else(Vec::new, |m| m.viewers.iter().copied().collect());
                if !recipients.contains(&id) {
                    recipients.push(id);
                }
                for pid in recipients {
                    self.critical(pid, gameplay::Delivery::packets(None, vec![pkt.clone()]));
                }
            }
            pvp::Action::Release => {
                let mut flags_pkt = None;
                let mut arrow_launch = None;
                let mut trident_launch = None;
                // `TridentItem.releaseUsing` riptide path: (level, post-push
                // velocity) — spin flag, sound and motion follow.
                let mut riptide_launch: Option<(i32, [f64; 3])> = None;
                let mut inv_changed = false;
                // `CrossbowItem.onUseTick` charge stages reached at release:
                // (Quick Charge level, middle heard, loaded).
                let mut charge_stage: Option<(u8, bool, bool)> = None;
                if let Some(active) = game.active_use.take() {
                    flags_pkt = Some(pvp::living_flags(id, 0));
                    if active.kind == gameplay::UseKind::DrawBow {
                        let t = now.saturating_duration_since(active.started).as_secs_f64();
                        let power = (((t * t + t * 2.0) / 3.0).min(1.0)) as f32;
                        if power >= 0.1 {
                            // `ProjectileWeaponItem.getProjectile`: any arrow
                            // the inventory holds.
                            let ammo_slot = game.inventory.slots.iter().position(|s| {
                                s.id() == pvp::Item::Arrow.id()
                                    || s.id() == pvp::Item::TippedArrow.id()
                                    || s.id() == pvp::Item::SpectralArrow.id()
                            });
                            if game.mode == 1 || ammo_slot.is_some() {
                                let bow_slot = if active.hand == 0 {
                                    36 + game.inventory.selected as usize
                                } else {
                                    45
                                };
                                let mut payload = super::entities::ArrowPayload::None;
                                if let Some(slot) = ammo_slot {
                                    let ammo = game.inventory.slots[slot];
                                    payload = if ammo.id() == pvp::Item::TippedArrow.id() {
                                        super::entities::ArrowPayload::Poison(
                                            game.inventory.potion_kinds[slot],
                                        )
                                    } else if ammo.id() == pvp::Item::SpectralArrow.id() {
                                        super::entities::ArrowPayload::Spectral
                                    } else {
                                        super::entities::ArrowPayload::None
                                    };
                                    if game.mode != 1 {
                                        // `ProjectileWeaponItem.useAmmo`: the
                                        // Infinity enchantment keeps only
                                        // plain arrows (`match_tool
                                        // minecraft:arrow`).
                                        let infinite = game.inventory.slots[bow_slot]
                                            .enchantments()
                                            .iter()
                                            .any(|(e, _)| *e == 16);
                                        if !(infinite && ammo.id() == pvp::Item::Arrow.id()) {
                                            game.inventory.slots[slot].take(1);
                                        }
                                    }
                                }
                                // `Enchantments.FLAME`: the `PROJECTILE_SPAWNED`
                                // `Ignite(100.0F)` effect makes every launched
                                // arrow burn (LIMIT: overrides a potion tip).
                                if game.inventory.slots[bow_slot].enchantments().iter().any(
                                    |(e, _)| {
                                        Some(*e as u8)
                                            == smolmc_protocol_777::components::enchantment_id(
                                                "flame",
                                            )
                                    },
                                ) {
                                    payload = super::entities::ArrowPayload::Flame;
                                }
                                // `ItemStack.processDurabilityChange`:
                                // creative keeps its durability; Unbreaking
                                // (`remove_binomial`) skips units.
                                if game.mode != 1
                                    && game.item_config.policy
                                        != gameplay::InventoryPolicy::ArenaKit
                                {
                                    let wear = crate::enchant::process_durability(
                                        game.inventory.slots[bow_slot],
                                        1,
                                    );
                                    game.inventory.slots[bow_slot].wear(wear);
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
                                arrow_launch = Some((origin, vel, power >= 1.0, payload, power));
                            }
                        }
                    } else if active.kind == gameplay::UseKind::Trident
                        && now.saturating_duration_since(active.started)
                            >= std::time::Duration::from_millis(500)
                    {
                        // `TridentItem.releaseUsing` at
                        // `THROW_THRESHOLD_TIME` (10 ticks): a Riptide
                        // trident spins instead of throwing — and re-checks
                        // water + the passenger state at release.
                        let riptide = active.item.enchantment_level(crate::enchant::RIPTIDE);
                        let wet = riptide > 0
                            && game.terrain.as_ref().is_some_and(|t| {
                                in_water_or_rain(t, source.state, self.env_raining())
                            });
                        if riptide > 0 {
                            if wet && game.vehicle.is_none() {
                                let hand_slot = if active.hand == 0 {
                                    36 + game.inventory.selected as usize
                                } else {
                                    45
                                };
                                if game.mode != 1
                                    && game.item_config.policy
                                        != gameplay::InventoryPolicy::ArenaKit
                                {
                                    // `hurtWithoutBreaking(1)`: wear without
                                    // consuming; `processDurabilityChange`
                                    // (Unbreaking) applies there too.
                                    let wear = crate::enchant::process_durability(
                                        game.inventory.slots[hand_slot],
                                        1,
                                    );
                                    game.inventory.slots[hand_slot].wear(wear);
                                    game.inventory.changed();
                                    inv_changed = true;
                                }
                                // `riptide.json` `trident_spin_attack_strength`:
                                // linear base 1.5, +0.75 per level above the
                                // first.
                                let strength =
                                    1.5_f32 + 0.75_f32 * (riptide.saturating_sub(1)) as f32;
                                let yr = f64::from(source.state.rotation[0]).to_radians();
                                let pr = f64::from(source.state.rotation[1]).to_radians();
                                let dir = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
                                let s = f64::from(strength);
                                // `Entity.push`: the impulse adds to the
                                // resting motion.
                                game.velocity = [
                                    game.velocity[0] + dir[0] * s,
                                    game.velocity[1] + dir[1] * s,
                                    game.velocity[2] + dir[2] * s,
                                ];
                                game.auto_spin_ticks = 20;
                                game.auto_spin_dmg = 8.0;
                                riptide_launch = Some((riptide as i32, game.velocity));
                            }
                            // A rejected release (dry land or passenger)
                            // does nothing: no wear, no spin, no sound.
                        } else {
                            let hand_slot = if active.hand == 0 {
                                36 + game.inventory.selected as usize
                            } else {
                                45
                            };
                            let mut thrown = pvp::Item::Empty;
                            if game.mode != 1
                                && game.item_config.policy != gameplay::InventoryPolicy::ArenaKit
                            {
                                thrown = game.inventory.slots[hand_slot];
                                // `TridentItem.releaseUsing`:
                                // `hurtWithoutBreaking(1)` — the throw wear
                                // the pickup stack carries back;
                                // `processDurabilityChange` (Unbreaking).
                                let wear = crate::enchant::process_durability(thrown, 1);
                                thrown.wear(wear);
                                game.inventory.slots[hand_slot].take(1);
                                game.inventory.changed();
                                inv_changed = true;
                            }
                            let eye_y = source.state.position[1]
                                + if source.state.crouching { 1.27 } else { 1.62 }
                                - 0.1;
                            let origin =
                                [source.state.position[0], eye_y, source.state.position[2]];
                            let yr = f64::from(source.state.rotation[0]).to_radians();
                            let pr = f64::from(source.state.rotation[1]).to_radians();
                            let dir = [-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos()];
                            // `TridentItem.PROJECTILE_SHOOT_POWER` (2.5F);
                            // `shootFromRotation` adds no spread (uncertainty 0).
                            let vel = [dir[0] * 2.5, dir[1] * 2.5, dir[2] * 2.5];
                            trident_launch = Some((
                                origin,
                                vel,
                                active.item.enchantment_level(crate::enchant::CHANNELING),
                                active.item.enchantment_level(crate::enchant::LOYALTY),
                                thrown,
                            ));
                        }
                    } else if active.kind == gameplay::UseKind::Crossbow {
                        // `CrossbowItem.getChargeDuration`: floor of
                        // (1.25 - 0.25 * Quick Charge level) * 20 ticks
                        // (levels 0-3); the harness clock runs 50 ms ticks.
                        let bow_slot = if active.hand == 0 {
                            36 + game.inventory.selected as usize
                        } else {
                            45
                        };
                        let held = game.inventory.slots[bow_slot];
                        let qc_id = smolmc_protocol_777::components::enchantment_id(
                            "minecraft:quick_charge",
                        )
                        .unwrap_or(u8::MAX);
                        let level = held.enchantment_level(qc_id).min(3);
                        let charge_ms = 50 * u64::from(25 - 5 * level);
                        let elapsed =
                            now.saturating_duration_since(active.started).as_millis() as u64;
                        // `CrossbowItem.releaseUsing`: `getPowerForTime >= 1`
                        // — an early release never charges.
                        if elapsed >= charge_ms {
                            // `CrossbowItem.releaseUsing`: the release completes
                            // the load — consume the held projectile (survival
                            // only), remember what the crossbow holds
                            // (`ChargedProjectiles`), and mark it charged; the
                            // next use press fires it.
                            if let Some(slot) = game.inventory.slots.iter().position(|s| {
                                s.id() == pvp::Item::Arrow.id()
                                    || s.id() == pvp::Item::TippedArrow.id()
                                    || s.id() == pvp::Item::SpectralArrow.id()
                                    || s.id() == pvp::Item::FireworkRocket.id()
                            }) {
                                let ammo = game.inventory.slots[slot];
                                game.crossbow_loaded = Some(gameplay::CrossbowLoad {
                                    item: ammo.id(),
                                    potion_kind: game.inventory.potion_kinds[slot],
                                    explosions: ammo
                                        .patch()
                                        .and_then(|p| p.firework_explosions())
                                        .unwrap_or(0)
                                        .max(0)
                                        as usize,
                                });
                                // `ChargedProjectiles.ofNonEmpty`: the
                                // loaded templates sync with the crossbow
                                // stack — `processProjectileCount` draws
                                // one extra intangible copy per Multishot
                                // level (max 1 → 3 total).
                                let multi_id = smolmc_protocol_777::components::enchantment_id(
                                    "minecraft:multishot",
                                )
                                .unwrap_or(u8::MAX);
                                let copies =
                                    2 * usize::from(held.enchantment_level(multi_id).min(1));
                                let mut value = Vec::with_capacity(5 + 6 * copies);
                                smolmc_protocol_777::encode_varint(
                                    1 + i32::try_from(copies).unwrap_or(0),
                                    &mut value,
                                );
                                for copy in 0..=copies {
                                    smolmc_protocol_777::encode_varint(
                                        i32::from(ammo.id()),
                                        &mut value,
                                    );
                                    smolmc_protocol_777::encode_varint(1, &mut value);
                                    smolmc_protocol_777::encode_varint(
                                        i32::from(copy > 0),
                                        &mut value,
                                    );
                                    smolmc_protocol_777::encode_varint(0, &mut value);
                                    if copy > 0 {
                                        smolmc_protocol_777::encode_varint(
                                            i32::from(
                                                smolmc_protocol_777::components::ty::
                                                    INTANGIBLE_PROJECTILE,
                                            ),
                                            &mut value,
                                        );
                                        // `fromCodecWithRegistries` network
                                        // form: an anonymous NBT compound —
                                        // tag kind 10 terminated by END 0.
                                        value.extend_from_slice(&[10, 0]);
                                    }
                                }
                                let mut patch =
                                    smolmc_protocol_777::components::Builder::from_patch(
                                        held.patch(),
                                    );
                                if patch
                                    .set(
                                        smolmc_protocol_777::components::ty::CHARGED_PROJECTILES,
                                        value,
                                    )
                                    .is_ok()
                                    && let Some(handle) =
                                        smolmc_protocol_777::components::intern(patch.build())
                                    && let Some(stack) = pvp::Item::with_components(
                                        held.id(),
                                        held.count(),
                                        held.damage(),
                                        handle,
                                    )
                                {
                                    game.inventory.slots[bow_slot] = stack;
                                    game.inventory.changed();
                                    inv_changed = true;
                                }
                                if game.mode != 1
                                    && game.item_config.policy
                                        != gameplay::InventoryPolicy::ArenaKit
                                {
                                    game.inventory.slots[slot].take(1);
                                    game.inventory.changed();
                                    inv_changed = true;
                                }
                            }
                            game.crossbow_charged = true;
                            charge_stage = Some((level, true, true));
                        } else if elapsed * 5 >= charge_ms {
                            // `CrossbowItem.onUseTick`: the start sound at
                            // 20% and the middle at 50% (level 0 only). The
                            // port has no per-tick charge loop, so the
                            // release evaluates the stages (the contract
                            // observes counts and parameters, not tick
                            // alignment).
                            charge_stage = Some((level, elapsed * 2 >= charge_ms, false));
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
                if let Some((level, middle, loaded)) = charge_stage {
                    // `CrossbowItem.onUseTick` / `releaseUsing`: the start
                    // sound at 20% (Quick Charge renames it), the middle at
                    // 50% (level 0 only), the end on load.
                    let pos = source.state.position;
                    let start = if level == 0 {
                        "minecraft:item.crossbow.loading_start".to_owned()
                    } else {
                        format!("minecraft:item.crossbow.quick_charge_{level}")
                    };
                    self.sound_player(id, &start, pos, 0.5, 1.0);
                    if level == 0 && middle {
                        self.sound_player(
                            id,
                            "minecraft:item.crossbow.loading_middle",
                            pos,
                            0.5,
                            1.0,
                        );
                    }
                    if loaded {
                        // `releaseUsing`: pitch `1 / (nextFloat * 0.5 + 1)
                        // + 0.2`.
                        let mut bytes = [0u8; 8];
                        let r = if openssl::rand::rand_bytes(&mut bytes).is_ok() {
                            ((i64::from_be_bytes(bytes) as u64) % 1_000_000) as f64 / 1_000_000.0
                        } else {
                            0.5
                        };
                        self.sound_player(
                            id,
                            "minecraft:item.crossbow.loading_end",
                            pos,
                            1.0,
                            1.0 / (r as f32 * 0.5 + 1.0) + 0.2,
                        );
                    }
                }
                if let Some((origin, vel, crit, payload, power)) = arrow_launch
                    && self
                        .sim_spawn_arrow(id, origin, vel, 2.0, crit, false, 0, 0, payload, now)
                        .is_some()
                {
                    // `BowItem.releaseUsing`: ARROW_SHOOT at the player's
                    // feet, pitch `1 / (nextFloat() * 0.4 + 1.2) + pow * 0.5`.
                    let mut bytes = [0u8; 8];
                    let r = if openssl::rand::rand_bytes(&mut bytes).is_ok() {
                        ((f64::from_be_bytes(bytes) as u64) % 1_000_000) as f64 / 1_000_000.0
                    } else {
                        0.5
                    };
                    let pitch = 1.0f32 / (r as f32 * 0.4 + 1.2) + power * 0.5;
                    self.sound_pitched(
                        id,
                        "minecraft:entity.arrow.shoot",
                        source.state.position,
                        pitch,
                    );
                }
                if let Some((origin, vel, channeling, loyalty, thrown)) = trident_launch {
                    // `TridentItem.releaseUsing` plays the throw sound at the
                    // trident entity (`PLAYERS`, 1, 1).
                    if let Some(trident_id) = self.sim_spawn_arrow(
                        id,
                        origin,
                        vel,
                        8.0,
                        false,
                        true,
                        loyalty,
                        0,
                        super::entities::ArrowPayload::None,
                        now,
                    ) {
                        if let Some(proj) = self.sim.arrows.get_mut(&trident_id) {
                            proj.trident_channeling = channeling;
                            proj.pickup_item = thrown;
                        }
                        let mut bytes = [0u8; 8];
                        let _ = openssl::rand::rand_bytes(&mut bytes);
                        let seed = i64::from_be_bytes(bytes);
                        self.effects(
                            id,
                            origin,
                            16.,
                            vec![pvp::sound_entity(
                                "minecraft:item.trident.throw",
                                trident_id,
                                seed,
                                7,
                                1.0,
                                1.0,
                            )],
                        );
                    }
                }
                if let Some((level, vel)) = riptide_launch {
                    // `TridentItem.releaseUsing` riptide: the spin flag to
                    // viewers (the use flag clears with the byte), the
                    // level's sound at the player (PLAYERS, 1, 1) and the
                    // push motion (`Entity.push` needsSync).
                    let mut bytes = [0u8; 8];
                    let _ = openssl::rand::rand_bytes(&mut bytes);
                    let seed = i64::from_be_bytes(bytes);
                    self.broadcast_critical(
                        id,
                        vec![
                            pvp::living_flags(id, 0x04),
                            pvp::sound_entity(
                                &format!("minecraft:item.trident.riptide_{level}"),
                                id,
                                seed,
                                7,
                                1.0,
                                1.0,
                            ),
                            pvp::velocity(id, vel),
                        ],
                        false,
                    );
                }
            }
            pvp::Action::Respawn | pvp::Action::ClientCommand => unreachable!(),
        }
    }

    /// `PiercingWeapon.attack`: every entity along the view ray between the
    /// spear's minimum and maximum range (`AttackRange(2, 4.5, 2, 6.5,
    /// 0.125)`) takes `Player.stabAttack` damage of type `spear`; a block
    /// before the minimum range stops the jab.
    #[allow(clippy::too_many_arguments)]
    fn stab(
        &mut self,
        id: i32,
        source: EntitySnapshot,
        movement: [f64; 3],
        creative: bool,
        damage: f32,
        weapon: pvp::Item,
        now: Instant,
    ) {
        let mut eye = source.position;
        eye[1] += if source.crouching { 1.27 } else { 1.62 };
        let (yaw, pitch) = (
            f64::from(source.rotation[0]).to_radians(),
            f64::from(source.rotation[1]).to_radians(),
        );
        let look = [
            -yaw.sin() * pitch.cos(),
            -pitch.sin(),
            yaw.cos() * pitch.cos(),
        ];
        let (min, max) = if creative { (2.0, 6.5) } else { (2.0, 4.5) };
        let ahead = (0..3).map(|i| movement[i] * look[i]).sum::<f64>().max(0.0);
        let from: [f64; 3] = std::array::from_fn(|i| eye[i] + look[i] * min);
        let mut reach = max + ahead;
        let blocked = self
            .members
            .get(&id)
            .and_then(|m| m.game.as_ref())
            .and_then(|g| {
                let g = g.lock().unwrap();
                g.terrain
                    .as_ref()
                    .and_then(|t| first_solid(t, eye, look, reach))
            });
        if let Some(hit) = blocked {
            if hit < min {
                return;
            }
            reach = hit;
        }
        let to: [f64; 3] = std::array::from_fn(|i| eye[i] + look[i] * reach);
        let margin = 0.125;
        let hits_box = |min_c: [f64; 3], max_c: [f64; 3]| {
            let lo = min_c.map(|v| v - margin);
            let hi = max_c.map(|v| v + margin);
            segment_hits(from, to, lo, hi)
        };
        let players: Vec<(i32, EntitySnapshot)> = self.members[&id]
            .visible
            .iter()
            .filter_map(|&t| {
                let m = self.members.get(&t)?;
                let pose = m.pending.lock().unwrap().latest;
                let p = pose.state.position;
                let h = if pose.state.crouching { 1.5 } else { 1.8 };
                (t != id
                    && pose.ready
                    && hits_box(
                        [p[0] - 0.3, p[1], p[2] - 0.3],
                        [p[0] + 0.3, p[1] + h, p[2] + 0.3],
                    ))
                .then_some((t, pose.state))
            })
            .collect();
        let mobs: Vec<i32> = self
            .mobs
            .entities
            .iter()
            .filter(|(_, m)| m.viewers.contains(&id))
            .filter(|(_, m)| {
                let (w, h) = m.kind.dims();
                let p = m.position;
                hits_box([p[0] - w, p[1], p[2] - w], [p[0] + w, p[1] + h, p[2] + w])
            })
            .map(|(&mid, _)| mid)
            .collect();
        let spear_type = crate::death::damage_type_id("spear").unwrap_or(0);
        let mut hit_any = false;
        for (target, pose) in players {
            hit_any |= self.damage_target(
                id,
                target,
                damage,
                DamageContext {
                    source,
                    target: pose,
                    damage_type: spear_type,
                    kind: gameplay::AttackKind::Strong,
                    secondary: false,
                    knockback: 0.,
                },
            );
        }
        for target in mobs {
            hit_any |= self.mob_melee(
                target,
                id,
                source,
                damage,
                spear_type,
                gameplay::AttackKind::Strong,
                0.,
            );
        }
        if hit_any {
            // `Player.itemAttackInteraction`: `Weapon(1)`.
            if let Some(shared) = self.members.get(&id).and_then(|m| m.game.clone()) {
                let breaks: Vec<Vec<u8>> = {
                    let mut g = shared.lock().unwrap();
                    if g.mode != 1 && g.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                        let cost = weapon.info().map_or(0, |i| i.attack_cost);
                        g.inventory.wear_main(cost);
                    }
                    g.add_exhaustion(0.1, now);
                    g.inventory
                        .take_broken()
                        .map(|code| pvp::entity_event(id, code))
                        .collect()
                };
                if !breaks.is_empty() {
                    self.broadcast_critical(id, breaks, true);
                }
                self.inventory_sync(id);
            }
            let wood = weapon
                .info()
                .is_some_and(|i| i.name == "minecraft:wooden_spear");
            self.sound(
                id,
                if wood {
                    "minecraft:item.spear_wood.hit"
                } else {
                    "minecraft:item.spear.hit"
                },
                source.position,
            );
        }
    }

    /// `KineticWeapon.damageEntities` via `Item.onUseTick` /
    /// `LivingEntity.updateUsingItem`: while a spear is held in use, every
    /// tick past the windup (`delayTicks` 15) the along-ray contact
    /// conditions decide `Player.stabAttack` damage / knockback / dismount.
    /// Wooden spear constants: damage `1 + floor(relative * 0.7)` within 300
    /// ticks at relative >= 4.6 b/s; knockback within 200 at >= 5.1 b/s;
    /// dismount within 100 at >= 14 b/s. Speeds are the look-vector
    /// projections of `getKnownSpeed * 20`.
    pub(super) fn sim_tick_spear_use(&mut self, now: Instant) {
        let wielders: Vec<i32> = self
            .members
            .iter()
            .filter_map(|(&pid, m)| {
                let g = m.game.as_ref()?.lock().unwrap();
                g.active_use
                    .as_ref()
                    .filter(|u| u.kind == gameplay::UseKind::Spear)
                    .map(|_| pid)
            })
            .collect();
        for id in wielders {
            self.spear_contact(id, now);
        }
    }

    fn spear_contact(&mut self, id: i32, now: Instant) {
        let Some(m) = self.members.get(&id) else {
            return;
        };
        let pose = m.pending.lock().unwrap().latest.state;
        let (started, motion) = {
            let g = m.game.as_ref().unwrap().lock().unwrap();
            let started = g.active_use.as_ref().map(|u| u.started).unwrap_or(now);
            let motion = if g.vehicle.is_some() {
                g.vehicle_motion
            } else {
                g.known_movement
            };
            (started, motion)
        };
        let visible: Vec<i32> = m.visible.iter().copied().filter(|&t| t != id).collect();
        // `LivingEntity.updateUsingItem` calls `onUseTick` once per tick
        // after the use starts, so the Nth 50 ms block past `started`
        // carries `ticksUsed = N − 1`; the windup gate is `delayTicks` 15.
        let ticks_used = now.saturating_duration_since(started).as_millis() as i64 / 50;
        let used = ticks_used.saturating_sub(1) - 15;
        if used < 0 {
            return;
        }
        let yaw = f64::from(pose.rotation[0]).to_radians();
        let pitch = f64::from(pose.rotation[1]).to_radians();
        let look = [
            -yaw.sin() * pitch.cos(),
            -pitch.sin(),
            yaw.cos() * pitch.cos(),
        ];
        let mut eye = pose.position;
        eye[1] += if pose.crouching { 1.27 } else { 1.62 };
        let (min, max) = (2.0, 4.5);
        let from: [f64; 3] = std::array::from_fn(|i| eye[i] + look[i] * min);
        let to: [f64; 3] = std::array::from_fn(|i| eye[i] + look[i] * max);
        let hits_box = |lo_c: [f64; 3], hi_c: [f64; 3]| {
            segment_hits(from, to, lo_c.map(|v| v - 0.125), hi_c.map(|v| v + 0.125))
        };
        let proj = |v: [f64; 3]| (look[0] * v[0] + look[1] * v[1] + look[2] * v[2]) * 20.0;
        let attacker_speed = proj(motion);
        let spear_type = crate::death::damage_type_id("spear").unwrap_or(0);
        let cooldown_until = |t: i32| -> bool {
            self.spear_stabbed
                .get(&(id, t))
                .is_some_and(|at| now.saturating_duration_since(*at).as_millis() < 500)
        };
        let targets: Vec<(i32, EntitySnapshot, f64)> = visible
            .iter()
            .filter(|&&t| !cooldown_until(t))
            .filter_map(|&t| {
                let tm = self.members.get(&t)?;
                let latest = tm.pending.lock().unwrap().latest;
                let p = latest.state.position;
                let h = if latest.state.crouching { 1.5 } else { 1.8 };
                if !(latest.ready
                    && hits_box(
                        [p[0] - 0.3, p[1], p[2] - 0.3],
                        [p[0] + 0.3, p[1] + h, p[2] + 0.3],
                    ))
                {
                    return None;
                }
                let tmotion = tm.game.as_ref()?.lock().unwrap().known_movement;
                Some((t, latest.state, proj(tmotion)))
            })
            .collect();
        let mut affected = false;
        for (target, tpose, target_speed) in targets {
            // `KineticWeapon.damageEntities`: `rememberStabbedEntity` guards
            // the 10-tick restab cooldown. Vanilla's head-yaw lag means the
            // first ray hit is the contact fire; SmolMC's pose turns at once,
            // so the memory lands with the deciding evaluation instead.
            let relative = (attacker_speed - target_speed).max(0.0);
            let deals_dismount = used <= 100 && attacker_speed >= 14.0;
            let deals_knockback = used <= 200 && attacker_speed >= 5.1;
            let deals_damage = used <= 300 && relative >= 4.6;
            if !(deals_dismount || deals_knockback || deals_damage) {
                continue;
            }
            self.spear_stabbed.insert((id, target), now);
            let damage_dealt = 1.0 + (relative * 0.7).floor() as f32;
            let was_hurt = if deals_damage {
                self.damage_target(
                    id,
                    target,
                    damage_dealt,
                    DamageContext {
                        source: pose,
                        target: tpose,
                        damage_type: spear_type,
                        kind: gameplay::AttackKind::Strong,
                        secondary: false,
                        // `Player.stabAttack`: `causeExtraKnockback(0.4)`
                        // rides the yaw-directed extra path when the
                        // knockback condition holds.
                        knockback: if deals_knockback { 0.4 } else { 0. },
                    },
                )
            } else {
                false
            };
            if deals_dismount {
                self.spear_dismount(target);
            }
            // The `causeExtraKnockback` motion packet travels with the hurt
            // delivery (`syncVelocity`): an unhurt victim keeps its motion.
            affected |= was_hurt || deals_knockback || deals_dismount;
        }
        if affected {
            if let Some(shared) = self.members.get(&id).and_then(|m| m.game.clone()) {
                let mut g = shared.lock().unwrap();
                if g.mode != 1 {
                    let cost = g.inventory.main().info().map_or(1, |i| i.attack_cost);
                    g.inventory.wear_main(cost);
                }
            }
            // `KineticWeapon.damageEntities`: `broadcastEntityEvent(body, 2)`.
            self.broadcast_critical(id, vec![pvp::entity_event(id, 2)], false);
        }
    }

    /// `Player.stabAttack`'s `dismounts` branch: `target.stopRiding()` for a
    /// seated victim, with the empty `SetPassengers` going to everyone
    /// tracking the vehicle.
    fn spear_dismount(&mut self, target: i32) {
        let boat = self
            .members
            .get(&target)
            .and_then(|m| m.game.as_ref())
            .and_then(|g| g.lock().unwrap().vehicle);
        let Some(boat) = boat else {
            return;
        };
        let Some(mob) = self.mobs.entities.get_mut(&boat) else {
            return;
        };
        if !mob.passengers.contains(&target) {
            return;
        }
        mob.passengers.retain(|&p| p != target);
        if let Some(shared) = self.members.get(&target).and_then(|m| m.game.clone()) {
            let mut g = shared.lock().unwrap();
            g.vehicle = None;
        }
        let pkt = pvp::set_passengers(boat, &[]);
        let mut recipients: Vec<i32> = self
            .mobs
            .entities
            .get(&boat)
            .map_or_else(Vec::new, |m| m.viewers.iter().copied().collect());
        if !recipients.contains(&target) {
            recipients.push(target);
        }
        for pid in recipients {
            self.critical(pid, gameplay::Delivery::packets(None, vec![pkt.clone()]));
        }
    }

    pub(super) fn main_changed(
        &mut self,
        id: i32,
        game: &mut gameplay::State,
        now: Instant,
        old: pvp::Item,
    ) {
        game.delayed_block.clear();
        if let Some(mining) = game.mining.take() {
            self.broadcast_critical(id, vec![pvp::block_destruction(id, mining.pos, -1)], false);
        }
        if let Some(flag) = game.cancel_use(id) {
            self.broadcast_critical(id, vec![flag], false);
        }
        // `Player.tick`: the attack ticker resets only when the held stack is
        // no longer the same item (`!ItemStack.isSameItem(last, mainHand)`);
        // a damage/count/component delta keeps the charge. The reset runs
        // AFTER the tick's `++attackStrengthTicker`, consuming the first
        // post-switch tick (`reset_charge_item_switch`, k ticks → ticker
        // k - 1); it is not the immediate `onAttack`/`handlePunch` reset.
        if old.id() != game.inventory.main().id() {
            game.reset_charge_item_switch(now);
        }
    }
}

fn eyes_in_water(terrain: &smolmc_world::collision::TerrainSnapshot, pose: EntitySnapshot) -> bool {
    let mut eye = pose.position;
    eye[1] += if pose.crouching { 1.27 } else { 1.62 };
    gameplay::fluid_surface(terrain, eye.map(|v| v.floor() as i32))
        .is_some_and(|(lava, top)| !lava && top >= eye[1])
}

/// `Entity.isInWaterOrRain`: water contact at the box, or rain under an
/// open sky. The arena is open, so the world rain level stands in for
/// the per-column `Level.precipitationAt` check (LIMIT: biome-level
/// precipitation is uniform).
fn in_water_or_rain(
    terrain: &smolmc_world::collision::TerrainSnapshot,
    pose: EntitySnapshot,
    raining: bool,
) -> bool {
    let (water, _, _) = hazard_contact(terrain, pose);
    water || (raining && super::environment::entity_in_rain(terrain, pose.position, 1.8))
}

fn hazard_contact(
    terrain: &smolmc_world::collision::TerrainSnapshot,
    pose: EntitySnapshot,
) -> (bool, bool, bool) {
    let p = pose.position;
    let height = if pose.crouching { 1.5 } else { 1.8 };
    let [water, lava] = gameplay::fluid_depths(terrain, p, 0.3, height);
    let feet = p.map(|v| v.floor() as i32);
    let body = [feet[0], (p[1] + height * 0.8).floor() as i32, feet[2]];
    (
        water > 0.0,
        lava > 0.0,
        terrain.block(feet).is_fire() || terrain.block(body).is_fire(),
    )
}

/// Block-contact hazards of `Entity.applyEffectsFromBlocks` /
/// `LivingEntity.baseTick` for one pose. LIMIT: full-cell contact only (no
/// partial shapes); magma needs `on_ground` (`getOnPosLegacy`).
#[derive(Default, Clone, Copy)]
struct BlockHazards {
    cactus: bool,
    powder_snow: bool,
    sweet_berry: bool,
    bush_age: &'static str,
    magma: bool,
    in_wall: bool,
    /// `CampfireBlock.entityInside` fire damage while standing in a lit
    /// campfire cell: 1 (campfire) or 2 (soul campfire); 0 when none.
    campfire: f32,
}

fn block_hazards(
    terrain: &smolmc_world::collision::TerrainSnapshot,
    pose: EntitySnapshot,
) -> BlockHazards {
    let p = pose.position;
    let height = if pose.crouching { 1.5 } else { 1.8 };
    let mut hz = BlockHazards::default();
    // `Entity.isInWall`: a suffocating block at the eye position.
    let mut eye = p;
    eye[1] += if pose.crouching { 1.27 } else { 1.62 };
    hz.in_wall = terrain.block(eye.map(|v| v.floor() as i32)).suffocating();
    // `MagmaBlock.stepOn`: the block underfoot while grounded.
    if pose.on_ground {
        let below = [
            p[0].floor() as i32,
            p[1].floor() as i32 - 1,
            p[2].floor() as i32,
        ];
        hz.magma = terrain.block(below).block().name == "minecraft:magma_block";
    }
    // `entityInside` cells of the player box (0.6 wide).
    let lo = [
        (p[0] - 0.3).floor() as i32,
        p[1].floor() as i32,
        (p[2] - 0.3).floor() as i32,
    ];
    let hi = [
        (p[0] + 0.3).floor() as i32,
        (p[1] + height - 1e-4).floor() as i32,
        (p[2] + 0.3).floor() as i32,
    ];
    for y in lo[1]..=hi[1] {
        for z in lo[2]..=hi[2] {
            for x in lo[0]..=hi[0] {
                let b = terrain.block([x, y, z]);
                match b.block().name {
                    "minecraft:cactus" => hz.cactus = true,
                    "minecraft:powder_snow" => hz.powder_snow = true,
                    "minecraft:sweet_berry_bush" => {
                        hz.sweet_berry = true;
                        hz.bush_age = b.property("age").unwrap_or("0");
                    }
                    // `CampfireBlock.entityInside`: lit campfires hurt for
                    // their fire damage (CAMPFIRE 1, SOUL_CAMPFIRE 2).
                    "minecraft:campfire" | "minecraft:soul_campfire" => {
                        if b.property("lit") == Some("true") {
                            let dmg = if b.block().name == "minecraft:soul_campfire" {
                                2.0
                            } else {
                                1.0
                            };
                            hz.campfire = hz.campfire.max(dmg);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    hz
}

/// `LivingEntity.canFreeze`: no `#minecraft:freeze_immune_wearables` piece
/// (the tag is the four leather armour pieces).
fn can_freeze(inv: &gameplay::Inventory) -> bool {
    static IMMUNE: std::sync::LazyLock<Vec<i32>> = std::sync::LazyLock::new(|| {
        [
            "minecraft:leather_helmet",
            "minecraft:leather_chestplate",
            "minecraft:leather_leggings",
            "minecraft:leather_boots",
        ]
        .iter()
        .filter_map(|n| smolmc_protocol_777::items::item_id(n))
        .collect()
    });
    !inv.slots[5..9].iter().any(|s| IMMUNE.contains(&s.id()))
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

fn has_nearby_water(geometry: &smolmc_world::collision::TerrainSnapshot, pos: [i32; 3]) -> bool {
    for dy in 0..=1 {
        for dx in -4..=4 {
            for dz in -4..=4 {
                let p = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                if geometry.base.bounds.contains(p) && geometry.block(p).is_water() {
                    return true;
                }
            }
        }
    }
    false
}

fn grow_oak_tree(
    geometry: &smolmc_world::collision::TerrainSnapshot,
    base: [i32; 3],
) -> Vec<([i32; 3], Material)> {
    let mut edits = Vec::new();
    let trunk_height = 5i32;
    for dy in 1..trunk_height {
        let p = [base[0], base[1] + dy, base[2]];
        if !geometry.base.bounds.contains(p) || !geometry.block(p).info().replaceable {
            return Vec::new();
        }
        edits.push((p, Material::OakLog));
    }
    for dy in 2..=trunk_height {
        let radius: i32 = if dy <= 3 { 2 } else { 1 };
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if dx == 0 && dz == 0 && dy < trunk_height {
                    continue;
                }
                if dy == trunk_height && dx.abs() == 1 && dz.abs() == 1 {
                    continue;
                }
                let p = [base[0] + dx, base[1] + dy, base[2] + dz];
                if geometry.base.bounds.contains(p) && geometry.block(p).info().replaceable {
                    edits.push((p, Material::OakLeaves));
                }
            }
        }
    }
    edits
}

/// The owner's pending `PlayerCombatEnter`/`PlayerCombatEnd` packets.
fn take_combat_packets(game: &mut gameplay::State) -> Vec<Vec<u8>> {
    let change = std::mem::take(&mut game.combat_change);
    let mut own = Vec::new();
    if let Some(duration) = change.ended {
        own.push(pvp::combat_end(duration));
    }
    if change.entered {
        own.push(pvp::combat_enter());
    }
    own
}

/// `LivingEntity.onClimbable` (`LivingEntity.java:1831-1848`): the feet
/// block is in `#minecraft:climbable` (`tags/block/climbable.json`: ladder,
/// vine, scaffolding, weeping/twisting/cave vines and their plants). A
/// critical attack requires `!onClimbable()`. LIMIT: the open-trapdoor-
/// over-ladder combo (same method) is not modelled — no row asserts it.
fn feet_climbable(terrain: &smolmc_world::collision::TerrainSnapshot, position: [f64; 3]) -> bool {
    const CLIMBABLE: [&str; 9] = [
        "minecraft:ladder",
        "minecraft:vine",
        "minecraft:scaffolding",
        "minecraft:weeping_vines",
        "minecraft:weeping_vines_plant",
        "minecraft:twisting_vines",
        "minecraft:twisting_vines_plant",
        "minecraft:cave_vines",
        "minecraft:cave_vines_plant",
    ];
    let feet = [
        position[0].floor() as i32,
        position[1].floor() as i32,
        position[2].floor() as i32,
    ];
    CLIMBABLE.contains(&terrain.block(feet).block().name)
}

/// `EntityType` registry path of a SmolMC mob (`entity.minecraft.<path>`).
pub(super) fn mob_type_name(kind: super::mobs::MobKind) -> &'static str {
    use super::mobs::MobKind;
    match kind {
        MobKind::Cow => "cow",
        MobKind::Pig => "pig",
        MobKind::Sheep => "sheep",
        MobKind::Wolf => "wolf",
        MobKind::Zombie => "zombie",
        MobKind::Husk => "husk",
        MobKind::Spider => "spider",
        MobKind::Guardian => "guardian",
        MobKind::IronGolem => "iron_golem",
        MobKind::Drowned => "drowned",
        MobKind::Vindicator => "vindicator",
        MobKind::Evoker => "evoker",
        MobKind::ElderGuardian => "elder_guardian",
        MobKind::Chicken => "chicken",
        MobKind::Parrot => "parrot",
        MobKind::WitherBoss => "wither",
        MobKind::Witch => "witch",
        MobKind::SulfurCube => "sulfur_cube",
        MobKind::Horse => "horse",
        MobKind::Llama => "llama",
        MobKind::Shulker => "shulker",
        MobKind::Goat => "goat",
        MobKind::Bee => "bee",
        MobKind::Axolotl => "axolotl",
        MobKind::Dolphin => "dolphin",
        MobKind::Warden => "warden",
        MobKind::Nautilus => "nautilus",
        MobKind::EnderDragon => "ender_dragon",
        MobKind::Stray => "stray",
        MobKind::Strider => "strider",
        MobKind::Skeleton => "skeleton",
        MobKind::Creeper => "creeper",
        MobKind::Blaze => "blaze",
        MobKind::WitherSkeleton => "wither_skeleton",
        MobKind::ArmorStand => "armor_stand",
        MobKind::ItemFrame => "item_frame",
        MobKind::GlowItemFrame => "glow_item_frame",
        MobKind::Painting => "painting",
        MobKind::LeashKnot => "leash_knot",
        MobKind::OakBoat => "oak_boat",
        MobKind::Minecart => "minecart",
    }
}

/// A `piercing_weapon` item (the spears).
fn is_spear(item: pvp::Item) -> bool {
    item.info().is_some_and(|i| i.name.ends_with("_spear"))
}

/// SmolMC potion kind from a stack's `minecraft:potion_contents` component
/// (`Optional<Holder<Potion>>`: present flag + synced registry index);
/// 0 (no effects) when absent, empty or an unknown potion.
fn potion_kind_from_item(item: pvp::Item) -> u8 {
    let Some(ty) = smolmc_protocol_777::components::type_id("potion_contents") else {
        return 0;
    };
    let Some(payload) = item.patch().and_then(|p| p.get(ty)) else {
        return 0;
    };
    let mut r = smolmc_protocol_777::Reader::new(payload);
    let Ok(true) = r.boolean() else {
        return 0;
    };
    let Ok(id) = r.varint() else {
        return 0;
    };
    u32::try_from(id)
        .ok()
        .and_then(crate::effects::potion_kind_from_registry)
        .unwrap_or(0)
}

/// Distance along `dir` (unit) from `from` to the first block collision box,
/// sampled every 1/32 block, within `reach`.
fn first_solid(
    terrain: &smolmc_world::collision::TerrainSnapshot,
    from: [f64; 3],
    dir: [f64; 3],
    reach: f64,
) -> Option<f64> {
    let steps = (reach * 32.0).ceil() as u32;
    (0..=steps).find_map(|step| {
        let d = reach * f64::from(step) / f64::from(steps.max(1));
        let p: [f64; 3] = std::array::from_fn(|i| from[i] + dir[i] * d);
        let cell = p.map(|v| v.floor() as i32);
        let inside: [f64; 3] = std::array::from_fn(|i| p[i] - f64::from(cell[i]));
        terrain
            .block(cell)
            .boxes()
            .iter()
            .any(|b| (0..3).all(|i| (b[i]..b[i + 3]).contains(&inside[i])))
            .then_some(d)
    })
}

/// `AABB.clip` or `AABB.contains(from)` for the segment `from`..`to`.
fn segment_hits(from: [f64; 3], to: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> bool {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for i in 0..3 {
        let d = to[i] - from[i];
        if d.abs() < 1e-12 {
            if from[i] < lo[i] || from[i] > hi[i] {
                return false;
            }
            continue;
        }
        let (a, b) = ((lo[i] - from[i]) / d, (hi[i] - from[i]) / d);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return false;
        }
    }
    true
}
