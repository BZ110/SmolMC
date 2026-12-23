//! Sign-editor production support (SGN-01..03; ledger
//! `docs/vanilla-likeness/areas/protocol.md`): the FRONT/BACK slot
//! derivation (`SignBlockEntity.getSlotPlayerIsFacing`), the
//! `ChatFormatting` strip for inbound sign lines, the per-sign editor
//! state, and the sign BlockEntityData NBT payload.

use std::sync::OnceLock;

/// Per-position sign state. Vanilla keeps these fields on the block
/// entity (`SignBlockEntity.frontText`/`backText` +
/// `allowedPlayerEditor`); SmolMC has no block-entity store, so the hub
/// mirrors the same fields. LIMIT: sign text is session state — it does
/// not survive a world restart, matching the absence of any BE
/// persistence in SmolMC.
#[derive(Clone, Debug, Default)]
pub struct SignState {
    pub front: [String; 4],
    pub back: [String; 4],
    /// `SignBlockEntity.getPlayerWhoMayEdit` — set by
    /// `SignBlock.openTextEdit` (`SignBlock.java:178-181`), cleared by a
    /// successful `updateSignText` (`SignBlockEntity.java:154`).
    pub editor: Option<[u8; 16]>,
}

/// `ChatFormatting.stripFormatting` (`ChatFormatting.java:12,26-28`):
/// removes every `(?i)§[0-9A-FK-OR]` occurrence. Characters outside the
/// class survive — '§z' keeps both bytes, '§a' loses the pair.
pub fn strip_formatting(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        let pair = c == '\u{a7}'
            && chars.peek().is_some_and(|&n| {
                matches!(
                    n,
                    // `(?i)§[0-9A-FK-OR]` — note `K-O` is a RANGE (K, L,
                    // M, N, O: obfuscated/bold/strikethrough/underline/
                    // italic), not two discrete letters.
                    '0'..='9' | 'a'..='f' | 'A'..='F' | 'k'..='o' | 'K'..='O' | 'r' | 'R'
                )
            });
        if pair {
            chars.next();
            continue;
        }
        out.push(c);
    }
    out
}

/// `Mth.fastInvSqrt` (`Mth.java:391-398`): the bit-trick initial guess
/// plus one Newton–Raphson step; pure integer/float arithmetic, no libm.
fn fast_inv_sqrt(x: f64) -> f64 {
    let xhalf = 0.5 * x;
    let i = 6910469410427058090u64.wrapping_sub(x.to_bits() >> 1);
    let mut x = f64::from_bits(i);
    x *= 1.5 - xhalf * x * x;
    x
}

/// `Mth.FRAC_BIAS` (`Mth.java:46`): 2^44, so `FRAC_BIAS + y` for
/// `y ∈ [0, 1]` keeps the exponent fixed and its low 32 mantissa bits
/// equal `round(y · 256)` — the table index range [0, 256].
const FRAC_BIAS: f64 = f64::from_bits(4805340802404319232);

/// The 257-entry asin/cos tables, built exactly like the Java static
/// initializer (`Mth.java:794-801`): `asin(ind/256)` and `cos(asin(ind/256))`.
/// Java's `Math.asin`/`Math.cos` and Rust's `f64::asin`/`cos` agree to at
/// most 1 ulp here; every FRONT/BACK boundary geometry runs through index
/// 0, where `asin(0) = 0` / `cos(0) = 1` are exact in any implementation.
fn atan_tables() -> (&'static [f64; 257], &'static [f64; 257]) {
    static ASIN: OnceLock<[f64; 257]> = OnceLock::new();
    static COS: OnceLock<[f64; 257]> = OnceLock::new();
    let asin = ASIN.get_or_init(|| std::array::from_fn(|i| (i as f64 / 256.0).asin()));
    let cos = COS.get_or_init(|| std::array::from_fn(|i| (i as f64 / 256.0).asin().cos()));
    (asin, cos)
}

