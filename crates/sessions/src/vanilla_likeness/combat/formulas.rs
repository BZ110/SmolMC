//! Bit-faithful ports of the vanilla 26.3 arithmetic the combat tests use to
//! compute expected values. Each function cites the vanilla source and keeps
//! Java's evaluation order and float/double widths (Java float arithmetic is
//! IEEE-754 binary32 with round-to-nearest, as is Rust `f32`).
//!
//! Nothing here calls SmolMC code.

/// `Attributes.ATTACK_SPEED` default 4.0 (`world/entity/ai/attributes/Attributes.java`).
pub const BASE_ATTACK_SPEED: f64 = 4.0;
/// `Player.createAttributes`: ATTACK_DAMAGE base 1.0.
pub const BASE_ATTACK_DAMAGE: f64 = 1.0;

/// Value of `Attributes.ATTACK_DAMAGE` with one main-hand ADD_VALUE modifier
/// `(double)(attackDamageBaseline + material.attackDamageBonus)` (float sum,
/// `ToolMaterial.createToolAttributes` / `createSwordAttributes`), read by
/// `Player.attack` as `(float) getAttributeValue(ATTACK_DAMAGE)`.
/// `AttributeInstance.calculateValue`: base + ADD_VALUE amounts.
pub fn attack_damage(baseline: f32, bonus: f32) -> f32 {
    (BASE_ATTACK_DAMAGE + f64::from(baseline + bonus)) as f32
}
/// Attack speed attribute with a main-hand ADD_VALUE modifier `(double)baseline`.
pub fn attack_speed(baseline: f32) -> f64 {
    BASE_ATTACK_SPEED + f64::from(baseline)
}
/// `Player.getCurrentItemAttackStrengthDelay`: `(float)(1.0D / speed * 20.0D)`.
pub fn strength_delay(speed: f64) -> f32 {
    (1.0 / speed * 20.0) as f32
}
/// `Player.getAttackStrengthScale(0.5F)`:
/// `Mth.clamp(((float) attackStrengthTicker + a) / delay, 0.0F, 1.0F)`.
pub fn strength_scale(ticker: i32, delay: f32) -> f32 {
    clampf((ticker as f32 + 0.5f32) / delay, 0.0, 1.0)
}
/// `Player.baseDamageScaleFactor`: `0.2F + s * s * 0.8F`.
pub fn damage_factor(s: f32) -> f32 {
    0.2f32 + s * s * 0.8f32
}
/// Damage dealt by `Player.attack` (no enchantments, no item bonus):
/// `baseDamage *= factor; if (crit) baseDamage *= 1.5F; total = base + 0.0F`.
pub fn melee_damage(attr: f32, s: f32, crit: bool) -> f32 {
    let mut base = attr * damage_factor(s);
    if crit {
        base *= 1.5f32;
    }
    base + 0.0f32
}

/// `util/Mth.java` `clamp(float value, float min, float max)`:
/// `value < min ? min : Math.min(value, max)`.
pub fn clampf(v: f32, min: f32, max: f32) -> f32 {
    if v < min { min } else { v.min(max) }
}

/// `CombatRules.getDamageAfterAbsorb` without enchantment effects
/// (`EnchantmentHelper.modifyArmorEffectiveness` returns its input for an
/// unenchanted weapon; the result is clamped to [0, 1]).
pub fn after_armor(damage: f32, total_armor: f32, toughness: f32) -> f32 {
    let t = 2.0f32 + toughness / 4.0f32;
    let real = clampf(total_armor - damage / t, total_armor * 0.2f32, 20.0f32);
    let fraction = real / 25.0f32;
    let modified = clampf(fraction, 0.0, 1.0);
    let mult = 1.0f32 - modified;
    damage * mult
}

/// `Mth.SIN` table entry: `(float) Math.sin((double) i / 10430.378350470453D)`.
fn sin_table(i: usize) -> f32 {
    ((i as f64) / 10430.378350470453).sin() as f32
}
/// `Mth.sin(double)`: `SIN[(int)((long)(i * 10430.378350470453D) & 65535L)]`.
pub fn mth_sin(v: f64) -> f32 {
    sin_table((((v * 10430.378350470453) as i64) & 65535) as usize)
}
/// `Mth.cos(double)`: `SIN[(int)((long)(i * 10430.378350470453D + 16384.0D) & 65535L)]`.
pub fn mth_cos(v: f64) -> f32 {
    sin_table((((v * 10430.378350470453 + 16384.0) as i64) & 65535) as usize)
}
/// `yRot * 0.017453292F` (float multiply), widened to double as in
/// `Player.causeExtraKnockback`/`doSweepAttack`.
pub fn yaw_rad(yaw: f32) -> f64 {
    f64::from(yaw * 0.017453292f32)
}

/// `Vec3.normalize`.
pub fn normalize(v: [f64; 3]) -> [f64; 3] {
    let d = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if d < 9.999999747378752E-6 {
        [0.0; 3]
    } else {
        [v[0] / d, v[1] / d, v[2] / d]
    }
}

