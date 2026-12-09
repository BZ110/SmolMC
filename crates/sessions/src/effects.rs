//! Bounded zero-idle status effects, potion presets, and modifier calculations.
use smolmc_protocol_777::{pvp, ui};
use std::time::Duration;
use tokio::time::Instant;

pub const MAX_EFFECTS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EffectKind {
    Speed,
    Slowness,
    Strength,
    InstantHealth,
    InstantDamage,
    Regeneration,
    Resistance,
    FireResistance,
    WaterBreathing,
    Invisibility,
    Hunger,
    Weakness,
    Poison,
    Wither,
    Absorption,
    Saturation,
}

impl EffectKind {
    pub const fn id(self) -> i32 {
        match self {
            Self::Speed => pvp::EFFECT_SPEED,
            Self::Slowness => pvp::EFFECT_SLOWNESS,
            Self::Strength => pvp::EFFECT_STRENGTH,
            Self::InstantHealth => pvp::EFFECT_INSTANT_HEALTH,
            Self::InstantDamage => pvp::EFFECT_INSTANT_DAMAGE,
            Self::Regeneration => pvp::EFFECT_REGENERATION,
            Self::Resistance => pvp::EFFECT_RESISTANCE,
            Self::FireResistance => pvp::EFFECT_FIRE_RESISTANCE,
            Self::WaterBreathing => pvp::EFFECT_WATER_BREATHING,
            Self::Invisibility => pvp::EFFECT_INVISIBILITY,
            Self::Hunger => pvp::EFFECT_HUNGER,
            Self::Weakness => pvp::EFFECT_WEAKNESS,
            Self::Poison => pvp::EFFECT_POISON,
            Self::Wither => pvp::EFFECT_WITHER,
            Self::Absorption => pvp::EFFECT_ABSORPTION,
            Self::Saturation => pvp::EFFECT_SATURATION,
        }
    }

    pub const fn from_id(id: i32) -> Option<Self> {
        match id {
            pvp::EFFECT_SPEED => Some(Self::Speed),
            pvp::EFFECT_SLOWNESS => Some(Self::Slowness),
            pvp::EFFECT_STRENGTH => Some(Self::Strength),
            pvp::EFFECT_INSTANT_HEALTH => Some(Self::InstantHealth),
            pvp::EFFECT_INSTANT_DAMAGE => Some(Self::InstantDamage),
            pvp::EFFECT_REGENERATION => Some(Self::Regeneration),
            pvp::EFFECT_RESISTANCE => Some(Self::Resistance),
            pvp::EFFECT_FIRE_RESISTANCE => Some(Self::FireResistance),
            pvp::EFFECT_WATER_BREATHING => Some(Self::WaterBreathing),
            pvp::EFFECT_INVISIBILITY => Some(Self::Invisibility),
            pvp::EFFECT_HUNGER => Some(Self::Hunger),
            pvp::EFFECT_WEAKNESS => Some(Self::Weakness),
            pvp::EFFECT_POISON => Some(Self::Poison),
            pvp::EFFECT_WITHER => Some(Self::Wither),
            pvp::EFFECT_ABSORPTION => Some(Self::Absorption),
            pvp::EFFECT_SATURATION => Some(Self::Saturation),
            _ => None,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let stripped = name.strip_prefix("minecraft:").unwrap_or(name);
        match stripped {
            "speed" => Some(Self::Speed),
            "slowness" => Some(Self::Slowness),
            "strength" => Some(Self::Strength),
            "instant_health" | "healing" => Some(Self::InstantHealth),
            "instant_damage" | "harming" => Some(Self::InstantDamage),
            "regeneration" => Some(Self::Regeneration),
            "resistance" => Some(Self::Resistance),
            "fire_resistance" => Some(Self::FireResistance),
            "water_breathing" => Some(Self::WaterBreathing),
            "invisibility" => Some(Self::Invisibility),
            "hunger" => Some(Self::Hunger),
            "weakness" => Some(Self::Weakness),
            "poison" => Some(Self::Poison),
            "wither" => Some(Self::Wither),
            "absorption" => Some(Self::Absorption),
            "saturation" => Some(Self::Saturation),
            _ => None,
        }
    }

    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::Speed => "speed",
            Self::Slowness => "slowness",
            Self::Strength => "strength",
            Self::InstantHealth => "instant_health",
            Self::InstantDamage => "instant_damage",
            Self::Regeneration => "regeneration",
            Self::Resistance => "resistance",
            Self::FireResistance => "fire_resistance",
            Self::WaterBreathing => "water_breathing",
            Self::Invisibility => "invisibility",
            Self::Hunger => "hunger",
            Self::Weakness => "weakness",
            Self::Poison => "poison",
            Self::Wither => "wither",
            Self::Absorption => "absorption",
            Self::Saturation => "saturation",
        }
    }

    pub const fn is_instant(self) -> bool {
        matches!(self, Self::InstantHealth | Self::InstantDamage)
    }

    pub fn interval(self, amplifier: u8) -> Option<Duration> {
        let ticks = match self {
            Self::Regeneration => u64::from((50u16 >> amplifier.min(5)).max(1)),
            Self::Poison => u64::from((25u16 >> amplifier.min(4)).max(1)),
            Self::Wither => u64::from((40u16 >> amplifier.min(4)).max(1)),
            Self::Hunger | Self::Saturation => 20,
            _ => return None,
        };
        Some(Duration::from_millis(ticks * 50))
    }
}

