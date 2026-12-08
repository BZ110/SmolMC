//! Creeper explosions and difficulty-scaled explosion damage on players,
//! including PEACEFUL (awaiting independent validation).
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `world/entity/monster/Creeper.java` `tick`: before `super.tick()` (so
//!   before the goals of the same tick), an ignited creeper sets swell dir 1;
//!   with dir > 0 and swell 0 it plays entity.creeper.primed (volume 1.0,
//!   pitch 0.5); `swell += dir`; at `swell >= maxSwell` (30) it calls
//!   `explodeCreeper`: `level.explode(this, x, y, z, 3 · (powered ? 2 : 1),
//!   MOB)` at its feet and discards itself. The primed sound (swell 0 → 1)
//!   and the explosion (29 → 30) are therefore exactly 29 ticks apart.
//!   `world/entity/ai/goal/SwellGoal.java`: dir 1 while the target is within
//!   7 blocks and visible, starting when it is within 3.
//! - `world/level/ServerExplosion.java` `hurtEntities`: for every entity with
//!   `dist = |feet − center| / (2·radius) <= 1`,
//!   `hurtServer(damageSource, ExplosionDamageCalculator.getEntityDamageAmount)`
//!   = `(float)(((p² + p) / 2) · 7 · 2·radius + 1)` with
//!   `p = (1 − dist) · getSeenPercent`. `hurtEntities` runs before blocks are
//!   destroyed.
//! - `world/damagesource/DamageSources.java` `explosion(Explosion)`:
//!   `explosion(direct, Explosion.getIndirectSourceEntity(direct))`; the
//!   indirect source of a LivingEntity is itself and of a PrimedTnt its owner,
//!   so both a creeper blast and a TNT primed by a player are
//!   `player_explosion` (type chosen when both entities are non-null) with
//!   cause creeper / player and direct creeper / TNT. Scaling `always`.
//! - `world/entity/player/Player.java` `hurtServer`: PEACEFUL makes the damage
//!   0 → returns false (no DamageEvent, no health change).
//! - `world/entity/LivingEntity.java` `applyItemBlocking`: explosions are not
//!   in `#bypasses_shield`; the source position of an entity-sourced explosion
//!   is the direct entity's position; not a projectile, so `blockUsingItem`.
//!
//! EXPOSURE: on flat ground with the creeper's feet at y = 64.0 every
//! `getSeenPercent` ray from the victim's box (y ∈ [64, 65.8]) to the center
//! ends exactly on the top face of the grass at y = 64 (`AABB.clip` accepts a
//! face only at `0 < s < 1`, here s = 1 exactly) or runs along y = 64 in air,
//! so the exposure is 1.0. The tests require center y = 64.0 as a
//! precondition. The stock witnesses check this reasoning.
use super::edge_mobs_support::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const CREEPER_POS: [f64; 3] = [2.5, 64.0, 0.5];
const PLAIN: &str = "{PersistenceRequired:1b}";

/// Summons an AI creeper 2 blocks in front of the victim and waits for its
/// explosion. Returns (victim, creeper, mark, explosion center).
async fn creeper_blast(
    b: &Backend,
    diff: Diff,
    items: &[(usize, &str, i32)],
    shield: bool,
) -> (Client, i32, usize, [f64; 3]) {
    let v = arena(b, diff, items).await;
    if shield {
        raise_shield(b, &v).await;
    }
    let m = v.mark();
    let c = summon(b, &v, "creeper", CREEPER_POS, PLAIN).await;
    b.until(&v, 200, "creeper explosion", move |st| {
        !explosions(&st.events[m..]).is_empty()
    })
    .await;
    b.tick(2).await;
    let ex = explosions(&v.events_since(m));
    assert_eq!(ex.len(), 1, "one explosion");
    let center = ex[0].1;
    // EXPOSURE (module doc) holds for any center at or above the ground.
    assert!(
        center[1] >= 64.0,
        "PRECONDITION: explosion center above the ground (center {center:?})"
    );
    (v, c, m, center)
}

/// VANILLA: see module doc (`Creeper.tick`).
/// EXPECT: Explode (radius 3.0) exactly 29 ticks after entity.creeper.primed,
///   and the creeper is removed.
/// DETECTS: off-by-one fuses, fuses counted from targeting, wrong radius,
///   creepers surviving their explosion.
async fn creeper_fuse(b: &Backend) {
    let (v, c, m, _) = creeper_blast(b, Diff::Easy, &[], false).await;
    let ev = v.events_since(m);
    let primed = sound_ticks(&ev, "entity.creeper.primed");
    let ex = explosions(&ev);
    assert!(
        !primed.is_empty(),
        "no entity.creeper.primed:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        (ex[0].0 - primed[0], ex[0].2),
        (29, 3.0),
        "(ticks from primed to explosion, radius):\n{}",
        quiet(&ev)
    );
    assert!(
        !v.st().entities.contains_key(&c),
        "creeper still tracked after exploding"
    );
    v.assert_healthy();
}

/// VANILLA: `Creeper.explodeCreeper`: `level.explode(this, getX(), getY(),
///   getZ(), ...)`, the creeper's feet. SwellGoal stopped its navigation
///   when swelling began, so it stands still on the flat ground (y 64) for the
///   last 29 ticks and its last synchronised position is where it explodes.
/// EXPECT: Explode center = (x, 64.0, z) of the creeper's last tracked
///   position (x, z within 1e-3; y exact).
/// DETECTS: explosions centred at the body middle or eye height (a raised
///   center changes the falloff of every damaged entity).
async fn creeper_center_at_feet(b: &Backend) {
    let v = arena(b, Diff::Easy, &[]).await;
    let m = v.mark();
    let c = summon(b, &v, "creeper", CREEPER_POS, PLAIN).await;
    b.until(&v, 200, "creeper primed", move |st| {
        !sound_ticks(&st.events[m..], "entity.creeper.primed").is_empty()
    })
    .await;
    b.tick(20).await;
    let pos = v
        .st()
        .entities
        .get(&c)
        .map(|e| e.pos)
        .expect("creeper tracked while swelling");
    b.until(&v, 20, "creeper explosion", move |st| {
        !explosions(&st.events[m..]).is_empty()
    })
    .await;
    let center = explosions(&v.events_since(m))[0].1;
    assert!(
        center[1] == 64.0 && (center[0] - pos[0]).abs() < 1e-3 && (center[2] - pos[2]).abs() < 1e-3,
        "explosion center {center:?}, creeper feet {pos:?}"
    );
    v.assert_healthy();
}

/// VANILLA: see module doc. Damage = getEntityDamageAmount(center, victim
///   feet, radius 3, exposure 1) scaled by `Player.hurtServer` (`always`),
///   health clamped at 0.
/// EXPECT: one DamageEvent(player_explosion, cause creeper, direct creeper)
///   and health exactly max(0, 20 − scaled) computed from the observed
///   explosion center (bit-faithful float port in `edge_mobs_support`).
/// WHY: the creeper's AI decides where it stands, so the center is read from
///   the Explode packet (exact doubles); the formula is deterministic in it.
/// DETECTS: unscaled explosion damage, `explosion` instead of
///   `player_explosion`, missing attribution, wrong falloff.
/// LIMITS: on NORMAL and HARD a creeper within its 3-block trigger range
///   usually kills an unarmoured player, so the expected health may be 0.
async fn creeper_damage(b: &Backend, diff: Diff) {
    let (v, c, m, center) = creeper_blast(b, diff, &[], false).await;
    let ev = v.events_since(m);
    let raw = explosion_damage(center, A_POS, 3.0, 1.0);
    assert_health(
        &v,
        health_after(20.0, scaled(raw, diff)),
        &format!("creeper at {center:?} on {} (raw {raw})", diff.name()),
    );
    let got: Vec<_> = hits(&ev, v.entity())
        .iter()
        .map(|h| (h.1, h.2, h.3))
        .collect();
    assert_eq!(
        got,
        vec![(dmg_type(&v, "player_explosion"), c, c)],
        "creeper blast DamageEvent:\n{}",
        quiet(&ev)
    );
    v.assert_healthy();
}

/// VANILLA: a NoAI creeper summoned ignited (`readAdditionalSaveData`
///   "ignited" → `ignite`) swells in `Creeper.tick` without AI and explodes
///   at its summon position, 4 blocks from the victim's feet:
///   p = 1 − 4/6 = 1/3 → raw 10.333333.
/// EXPECT: center (4.5, 64, 0.5); health 13.833333 (EASY, 6.1666665),
///   9.666667 (NORMAL), 4.5 (HARD, 15.5).
/// DETECTS: the per-difficulty explosion scaling at a distance where every
///   difficulty is survivable.
/// LIMITS: SmolMC cannot spawn a NoAI or pre-ignited creeper (MISSING
///   fixture).
async fn creeper_fixed_distance(b: &Backend, diff: Diff) {
    let v = arena(b, diff, &[]).await;
    let m = v.mark();
    let c = summon_configured(
        b,
        &v,
        "creeper",
        [4.5, 64.0, 0.5],
        "{NoAI:1b,ignited:1b,PersistenceRequired:1b}",
    )
    .await;
    b.until(&v, 40, "ignited creeper explosion", move |st| {
        !explosions(&st.events[m..]).is_empty()
    })
    .await;
    b.tick(2).await;
    let ev = v.events_since(m);
    let ex = explosions(&ev);
    assert_eq!(
        (ex[0].1, ex[0].2),
        ([4.5, 64.0, 0.5], 3.0),
        "explosion center and radius"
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
    assert_health(
        &v,
        health_after(
            20.0,
            scaled(explosion_damage([4.5, 64.0, 0.5], A_POS, 3.0, 1.0), diff),
        ),
        &format!("creeper 4 blocks away on {}", diff.name()),
    );
    v.assert_healthy();
}

/// VANILLA: see module doc (`applyItemBlocking`). The raised shield faces the
///   creeper, so the whole (scaled) blast is blocked: item.shield.block, no
///   DamageEvent, wear `floor(1 + scaled)` (≥ 3 for any creeper within its
///   trigger range).
/// EXPECT: no DamageEvent, health 20, one block sound, shield damage
///   floor(1 + EASY-scaled damage from the observed center).
/// DETECTS: explosions bypassing shields, wear from the unscaled damage.
async fn shield_blocks_creeper(b: &Backend) {
    let (v, _, m, center) = creeper_blast(b, Diff::Easy, &[(OFFHAND, "shield", 1)], true).await;
    let ev = v.events_since(m);
    assert!(
        hits(&ev, v.entity()).is_empty(),
        "blast went through the shield:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        sound_ticks(&ev, "item.shield.block").len(),
        1,
        "one block sound:\n{}",
        quiet(&ev)
    );
    assert_health(&v, 20.0, "shield-blocked creeper blast");
    let blocked = scaled(explosion_damage(center, A_POS, 3.0, 1.0), Diff::Easy);
    assert_eq!(
        slot_damage(&v, OFFHAND),
        Some(shield_wear(blocked)),
        "shield after blocking {blocked}: {}",
        slot_show(&v, OFFHAND)
    );
    v.assert_healthy();
}

/// VANILLA: `TntBlock.useItemOn` with flint and steel → `prime(level, pos,
///   player)` → PrimedTnt owned by the player, fuse 80; its explosion
///   (radius 4) is `player_explosion` with cause = the player and direct =
///   the TNT; `always` scaling: PEACEFUL → 0 → `Player.hurtServer` returns
///   false.
/// EXPECT: PEACEFUL: no DamageEvent for the victim and health 20 after the
///   explosion. EASY (control): exactly one DamageEvent(player_explosion,
///   cause victim, direct TNT) and health below 20.
/// DETECTS: PEACEFUL not cancelling `always`-scaled damage, explosions
///   bypassing difficulty, own TNT not attributed to its igniter.
/// LIMITS: the TNT's launch drift is random, so the EASY amount is not
///   asserted exactly.
async fn own_tnt(b: &Backend, diff: Diff) {
    let v = arena(b, diff, &[(HOTBAR0, "flint_and_steel", 1)]).await;
    b.set_block([2, 64, 0], "tnt", &[("unstable", "false")])
        .await;
    b.tick(1).await;
    let m = v.mark();
    v.send_all(vec![
        out::use_item_on(0, [2, 64, 0], 4, [0.0, 0.5, 0.5], false, 1),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.until(&v, 100, "TNT explosion", move |st| {
        !explosions(&st.events[m..]).is_empty()
    })
    .await;
    b.tick(2).await;
    let ev = v.events_since(m);
    let tnt: Vec<i32> = adds(&ev, "tnt").iter().map(|a| a.1).collect();
    assert_eq!(
        tnt.len(),
        1,
        "PRECONDITION: one primed TNT:\n{}",
        quiet(&ev)
    );
    let got: Vec<_> = hits(&ev, v.entity())
        .iter()
        .map(|h| (h.1, h.2, h.3))
        .collect();
    if diff == Diff::Peaceful {
        assert_eq!(
            got,
            vec![],
            "PEACEFUL: no DamageEvent from the player's own TNT"
        );
        assert_health(&v, 20.0, "PEACEFUL own TNT");
    } else {
        assert_eq!(
            got,
            vec![(dmg_type(&v, "player_explosion"), v.entity(), tnt[0])],
            "own TNT DamageEvent:\n{}",
            quiet(&ev)
        );
        assert!(
            health(&v) < 20.0,
            "own TNT must hurt on {}: health {}",
            diff.name(),
            health(&v)
        );
    }
    v.assert_healthy();
}

dual! {
    /// Fuse: 29 ticks from primed sound to explosion.
    creeper_explodes_29_ticks_after_primed_sound / stock_creeper_explodes_29_ticks_after_primed_sound => creeper_fuse();
    /// Explosion centred on the creeper's feet.
    creeper_explosion_centered_on_its_feet / stock_creeper_explosion_centered_on_its_feet => creeper_center_at_feet();
    /// EASY blast from the observed center.
    creeper_blast_damage_easy / stock_creeper_blast_damage_easy => creeper_damage(Diff::Easy);
    /// NORMAL blast from the observed center.
    creeper_blast_damage_normal / stock_creeper_blast_damage_normal => creeper_damage(Diff::Normal);
    /// HARD blast from the observed center.
    creeper_blast_damage_hard / stock_creeper_blast_damage_hard => creeper_damage(Diff::Hard);
    /// EASY at 4 blocks: 13.833333.
    ignited_creeper_4_blocks_easy / stock_ignited_creeper_4_blocks_easy => creeper_fixed_distance(Diff::Easy);
    /// NORMAL at 4 blocks: 9.666667.
    ignited_creeper_4_blocks_normal / stock_ignited_creeper_4_blocks_normal => creeper_fixed_distance(Diff::Normal);
    /// HARD at 4 blocks: 4.5.
    ignited_creeper_4_blocks_hard / stock_ignited_creeper_4_blocks_hard => creeper_fixed_distance(Diff::Hard);
    /// Shield blocks the blast and wears by the scaled damage.
    shield_blocks_creeper_blast_easy / stock_shield_blocks_creeper_blast_easy => shield_blocks_creeper();
    /// PEACEFUL: own TNT deals nothing.
    peaceful_own_tnt_deals_no_damage / stock_peaceful_own_tnt_deals_no_damage => own_tnt(Diff::Peaceful);
    /// EASY control: own TNT hurts, attributed to the igniter.
    easy_own_tnt_damages_igniter / stock_easy_own_tnt_damages_igniter => own_tnt(Diff::Easy);
}
