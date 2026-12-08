//! Configured creepers: powered (charged) blasts per difficulty, the 2·radius
//! damage boundary, shields against a powered blast, and the `Fuse` /
//! `ExplosionRadius` NBT (awaiting independent validation).
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `world/entity/monster/Creeper.java` `readAdditionalSaveData`: `powered`
//!   → `DATA_IS_POWERED` (entity data 17), `Fuse` → `maxSwell` (default 30),
//!   `ExplosionRadius` → `explosionRadius` (default 3), `ignited` →
//!   `ignite()`. `tick`: an ignited creeper sets swell dir 1; at swell 0 it
//!   plays entity.creeper.primed; `swell += 1`; at `swell >= maxSwell` it
//!   calls `explodeCreeper`: `level.explode(this, x, y, z, explosionRadius ·
//!   (powered ? 2 : 1), MOB)` at its feet. Primed sound → explosion is
//!   therefore `maxSwell − 1` ticks (both in creeper ticks, which `tick step`
//!   drives on stock).
//! - `world/level/ServerExplosion.java` `hurtEntities`: entities with
//!   `dist = |feet − center| / (2·radius) <= 1.0` take
//!   `ExplosionDamageCalculator.getEntityDamageAmount` =
//!   `(float)(((p² + p) / 2) · 7 · 2·radius + 1)`, `p = (1 − dist)·exposure`;
//!   at exactly `dist == 1` that is 1.0 whatever the exposure; beyond it
//!   nothing. Exposure on the flat arena with the center at y = 64 is 1.0
//!   (see `edge_mobs_explosions`, stock-confirmed).
//! - `world/damagesource/DamageSources.java` `explosion` → `player_explosion`
//!   (cause = direct = creeper), scaling `always` (`Player.hurtServer`).
//! - `world/entity/LivingEntity.java` `applyItemBlocking`; Items.SHIELD wear
//!   `floor(1 + blocked)` for blocked ≥ 3, applied to the scaled damage.
use super::edge_mobs_support::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// NoAI creeper with extra NBT, already ignited.
fn ignited(extra: &str) -> String {
    format!("{{NoAI:1b,ignited:1b,PersistenceRequired:1b{extra}}}")
}

/// Summons an ignited creeper at `pos` and waits for its explosion.
/// Returns (victim, creeper id, events since the summon).
async fn blast(
    b: &Backend,
    diff: Diff,
    items: &[(usize, &str, i32)],
    shield: bool,
    pos: [f64; 3],
    extra: &str,
) -> (Client, i32, Vec<Event>) {
    let v = arena(b, diff, items).await;
    if shield {
        raise_shield(b, &v).await;
    }
    let m = v.mark();
    let c = summon_configured(b, &v, "creeper", pos, &ignited(extra)).await;
    b.until(&v, 60, "ignited creeper explosion", move |st| {
        !explosions(&st.events[m..]).is_empty()
    })
    .await;
    b.tick(2).await;
    let ev = v.events_since(m);
    (v, c, ev)
}

