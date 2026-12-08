//! Shared helpers for the `edge_effects_*` combat modules (status effects in
//! combat). Status: every test using these is AWAITING INDEPENDENT VALIDATION.
//!
//! Every arithmetic helper here is a bit-faithful port of vanilla 26.3 code
//! (paths relative to `unz/net/minecraft/`). None of them calls SmolMC code.
//!
//! TIMING (traced, used by every module):
//! - A fixture effect is added between ticks (like a packet handler or a
//!   console command processed before the next player tick). The k-th
//!   following server tick runs `LivingEntity.tickEffects` (inside
//!   `ServerPlayer.doTick` → `Player.tick` → `LivingEntity.baseTick`) and sees
//!   remaining duration `D - k + 1` (`MobEffectInstance.tickServer` checks
//!   `shouldApplyEffectTickThisTick(duration)` before `tickDownDuration`).
//! - In each server tick the level ticks first (`ServerLevel.tickNonPassenger`:
//!   `Entity.commonTick` (`++tickCount`) then `ServerPlayer.tick`, which
//!   decrements `damageCooldownTime`), then the player connection runs
//!   `ServerPlayer.doTick` (effects). So an effect hit at tick `k` after a hit
//!   that set `damageCooldownTime = 20` sees a cooldown of `20 - k`, and
//!   `LivingEntity.hurtServer` accepts an equal hit only when it is `<= 10`.
//! - Entity data changed during player tick `k` is sent by tick `k + 1`'s
//!   `ServerEntity.sendChanges` (`ChunkMap.tick` runs in the level phase),
//!   while `ClientboundUpdateMobEffectPacket`/`RemoveMobEffectPacket` and
//!   `ClientboundSetHealthPacket` go out during the player tick itself.
use super::*;

/// `MobEffects.HASTE` attack-speed modifier amount (ADD_MULTIPLIED_TOTAL).
pub const HASTE_AMOUNT: f64 = 0.10000000149011612;
/// `MobEffects.MINING_FATIGUE` attack-speed modifier amount (ADD_MULTIPLIED_TOTAL).
pub const FATIGUE_AMOUNT: f64 = -0.10000000149011612;
/// `Player.DATA_PLAYER_ABSORPTION_ID`: Entity 0-7, LivingEntity 8-14,
/// Avatar 15-16, Player absorption 17.
pub const META_ABSORPTION: u8 = 17;
/// `LivingEntity.DATA_EFFECT_PARTICLES` (index 10) and
/// `DATA_EFFECT_AMBIENCE_ID` (index 11).
pub const META_EFFECT_PARTICLES: u8 = 10;
pub const META_EFFECT_AMBIENCE: u8 = 11;

/// `AttributeInstance.calculateValue` for a base value with one
/// ADD_MULTIPLIED_TOTAL modifier `amount * (amp + 1)`
/// (`MobEffect.AttributeTemplate.create`: `amount * (double)(amplifier + 1)`),
/// then `RangedAttribute.sanitizeValue` for `attack_speed` ([0, 1024],
/// `Attributes.ATTACK_SPEED`).
pub fn speed_with_effect(base: f64, amount: f64, amp: i32) -> f64 {
    let modifier = amount * f64::from(amp + 1);
    let result = base * (1.0 + modifier);
    if result.is_nan() {
        0.0
    } else {
        result.clamp(0.0, 1024.0)
    }
}
/// `Player.getCurrentItemAttackStrengthDelay` for an arbitrary attack speed,
/// including speed 0 (`1.0D / 0.0 * 20.0D` = +Infinity, cast to float).
pub fn delay_for(speed: f64) -> f32 {
    (1.0 / speed * 20.0) as f32
}
/// `LivingEntity.getDamageAfterMagicAbsorb` for Resistance amplifier `amp`:
/// `absorb = 25 - (amp + 1) * 5; damage = max(damage * (float) absorb / 25.0F, 0.0F)`.
pub fn after_resistance(damage: f32, amp: i32) -> f32 {
    let absorb = 25 - (amp + 1) * 5;
    let v = damage * absorb as f32;
    (v / 25.0f32).max(0.0)
}
/// `HealOrHarmMobEffect.applyEffectTick` harm amount: `(float)(6 << amp)`
/// (Java masks the shift distance to 5 bits and wraps on overflow; Rust
/// `wrapping_shl` does the same).
pub fn instant_harm(amp: u32) -> f32 {
    6i32.wrapping_shl(amp) as f32
}
/// `HealOrHarmMobEffect.applyEffectTick` heal amount: `(float) Math.max(4 << amp, 0)`.
pub fn instant_heal(amp: u32) -> f32 {
    4i32.wrapping_shl(amp).max(0) as f32
}
/// Ticks `k` (1-based) at which an interval effect is due:
/// `shouldApplyEffectTickThisTick(remaining = D - k + 1)` with
/// `interval = base >> amp` (Java int shift, distance masked to 5 bits);
/// `interval > 0 ? remaining % interval == 0 : true`.
pub fn due_ticks(duration: i32, base: i32, amp: u32) -> Vec<u64> {
    let interval = base.wrapping_shr(amp);
    (1..=duration)
        .filter(|&k| {
            let rem = duration - k + 1;
            if interval > 0 {
                rem % interval == 0
            } else {
                true
            }
        })
        .map(|k| k as u64)
        .collect()
}
/// Filters equal-damage hits due at ticks `due` through the player damage
/// cooldown: a hit sets `damageCooldownTime = 20`; `ServerPlayer.tick`
/// decrements it before the effect tick; `LivingEntity.hurtServer` rejects an
/// equal hit while `(float) damageCooldownTime > 10.0F`.
/// `cooldown_at_start` is the cooldown before tick 1.
pub fn through_cooldown(due: &[u64], cooldown_at_start: i32) -> Vec<u64> {
    let mut accepted = Vec::new();
    let mut last_hit: Option<u64> = None;
    for &k in due {
        let cooldown = match last_hit {
            Some(h) => 20 - (k - h) as i32,
            None => cooldown_at_start - k as i32,
        }
        .max(0);
        if cooldown as f32 > 10.0 {
            continue;
        }
        accepted.push(k);
        last_hit = Some(k);
    }
    accepted
}

