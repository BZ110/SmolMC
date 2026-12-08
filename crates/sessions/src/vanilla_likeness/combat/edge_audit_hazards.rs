//! Environmental damage edges not covered elsewhere (audit slice):
//! campfires, the sweet berry movement threshold, lightning bolt reach,
//! suffocation by non-full suffocating blocks, entity cramming and the
//! `freeze_hurts_extra_types` multiplier. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/level/block/CampfireBlock.java` `entityInside`: lit and a
//!   LivingEntity → `hurt(campfire(), fireDamage)`; `Blocks.CAMPFIRE` is
//!   `new CampfireBlock(true, 1, ...)`, `Blocks.SOUL_CAMPFIRE`
//!   `new CampfireBlock(false, 2, ...)`. No `getEntityInsideCollisionShape`
//!   override (`Shapes.block()`), so `Entity.checkInsideBlocks` visits it for
//!   any entity box inside the cell, including one standing on its 7/16 top.
//! - `world/level/block/SweetBerryBushBlock.java` `entityInside`: age != 0;
//!   movement = `getKnownMovement()` for a client-authoritative player
//!   (`ServerPlayer.lastKnownClientMovement`, set by
//!   `ServerGamePacketListenerImpl.handlePlayerKnownMovement` from the
//!   accepted move and cleared by `handleClientTickEnd` when no movement
//!   came that client tick); hurt 1.0 only if
//!   `horizontalDistanceSqr() > 0` and `|x| >= 0.003000000026077032` or
//!   `|z| >= 0.003000000026077032`.
//! - `world/entity/LightningBolt.java` `tick`: while `life >= 0` every
//!   living entity intersecting `AABB(x-3, y-3, z-3, x+3, y+9, z+3)` gets
//!   `Entity.thunderHit` → `hurtServer(lightningBolt(), 5.0F)`;
//!   `lightning_bolt.json` scales only with a living non-player cause (none).
//! - `world/entity/Entity.java` `isInWall`: a 0.8·width square of height
//!   1e-6 at the eye; a block counts if `isSuffocating` and its collision
//!   shape intersects that square. `Blocks.SOUL_SAND` has
//!   `isSuffocating(Blocks::always)` and a 14/16 collision shape;
//!   the default predicate (`BlockBehaviour.Properties`) needs
//!   `blocksMotion && isCollisionShapeFullBlock`, which a slab fails.
//!   `LivingEntity.baseTick` → `hurtServer(inWall(), 1.0F)`.
//! - `world/entity/LivingEntity.java` `pushEntities`: `maxCramming > 0 &&
//!   pushable.size() > maxCramming - 1 && random.nextInt(4) == 0`, then if
//!   the non-passenger count `> maxCramming - 1` → `hurtServer(cramming(),
//!   6.0F)`; `cramming` is in `bypasses_armor`.
//! - `LivingEntity.aiStep` freezing: `tickCount % 40 == 0 && isFullyFrozen()
//!   && canFreeze()` → `hurtServer(freeze(), 1.0F)`; `hurtServer`:
//!   `IS_FREEZING` and `EntityTypeTags.FREEZE_HURTS_EXTRA_TYPES` (strider,
//!   blaze, magma_cube) → `damage *= 5.0F`;
//!   `freeze_immune_entity_types` (stray, ...) → `Entity.canFreeze` false,
//!   and `InsideBlockEffectType.FREEZE` never raises their ticks frozen.
use super::edge_audit_support::*;
use super::edge_death_common::{duelists, gamerule};
use super::edge_defense_support::{dtype, health_after_first, one_tick_in, step};
use super::edge_mobs_support::{dual, summon};
use super::pvp_support::{begin_exact, end_exact, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

// ---------------------------------------------------------------- campfires

/// VANILLA: CampfireBlock.entityInside (module docs). The defender steps
///   from (3.5, 64, 0.5) onto a campfire at (4, 64, 0) (top y 64.4375) for
///   exactly one player tick and back (`one_tick_in`, exact driver), so only
///   the first hit can land (later visits in the same 10-tick window are
///   equal hits, rejected by `LivingEntity.hurtServer`).
/// EXPECT: lit campfire: SetHealth 19.0 after the first `campfire`
///   DamageEvent; lit soul campfire: 18.0; unlit campfire: no DamageEvent and
///   health 20.0 over 5 more ticks. For a hit, the attacker hears
///   `entity.player.hurt_on_fire` (campfire effects = burning).
/// DETECTS: campfire damage missing, soul campfire using 1, unlit campfires
///   hurting, campfires only hurting entities inside the 7/16 shape.
async fn campfire(b: &Backend, block: &str, lit: bool, want: Option<f32>) {
    let (a, d) = duelists(b, &[], &[]).await;
    b.set_block(
        [4, 64, 0],
        block,
        &[("lit", if lit { "true" } else { "false" })],
    )
    .await;
    b.tick_bulk(2).await;
    step(b, &d, [3.5, 64.0, 0.5], true).await;
    let (am, dm) = (a.mark(), d.mark());
    one_tick_in(b, &d, [4.5, 64.4375, 0.5], [3.5, 64.0, 0.5], true).await;
    b.tick_bulk(5).await;
    let (aev, dev) = (a.events_since(am), d.events_since(dm));
    match want {
        Some(h) => {
            assert_eq!(
                health_after_first(&dev, d.entity(), dtype(&d, "campfire")),
                Some(h),
                "{block} lit={lit}: {}",
                quiet(&dev)
            );
            let heard: Vec<String> = hurt_family(&aev).into_iter().map(|s| s.name).collect();
            assert_eq!(
                heard.first().map(String::as_str),
                Some("entity.player.hurt_on_fire"),
                "attacker sounds: {}",
                quiet(&aev)
            );
        }
        None => {
            assert!(
                damage_events(&dev, d.entity()).is_empty(),
                "unlit {block} must not hurt: {}",
                quiet(&dev)
            );
            assert_health(&d, 20.0, "unlit campfire");
        }
    }
    a.assert_healthy();
    d.assert_healthy();
}
async fn campfire_lit(b: &Backend) {
    campfire(b, "campfire", true, Some(19.0)).await;
}
async fn soul_campfire_lit(b: &Backend) {
    campfire(b, "soul_campfire", true, Some(18.0)).await;
}
async fn campfire_unlit(b: &Backend) {
    campfire(b, "campfire", false, None).await;
}

// ------------------------------------------------------ sweet berry threshold

/// VANILLA: SweetBerryBushBlock.entityInside (module docs). A bush of `age`
///   is placed into the resting defender's cell (no collision), so its known
///   movement is zero. Exact driver: one move of (`dx`, 0, `dz`) plus
///   ClientTickEnd before player tick 1, then a bare ClientTickEnd (known
///   movement cleared) before tick 2, then 23 more ticks.
/// EXPECT: no `sweet_berry_bush` DamageEvent while resting (5 ticks before
///   the move). Then, if `hit`: exactly one `sweet_berry_bush` DamageEvent and
///   SetHealth 19.0 after it, and the attacker hears
///   `entity.player.hurt_sweet_berry_bush`; otherwise none and health 20.0.
/// WHY: dx = 0.00301 gives `x - startX` = 0.0030100000000001 (≥ the float
///   literal 0.003000000026077032); 0.00299 gives 0.00299 (<); the negative
///   direction uses `Math.abs`; z is checked independently of x.
/// DETECTS: a missing or wrong movement threshold, hurting a resting
///   player, using the vertical component, ignoring age 2/3, sign errors.
async fn sweet_berry(b: &Backend, age: &str, dx: f64, dz: f64, hit: bool) {
    let (a, d) = duelists(b, &[], &[]).await;
    let dm0 = d.mark();
    b.set_block([2, 64, 0], "sweet_berry_bush", &[("age", age)])
        .await;
    b.tick_bulk(5).await;
    assert_eq!(
        count_hits(&d, &d.events_since(dm0), d.entity(), "sweet_berry_bush"),
        0,
        "PRECONDITION: a resting player in the bush is not hurt"
    );
    let (am, dm) = (a.mark(), d.mark());
    let to = [B_POS[0] + dx, B_POS[1], B_POS[2] + dz];
    begin_exact(b).await;
    d.st().position = Some(to);
    send_exact(b, &d, vec![out::move_pos(to, true), out::client_tick_end()]).await;
    ticks_exact(b, 1).await;
    send_exact(b, &d, vec![out::client_tick_end()]).await;
    ticks_exact(b, 24).await;
    settle_exact(b).await;
    end_exact(b).await;
    let (aev, dev) = (a.events_since(am), d.events_since(dm));
    let n = count_hits(&d, &dev, d.entity(), "sweet_berry_bush");
    if hit {
        assert_eq!(
            n,
            1,
            "age {age} move ({dx}, {dz}): one hit: {}",
            quiet(&dev)
        );
        assert_eq!(
            health_after_first(&dev, d.entity(), dtype(&d, "sweet_berry_bush")),
            Some(19.0),
            "{}",
            quiet(&dev)
        );
        let heard: Vec<String> = hurt_family(&aev).into_iter().map(|s| s.name).collect();
        assert_eq!(
            heard,
            vec!["entity.player.hurt_sweet_berry_bush".to_string()],
            "attacker sounds: {}",
            quiet(&aev)
        );
    } else {
        assert_eq!(
            n,
            0,
            "age {age} move ({dx}, {dz}) is below the threshold: {}",
            quiet(&dev)
        );
        assert_health(&d, 20.0, "below-threshold movement in a sweet berry bush");
    }
    a.assert_healthy();
    d.assert_healthy();
}
async fn berry_age1_x_above(b: &Backend) {
    sweet_berry(b, "1", 0.00301, 0.0, true).await;
}
async fn berry_age1_x_below(b: &Backend) {
    sweet_berry(b, "1", 0.00299, 0.0, false).await;
}
async fn berry_age2_negative_x_above(b: &Backend) {
    sweet_berry(b, "2", -0.00301, 0.0, true).await;
}
async fn berry_age3_z_above(b: &Backend) {
    sweet_berry(b, "3", 0.0, 0.00301, true).await;
}
async fn berry_age3_diagonal_below(b: &Backend) {
    // Each axis below 0.003 although the horizontal length (0.00423) is above.
    sweet_berry(b, "3", 0.00299, 0.00299, false).await;
}

// ------------------------------------------------------------- lightning bolt

/// VANILLA: LightningBolt.tick / Entity.thunderHit (module docs). Bolt
///   summoned at (`x`, 64, 0.5); the defender's box is x ∈ [2.2, 2.8]
///   (width 0.6 at 2.5); `AABB.intersects` is strict, so the bolt box
///   [x - 3, x + 3] reaches it iff x - 3 < 2.8.
/// EXPECT: x = 5.7: SetHealth 15.0 after the first `lightning_bolt`
///   DamageEvent (later flashes are equal hits inside the window);
///   x = 5.9: no `lightning_bolt` DamageEvent for the defender and health 20.0.
///   The attacker (box x ∈ [0.2, 0.8]) is never struck.
/// DETECTS: wrong strike radius, lightning damage other than 5, damage
///   scaled by EASY difficulty, repeated flashes stacking.
async fn lightning(b: &Backend, x: f64, hit: bool) {
    let (a, d) = duelists(b, &[], &[]).await;
    let (am, dm) = (a.mark(), d.mark());
    summon_cmd(b, &a, &a, "lightning_bolt", [x, 64.0, 0.5], None).await;
    b.tick_bulk(6).await;
    let (aev, dev) = (a.events_since(am), d.events_since(dm));
    let n = count_hits(&d, &dev, d.entity(), "lightning_bolt");
    if hit {
        assert!(
            n >= 1,
            "bolt at x = {x} must strike the defender: {}",
            quiet(&dev)
        );
        assert_eq!(
            health_after_first(&dev, d.entity(), dtype(&d, "lightning_bolt")),
            Some(15.0),
            "{}",
            quiet(&dev)
        );
    } else {
        assert_eq!(n, 0, "bolt at x = {x} is out of reach: {}", quiet(&dev));
        assert_health(&d, 20.0, "lightning out of reach");
    }
    assert_eq!(
        count_hits(&a, &aev, a.entity(), "lightning_bolt"),
        0,
        "the attacker is outside the bolt box: {}",
        quiet(&aev)
    );
    a.assert_healthy();
    d.assert_healthy();
}
async fn lightning_inside_box(b: &Backend) {
    lightning(b, 5.7, true).await;
}
async fn lightning_outside_box(b: &Backend) {
    lightning(b, 5.9, false).await;
}

// ---------------------------------------------------------------- suffocation

/// VANILLA: Entity.isInWall (module docs). The block is placed into the
///   standing defender's head cell (2, 65, 0) (a client move into a block is
///   rejected by `handleMovePlayer`). Eye y = 64 + 1.62 = 65.62.
/// EXPECT: soul sand (shape top 65.875, `isSuffocating` always): first
///   `in_wall` DamageEvent within 10 ticks, SetHealth 19.0. Bottom stone slab
///   (shape 65..65.5, not suffocating): no `in_wall` DamageEvent in 25 ticks,
///   health 20.0.
/// DETECTS: suffocation limited to full cubes, the per-block suffocation
///   predicate ignored, eye-height errors.
async fn head_block(b: &Backend, block: &str, props: &[(&str, &str)], hurts: bool) {
    let (_a, d) = duelists(b, &[], &[]).await;
    let dm = d.mark();
    b.set_block([2, 65, 0], block, props).await;
    if hurts {
        let id = d.entity();
        let t = dtype(&d, "in_wall");
        b.until(&d, 10, "first in_wall DamageEvent", |st| {
            st.events[dm..].iter().any(|e| matches!(e.pkt, Cb::DamageEvent { id: i, source_type, .. } if i == id && source_type == t))
        })
        .await;
        b.tick_bulk(1).await;
        let dev = d.events_since(dm);
        assert_eq!(
            health_after_first(&dev, d.entity(), t),
            Some(19.0),
            "{block} at head height: {}",
            quiet(&dev)
        );
    } else {
        b.tick_bulk(25).await;
        let dev = d.events_since(dm);
        assert_eq!(
            count_hits(&d, &dev, d.entity(), "in_wall"),
            0,
            "{block} must not suffocate: {}",
            quiet(&dev)
        );
        assert_health(&d, 20.0, "non-suffocating block at head height");
    }
    b.set_block([2, 65, 0], "air", &[]).await;
    d.assert_healthy();
}
async fn soul_sand_at_head(b: &Backend) {
    head_block(b, "soul_sand", &[], true).await;
}
async fn bottom_slab_at_head(b: &Backend) {
    head_block(b, "stone_slab", &[("type", "bottom")], false).await;
}

// -------------------------------------------------------------------- cramming

/// VANILLA: LivingEntity.pushEntities (module docs). `max_entity_cramming`
///   is set to `rule`; `cows` cows with `{NoAI:1b,Invulnerable:1b}` are
///   summoned exactly at the defender's position (coincident centres:
///   `Entity.push` does nothing below 0.01, and Invulnerable cows are not
///   hurt by their own cramming).
/// EXPECT: rule 3 with 3 cows (3 > 2): a `cramming` DamageEvent for the
///   defender within 200 ticks, SetHealth 14.0 after the first one.
///   Rule 3 with 2 cows (2 > 2 false) and rule 0 with 3 cows (rule
///   disabled): no `cramming` DamageEvent in 100 ticks.
/// WHY: each tick the positive case fires with probability 1/4, so the
///   chance of no hit in 200 player ticks is (3/4)^200 < 1e-24 (stock
///   players also tick in real time between steps, which only adds ticks).
///   The negative rows are deterministic.
/// DETECTS: no cramming for players, an off-by-one in the `> max - 1`
///   comparison, the 0 rule not disabling cramming, cramming damage other
///   than 6 or reduced by anything.
async fn cramming(b: &Backend, rule: i32, cows: usize, hurts: bool) {
    let (a, d) = duelists(b, &[], &[]).await;
    gamerule(b, &a, "max_entity_cramming", &rule.to_string()).await;
    let dm = d.mark();
    for _ in 0..cows {
        summon_cmd(b, &a, &a, "cow", B_POS, Some("{NoAI:1b,Invulnerable:1b}")).await;
    }
    let id = d.entity();
    let t = dtype(&d, "cramming");
    if hurts {
        b.until(&d, 200, "first cramming DamageEvent", |st| {
            st.events[dm..].iter().any(|e| matches!(e.pkt, Cb::DamageEvent { id: i, source_type, .. } if i == id && source_type == t))
        })
        .await;
        b.tick_bulk(1).await;
        let dev = d.events_since(dm);
        assert_eq!(
            health_after_first(&dev, id, t),
            Some(14.0),
            "first cramming hit: {}",
            quiet(&dev)
        );
    } else {
        b.tick_bulk(100).await;
        let dev = d.events_since(dm);
        assert_eq!(
            count_hits(&d, &dev, id, "cramming"),
            0,
            "rule {rule} with {cows} cows must not cram: {}",
            quiet(&dev)
        );
        assert_health(&d, 20.0, "no cramming");
    }
    a.assert_healthy();
    d.assert_healthy();
}
async fn cramming_three_over_rule_three(b: &Backend) {
    cramming(b, 3, 3, true).await;
}
async fn cramming_two_at_rule_three(b: &Backend) {
    cramming(b, 3, 2, false).await;
}
async fn cramming_rule_zero_disabled(b: &Backend) {
    cramming(b, 0, 3, false).await;
}

// ----------------------------------------------------- freezing multipliers

/// VANILLA: LivingEntity.aiStep freezing and hurtServer multiplier (module
///   docs). A powder snow block at (6, 64, 3); the mob stands in it (stock:
///   `{NoAI:1b,PersistenceRequired:1b}` so it neither moves nor despawns;
///   SmolMC's pig comes from its spawn API). Ticks frozen reach 140
///   (`getTicksRequiredToFreeze`) after 140 ticks in the snow; the first
///   freeze hit comes at the next `tickCount % 40 == 0`.
/// EXPECT: strider / blaze (max health 20, extra type): tracked health 15.0
///   right after the first `freeze` DamageEvent (1.0 × 5); pig (10, not an
///   extra type): 9.0; stray (freeze immune): no `freeze` DamageEvent within
///   320 ticks.
/// DETECTS: the ×5 multiplier missing or applied to every mob, freezing
///   ignoring `freeze_immune_entity_types`.
async fn frozen_mob(b: &Backend, kind: &str, native: bool, start: f32, want: Option<f32>) {
    let (a, _d) = duelists(b, &[], &[]).await;
    b.set_block([6, 64, 3], "powder_snow", &[]).await;
    b.tick_bulk(1).await;
    let am = a.mark();
    let pos = [6.5, 64.0, 3.5];
    let id = if native {
        summon(b, &a, kind, pos, "{NoAI:1b,PersistenceRequired:1b}").await
    } else {
        summon_cmd(
            b,
            &a,
            &a,
            kind,
            pos,
            Some("{NoAI:1b,PersistenceRequired:1b}"),
        )
        .await
    };
    let t = dtype(&a, "freeze");
    b.tick_bulk(140).await;
    match want {
        Some(h) => {
            b.until(&a, 120, "first freeze DamageEvent on the mob", |st| {
                st.events[am..].iter().any(|e| matches!(e.pkt, Cb::DamageEvent { id: i, source_type, .. } if i == id && source_type == t))
            })
            .await;
            b.tick_bulk(2).await;
            let ev = a.events_since(am);
            let i = ev.iter().position(|e| matches!(e.pkt, Cb::DamageEvent { id: i, source_type, .. } if i == id && source_type == t)).unwrap();
            let health = ev[i..].iter().find_map(|e| match &e.pkt {
                Cb::EntityData { id: i, values } if *i == id => {
                    values.iter().find_map(|(k, v)| match v {
                        MetaValue::Float(x) if *k == 9 => Some(*x),
                        _ => None,
                    })
                }
                _ => None,
            });
            assert_eq!(
                health,
                Some(h),
                "{kind} (max {start}) health after its first freeze hit: {}",
                quiet(&ev[i..])
            );
        }
        None => {
            b.tick_bulk(180).await;
            let ev = a.events_since(am);
            assert_eq!(
                count_hits(&a, &ev, id, "freeze"),
                0,
                "{kind} is freeze immune: {}",
                quiet(&ev)
            );
        }
    }
    a.assert_healthy();
}
async fn strider_freezes_for_five(b: &Backend) {
    frozen_mob(b, "strider", false, 20.0, Some(15.0)).await;
}
async fn blaze_freezes_for_five(b: &Backend) {
    frozen_mob(b, "blaze", false, 20.0, Some(15.0)).await;
}
async fn pig_freezes_for_one(b: &Backend) {
    frozen_mob(b, "pig", true, 10.0, Some(9.0)).await;
}
async fn stray_never_freezes(b: &Backend) {
    frozen_mob(b, "stray", false, 20.0, None).await;
}

// --------------------------------------------------------- water-sensitive mob

/// VANILLA: `LivingEntity.aiStep`: `isSensitiveToWater() && isInWaterOrRain()`
///   → `hurtServer(drown(), 1.0F)`; `Blaze.isSensitiveToWater` is true.
///   A water source at (6, 64, 3) and a blaze (`{NoAI:1b,
///   PersistenceRequired:1b}`) standing in it.
/// EXPECT: a `drown` DamageEvent for the blaze within 5 ticks, tracked health
///   19.0 right after it.
/// DETECTS: water-sensitive mobs immune to water, the wrong damage type.
async fn blaze_in_water(b: &Backend) {
    let (a, _d) = duelists(b, &[], &[]).await;
    b.set_block([6, 64, 3], "water", &[("level", "0")]).await;
    let am = a.mark();
    let id = summon_cmd(
        b,
        &a,
        &a,
        "blaze",
        [6.5, 64.0, 3.5],
        Some("{NoAI:1b,PersistenceRequired:1b}"),
    )
    .await;
    let t = dtype(&a, "drown");
    b.until(&a, 5, "first drown DamageEvent on the blaze", |st| {
        st.events[am..].iter().any(|e| matches!(e.pkt, Cb::DamageEvent { id: i, source_type, .. } if i == id && source_type == t))
    })
    .await;
    b.tick_bulk(2).await;
    let ev = a.events_since(am);
    let i = ev.iter().position(|e| matches!(e.pkt, Cb::DamageEvent { id: i, source_type, .. } if i == id && source_type == t)).unwrap();
    let health = ev[i..].iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(k, v)| match v {
            MetaValue::Float(x) if *k == 9 => Some(*x),
            _ => None,
        }),
        _ => None,
    });
    assert_eq!(
        health,
        Some(19.0),
        "blaze health after its first drown hit: {}",
        quiet(&ev[i..])
    );
    a.assert_healthy();
}

