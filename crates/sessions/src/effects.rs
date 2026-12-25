//! Bounded zero-idle status effects, potion presets, and modifier calculations.
//!
//! Vanilla model (`world/effect/MobEffectInstance.java`, `MobEffects.java`,
//! `LivingEntity.addEffect`/`tickEffects`): each active effect has an
//! amplifier, a remaining duration in ticks (or infinite) and a chain of
//! hidden weaker-but-longer instances. Durations are kept as absolute
//! deadlines, so an idle player schedules exactly one wake-up (the earliest
//! periodic tick or expiry) and nothing runs in between.
use smolmc_protocol_777::ui;
use std::time::Duration;
use tokio::time::Instant;

pub const MAX_EFFECTS: usize = 16;
/// Hidden instances kept below one active effect (`MobEffectInstance.hiddenEffect`).
const MAX_HIDDEN: usize = 4;
const TICK: Duration = Duration::from_millis(50);
/// Stand-in deadline for an infinite (`-1`) duration.
const INFINITE: Duration = Duration::from_secs(365 * 24 * 3600);

/// `ClientboundUpdateMobEffectPacket` flags (`ambient 1, visible 2, icon 4,
/// blend 8`; `ClientboundUpdateMobEffectPacket.java:16-19`).
const FLAG_AMBIENT: u8 = 0x01;
const FLAG_VISIBLE: u8 = 0x02;
const FLAG_SHOW_ICON: u8 = 0x04;
const FLAG_BLEND: u8 = 0x08;

/// `MobEffects` in registry order: the discriminant is the protocol id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EffectKind {
    Speed,
    Slowness,
    Haste,
    MiningFatigue,
    Strength,
    InstantHealth,
    InstantDamage,
    JumpBoost,
    Nausea,
    Regeneration,
    Resistance,
    FireResistance,
    WaterBreathing,
    Invisibility,
    Blindness,
    NightVision,
    Hunger,
    Weakness,
    Poison,
    Wither,
    HealthBoost,
    Absorption,
    Saturation,
    Glowing,
    Levitation,
    Luck,
    Unluck,
    SlowFalling,
    ConduitPower,
    DolphinsGrace,
    BadOmen,
    HeroOfTheVillage,
    Darkness,
    TrialOmen,
    RaidOmen,
    WindCharged,
    Weaving,
    Oozing,
    Infested,
    BreathOfTheNautilus,
}

const ALL: [EffectKind; 40] = {
    use EffectKind::*;
    [
        Speed,
        Slowness,
        Haste,
        MiningFatigue,
        Strength,
        InstantHealth,
        InstantDamage,
        JumpBoost,
        Nausea,
        Regeneration,
        Resistance,
        FireResistance,
        WaterBreathing,
        Invisibility,
        Blindness,
        NightVision,
        Hunger,
        Weakness,
        Poison,
        Wither,
        HealthBoost,
        Absorption,
        Saturation,
        Glowing,
        Levitation,
        Luck,
        Unluck,
        SlowFalling,
        ConduitPower,
        DolphinsGrace,
        BadOmen,
        HeroOfTheVillage,
        Darkness,
        TrialOmen,
        RaidOmen,
        WindCharged,
        Weaving,
        Oozing,
        Infested,
        BreathOfTheNautilus,
    ]
};

const NAMES: [&str; 40] = [
    "speed",
    "slowness",
    "haste",
    "mining_fatigue",
    "strength",
    "instant_health",
    "instant_damage",
    "jump_boost",
    "nausea",
    "regeneration",
    "resistance",
    "fire_resistance",
    "water_breathing",
    "invisibility",
    "blindness",
    "night_vision",
    "hunger",
    "weakness",
    "poison",
    "wither",
    "health_boost",
    "absorption",
    "saturation",
    "glowing",
    "levitation",
    "luck",
    "unluck",
    "slow_falling",
    "conduit_power",
    "dolphins_grace",
    "bad_omen",
    "hero_of_the_village",
    "darkness",
    "trial_omen",
    "raid_omen",
    "wind_charged",
    "weaving",
    "oozing",
    "infested",
    "breath_of_the_nautilus",
];

/// `MobEffect` colours in registry order (`MobEffects`).
const COLORS: [u32; 40] = [
    3402751, 9154528, 14270531, 4866583, 16762624, 16262179, 11101546, 16646020, 5578058, 13458603,
    9520880, 16750848, 10017472, 16185078, 2039587, 12779366, 5797459, 4738376, 8889187, 7561558,
    16284963, 2445989, 16262179, 9740385, 13565951, 5882118, 12624973, 15978425, 1950417, 8954814,
    745784, 4521796, 2696993, 1484454, 14565464, 12438015, 7891290, 10092451, 9214860, 65518,
];

/// When an effect's `applyEffectTick` runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cadence {
    /// Never (attribute or flag effects).
    None,
    /// `base >> amplifier` ticks of remaining duration (`0` = every tick).
    Shifted(i32),
    /// Every tick while the remaining duration is at least 1
    /// (`InstantaneousMobEffect`; `HungerMobEffect`/`SaturationMobEffect`
    /// apply every tick too).
    EveryTick,
}

impl EffectKind {
    pub const fn id(self) -> i32 {
        self as i32
    }