/// VANILLA: see module doc. Powered creeper (radius 3·2 = 6) 10 blocks from
///   the victim's feet: dist = 10/12, p = 1/6 → raw
///   ((1/36 + 1/6)/2)·7·12 + 1 = 9.166667 (float port), scaled `always`.
/// EXPECT: DATA_IS_POWERED (17) true on the creeper; Explode at (10.5, 64,
///   0.5) radius 6.0; one DamageEvent(player_explosion, creeper, creeper);
///   health 20 − scaled: EASY 14.416667 (5.5833335), NORMAL 10.833333,
///   HARD ≈6.25 (13.75, float-rounded; asserted bit-exactly via the port).
/// DETECTS: the charged multiplier ignored, damage falloff from the
///   unmultiplied radius (no damage at 10 blocks), unscaled damage.
/// LIMITS: SmolMC: NBT summon (and `/difficulty` for NORMAL/HARD) MISSING.
async fn powered_at_10(b: &Backend, diff: Diff) {
    let pos = [10.5, 64.0, 0.5];
    let (v, c, ev) = blast(b, diff, &[], false, pos, ",powered:1b").await;
    let powered = ev.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == c => values
            .iter()
            .find(|(k, _)| *k == 17)
            .map(|(_, v)| v.clone()),
        _ => None,
    });
    assert_eq!(
        powered,
        Some(MetaValue::Bool(true)),
        "PRECONDITION: DATA_IS_POWERED"
    );
    let ex = explosions(&ev);
    assert_eq!(
        (ex[0].1, ex[0].2),
        (pos, 6.0),
        "powered explosion center and radius"
    );
    let got: Vec<_> = hits(&ev, v.entity())
        .iter()
        .map(|h| (h.1, h.2, h.3))
        .collect();
    assert_eq!(
        got,
        vec![(dmg_type(&v, "player_explosion"), c, c)],
        "DamageEvent:\n{}",
        quiet(&ev)
    );
    let raw = explosion_damage(pos, A_POS, 6.0, 1.0);
    assert_health(
        &v,
        health_after(20.0, scaled(raw, diff)),
        &format!(
            "powered creeper 10 blocks away on {} (raw {raw})",
            diff.name()
        ),
    );
    v.assert_healthy();
}

/// VANILLA: `hurtEntities` boundary. Powered radius 6: at exactly 12.0
///   blocks dist = 1.0 → damage 1.0 (EASY `min(1.5, 1)` = 1.0); at 12.25
///   blocks dist > 1 → no damage. Unpowered (radius 3, 2r = 6) at 10 blocks
///   → no damage.
/// EXPECT: 12.0: one DamageEvent, health 19.0; 12.25 and unpowered 10: an
///   Explode packet but no DamageEvent, health 20.
/// DETECTS: `<` instead of `<=` at the edge, an off-by-one reach, a radius
///   that ignores `powered`.
/// LIMITS: SmolMC: NBT summon MISSING.
async fn boundary(b: &Backend, pos: [f64; 3], powered: bool, want: f32) {
    let extra = if powered { ",powered:1b" } else { "" };
    let (v, _, ev) = blast(b, Diff::Easy, &[], false, pos, extra).await;
    let ex = explosions(&ev);
    assert_eq!(
        (ex[0].1, ex[0].2),
        (pos, if powered { 6.0 } else { 3.0 }),
        "explosion center and radius"
    );
    assert_eq!(
        hits(&ev, v.entity()).len(),
        usize::from(want < 20.0),
        "DamageEvents at {pos:?} (powered {powered}):\n{}",
        quiet(&ev)
    );
    assert_health(&v, want, &format!("creeper at {pos:?}, powered {powered}"));
    v.assert_healthy();
}

/// VANILLA: shield raised towards a powered blast 10 blocks away (source
///   position = the creeper, inside the 90° block arc). EASY scaled
///   5.5833335 → fully blocked, wear `floor(1 + 5.5833335)` = 6.
/// EXPECT: no DamageEvent, item.shield.block once, health 20, shield damage 6.
/// DETECTS: powered blasts bypassing shields, wear from the raw 9.17.
/// LIMITS: SmolMC: NBT summon MISSING.
async fn powered_vs_shield(b: &Backend) {
    let pos = [10.5, 64.0, 0.5];
    let (v, _, ev) = blast(
        b,
        Diff::Easy,
        &[(OFFHAND, "shield", 1)],
        true,
        pos,
        ",powered:1b",
    )
    .await;
    assert!(
        hits(&ev, v.entity()).is_empty(),
        "powered blast went through the shield:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        sound_ticks(&ev, "item.shield.block").len(),
        1,
        "one block sound:\n{}",
        quiet(&ev)
    );
    assert_health(&v, 20.0, "shield-blocked powered blast");
    let blocked = scaled(explosion_damage(pos, A_POS, 6.0, 1.0), Diff::Easy);
    assert_eq!(
        slot_damage(&v, OFFHAND),
        Some(shield_wear(blocked)),
        "shield after blocking {blocked}: {}",
        slot_show(&v, OFFHAND)
    );
    v.assert_healthy();
}