#[derive(Clone, Debug)]
pub struct ActiveEffect {
    pub kind: EffectKind,
    pub amplifier: u8,
    pub expires_at: Instant,
    pub next_tick_at: Option<Instant>,
    pub show_particles: bool,
    pub show_icon: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct EffectSpec {
    pub kind: EffectKind,
    pub amplifier: u8,
    pub duration_ticks: i32,
}

#[derive(Default)]
pub struct ApplyResult {
    pub packet: Option<Vec<u8>>,
    pub instant_heal: f32,
    pub instant_damage: f32,
    pub speed_changed: bool,
    pub absorption_changed: bool,
    pub invis_changed: bool,
}

#[derive(Default)]
pub struct EffectTick {
    pub expired_ids: Vec<i32>,
    pub heal: f32,
    pub poison_damage: f32,
    pub wither_damage: f32,
    pub exhaustion: f32,
    pub saturation_food: i32,
    pub speed_changed: bool,
    pub absorption_changed: bool,
    pub invis_changed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ActiveEffects {
    pub entries: Vec<ActiveEffect>,
    pub absorption: f32,
}

impl ActiveEffects {
    pub fn next_due(&self) -> Option<Instant> {
        self.entries
            .iter()
            .flat_map(|e| std::iter::once(e.expires_at).chain(e.next_tick_at))
            .min()
    }

    pub fn amplifier(&self, kind: EffectKind) -> Option<u8> {
        self.entries
            .iter()
            .find(|e| e.kind == kind)
            .map(|e| e.amplifier)
    }

    pub fn has(&self, kind: EffectKind) -> bool {
        self.entries.iter().any(|e| e.kind == kind)
    }

    pub fn is_invisible(&self) -> bool {
        self.has(EffectKind::Invisibility)
    }

    pub fn has_fire_resistance(&self) -> bool {
        self.has(EffectKind::FireResistance)
    }

    pub fn has_water_breathing(&self) -> bool {
        self.has(EffectKind::WaterBreathing)
    }

    pub fn speed_attribute(&self) -> f64 {
        let mut mul = 1.0_f64;
        if let Some(amp) = self.amplifier(EffectKind::Speed) {
            mul += 0.2 * (f64::from(amp) + 1.0);
        }
        if let Some(amp) = self.amplifier(EffectKind::Slowness) {
            mul = (mul - 0.15 * (f64::from(amp) + 1.0)).max(0.05);
        }
        0.1 * mul
    }