/// `Mth.atan2` (`Mth.java:401-452`): abs/steep normalization, the
/// polynomial correction `phi + (6 + sd²)·sd/6`, then the steep/negX/negY
/// reflections — the same control flow as the Java original.
fn mth_atan2(y: f64, x: f64) -> f64 {
    let d2 = x * x + y * y;
    if d2.is_nan() {
        return f64::NAN;
    }
    let neg_y = y < 0.0;
    let y = if neg_y { -y } else { y };
    let neg_x = x < 0.0;
    let x = if neg_x { -x } else { x };
    let steep = y > x;
    let (x, y) = if steep { (y, x) } else { (x, y) };
    let rinv = fast_inv_sqrt(d2);
    let x = x * rinv;
    let y = y * rinv;
    let yp = FRAC_BIAS + y;
    // `(int) Double.doubleToRawLongBits(yp)` — low 32 bits; the index is
    // `round(y · 256) ∈ [0, 256]` for the normalized `y ≤ 1`.
    let index = (yp.to_bits() & 0xffff_ffff) as usize;
    debug_assert!(index <= 256, "atan2 table index {index}");
    let (asin_tab, cos_tab) = atan_tables();
    let phi = asin_tab[index];
    let c_phi = cos_tab[index];
    let s_phi = yp - FRAC_BIAS;
    let sd = y * c_phi - x * s_phi;
    let d = (6.0 + sd * sd) * sd * 0.16666666666666666;
    let mut theta = phi + d;
    if steep {
        // The Java original inlines `1.5707963267948966` — the same double
        // as `f64::consts::FRAC_PI_2`.
        theta = std::f64::consts::FRAC_PI_2 - theta;
    }
    if neg_x {
        theta = std::f64::consts::PI - theta;
    }
    if neg_y {
        theta = -theta;
    }
    theta
}

/// `RotationSegment.convertToDegrees` (`RotationSegment.java:55-57`) via
/// `SegmentedAnglePrecision.toDegrees` (`SegmentedAnglePrecision.java:55-59`):
/// segment · 22.5°, values ≥ 180° shifted by −360°. Signs use the 16-segment
/// rotation property (mask 15).
fn rotation_degrees(rotation: i32) -> f32 {
    let degrees = (rotation & 15) as f32 * 22.5;

    if degrees >= 180.0 {
        degrees - 360.0
    } else {
        degrees
    }
}

/// `Mth.degreesDifferenceAbs` (`Mth.java:255-268`): `|wrapDegrees(b − a)|`,
/// with `wrapDegrees` = `% 360`, then ≥ 180 → −360, < −180 → +360.
fn degrees_difference_abs(a: f32, b: f32) -> f32 {
    let mut f = (b - a) % 360.0;
    if f >= 180.0 {
        f -= 360.0;
    }
    if f < -180.0 {
        f += 360.0;
    }
    f.abs()
}

/// `SignBlockEntity.getSlotPlayerIsFacing` (`SignBlockEntity.java:69-83`):
/// the player position minus the sign hitbox centre (offset (0.5, 0.5, 0.5),
/// `SignBlock.getSignHitboxCenterPosition:153-155`),
/// `playerYRot = atan2(zd, xd) · 57.2957763671875 − 90`, and the
/// `degreesDifferenceAbs(signYRot, playerYRot) ≤ 90` (inclusive) test.
/// Returns the wire slot id: BACK 0 / FRONT 1 (`SignTextSlot.java:11`).
pub fn sign_slot(player: [f64; 3], pos: [i32; 3], rotation: i32) -> u8 {
    let xd = player[0] - (f64::from(pos[0]) + 0.5);
    let zd = player[2] - (f64::from(pos[2]) + 0.5);
    let player_y_rot = (mth_atan2(zd, xd) * 57.2957763671875) as f32 - 90.0;
    let sign_y_rot = rotation_degrees(rotation);
    if degrees_difference_abs(sign_y_rot, player_y_rot) <= 90.0 {
        1
    } else {
        0
    }
}