/// Every `SetHealth` health at or after virtual tick `t0`, as
/// `(tick - t0, health)`. `t0` is the gap in which the effect was given, so
/// a packet the implementation sends in that gap (before vanilla's first
/// effect tick) shows up as `k = 0` and fails a `k >= 1` expectation.
pub fn health_steps(ev: &[Event], t0: u64) -> Vec<(u64, f32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::Health { health, .. } if e.tick >= t0 => Some((e.tick - t0, health)),
            _ => None,
        })
        .collect()
}
/// DamageEvents for `victim` as `(tick, damage type name)` using the
/// observer's synchronised `minecraft:damage_type` registry order.
pub fn damage_types(observer: &Client, ev: &[Event], victim: i32) -> Vec<(u64, String)> {
    let table = observer
        .st()
        .registries
        .get("minecraft:damage_type")
        .cloned()
        .unwrap_or_default();
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id, source_type, ..
            } if id == victim => Some((
                e.tick,
                table
                    .get(source_type as usize)
                    .cloned()
                    .unwrap_or_else(|| format!("<unknown {source_type}>")),
            )),
            _ => None,
        })
        .collect()
}
/// `UpdateMobEffect` packets for (`entity`, `effect`): (tick, amplifier, duration, flags).
pub fn effect_packets(ev: &[Event], entity: i32, effect: &str) -> Vec<(u64, i32, i32, u8)> {
    let want = vanilla::mob_effect(effect);
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::UpdateMobEffect {
                id,
                effect,
                amplifier,
                duration,
                flags,
            } if id == entity && effect == want => Some((e.tick, amplifier, duration, flags)),
            _ => None,
        })
        .collect()
}
/// `RemoveMobEffect` ticks for (`entity`, `effect`).
pub fn effect_removals(ev: &[Event], entity: i32, effect: &str) -> Vec<u64> {
    let want = vanilla::mob_effect(effect);
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::RemoveMobEffect { id, effect } if id == entity && effect == want => Some(e.tick),
            _ => None,
        })
        .collect()
}
/// Every `RemoveMobEffect` addressed to `entity`: (tick, effect id).
pub fn all_removals(ev: &[Event], entity: i32) -> Vec<(u64, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::RemoveMobEffect { id, effect } if id == entity => Some((e.tick, effect)),
            _ => None,
        })
        .collect()
}
/// Values of entity data `index` for `entity` in `ev`: (tick, value).
pub fn meta_values(ev: &[Event], entity: i32, index: u8) -> Vec<(u64, MetaValue)> {
    ev.iter()
        .flat_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == entity => values
                .iter()
                .filter(|(i, _)| *i == index)
                .map(|(_, v)| (e.tick, v.clone()))
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect()
}
/// Absorption amounts synchronised for `entity` at or after `t0`: (tick - t0, amount).
pub fn absorption_steps(ev: &[Event], entity: i32, t0: u64) -> Vec<(u64, f32)> {
    meta_values(ev, entity, META_ABSORPTION)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Float(x) if t >= t0 => Some((t - t0, x)),
            _ => None,
        })
        .collect()
}
/// `entity.player.attack.*` sound names in `ev` (in order).
pub fn attack_sounds(ev: &[Event]) -> Vec<String> {
    sound_names(ev)
        .into_iter()
        .filter(|n| n.starts_with("entity.player.attack"))
        .collect()
}
/// `PlayerCombatKill` messages in `ev` as (victim id, translation key, plain text).
pub fn kill_messages(ev: &[Event]) -> Vec<(i32, Option<String>, String)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::PlayerCombatKill { id, message } => Some((
                *id,
                message.translate_key().map(str::to_owned),
                message.plain(),
            )),
            _ => None,
        })
        .collect()
}
/// `AddEntity` packets of `kind` in `ev`: (tick, id, position).
pub fn added_of(ev: &[Event], kind: &str) -> Vec<(u64, i32, [f64; 3])> {
    let want = vanilla::entity_type(kind);
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, pos, .. } if kind == want => Some((e.tick, id, pos)),
            _ => None,
        })
        .collect()
}