    pub fn from_id(id: i32) -> Option<Self> {
        usize::try_from(id).ok().and_then(|i| ALL.get(i).copied())
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let stripped = name.strip_prefix("minecraft:").unwrap_or(name);
        match stripped {
            "healing" => Some(Self::InstantHealth),
            "harming" => Some(Self::InstantDamage),
            _ => NAMES.iter().position(|n| *n == stripped).map(|i| ALL[i]),
        }
    }

    pub const fn wire_name(self) -> &'static str {
        NAMES[self as usize]
    }

    pub const fn is_instant(self) -> bool {
        matches!(self, Self::InstantHealth | Self::InstantDamage)
    }

    const fn cadence(self) -> Cadence {
        match self {
            Self::Regeneration => Cadence::Shifted(50),
            Self::Poison => Cadence::Shifted(25),
            Self::Wither => Cadence::Shifted(40),
            Self::InstantHealth | Self::InstantDamage => Cadence::EveryTick,
            Self::Hunger | Self::Saturation => Cadence::EveryTick,
            _ => Cadence::None,
        }
    }

    /// Periodic interval in ticks: Java's `base >> amplifier` (the shift
    /// distance is masked to 5 bits), `Some(0)` for every tick.
    pub fn interval_ticks(self, amplifier: u8) -> Option<u32> {
        match self.cadence() {
            Cadence::Shifted(base) => Some(base.wrapping_shr(u32::from(amplifier)).max(0) as u32),
            Cadence::EveryTick => Some(0),
            Cadence::None => None,
        }
    }

    /// `HealOrHarmMobEffect`: heal `max(4 << amp, 0)`, harm `6 << amp`
    /// (Java int shifts, so large amplifiers wrap).
    pub fn instant_amounts(self, amplifier: u8) -> (f32, f32) {
        let amp = u32::from(amplifier);
        match self {
            Self::InstantHealth => (4i32.wrapping_shl(amp).max(0) as f32, 0.0),
            Self::InstantDamage => (0.0, 6i32.wrapping_shl(amp) as f32),
            _ => (0.0, 0.0),
        }
    }
}

/// A hidden instance under an active effect.
#[derive(Clone, Copy, Debug)]
pub struct HiddenEffect {
    pub amplifier: u8,
    pub expires_at: Instant,
    pub infinite: bool,
}

#[derive(Clone, Debug)]
pub struct ActiveEffect {
    pub kind: EffectKind,
    pub amplifier: u8,
    pub expires_at: Instant,
    pub infinite: bool,
    pub next_tick_at: Option<Instant>,
    /// `LivingEntity.tickEffects` (`LivingEntity.java:885-887`): the earliest
    /// instant at which the post-decrement remaining duration is a positive
    /// multiple of 600 and the instance is re-sent (`onEffectUpdated(effect,
    /// false, null)` — no attribute refresh). `None` while no such boundary
    /// lies in the instance's remaining life; infinite instances never
    /// resync (duration stays -1 and `-1 % 600 != 0`).
    pub resync_at: Option<Instant>,
    pub show_particles: bool,
    pub show_icon: bool,
    /// `MobEffectInstance.ambient` (`MobEffectInstance.java:39`): drives the
    /// UpdateMobEffect ambient flag and `DATA_EFFECT_AMBIENCE_ID`.
    pub ambient: bool,
    /// Weaker but longer instances, most recent first.
    pub hidden: Vec<HiddenEffect>,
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
    pub speed_changed: bool,
    pub absorption_changed: bool,
    pub invis_changed: bool,
    pub flags_changed: bool,
    pub health_boost_changed: bool,
    /// The set of effects changed (`effectsDirty`): resend the particles.
    pub particles_changed: bool,
}