fn nbt_name(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u16).to_be_bytes());
    out.extend_from_slice(s.as_bytes());
}

/// The `messages` list payload: tag 0x09, element type string (0x08),
/// fixed count 4, then four length-prefixed UTF-8 strings. Plain-string
/// components are valid `ComponentSerialization` NBT (the harness
/// `Text::plain` accepts the String tag directly).
fn nbt_messages(out: &mut Vec<u8>, lines: &[String; 4]) {
    out.push(0x09);
    nbt_name(out, "messages");
    out.push(0x08);
    out.extend_from_slice(&4i32.to_be_bytes());
    for line in lines {
        nbt_name(out, line);
    }
}

/// The sign BlockEntityData NBT payload (`SignBlockEntity.saveAdditional:111-120`):
/// `front_text`/`back_text` (`SignText.CODEC` — `filtered_messages` omitted
/// while equal, `SignText.java:115-117`; `color`/`has_glowing_text` omitted
/// at their defaults) plus `is_waxed`. The root compound is NAMELESS: the
/// BED stream reads entries directly after the root tag byte (harness
/// `codec.rs` `Rd::nbt`).
pub fn sign_bed_nbt(front: &[String; 4], back: &[String; 4]) -> Vec<u8> {
    let mut out = vec![0x0a];
    out.push(0x0a);
    nbt_name(&mut out, "front_text");
    nbt_messages(&mut out, front);
    out.push(0x00);
    out.push(0x0a);
    nbt_name(&mut out, "back_text");
    nbt_messages(&mut out, back);
    out.push(0x00);
    out.push(0x01);
    nbt_name(&mut out, "is_waxed");
    out.push(0x00);
    out.push(0x00);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_matches_chat_formatting_class() {
        assert_eq!(strip_formatting("§ahello"), "hello");
        assert_eq!(strip_formatting("§lbold"), "bold");
        assert_eq!(strip_formatting("§zkeep"), "§zkeep");
        assert_eq!(strip_formatting("§R§r§0§9§f"), "");
        assert_eq!(strip_formatting("no codes"), "no codes");
        assert_eq!(strip_formatting("trailing §"), "trailing §");
    }

    #[test]
    fn slot_matrix_rotation_zero() {
        // Exact traces from the ledger tests: south FRONT, north BACK,
        // east/west FRONT at the inclusive 90° boundary.
        assert_eq!(sign_slot([2.5, 64.0, 3.0], [2, 64, 1], 0), 1);
        assert_eq!(sign_slot([2.5, 64.0, -1.0], [2, 64, 1], 0), 0);
        assert_eq!(sign_slot([4.5, 64.0, 1.5], [2, 64, 1], 0), 1);
        assert_eq!(sign_slot([0.5, 64.0, 1.5], [2, 64, 1], 0), 1);
    }

    #[test]
    fn atan2_matches_reference_points() {
        // Axis cases are exact through table index 0.
        assert_eq!(mth_atan2(1.5, 0.0), std::f64::consts::FRAC_PI_2);
        assert_eq!(mth_atan2(-2.5, 0.0), -std::f64::consts::FRAC_PI_2);
        assert_eq!(mth_atan2(0.0, 2.0), 0.0);
        assert_eq!(mth_atan2(0.0, -2.0), std::f64::consts::PI);
        // Quadrant sanity: the polynomial correction is an approximation —
        // measured max deviation from libm over the circle is 7.5e-6 rad
        // (same in the Java original); axis cases above are exact. A
        // table/index/reflection bug would show O(1) errors here.
        for k in 0..360 {
            let a = f64::from(k).to_radians();
            let expected = if a > std::f64::consts::PI {
                a - 2.0 * std::f64::consts::PI
            } else {
                a
            };
            let got = mth_atan2(a.sin(), a.cos());
            assert!((got - expected).abs() < 1e-5, "angle {k}: got {got}");
        }
    }
}