dual! {
    lit_campfire_deals_one_campfire_damage / stock_lit_campfire_deals_one_campfire_damage => campfire_lit();
    lit_soul_campfire_deals_two / stock_lit_soul_campfire_deals_two => soul_campfire_lit();
    unlit_campfire_deals_nothing / stock_unlit_campfire_deals_nothing => campfire_unlit();
    sweet_berry_age1_x_move_at_threshold_hurts / stock_sweet_berry_age1_x_move_at_threshold_hurts => berry_age1_x_above();
    sweet_berry_age1_x_move_below_threshold_is_safe / stock_sweet_berry_age1_x_move_below_threshold_is_safe => berry_age1_x_below();
    sweet_berry_age2_negative_x_move_hurts / stock_sweet_berry_age2_negative_x_move_hurts => berry_age2_negative_x_above();
    sweet_berry_age3_z_move_hurts / stock_sweet_berry_age3_z_move_hurts => berry_age3_z_above();
    sweet_berry_age3_diagonal_below_per_axis_is_safe / stock_sweet_berry_age3_diagonal_below_per_axis_is_safe => berry_age3_diagonal_below();
    lightning_bolt_box_edge_strikes_for_five / stock_lightning_bolt_box_edge_strikes_for_five => lightning_inside_box();
    lightning_bolt_just_outside_box_misses / stock_lightning_bolt_just_outside_box_misses => lightning_outside_box();
    soul_sand_at_head_suffocates / stock_soul_sand_at_head_suffocates => soul_sand_at_head();
    bottom_slab_at_head_does_not_suffocate / stock_bottom_slab_at_head_does_not_suffocate => bottom_slab_at_head();
    cramming_three_cows_over_rule_three_deals_six / stock_cramming_three_cows_over_rule_three_deals_six => cramming_three_over_rule_three();
    cramming_two_cows_at_rule_three_is_safe / stock_cramming_two_cows_at_rule_three_is_safe => cramming_two_at_rule_three();
    cramming_rule_zero_disables_cramming / stock_cramming_rule_zero_disables_cramming => cramming_rule_zero_disabled();
    strider_in_powder_snow_takes_five_freeze / stock_strider_in_powder_snow_takes_five_freeze => strider_freezes_for_five();
    blaze_in_powder_snow_takes_five_freeze / stock_blaze_in_powder_snow_takes_five_freeze => blaze_freezes_for_five();
    pig_in_powder_snow_takes_one_freeze / stock_pig_in_powder_snow_takes_one_freeze => pig_freezes_for_one();
    stray_in_powder_snow_never_freezes / stock_stray_in_powder_snow_never_freezes => stray_never_freezes();
    blaze_in_water_takes_drown_damage / stock_blaze_in_water_takes_drown_damage => blaze_in_water();
}