#[derive(Default)]
pub struct EffectTick {
    pub expired_ids: Vec<i32>,
    /// `onEffectUpdated` packets: hidden-instance downgrades and the
    /// 600-boundary duration resync (`LivingEntity.java:885-887`).
    pub updated: Vec<Vec<u8>>,
    pub heal: f32,
    pub poison_damage: f32,
    pub wither_damage: f32,
    /// Instant Damage ticks (`6 << amp`, possibly negative or zero).
    pub harm: Vec<f32>,
    pub exhaustion: f32,
    pub saturation_food: i32,
    pub speed_changed: bool,
    pub absorption_changed: bool,
    pub invis_changed: bool,
    pub flags_changed: bool,
    pub health_boost_changed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ActiveEffects {
    pub entries: Vec<ActiveEffect>,
    pub absorption: f32,
}

fn ticks(n: u32) -> Duration {
    TICK * n
}

/// `MobEffectInstance.isShorterDurationThan`.
fn shorter(a_infinite: bool, a_left: i64, b_infinite: bool, b_left: i64) -> bool {
    !a_infinite && (a_left < b_left || b_infinite)
}

fn left_ticks(expires_at: Instant, now: Instant) -> i64 {
    expires_at
        .saturating_duration_since(now)
        .as_millis()
        .div_ceil(50)
        .min(i64::MAX as u128) as i64
}

impl ActiveEffects {
    pub fn next_due(&self) -> Option<Instant> {
        self.entries
            .iter()
            .flat_map(|e| {
                (!e.infinite || !e.hidden.is_empty())
                    .then_some(e.expires_at)
                    .into_iter()
                    .chain(e.next_tick_at)
                    .chain(e.resync_at)
            })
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

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn is_invisible(&self) -> bool {
        self.has(EffectKind::Invisibility)
    }

    pub fn is_glowing(&self) -> bool {
        self.has(EffectKind::Glowing)
    }

    pub fn has_fire_resistance(&self) -> bool {
        self.has(EffectKind::FireResistance)
    }

    pub fn has_water_breathing(&self) -> bool {
        self.has(EffectKind::WaterBreathing)
    }

    /// `LivingEntity.travel`: Slow Falling and Levitation reset the fall
    /// distance every tick.
    pub fn resets_fall_distance(&self) -> bool {
        self.has(EffectKind::SlowFalling) || self.has(EffectKind::Levitation)
    }

    /// `Attributes.SAFE_FALL_DISTANCE`: base 3.0 plus Jump Boost's ADD_VALUE
    /// `1.0 × (amp + 1)` (`MobEffects.java:16-42` JUMP_BOOST registration;
    /// `LivingEntity.calculateFallDamage` subtracts the attribute value).
    pub fn safe_fall_distance(&self) -> f64 {
        let mut safe = 3.0_f64;
        if let Some(amp) = self.amplifier(EffectKind::JumpBoost) {
            safe += 1.0 * (f64::from(amp) + 1.0);
        }
        safe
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

    /// `Attributes.ATTACK_SPEED` `ADD_MULTIPLIED_TOTAL` factor from Haste
    /// (`+0.1 × (amp + 1)`) and Mining Fatigue (`-0.1 × (amp + 1)`).
    pub fn attack_speed_factor(&self) -> f64 {
        let step = 0.10000000149011612_f64;
        let mut factor = 1.0_f64;
        if let Some(amp) = self.amplifier(EffectKind::Haste) {
            factor *= 1.0 + step * (f64::from(amp) + 1.0);
        }
        if let Some(amp) = self.amplifier(EffectKind::MiningFatigue) {
            factor *= 1.0 - step * (f64::from(amp) + 1.0);
        }
        factor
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

    /// `Attributes.MAX_HEALTH` bonus from Health Boost (`+4 × (amp + 1)`).
    pub fn health_boost(&self) -> f32 {
        self.amplifier(EffectKind::HealthBoost)
            .map_or(0.0, |amp| 4.0 * (f32::from(amp) + 1.0))
    }

    /// `Attributes.MAX_ABSORPTION` from the active Absorption effect.
    pub fn max_absorption(&self) -> f32 {
        self.amplifier(EffectKind::Absorption)
            .map_or(0.0, |amp| 4.0 * (f32::from(amp) + 1.0))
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

    /// `LivingEntity.setAbsorptionAmount` clamps to `[0, max_absorption]`.
    /// Returns whether the amount changed.
    fn clamp_absorption(&mut self) -> bool {
        let clamped = self.absorption.clamp(0.0, self.max_absorption());
        let changed = clamped != self.absorption;
        self.absorption = clamped;
        changed
    }

    /// Called after damage reduced the absorption amount: an Absorption
    /// effect whose amount reached 0 is removed on the current tick's effect
    /// pass (`AbsorptionMobEffect.applyEffectTick` returns false; vanilla
    /// processes the landing packet's damage before `doTick`'s `tickEffects`
    /// inside the same server tick — `MinecraftServer.processPacketsAndTick`
    /// `:1101` → `tickConnection` → `ServerPlayer.doTick` — so the removal
    /// shares the damage tick). The deadline is the damage instant, already
    /// due, so the next effect pass (same tick window) removes it.
    pub fn absorption_spent(&mut self, now: Instant) {
        if self.absorption <= 0.0
            && let Some(e) = self
                .entries
                .iter_mut()
                .find(|e| e.kind == EffectKind::Absorption)
        {
            e.next_tick_at = Some(now);
        }
    }

    /// First periodic tick for `entry` as seen from `now`: vanilla applies
    /// the tick when the remaining duration (before the decrement) is a
    /// multiple of the interval.
    fn schedule(entry: &mut ActiveEffect, now: Instant) {
        entry.next_tick_at = entry.kind.interval_ticks(entry.amplifier).map(|iv| {
            let left = left_ticks(entry.expires_at, now);
            let offset = if iv == 0 || entry.infinite {
                1
            } else {
                1 + (left % i64::from(iv)) as u32
            };
            now + ticks(offset)
        });
        entry.resync_at = Self::resync_deadline(entry.expires_at, entry.infinite, now);
    }

    /// UpdateMobEffect flags for the instance's own state
    /// (`ClientboundUpdateMobEffectPacket.java:16-19,36-51`): ambient(1) |
    /// visible(2) | showIcon(4). The blend bit (8) belongs to
    /// `onEffectAdded` only — `onEffectUpdated` packets (hidden-effect
    /// upgrade, 600-boundary resync) never carry it.
    fn resync_flags(e: &ActiveEffect) -> u8 {
        let mut f = 0u8;
        if e.ambient {
            f |= FLAG_AMBIENT;
        }
        if e.show_particles {
            f |= FLAG_VISIBLE;
        }
        if e.show_icon {
            f |= FLAG_SHOW_ICON;
        }
        f
    }

    /// The earliest instant after `now` at which the post-decrement remaining
    /// duration is a positive multiple of 600. Vanilla checks
    /// `effect.getDuration() % 600 == 0` after every `tickDownDuration`
    /// decrement (`LivingEntity.java:885-887`, `MobEffectInstance.java:235-243`);
    /// infinite instances keep duration -1 (`MobEffectInstance.mapDuration`
    /// guards `isInfiniteDuration`), so they never hit the boundary. With
    /// `left` ticks remaining at `now`, the first boundary after the next
    /// tick is `600 * floor((left - 1) / 600)`, reached `left - 600 * floor(
    /// (left - 1) / 600)` ∈ [1, 600] ticks after `now`.
    fn resync_deadline(expires_at: Instant, infinite: bool, now: Instant) -> Option<Instant> {
        if infinite {
            return None;
        }
        let left = left_ticks(expires_at, now);
        let m = if left > 0 { (left - 1) / 600 } else { 0 };
        if m == 0 {
            return None;
        }
        Some(now + ticks((left - 600 * m) as u32))
    }

    fn state(&self) -> (f64, bool, bool, f32) {
        (
            self.speed_attribute(),
            self.is_invisible(),
            self.is_glowing(),
            self.health_boost(),
        )
    }

    /// `LivingEntity.addEffect` from a command, the control API, food or a
    /// potion's lasting effects. Instant effects become one-tick instances
    /// that apply on the next tick (use [`Self::instant_amounts`] for a
    /// potion's immediate application).
    #[allow(clippy::too_many_arguments)]
    pub fn apply(
        &mut self,
        entity_id: i32,
        kind: EffectKind,
        amplifier: u8,
        duration_ticks: i32,
        show_particles: bool,
        show_icon: bool,
        ambient: bool,
        now: Instant,
    ) -> ApplyResult {
        let mut out = ApplyResult::default();
        let infinite = duration_ticks == -1;
        // `LivingEntity.addEffect` adds even a 0-tick instance (EASY husk
        // hunger): the packet goes out and the next effect tick removes it.
        if !infinite && duration_ticks < 0 {
            return out;
        }
        let expires_at = if infinite {
            now + INFINITE
        } else {
            now + ticks(duration_ticks as u32)
        };
        let new_left = i64::from(duration_ticks);
        let before = self.state();
        let mut flags = None;
        if let Some(existing) = self.entries.iter_mut().find(|e| e.kind == kind) {
            // `MobEffectInstance.update`.
            let left = left_ticks(existing.expires_at, now);
            let mut changed = false;
            if amplifier > existing.amplifier {
                if shorter(infinite, new_left, existing.infinite, left)
                    && existing.hidden.len() < MAX_HIDDEN
                {
                    existing.hidden.insert(
                        0,
                        HiddenEffect {
                            amplifier: existing.amplifier,
                            expires_at: existing.expires_at,
                            infinite: existing.infinite,
                        },
                    );
                }
                existing.amplifier = amplifier;
                existing.expires_at = expires_at;
                existing.infinite = infinite;
                changed = true;
            } else if shorter(existing.infinite, left, infinite, new_left) {
                if amplifier == existing.amplifier {
                    existing.expires_at = expires_at;
                    existing.infinite = infinite;
                    changed = true;
                } else {
                    update_hidden(&mut existing.hidden, amplifier, expires_at, infinite, now);
                }
            }
            if changed {
                Self::schedule(existing, now);
                flags = Some(FLAG_VISIBLE | FLAG_SHOW_ICON);
            }
        } else {
            if self.entries.len() >= MAX_EFFECTS {
                return out;
            }
            let mut entry = ActiveEffect {
                kind,
                amplifier,
                expires_at,
                infinite,
                next_tick_at: None,
                resync_at: None,
                show_particles,
                show_icon,
                ambient,
                hidden: Vec::new(),
            };
            Self::schedule(&mut entry, now);
            self.entries.push(entry);
            // `ClientboundUpdateMobEffectPacket`: the flags byte carries
            // ambient(1) | visible(2) | showIcon(4) | blend(8). A command
            // `hideParticles` sets visible = showIcon = false, leaving the
            // blend bit alone.
            let mut f = FLAG_BLEND;
            if ambient {
                f |= FLAG_AMBIENT;
            }
            if show_particles {
                f |= FLAG_VISIBLE;
            }
            if show_icon {
                f |= FLAG_SHOW_ICON;
            }
            flags = Some(f);
            out.particles_changed = show_particles;
        }
        if kind == EffectKind::Absorption {
            // `AbsorptionMobEffect.onEffectStarted` runs for every
            // application, changed or not, after the attribute refresh.
            let prev = self.absorption;
            self.absorption = self.absorption.max(4.0 * (f32::from(amplifier) + 1.0));
            self.clamp_absorption();
            out.absorption_changed = self.absorption != prev;
        }
        if let Some(flags) = flags
            && let Some(e) = self.entries.iter().find(|e| e.kind == kind)
        {
            out.packet = Some(ui::update_mob_effect(
                entity_id,
                kind.id(),
                i32::from(e.amplifier),
                if e.infinite { -1 } else { duration_ticks },
                flags,
            ));
        }
        self.diff(before, &mut out);
        out
    }

    fn diff(&self, before: (f64, bool, bool, f32), out: &mut ApplyResult) {
        let after = self.state();
        out.speed_changed = (after.0 - before.0).abs() > 1.0e-9;
        out.invis_changed = after.1 != before.1;
        out.flags_changed = after.1 != before.1 || after.2 != before.2;
        out.health_boost_changed = after.3 != before.3;
    }

    /// `LivingEntity.updateSynchronizedMobEffectParticles`: the visible
    /// effects' opaque colours (`ColorParticleOption(ENTITY_EFFECT, ARGB)`;
    /// the omen effects use their own particles and are left out).
    pub fn particle_colors(&self) -> Vec<u32> {
        self.entries
            .iter()
            .filter(|e| {
                e.show_particles && !matches!(e.kind, EffectKind::TrialOmen | EffectKind::RaidOmen)
            })
            .map(|e| 0xFF00_0000 | COLORS[e.kind as usize])
            .collect()
    }

    /// `LivingEntity.areAllEffectsAmbient` (`LivingEntity.java:1001-1015`):
    /// true when the collection is empty or every instance is invisible or
    /// ambient; false as soon as one visible non-ambient effect remains.
    pub fn all_effects_ambient(&self) -> bool {
        self.entries.iter().all(|e| !e.show_particles || e.ambient)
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
            .filter(|e| e.infinite || e.expires_at > now)
            .map(|e| {
                (
                    e.kind.id(),
                    e.amplifier,
                    if e.infinite {
                        72_000
                    } else {
                        Self::remaining_ticks(e, now).min(72_000)
                    },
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
                let res = self.apply(
                    entity_id,
                    kind,
                    amp,
                    ticks.min(72_000),
                    true,
                    true,
                    false,
                    now,
                );
                if let Some(pkt) = res.packet {
                    packets.push(pkt);
                }
            }
        }
        packets
    }

    /// `LivingEntity.tickEffects` for every tick up to `now`.
    pub fn tick(&mut self, entity_id: i32, now: Instant) -> EffectTick {
        let mut out = EffectTick::default();
        let before = self.state();
        let max_absorption = self.max_absorption();
        let mut i = 0;
        while i < self.entries.len() {
            // Periodic ticks due at or before the expiry.
            while let Some(due) = self.entries[i].next_tick_at
                && due <= now
                && (self.entries[i].infinite || due <= self.entries[i].expires_at)
            {
                let e = &mut self.entries[i];
                let kind = e.kind;
                let amp = e.amplifier;
                e.next_tick_at = match kind.interval_ticks(amp) {
                    Some(0) => Some(due + TICK),
                    Some(iv) => Some(due + ticks(iv)),
                    None => None,
                };
                match kind {
                    EffectKind::Regeneration => out.heal += 1.0,
                    EffectKind::Poison => out.poison_damage += 1.0,
                    EffectKind::Wither => out.wither_damage += 1.0,
                    EffectKind::Hunger => out.exhaustion += 0.005 * (f32::from(amp) + 1.0),
                    EffectKind::Saturation => out.saturation_food += i32::from(amp) + 1,
                    EffectKind::InstantHealth => out.heal += kind.instant_amounts(amp).0,
                    EffectKind::InstantDamage => out.harm.push(kind.instant_amounts(amp).1),
                    EffectKind::Absorption => {
                        e.next_tick_at = None;
                        if self.absorption <= 0.0 {
                            // Removed like an expiry, this tick.
                            self.entries[i].expires_at = due;
                            self.entries[i].infinite = false;
                            self.entries[i].hidden.clear();
                            break;
                        }
                    }
                    _ => {}
                }
                // Regeneration, poison and wither stop once their next tick
                // lies past the expiry; instant ticks run while time is left.
            }
            let e = &mut self.entries[i];
            if !e.infinite && now >= e.expires_at {
                // `downgradeToHiddenEffect`, else removal.
                e.hidden.retain(|h| h.infinite || h.expires_at > now);
                if e.hidden.is_empty() {
                    let removed = self.entries.remove(i);
                    out.expired_ids.push(removed.kind.id());
                    continue;
                }
                let h = e.hidden.remove(0);
                e.amplifier = h.amplifier;
                e.expires_at = h.expires_at;
                e.infinite = h.infinite;
                Self::schedule(e, now);
                out.updated.push(ui::update_mob_effect(
                    entity_id,
                    e.kind.id(),
                    i32::from(e.amplifier),
                    if e.infinite {
                        -1
                    } else {
                        left_ticks(e.expires_at, now).min(i64::from(i32::MAX)) as i32
                    },
                    FLAG_VISIBLE | FLAG_SHOW_ICON,
                ));
                // `LivingEntity.java:885-887`: the same tick's `% 600` check
                // runs against the restored instance's duration; a positive
                // multiple re-sends the instance packet (identical wire
                // contents — `onEffectUpdated(effect, false, null)`).
                let left = left_ticks(e.expires_at, now);
                if !e.infinite && left > 0 && left % 600 == 0 {
                    out.updated.push(ui::update_mob_effect(
                        entity_id,
                        e.kind.id(),
                        i32::from(e.amplifier),
                        left.min(i64::from(i32::MAX)) as i32,
                        Self::resync_flags(e),
                    ));
                }
            }
            // `LivingEntity.tickEffects` (`LivingEntity.java:880-887`): after
            // the `tickServer` decrement, a surviving instance whose remaining
            // duration is a positive multiple of 600 is re-sent
            // (`onEffectUpdated(effect, false, null)` → UpdateMobEffect with
            // the instance's ambient/visible/icon bits and no blend; no
            // attribute refresh). The loop also catches boundaries a
            // late-arriving `now` stepped over.
            while e.resync_at.is_some_and(|at| at <= now) && now < e.expires_at {
                let at = e.resync_at.expect("resync_at checked");
                let left = left_ticks(e.expires_at, at);
                if left > 0 && left % 600 == 0 {
                    out.updated.push(ui::update_mob_effect(
                        entity_id,
                        e.kind.id(),
                        i32::from(e.amplifier),
                        left.min(i64::from(i32::MAX)) as i32,
                        Self::resync_flags(e),
                    ));
                }
                e.resync_at = Self::resync_deadline(e.expires_at, e.infinite, at);
            }
            i += 1;
        }
        if self.max_absorption() != max_absorption {
            out.absorption_changed |= self.clamp_absorption();
        }
        let after = self.state();
        out.speed_changed = (after.0 - before.0).abs() > 1.0e-9;
        out.invis_changed = after.1 != before.1;
        out.flags_changed = after.1 != before.1 || after.2 != before.2;
        out.health_boost_changed = after.3 != before.3;
        out
    }

    pub fn remaining_ticks(effect: &ActiveEffect, now: Instant) -> i32 {
        left_ticks(effect.expires_at, now).min(i64::from(i32::MAX)) as i32
    }
}

/// `hiddenEffect.update(takeOver)` down the hidden chain.
fn update_hidden(
    chain: &mut Vec<HiddenEffect>,
    amplifier: u8,
    expires_at: Instant,
    infinite: bool,
    now: Instant,
) {
    let new_left = left_ticks(expires_at, now);
    let mut i = 0;
    loop {
        let Some(h) = chain.get_mut(i) else {
            if chain.len() < MAX_HIDDEN {
                chain.push(HiddenEffect {
                    amplifier,
                    expires_at,
                    infinite,
                });
            }
            return;
        };
        let left = left_ticks(h.expires_at, now);
        if amplifier > h.amplifier {
            let old = *h;
            h.amplifier = amplifier;
            h.expires_at = expires_at;
            h.infinite = infinite;
            if shorter(infinite, new_left, old.infinite, left) && chain.len() < MAX_HIDDEN {
                chain.insert(i + 1, old);
            }
            return;
        }
        if !shorter(h.infinite, left, infinite, new_left) {
            return;
        }
        if amplifier == h.amplifier {
            h.expires_at = expires_at;
            h.infinite = infinite;
            return;
        }
        i += 1;
    }
}

/// The 46 `minecraft:potion` effect presets in wire-registry order
/// (`POTION_REGISTRY` == `vanilla_likeness/generated/ids.rs::POTIONS` ==
/// `unz/net/minecraft/world/item/alchemy/Potions.java:12-57` registration
/// order). A potion KIND is its registry index (sidecar default `0` =
/// water = no effects, `Potions.java:12-15`); every consumer (drink
/// `replication/combat.rs`, splash/lingering `replication/entities.rs`,
/// tipped arrows) reads this one table. Instant effects carry duration 1
/// and take the immediate branch (`PotionContents.java:179-186`: heal
/// `4 << amp`, harm `6 << amp`, never emitted as effect instances).
pub static POTION_EFFECTS: [&[EffectSpec]; 46] = [
    /* 0 water */ &[],
    /* 1 mundane */ &[],
    /* 2 thick */ &[],
    /* 3 awkward */ &[],
    /* 4 night_vision */
    &[EffectSpec {
        kind: EffectKind::NightVision,
        amplifier: 0,
        duration_ticks: 3600,
    }],
    /* 5 long_night_vision */
    &[EffectSpec {
        kind: EffectKind::NightVision,
        amplifier: 0,
        duration_ticks: 9600,
    }],
    /* 6 invisibility */
    &[EffectSpec {
        kind: EffectKind::Invisibility,
        amplifier: 0,
        duration_ticks: 3600,
    }],
    /* 7 long_invisibility */
    &[EffectSpec {
        kind: EffectKind::Invisibility,
        amplifier: 0,
        duration_ticks: 9600,
    }],
    /* 8 leaping */
    &[EffectSpec {
        kind: EffectKind::JumpBoost,
        amplifier: 0,
        duration_ticks: 3600,
    }],
    /* 9 long_leaping */
    &[EffectSpec {
        kind: EffectKind::JumpBoost,
        amplifier: 0,
        duration_ticks: 9600,
    }],
    /* 10 strong_leaping */
    &[EffectSpec {
        kind: EffectKind::JumpBoost,
        amplifier: 1,
        duration_ticks: 1800,
    }],
    /* 11 fire_resistance */
    &[EffectSpec {
        kind: EffectKind::FireResistance,
        amplifier: 0,
        duration_ticks: 3600,
    }],
    /* 12 long_fire_resistance */
    &[EffectSpec {
        kind: EffectKind::FireResistance,
        amplifier: 0,
        duration_ticks: 9600,
    }],
    /* 13 swiftness */
    &[EffectSpec {
        kind: EffectKind::Speed,
        amplifier: 0,
        duration_ticks: 3600,
    }],
    /* 14 long_swiftness */
    &[EffectSpec {
        kind: EffectKind::Speed,
        amplifier: 0,
        duration_ticks: 9600,
    }],
    /* 15 strong_swiftness */
    &[EffectSpec {
        kind: EffectKind::Speed,
        amplifier: 1,
        duration_ticks: 1800,
    }],
    /* 16 slowness */
    &[EffectSpec {
        kind: EffectKind::Slowness,
        amplifier: 0,
        duration_ticks: 1800,
    }],
    /* 17 long_slowness */
    &[EffectSpec {
        kind: EffectKind::Slowness,
        amplifier: 0,
        duration_ticks: 4800,
    }],
    /* 18 strong_slowness */
    &[EffectSpec {
        kind: EffectKind::Slowness,
        amplifier: 3,
        duration_ticks: 400,
    }],
    /* 19 turtle_master */
    &[
        EffectSpec {
            kind: EffectKind::Slowness,
            amplifier: 3,
            duration_ticks: 400,
        },
        EffectSpec {
            kind: EffectKind::Resistance,
            amplifier: 2,
            duration_ticks: 400,
        },
    ],
    /* 20 long_turtle_master */
    &[
        EffectSpec {
            kind: EffectKind::Slowness,
            amplifier: 3,
            duration_ticks: 800,
        },
        EffectSpec {
            kind: EffectKind::Resistance,
            amplifier: 2,
            duration_ticks: 800,
        },
    ],
    /* 21 strong_turtle_master */
    &[
        EffectSpec {
            kind: EffectKind::Slowness,
            amplifier: 5,
            duration_ticks: 400,
        },
        EffectSpec {
            kind: EffectKind::Resistance,
            amplifier: 3,
            duration_ticks: 400,
        },
    ],
    /* 22 water_breathing */
    &[EffectSpec {
        kind: EffectKind::WaterBreathing,
        amplifier: 0,
        duration_ticks: 3600,
    }],
    /* 23 long_water_breathing */
    &[EffectSpec {
        kind: EffectKind::WaterBreathing,
        amplifier: 0,
        duration_ticks: 9600,
    }],
    /* 24 healing */
    &[EffectSpec {
        kind: EffectKind::InstantHealth,
        amplifier: 0,
        duration_ticks: 1,
    }],
    /* 25 strong_healing */
    &[EffectSpec {
        kind: EffectKind::InstantHealth,
        amplifier: 1,
        duration_ticks: 1,
    }],
    /* 26 harming */
    &[EffectSpec {
        kind: EffectKind::InstantDamage,
        amplifier: 0,
        duration_ticks: 1,
    }],
    /* 27 strong_harming */
    &[EffectSpec {
        kind: EffectKind::InstantDamage,
        amplifier: 1,
        duration_ticks: 1,
    }],
    /* 28 poison */
    &[EffectSpec {
        kind: EffectKind::Poison,
        amplifier: 0,
        duration_ticks: 900,
    }],
    /* 29 long_poison */
    &[EffectSpec {
        kind: EffectKind::Poison,
        amplifier: 0,
        duration_ticks: 1800,
    }],
    /* 30 strong_poison */
    &[EffectSpec {
        kind: EffectKind::Poison,
        amplifier: 1,
        duration_ticks: 432,
    }],
    /* 31 regeneration */
    &[EffectSpec {
        kind: EffectKind::Regeneration,
        amplifier: 0,
        duration_ticks: 900,
    }],
    /* 32 long_regeneration */
    &[EffectSpec {
        kind: EffectKind::Regeneration,
        amplifier: 0,
        duration_ticks: 1800,
    }],
    /* 33 strong_regeneration */
    &[EffectSpec {
        kind: EffectKind::Regeneration,
        amplifier: 1,
        duration_ticks: 450,
    }],
    /* 34 strength */
    &[EffectSpec {
        kind: EffectKind::Strength,
        amplifier: 0,
        duration_ticks: 3600,
    }],
    /* 35 long_strength */
    &[EffectSpec {
        kind: EffectKind::Strength,
        amplifier: 0,
        duration_ticks: 9600,
    }],
    /* 36 strong_strength */
    &[EffectSpec {
        kind: EffectKind::Strength,
        amplifier: 1,
        duration_ticks: 1800,
    }],
    /* 37 weakness */
    &[EffectSpec {
        kind: EffectKind::Weakness,
        amplifier: 0,
        duration_ticks: 1800,
    }],
    /* 38 long_weakness */
    &[EffectSpec {
        kind: EffectKind::Weakness,
        amplifier: 0,
        duration_ticks: 4800,
    }],
    /* 39 luck */
    &[EffectSpec {
        kind: EffectKind::Luck,
        amplifier: 0,
        duration_ticks: 6000,
    }],
    /* 40 slow_falling */
    &[EffectSpec {
        kind: EffectKind::SlowFalling,
        amplifier: 0,
        duration_ticks: 1800,
    }],
    /* 41 long_slow_falling */
    &[EffectSpec {
        kind: EffectKind::SlowFalling,
        amplifier: 0,
        duration_ticks: 4800,
    }],
    /* 42 wind_charged */
    &[EffectSpec {
        kind: EffectKind::WindCharged,
        amplifier: 0,
        duration_ticks: 3600,
    }],
    /* 43 weaving */
    &[EffectSpec {
        kind: EffectKind::Weaving,
        amplifier: 0,
        duration_ticks: 3600,
    }],
    /* 44 oozing */
    &[EffectSpec {
        kind: EffectKind::Oozing,
        amplifier: 0,
        duration_ticks: 3600,
    }],
    /* 45 infested */
    &[EffectSpec {
        kind: EffectKind::Infested,
        amplifier: 0,
        duration_ticks: 3600,
    }],
];

/// Maps a potion-kind tag (the wire-registry index stored in sidecar
/// inventory slots, default `0` = water) to its Vanilla effect presets.
pub fn potion_effects(kind: u8) -> &'static [EffectSpec] {
    POTION_EFFECTS.get(kind as usize).copied().unwrap_or(&[])
}

pub fn potion_kind_from_name(name: &str) -> Option<u8> {
    if let Some(i) = POTION_REGISTRY.iter().position(|&n| n == name) {
        return Some(i as u8);
    }
    // Pre-26.3 command aliases (`/give` input surface) → registry names.
    match name {
        "instant_health" | "health" => Some(24), // healing
        "regen" => Some(31),                     // regeneration
        "speed" => Some(13),                     // swiftness
        "instant_damage" => Some(26),            // harming
        "strong_instant_damage" => Some(27),     // strong_harming
        _ => None,
    }
}

/// The synced `minecraft:potion` registry in wire order — the same list
/// `vanilla_likeness/generated/ids.rs::POTIONS` encodes into a
/// `potion_contents` component's `Holder<Potion>` index. Keep both in step
/// when the registry data changes.
pub static POTION_REGISTRY: &[&str] = &[
    "water",
    "mundane",
    "thick",
    "awkward",
    "night_vision",
    "long_night_vision",
    "invisibility",
    "long_invisibility",
    "leaping",
    "long_leaping",
    "strong_leaping",
    "fire_resistance",
    "long_fire_resistance",
    "swiftness",
    "long_swiftness",
    "strong_swiftness",
    "slowness",
    "long_slowness",
    "strong_slowness",
    "turtle_master",
    "long_turtle_master",
    "strong_turtle_master",
    "water_breathing",
    "long_water_breathing",
    "healing",
    "strong_healing",
    "harming",
    "strong_harming",
    "poison",
    "long_poison",
    "strong_poison",
    "regeneration",
    "long_regeneration",
    "strong_regeneration",
    "strength",
    "long_strength",
    "strong_strength",
    "weakness",
    "long_weakness",
    "luck",
    "slow_falling",
    "long_slow_falling",
    "wind_charged",
    "weaving",
    "oozing",
    "infested",
];

/// SmolMC potion kind from a `potion_contents` wire registry index
/// (`Optional<Holder<Potion>>`); `None` for absent/unknown potions.
pub fn potion_kind_from_registry(index: u32) -> Option<u8> {
    POTION_REGISTRY
        .get(index as usize)
        .and_then(|name| potion_kind_from_name(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use smolmc_protocol_777::pvp;

    #[test]
    fn registry_ids_names_and_java_shifts() {
        for (i, kind) in ALL.iter().enumerate() {
            assert_eq!(kind.id(), i as i32);
            assert_eq!(EffectKind::from_id(i as i32), Some(*kind));
            assert_eq!(EffectKind::from_name(kind.wire_name()), Some(*kind));
        }
        assert_eq!(EffectKind::from_id(40), None);
        for (kind, id) in [
            (EffectKind::Speed, pvp::EFFECT_SPEED),
            (EffectKind::Haste, pvp::EFFECT_HASTE),
            (EffectKind::Strength, pvp::EFFECT_STRENGTH),
            (EffectKind::Regeneration, pvp::EFFECT_REGENERATION),
            (EffectKind::NightVision, pvp::EFFECT_NIGHT_VISION),
            (EffectKind::Wither, pvp::EFFECT_WITHER),
            (EffectKind::Absorption, pvp::EFFECT_ABSORPTION),
            (EffectKind::Saturation, pvp::EFFECT_SATURATION),
        ] {
            assert_eq!(kind.id(), id);
        }
        assert_eq!(
            EffectKind::from_name("minecraft:breath_of_the_nautilus").map(EffectKind::id),
            Some(39)
        );
        assert_eq!(EffectKind::Poison.interval_ticks(32), Some(25));
        assert_eq!(EffectKind::Poison.interval_ticks(31), Some(0));
        assert_eq!(
            EffectKind::InstantDamage.instant_amounts(29).1,
            -1073741824.0
        );
        assert_eq!(EffectKind::InstantDamage.instant_amounts(31).1, 0.0);
        assert_eq!(EffectKind::InstantHealth.instant_amounts(29).0, 0.0);
        assert_eq!(EffectKind::InstantHealth.instant_amounts(32).0, 4.0);
    }

    #[test]
    fn periodic_ticks_follow_remaining_duration_and_hidden_chain() {
        let mut e = ActiveEffects::default();
        let t0 = Instant::now();
        // Poison I for 50 ticks: due at remaining 50 and 25 (k = 1, 26).
        assert!(
            e.apply(1, EffectKind::Poison, 0, 50, true, true, false, t0)
                .packet
                .is_some()
        );
        let mut hits = Vec::new();
        for k in 1..=51u32 {
            let tick = e.tick(1, t0 + ticks(k));
            if tick.poison_damage > 0.0 {
                hits.push(k);
            }
        }
        assert_eq!(hits, vec![1, 26]);
        assert!(e.entries.is_empty());
        // Strength II (20 ticks) over Strength I (60 ticks): downgrade at 20.
        assert!(
            e.apply(1, EffectKind::Strength, 0, 60, true, true, false, t0)
                .packet
                .is_some()
        );
        assert!(
            e.apply(1, EffectKind::Strength, 1, 20, true, true, false, t0)
                .packet
                .is_some()
        );
        // An identical re-application changes nothing.
        assert!(
            e.apply(1, EffectKind::Strength, 1, 20, true, true, false, t0)
                .packet
                .is_none()
        );
        let tick = e.tick(1, t0 + ticks(20));
        assert_eq!(tick.updated.len(), 1);
        assert_eq!(e.amplifier(EffectKind::Strength), Some(0));
        let tick = e.tick(1, t0 + ticks(60));
        assert_eq!(tick.expired_ids, vec![EffectKind::Strength.id()]);
    }
}