    pub fn melee_bonus(&self) -> f32 {
        let mut bonus = 0.0_f32;
        if let Some(amp) = self.amplifier(EffectKind::Strength) {
            bonus += 3.0 * (f32::from(amp) + 1.0);
        }
        if let Some(amp) = self.amplifier(EffectKind::Weakness) {
            bonus -= 4.0 * (f32::from(amp) + 1.0);
        }
        bonus
    }

    /// `LivingEntity.getDamageAfterMagicAbsorb` Resistance step, in
    /// vanilla's float order: `max(damage * (25 - 5 * (amp + 1)) / 25, 0)`.
    pub fn after_resistance(&self, damage: f32) -> f32 {
        if let Some(amp) = self.amplifier(EffectKind::Resistance) {
            let absorb = 25 - (i32::from(amp) + 1) * 5;
            (damage * absorb as f32 / 25.0).max(0.0)
        } else {
            damage
        }
    }

    pub fn apply(
        &mut self,
        entity_id: i32,
        kind: EffectKind,
        amplifier: u8,
        duration_ticks: i32,
        now: Instant,
    ) -> ApplyResult {
        let mut out = ApplyResult::default();
        if kind.is_instant() {
            let mult = 1u32 << u32::from(amplifier.min(4));
            match kind {
                EffectKind::InstantHealth => out.instant_heal = 4.0 * (mult as f32),
                EffectKind::InstantDamage => out.instant_damage = 6.0 * (mult as f32),
                _ => {}
            }
            return out;
        }
        if duration_ticks <= 0 {
            return out;
        }
        let duration = Duration::from_millis((duration_ticks as u64) * 50);
        let expires_at = now + duration;
        let next_tick_at = kind.interval(amplifier).map(|iv| now + iv);
        let prev_speed = self.speed_attribute();
        let prev_invis = self.is_invisible();

        if let Some(existing) = self.entries.iter_mut().find(|e| e.kind == kind) {
            if amplifier < existing.amplifier
                || (amplifier == existing.amplifier && expires_at <= existing.expires_at)
            {
                return out;
            }
            existing.amplifier = amplifier;
            existing.expires_at = expires_at;
            existing.next_tick_at = next_tick_at;
        } else {
            if self.entries.len() >= MAX_EFFECTS {
                return out;
            }
            self.entries.push(ActiveEffect {
                kind,
                amplifier,
                expires_at,
                next_tick_at,
                show_particles: true,
                show_icon: true,
            });
        }

        if kind == EffectKind::Absorption {
            let target = 4.0 * (f32::from(amplifier) + 1.0);
            if target > self.absorption {
                self.absorption = target;
                out.absorption_changed = true;
            }
        }
        out.speed_changed = (self.speed_attribute() - prev_speed).abs() > 1.0e-9;
        out.invis_changed = self.is_invisible() != prev_invis;
        // flags bit 0x02 = showParticles, 0x04 = showIcon
        out.packet = Some(ui::update_mob_effect(
            entity_id,
            kind.id(),
            i32::from(amplifier),
            duration_ticks,
            0x06,
        ));
        out
    }

    pub fn clear(&mut self) -> Vec<i32> {
        let ids: Vec<i32> = self.entries.iter().map(|e| e.kind.id()).collect();
        self.entries.clear();
        self.absorption = 0.0;
        ids
    }

    pub fn remove(&mut self, kind: EffectKind) -> bool {
        let len_before = self.entries.len();
        self.entries.retain(|e| e.kind != kind);
        if kind == EffectKind::Absorption {
            self.absorption = 0.0;
        }
        self.entries.len() < len_before
    }

    pub fn snapshot(&self, now: Instant) -> Vec<(i32, u8, i32)> {
        self.entries
            .iter()
            .filter(|e| e.expires_at > now)
            .map(|e| {
                (
                    e.kind.id(),
                    e.amplifier,
                    Self::remaining_ticks(e, now).min(72_000),
                )
            })
            .collect()
    }