/// `Server::start` plus `Service::enable_control` before any player joins.
///
/// INFRA NOTE: `fixture_effect` (and the other control fixtures) return
/// `ControlError::Disabled` unless control was enabled before the first
/// join, and the shared `fight_with`/`duel` do not enable it. This copy of
/// their setup differs only in that call; it sets preconditions only.
pub async fn start_ctl(spec: Spec) -> Server {
    let s = Server::start(spec).await;
    s.service
        .enable_control()
        .expect("enable_control before any player joins");
    s
}
/// `fight_with` (combat/mod.rs) with control enabled: joins A, B (and C),
/// places them with two identical position packets one tick apart (known
/// movement zero), replaces every inventory with exactly the listed items,
/// sets food 17 / saturation 0 (no natural regeneration) and waits `CHARGE`.
pub async fn fight_ctl(
    spec: Spec,
    a: Fighter<'_>,
    b: Fighter<'_>,
    c: Option<Fighter<'_>>,
) -> Fight {
    let s = start_ctl(spec).await;
    let ca = s.join("A").await;
    let cb = s.join("B").await;
    let cc = match &c {
        Some(_) => Some(s.join("C").await),
        None => None,
    };
    s.tick(2).await;
    for _ in 0..2 {
        place(&ca, a.pos, a.yaw, true);
        place(&cb, b.pos, b.yaw, true);
        if let (Some(cc), Some(c)) = (&cc, &c) {
            place(cc, c.pos, c.yaw, true);
        }
        s.tick(1).await;
    }
    s.fixture_inventory(&ca, a.items).await;
    s.fixture_inventory(&cb, b.items).await;
    if let (Some(cc), Some(c)) = (&cc, &c) {
        s.fixture_inventory(cc, c.items).await;
    }
    for c in [Some(&ca), Some(&cb), cc.as_ref()].into_iter().flatten() {
        s.fixture_vitals(c, 20.0, 17, 0.0, 0.0).await;
    }
    s.tick(CHARGE).await;
    Fight {
        s,
        a: ca,
        b: cb,
        c: cc,
    }
}
/// `duel` (combat/mod.rs) with control enabled.
pub async fn duel_ctl(weapon: Option<&str>, b_items: &[(usize, &str, i32)]) -> Fight {
    let w: Vec<(usize, &str, i32)> = weapon.map(|w| vec![(HOTBAR0, w, 1)]).unwrap_or_default();
    fight_ctl(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &w),
        at(B_POS, YAW_NEG_X, b_items),
        None,
    )
    .await
}

/// Starts a server with one player `name` (food 17, saturation 0, so
/// `FoodData.tick` neither regenerates nor starves) at `health`, an empty
/// inventory, and lets two ticks pass.
pub async fn lone(name: &str, health: f32) -> (Server, Client) {
    let s = start_ctl(Spec::survival()).await;
    let a = s.join(name).await;
    s.tick(2).await;
    place(&a, A_POS, YAW_POS_X, true);
    s.tick(1).await;
    place(&a, A_POS, YAW_POS_X, true);
    s.tick(1).await;
    s.fixture_inventory(&a, &[]).await;
    s.fixture_vitals(&a, health, 17, 0.0, 0.0).await;
    s.tick(2).await;
    (s, a)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Hand-derived anchors for the ports above.
    #[test]
    fn edge_effects_formula_anchors() {
        // 6 << 29 overflows to -2^30; 6 << 31 drops every bit; 6 << 32 is 6 << 0.
        assert_eq!(instant_harm(29), -1073741824.0);
        assert_eq!(instant_harm(30), -2147483648.0);
        assert_eq!(instant_harm(31), 0.0);
        assert_eq!(instant_harm(32), 6.0);
        assert_eq!(instant_heal(28), 1073741824.0);
        assert_eq!(instant_heal(29), 0.0);
        assert_eq!(instant_heal(32), 4.0);
        // 25 >> 31 = 0 (every tick); 25 >> 32 = 25.
        assert_eq!(due_ticks(3, 25, 31), vec![1, 2, 3]);
        assert_eq!(due_ticks(50, 25, 32), vec![1, 26]);
        // Every-tick poison through the cooldown: 1, 11, 21, 31.
        assert_eq!(
            through_cooldown(&due_ticks(40, 25, 5), 0),
            vec![1, 11, 21, 31]
        );
        // Mining fatigue X makes attack speed 0 → infinite delay.
        assert_eq!(speed_with_effect(4.0, FATIGUE_AMOUNT, 9), 0.0);
        assert!(delay_for(0.0).is_infinite());
        assert_eq!(after_resistance(1.0, 0), 0.8f32);
        assert_eq!(after_resistance(7.0, 4), 0.0);
    }
}