/// VANILLA: `Fuse` sets `maxSwell`; the explosion comes `maxSwell − 1`
///   creeper ticks after entity.creeper.primed. `ExplosionRadius:1b` with
///   `powered` gives radius 1·2 = 2.
/// EXPECT: Fuse 10: Explode exactly 9 ticks after the primed sound, radius
///   3.0. ExplosionRadius 1 + powered: radius 2.0 after the default 29 ticks.
/// DETECTS: NBT fuse/radius ignored, the multiplier applied to the default
///   radius instead of the configured one.
/// LIMITS: SmolMC: NBT summon MISSING.
async fn fuse_and_radius(b: &Backend, extra: &str, ticks: u64, radius: f32) {
    let (v, _, ev) = blast(b, Diff::Easy, &[], false, [6.5, 64.0, 0.5], extra).await;
    let primed = sound_ticks(&ev, "entity.creeper.primed");
    let ex = explosions(&ev);
    assert!(!primed.is_empty(), "no primed sound:\n{}", quiet(&ev));
    assert_eq!(
        (ex[0].0 - primed[0], ex[0].2),
        (ticks, radius),
        "(primed → explosion ticks, radius) for {extra}"
    );
    v.assert_healthy();
}

dual! {
    /// Powered at 10 blocks, EASY: 14.416667.
    powered_creeper_10_blocks_easy / stock_powered_creeper_10_blocks_easy => powered_at_10(Diff::Easy);
    /// Powered at 10 blocks, NORMAL: 10.833333.
    powered_creeper_10_blocks_normal / stock_powered_creeper_10_blocks_normal => powered_at_10(Diff::Normal);
    /// Powered at 10 blocks, HARD: 6.25.
    powered_creeper_10_blocks_hard / stock_powered_creeper_10_blocks_hard => powered_at_10(Diff::Hard);
    /// Exactly 2·radius: 1.0 damage.
    powered_creeper_exactly_12_blocks_deals_1 / stock_powered_creeper_exactly_12_blocks_deals_1 => boundary([12.5, 64.0, 0.5], true, 19.0);
    /// Beyond 2·radius (12.25 blocks; x 12.75 because `/summon` centre-corrects
    /// integer x/z, `WorldCoordinates.parseDouble(…, centerCorrect)`): nothing.
    powered_creeper_12_25_blocks_no_damage / stock_powered_creeper_12_25_blocks_no_damage => boundary([12.75, 64.0, 0.5], true, 20.0);
    /// Unpowered at 10 blocks: nothing.
    unpowered_creeper_10_blocks_no_damage / stock_unpowered_creeper_10_blocks_no_damage => boundary([10.5, 64.0, 0.5], false, 20.0);
    /// Shield vs powered blast: wear 6.
    shield_blocks_powered_creeper_wear_6 / stock_shield_blocks_powered_creeper_wear_6 => powered_vs_shield();
    /// Fuse 10: 9 ticks.
    creeper_fuse_10_explodes_9_ticks_after_primed / stock_creeper_fuse_10_explodes_9_ticks_after_primed => fuse_and_radius(",Fuse:10s", 9, 3.0);
    /// ExplosionRadius 1, powered: radius 2.
    creeper_explosion_radius_1_powered_is_2 / stock_creeper_explosion_radius_1_powered_is_2 => fuse_and_radius(",powered:1b,ExplosionRadius:1b", 29, 2.0);
}

#[test]
fn edge_mobcfg_creeper_anchors() {
    let d = explosion_damage([10.5, 64.0, 0.5], A_POS, 6.0, 1.0);
    assert!((d - 9.166_667).abs() < 1e-5, "{d}");
    assert_eq!(explosion_damage([12.5, 64.0, 0.5], A_POS, 6.0, 1.0), 1.0);
    assert!((health_after(20.0, scaled(d, Diff::Easy)) - 14.416_667).abs() < 1e-5);
    assert!((health_after(20.0, scaled(d, Diff::Hard)) - 6.25).abs() < 1e-5);
    assert_eq!(shield_wear(scaled(d, Diff::Easy)), 6);
}