    pub fn restore(
        &mut self,
        entity_id: i32,
        list: &[(i32, u8, i32)],
        now: Instant,
    ) -> Vec<Vec<u8>> {
        self.entries.clear();
        self.absorption = 0.0;
        let mut packets = Vec::new();
        for &(id, amp, ticks) in list {
            if ticks > 0
                && let Some(kind) = EffectKind::from_id(id)
            {
                let res = self.apply(entity_id, kind, amp.min(10), ticks.min(72_000), now);
                if let Some(pkt) = res.packet {
                    packets.push(pkt);
                }
            }
        }
        packets
    }

    pub fn tick(&mut self, now: Instant) -> EffectTick {
        let mut out = EffectTick::default();
        let prev_speed = self.speed_attribute();
        let prev_invis = self.is_invisible();

        let mut i = 0;
        while i < self.entries.len() {
            if now >= self.entries[i].expires_at {
                let removed = self.entries.remove(i);
                out.expired_ids.push(removed.kind.id());
                if removed.kind == EffectKind::Absorption && self.absorption > 0.0 {
                    self.absorption = 0.0;
                    out.absorption_changed = true;
                }
                continue;
            }
            if let Some(due) = self.entries[i].next_tick_at
                && now >= due
            {
                let kind = self.entries[i].kind;
                let amp = self.entries[i].amplifier;
                if let Some(iv) = kind.interval(amp) {
                    self.entries[i].next_tick_at = Some(now + iv);
                }
                match kind {
                    EffectKind::Regeneration => out.heal += 1.0,
                    EffectKind::Poison => out.poison_damage += 1.0,
                    EffectKind::Wither => out.wither_damage += 1.0,
                    EffectKind::Hunger => out.exhaustion += 0.1 * (f32::from(amp) + 1.0),
                    EffectKind::Saturation => out.saturation_food += i32::from(amp) + 1,
                    _ => {}
                }
            }
            i += 1;
        }

        out.speed_changed = (self.speed_attribute() - prev_speed).abs() > 1.0e-9;
        out.invis_changed = self.is_invisible() != prev_invis;
        out
    }

    pub fn remaining_ticks(effect: &ActiveEffect, now: Instant) -> i32 {
        let ms = effect.expires_at.saturating_duration_since(now).as_millis();
        ms.div_ceil(50).min(i32::MAX as u128) as i32
    }
}

/// Maps a compact `u8` potion kind tag (stored in sidecar inventory slots, default `0`)
/// to its Vanilla effect preset.
pub fn potion_effects(kind: u8) -> &'static [EffectSpec] {
    match kind {
        1 => &[EffectSpec {
            kind: EffectKind::Speed,
            amplifier: 0,
            duration_ticks: 3600,
        }],
        2 => &[EffectSpec {
            kind: EffectKind::Regeneration,
            amplifier: 0,
            duration_ticks: 900,
        }],
        3 => &[EffectSpec {
            kind: EffectKind::Strength,
            amplifier: 0,
            duration_ticks: 3600,
        }],
        4 => &[EffectSpec {
            kind: EffectKind::FireResistance,
            amplifier: 0,
            duration_ticks: 3600,
        }],
        5 => &[EffectSpec {
            kind: EffectKind::Poison,
            amplifier: 0,
            duration_ticks: 900,
        }],
        6 => &[EffectSpec {
            kind: EffectKind::InstantDamage,
            amplifier: 0,
            duration_ticks: 1,
        }],
        _ => &[EffectSpec {
            kind: EffectKind::InstantHealth,
            amplifier: 1,
            duration_ticks: 1,
        }],
    }
}

pub fn potion_kind_from_name(name: &str) -> Option<u8> {
    match name {
        "healing" | "instant_health" | "health" => Some(0),
        "speed" | "swiftness" => Some(1),
        "regeneration" | "regen" => Some(2),
        "strength" => Some(3),
        "fire_resistance" => Some(4),
        "poison" => Some(5),
        "harming" | "instant_damage" => Some(6),
        _ => None,
    }
}