/// `LivingEntity.knockback(power, xd, zd, ...)` applied to `delta`
/// (deterministic branch: `xd*xd + zd*zd >= 1e-5`).
/// `power *= 1.0D - KNOCKBACK_RESISTANCE`; if `power > 0`:
/// `delta = (d.x/2 - v.x, onGround ? min(0.4, d.y/2 + power) : d.y, d.z/2 - v.z)`
/// with `v = normalize(xd, 0, zd) * power`.
pub fn knockback(
    delta: [f64; 3],
    power: f64,
    xd: f64,
    zd: f64,
    kb_resistance: f64,
    on_ground: bool,
) -> [f64; 3] {
    let power = power * (1.0 - kb_resistance);
    if power <= 0.0 {
        return delta;
    }
    assert!(
        xd * xd + zd * zd >= 9.999999747378752E-6,
        "random knockback direction is not deterministic"
    );
    let n = normalize([xd, 0.0, zd]);
    let v = [n[0] * power, n[1] * power, n[2] * power];
    [
        delta[0] / 2.0 - v[0],
        if on_ground {
            (0.4f64).min(delta[1] / 2.0 + power)
        } else {
            delta[1]
        },
        delta[2] / 2.0 - v[2],
    ]
}
/// `LivingEntity.dealDefaultKnockback` power (`0.4000000059604645D`).
pub const DEFAULT_KNOCKBACK: f64 = 0.4000000059604645;

/// `network/LpVec3.java` write followed by read: the exact value a vanilla
/// client decodes for `v` (`ClientboundSetEntityMotionPacket`).
pub fn lp_vec3_roundtrip(v: [f64; 3]) -> [f64; 3] {
    let m = v[0].abs().max(v[1].abs()).max(v[2].abs());
    if m < 3.051944088384301E-5 {
        return [0.0; 3];
    }
    let scale = m.ceil() as i64; // Mth.ceilLong
    // Math.round(x) = floor(x + 0.5) for these non-negative arguments.
    let pack = |x: f64| ((x / scale as f64 * 0.5 + 0.5) * 32766.0 + 0.5).floor() as i64;
    let unpack = |q: i64| ((q & 32767) as f64).min(32766.0) * 2.0 / 32766.0 - 1.0;
    [
        unpack(pack(v[0])) * scale as f64,
        unpack(pack(v[1])) * scale as f64,
        unpack(pack(v[2])) * scale as f64,
    ]
}

/// `Mth.atan2(y, x)` (table-based approximation), ported exactly.
pub fn mth_atan2(mut y: f64, mut x: f64) -> f64 {
    let d2 = x * x + y * y;
    if d2.is_nan() {
        return f64::NAN;
    }
    let neg_y = y < 0.0;
    if neg_y {
        y = -y;
    }
    let neg_x = x < 0.0;
    if neg_x {
        x = -x;
    }
    let steep = y > x;
    if steep {
        std::mem::swap(&mut x, &mut y);
    }
    let rinv = fast_inv_sqrt(d2);
    x *= rinv;
    y *= rinv;
    let frac_bias = f64::from_bits(4805340802404319232);
    let yp = frac_bias + y;
    let index = yp.to_bits() as i32 as usize;
    let v = index as f64 / 256.0;
    let phi = v.asin();
    let c_phi = phi.cos();
    let s_phi = yp - frac_bias;
    let sd = y * c_phi - x * s_phi;
    let d = (6.0 + sd * sd) * sd * 0.16666666666666666;
    let mut theta = phi + d;
    if steep {
        theta = 1.5707963267948966 - theta;
    }
    if neg_x {
        theta = std::f64::consts::PI - theta;
    }
    if neg_y {
        theta = -theta;
    }
    theta
}
/// `Mth.fastInvSqrt(double)`.
fn fast_inv_sqrt(x: f64) -> f64 {
    let xhalf = 0.5 * x;
    let i = 6910469410427058090i64 - ((x.to_bits() as i64) >> 1);
    let x = f64::from_bits(i as u64);
    x * (1.5 - xhalf * x * x)
}
/// `ServerPlayer.indicateDamage`: `hurtDir = (float)(Mth.atan2(zd, xd) * 57.2957763671875D - (double) getYRot())`.
pub fn hurt_dir(xd: f64, zd: f64, victim_yaw: f32) -> f32 {
    (mth_atan2(zd, xd) * 57.2957763671875 - f64::from(victim_yaw)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Self-checks of the ports against values derivable by hand.
    #[test]
    fn combat_formula_ports_anchor_values() {
        // Diamond sword: 1 + (3 + 3) = 7, speed 4 - 2.4f.
        assert_eq!(attack_damage(3.0, 3.0), 7.0);
        assert_eq!(strength_scale(40, strength_delay(attack_speed(-2.4))), 1.0);
        assert_eq!(damage_factor(1.0), 1.0);
        // Fist: delay 5 ticks.
        assert_eq!(strength_delay(4.0), 5.0);
        assert_eq!(strength_scale(4, 5.0), 0.9f32);
        // No armor: unchanged.
        assert_eq!(after_armor(7.0, 0.0, 0.0), 7.0);
        // atan2 on the axes is exact.
        assert_eq!(mth_atan2(0.0, -2.0), std::f64::consts::PI);
        assert_eq!(mth_atan2(0.0, 2.0), 0.0);
        // LpVec3 round trip keeps 0.
        assert_eq!(lp_vec3_roundtrip([0.0; 3]), [0.0; 3]);
        // yaw -90 (facing +x): sin table entry 49153 is ~-1, cos is exactly 0.
        assert_eq!(mth_cos(yaw_rad(-90.0)), 0.0);
        assert!((mth_sin(yaw_rad(-90.0)) + 1.0).abs() < 1e-6);
    }
}
