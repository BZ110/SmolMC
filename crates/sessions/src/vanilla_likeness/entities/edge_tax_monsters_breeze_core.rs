//! `edge_tax_monsters_breeze_core` — the BREEZE slice scenarios (B1 summon
//! wire pairing health 30.0 + silent control + no-index-16+ + pose-default
//! negative, B2 Shoot cycle inhale→fire@+16→stop@+21 with the wind-charge
//! AddEntity cell/velocity bound + BREEZE_SHOOT 1.5/1.0 + pose rows, B3
//! wind-charge impact 1.0 wind_charge + Cb::Explode radius 3.0 + NO
//! explosion damage (shouldDamageEntity false), B4 long-jump charge+11 jump
//! pose/sound invariants + land + cooldown floor, B5 fall land sound over
//! 3.0 with NO fall damage (FALL_DAMAGE_IMMUNE membership), B6 breeze-MOB
//! projectile deflection (BREEZE_DEFLECT SoundEntity +
//! exact REVERSE motion law), B7 XP 10 → deterministic 7+3 two orbs +
//! BREEZE_DEATH + the /kill orb negative). Status: AWAITING VALIDATION
//! (every case; the stock witnesses carry the contract — SmolMC cannot
//! create a breeze, see the support mask inventory).
//!
//! All expectations come from `unz/net/minecraft/world/entity/monster/
//! breeze/{Breeze,BreezeAi,LongJump,Shoot}.java`, `world/entity/projectile/
//! hurtingprojectile/windcharge/{AbstractWindCharge,BreezeWindCharge}.java`,
//! `world/entity/projectile/{Projectile,ProjectileDeflection,ProjectileUtil,
//! ThrowableProjectile}.java`, `world/entity/projectile/throwableitemprojectile/
//! Snowball.java`, `world/entity/{Mob,LivingEntity,Entity}.java`,
//! `world/level/{Level,ServerExplosion,SimpleExplosionDamageCalculator,
//! ExplosionDamageCalculator}.java`, `server/level/{ServerLevel,ServerEntity}
//! .java`, `world/entity/ai/{Brain}.java`, `world/entity/ai/behavior/
//! Behavior.java`, `world/entity/ai/memory/MemorySlot.java`,
//! `world/entity/Pose.java`, `sounds/{SoundEvents,SoundSource,SoundEvent}
//! .java` and the damage type / tag / loot data under `unz/data/`; citations
//! inline and in the support header.

use super::edge_spawn_support::summon;
use super::edge_tax_monsters_breeze_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP_BR: &str = "TaxBr1";

dual!(
    sc_breeze_summon_wire_pairing_health_silent_pose_default /
    stock_breeze_summon_wire_pairing_health_silent_pose_default =>
        breeze_summon_wire_pairing_health_silent_pose_default();
    sc_breeze_shoot_cycle_inhale_fire16_stop21_charge_cell_vel /
    stock_breeze_shoot_cycle_inhale_fire16_stop21_charge_cell_vel =>
        breeze_shoot_cycle_inhale_fire16_stop21_charge_cell_vel();
    sc_breeze_wind_charge_impact_one_damage_event_explode_no_explosion_dmg /
    stock_breeze_wind_charge_impact_one_damage_event_explode_no_explosion_dmg =>
        breeze_wind_charge_impact_one_damage_event_explode_no_explosion_dmg();
    sc_breeze_long_jump_charge11_pose_sound_sequence_land /
    stock_breeze_long_jump_charge11_pose_sound_sequence_land =>
        breeze_long_jump_charge11_pose_sound_sequence_land();
    sc_breeze_fall_land_sound_over_3_no_damage_fall_damage_immune /
    stock_breeze_fall_land_sound_over_3_no_damage_fall_damage_immune =>
        breeze_fall_land_sound_over_3_no_damage_fall_damage_immune();
    sc_breeze_deflect_snowball_reverse_motion_and_deflect_sound /
    stock_breeze_deflect_snowball_reverse_motion_and_deflect_sound =>
        breeze_deflect_snowball_reverse_motion_and_deflect_sound();
    sc_breeze_player_kill_two_xp_orbs_7_3_death_sound_kill_no_orbs /
    stock_breeze_player_kill_two_xp_orbs_7_3_death_sound_kill_no_orbs =>
        breeze_player_kill_two_xp_orbs_7_3_death_sound_kill_no_orbs();
);

// ---------------------------------------------------------------------------
// Local helpers (area-local; the chain has no breeze-specific helpers)
// ---------------------------------------------------------------------------

/// `entity.<name>` sounds emitted from the STATIC position `cell` (the
/// shulker-slice `entity_sounds` pattern): `Cb::Sound.pos` holds the
/// `floor(pos·8)` wire ints (`ClientboundSoundPacket.java:14,27-28`), so
/// attribution is by (sound id, truncated position) with a 1/8 margin.
fn entity_sounds(ev: &[Event], name: &str, cell: [f64; 3]) -> Vec<(u64, f32, f32)> {
    let want = vanilla::sound(name);
    let base: [i32; 3] = [
        (cell[0] * 8.0).floor() as i32,
        (cell[1] * 8.0).floor() as i32,
        (cell[2] * 8.0).floor() as i32,
    ];
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                sound,
                pos,
                volume,
                pitch,
                ..
            } if *sound == want => {
                let near = (0..3).all(|k| (pos[k] - base[k]).abs() <= 1);
                near.then_some((e.tick, *volume, *pitch))
            }
            _ => None,
        })
        .collect()
}

/// `Cb::SoundEntity` rows of one sound anchored on entity `id` (the
/// `level.playSound(null, sourceEntity, ...)` path — `ServerLevel.java
/// :1131-1143`; the frog-slice attribution pattern: entity id, NO position).
fn sound_entity_for(ev: &[Event], name: &str, id: i32) -> Vec<(u64, i32, f32, f32)> {
    let want = vanilla::sound(name);
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SoundEntity {
                sound,
                id: eid,
                source,
                volume,
                pitch,
                ..
            } if *sound == want && *eid == id => Some((e.tick, *source, *volume, *pitch)),
            _ => None,
        })
        .collect()
}

/// `Cb::EntityData` pose rows for entity `id`: (tick, pose id) filtered to
/// wire index `IDX_POSE` decoding as `MetaValue::Pose`.
fn pose_reports(ev: &[Event], id: i32) -> Vec<(u64, i32)> {
    meta_index_reports(ev, id, IDX_POSE)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Pose(p) => Some((t, p)),
            _ => None,
        })
        .collect()
}

/// (tick, MetaValue) reports for one (entity, index) pair from `Cb::
/// EntityData` packets (`edge_tax_monsters_ranged_shulker_guardian_support::
/// meta_reports` re-implemented locally over the raw packet stream so the
/// breeze slice does not widen the shared chain).
fn meta_index_reports(ev: &[Event], id: i32, index: u8) -> Vec<(u64, MetaValue)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => values
                .iter()
                .find(|(idx, _)| *idx == index)
                .map(|(_, v)| (e.tick, v.clone())),
            _ => None,
        })
        .collect()
}

/// Every wire index ever synced for entity `id` (B1's no-index-16+ control).
fn synced_indices(ev: &[Event], id: i32) -> Vec<u8> {
    let mut out = Vec::new();
    for e in ev {
        if let Cb::EntityData { id: i, values } = &e.pkt {
            if *i == id {
                for (idx, _) in values {
                    out.push(*idx);
                }
            }
        }
    }
    out
}

/// `Cb::DamageEvent` rows for the damaged entity `id`.
fn damage_events_for(ev: &[Event], id: i32) -> Vec<(u64, i32, i32, i32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id: i,
                source_type,
                cause,
                direct,
                ..
            } if *i == id => Some((e.tick, *source_type, *cause, *direct)),
            _ => None,
        })
        .collect()
}

/// The op's health as last observed by the player-health sync
/// (`ClientboundUpdateHealthPacket` → `Cb::Health`).
fn last_health(ev: &[Event]) -> Option<f32> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::Health { health, .. } => Some(*health),
        _ => None,
    })
}

/// `/difficulty normal` (NORMAL id 2 — `Difficulty.java:14` → Shoot
/// uncertainty `5 − 2·4 = −3`, spread σ = 0.0172275·3 = 0.0517 per
/// component, `Shoot.java:79`; the dedicated default is EASY — blaze-slice
/// `set_difficulty_normal`, live-verified there).
async fn set_difficulty_normal(b: &Backend, c: &Client) {
    match b {
        Backend::SmolMc(s) => s.set_difficulty(c, "normal", 2).await,
        Backend::Stock(s) => s.difficulty("normal").await,
    }
}
// ---------------------------------------------------------------------------
// B1 — summon wire pairing: health 30.0 + Silent control + no index ≥ 16 +
// pose-default negative
// ---------------------------------------------------------------------------

/// VANILLA: `Breeze.createAttributes` MAX_HEALTH 30.0 (`Breeze.java:66`);
/// fresh constructor health = max (`LivingEntity.java:292`) → the HEALTH row
/// (wire 9) syncs 30.0 at pairing. Summon NBT `Silent:1b` is read at
/// `Entity.java:2358` into DATA_SILENT (wire 4, default false) → non-default
/// → synced `true`. POSE (wire 6) stays at its synced default STANDING
/// (`Entity.java:344`) → pairing syncs NOTHING at 6. The breeze accessor
/// space ends at the Mob chain (no `defineSynchedData` in Breeze.java;
/// ClassTreeIdRegistry `util/ClassTreeIdRegistry.java:37-43`): indices 0-15,
/// 16+ must NEVER appear.
/// PATH: `/summon minecraft:breeze` at BREEZE_CELL with `{PersistenceRequired:1b,Silent:1b}`, observer 60 blocks away (outside FOLLOW_RANGE 24 AND outside the 16-block sound range — the pairing rows must not be perturbed by AI/sound fixtures).
/// EXPECT: the breeze's synced index SET == {4, 9} exactly; index 4 = true;
/// index 9 = 30.0; NO report at index 6; NO index ≥ 16 ever.
/// WHY: 30.0 is the breeze-specific health surface (the 20.0 class default
/// would pass a laxer check); {4,9}-exactness is the "no new wire index"
/// negative for the chain-ends-at-Mob-15 derivation.
/// DETECTS: a breeze with a wrong MAX_HEALTH, a missing/extra synched
/// accessor, a pose default that syncs spuriously, an out-of-chain index.
/// LIMITS: the op never approaches (no AI rows here); other scenarios carry
/// the behavior surfaces.
async fn breeze_summon_wire_pairing_health_silent_pose_default(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BR, OP_FAR).await;
    let m0 = a.mark();
    let s = summon(
        b,
        &a,
        "breeze",
        BREEZE_CELL,
        "{PersistenceRequired:1b,Silent:1b}",
    )
    .await;
    let ev = a.events_since(m0);
    // Health row: EXACTLY 30.0 (f32-exact — 30.0 is dyadic).
    assert_eq!(
        meta_float(&a, s.id, IDX_HEALTH),
        Some(BREEZE_MAX_HEALTH),
        "vanilla: fresh breeze health = MAX_HEALTH 30.0 (Breeze.java:66 + \
         LivingEntity.java:292):\n{}",
        fmt_events(&ev)
    );
    // Silent control: the summon NBT flag lands on wire 4.
    assert_eq!(
        meta_bool(&a, s.id, IDX_SILENT),
        Some(true),
        "vanilla: summon NBT Silent:1b → DATA_SILENT (wire 4, Entity.java:2358)"
    );
    // Pose default: NOTHING synced at wire 6 (default STANDING is the synced
    // default, Entity.java:344 — pairing sends only non-default values).
    assert_eq!(
        meta(&a, s.id, IDX_POSE),
        None,
        "vanilla: pose default syncs nothing at wire 6 (Entity.java:344)"
    );
    // No new wire index: the synced set is EXACTLY {SILENT, HEALTH} and all
    // indices < 16 (the breeze chain ends at Mob 15).
    let mut idx: Vec<u8> = synced_indices(&ev, s.id);
    idx.sort_unstable();
    idx.dedup();
    assert!(
        idx.iter().all(|i| *i < 16),
        "vanilla: the breeze accessor space ends at the Mob chain (15) — \
         got an out-of-chain index: {idx:?}"
    );
    assert_eq!(
        idx,
        vec![IDX_SILENT, IDX_HEALTH],
        "vanilla: the fresh-summon pairing syncs EXACTLY wire 4 (Silent NBT) \
         and wire 9 (health 30.0 ≠ the 20.0 default) — got {idx:?}"
    );
}

// ---------------------------------------------------------------------------
// B2 — Shoot cycle: INHALE anchor, fire @ +16 (charge cell + vel band +
// BREEZE_SHOOT 1.5/1.0), stop @ +21 (pose STANDING)
// ---------------------------------------------------------------------------

/// VANILLA: the cadence is PURE arithmetic — `MemorySlot` ttl 15
/// (`Shoot.java:54`, `ai/memory/MemorySlot.java:17-25`: ttl N set at T
/// clears at the first forget-outdated tick with ttl ≤ 0 = T+N+1, because
/// `Brain.tick :455-460` forgets BEFORE behaviors) → fire at start+16; the
/// behavior timeout 20 (`Shoot.java:25-27` → `Behavior.java:47-53`
/// endTimestamp = start+20; `timedOut` strict `>` `:81-83`) → stop at
/// start+21. Fire vector: `spawnProjectileUsingShoot(..., 0.7F, 5 −
/// difficulty·4)` (`Shoot.java:79`) → power 0.7; NORMAL (id 2,
/// `Difficulty.java:14`) → uncertainty `5 − 2·4 = −3` → σ = 0.0172275·3 =
/// 0.0517/component (`RandomSource.triangle:62-64` +
/// `Projectile.getMovementToShoot:170`) → aim-noise norm < σ·√3 = 0.0895
/// → |v| ≈ 0.7·(1±0.0895) ⊂ (0.62, 0.78) before LpVec3 quantisation
/// (±LP·√3 ≈ 5.3e-5). Spawn cell:
/// `getFiringYPosition` = y + 1.77/2 + 0.3 (`Breeze.java:258-260`). Pose:
/// SHOOTING at start (`Shoot.java:52`), STANDING at stop (`Shoot.java:60`).
/// Sounds: BREEZE_INHALE 1.0/1.0 at start (`Shoot.java:55`), BREEZE_SHOOT
/// 1.5/1.0 at fire (`Shoot.java:80`) — both positional via
/// `Entity.playSound` (`Entity.java:1604-1608`).
/// PATH: `/difficulty normal`; op 14 blocks east (d² = 196 < 256 Shoot range, `Shoot.java:21,85-89`); breeze at BREEZE_CELL; window anchored on the observed INHALE (the brain's shoot-selection is the RNG surface — the cadence after it is exact).
/// EXPECT: one BREEZE_INHALE at t_s (1.0/1.0, pose row SHOOTING 16 at t_s);
/// EXACTLY one `breeze_wind_charge` AddEntity with y = 65.185 (the firing
/// offset) and |v| ∈ (0.62, 0.78) at t_s+16 with one BREEZE_SHOOT 1.5/1.0
/// the same tick; pose STANDING 0 at t_s+21 and no pose row in between.
/// The x/z cell and the fire BEARING are chase-dependent (the breeze
/// circles its target — `BreezeUtil.randomPointBehindTarget`; round-3 stock
/// fired diagonally) and are never asserted.
/// WHY: fire/stop offsets are ttl/timeout arithmetic (exact, no RNG); the
/// vel BAND is the RNG-safe invariant (direction never asserted — the blaze
/// fireball non-determinism rule); the +x bias encodes the known op bearing.
/// DETECTS: wrong charge spawn cell/firing height, wrong power or
/// difficulty scaling, a cadence off by one (ttl semantics), missing pose
/// transitions, missing sounds.
/// LIMITS: aim DIRECTION and per-component values are RNG-bounded only;
/// which behavior the brain picks first is RNG (the window absorbs it);
/// impact is B3's subject. The SHOOT row is an existence `.any()` (volume/
/// pitch exact), not count == 1.
async fn breeze_shoot_cycle_inhale_fire16_stop21_charge_cell_vel(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BR, OP_VOLLEY).await;
    set_difficulty_normal(b, &a).await;
    steps(b, 5).await; // drain the difficulty reply before the next mark
    let s = summon(b, &a, "breeze", BREEZE_CELL, "{PersistenceRequired:1b}").await;
    let m0 = a.mark();
    // Anchor: the first observed INHALE (bounded window — the brain's
    // shoot-selection is the only RNG here; the cadence after it is exact).
    let inhale_ev = await_event(b, &a, m0, 800, "breeze BREEZE_INHALE (Shoot.start)", |ev| {
        !sounds_named(ev, "entity.breeze.inhale").is_empty()
    })
    .await;
    let inhales: Vec<(u64, Cb)> = sounds_named(&inhale_ev, "entity.breeze.inhale");
    let t_s = inhales[0].0;
    assert!(
        inhales.len() == 1,
        "vanilla: exactly ONE BREEZE_INHALE before the fire tick (Shoot.java:55) — got {} at {inhales:?}",
        inhales.len()
    );
    match &inhales[0].1 {
        Cb::Sound { volume, pitch, .. } => {
            assert!(
                (*volume - 1.0).abs() < 1e-6 && (*pitch - 1.0).abs() < 1e-6,
                "vanilla: BREEZE_INHALE is 1.0/1.0 (Shoot.java:55) — got {volume}/{pitch}"
            );
        }
        other => panic!("vanilla: BREEZE_INHALE routes positional (got {other:?})"),
    }
    // t_s + 16: the fire tick.
    steps(b, SHOOT_FIRE_DELAY).await;
    let ev = a.events_since(m0);
    let charges = added(&ev, vanilla::entity_type("breeze_wind_charge"));
    assert_eq!(
        charges.len(),
        1,
        "vanilla: EXACTLY one breeze_wind_charge at the fire tick t_s+16 \
         (ttl 15 clears at +16, Shoot.java:54 + MemorySlot arithmetic) — \
         got {}:\n{}",
        charges.len(),
        fmt_events(&ev)
    );
    let (t_f, _charge_id, cpos, cvel) = charges[0];
    assert_eq!(
        t_f,
        t_s + SHOOT_FIRE_DELAY,
        "vanilla: the charge AddEntity lands ON the fire tick (+16) — AddEntity at {t_f}, INHALE at {t_s}"
    );
    // Height EXACT (firing offset); x/z are chase-dependent — the breeze
    // closes on the op before firing (round-1 stock: fired from x≈32.8,
    // z≈8.96, y exactly 65.185; Shoot requires pose STANDING → grounded →
    // the breeze y stays 64.0).
    let want_y = BREEZE_CELL[1] + FIRING_Y_OFFSET;
    assert!(
        (cpos[1] - want_y).abs() < 1e-6,
        "vanilla: the charge spawns at getFiringYPosition (y + 1.77/2 + 0.3, \
         Breeze.java:258-260) — expected y {want_y}, got {cpos:?}"
    );
    let speed = (cvel[0] * cvel[0] + cvel[1] * cvel[1] + cvel[2] * cvel[2]).sqrt();
    assert!(
        speed > WIND_CHARGE_VEL_MIN && speed < WIND_CHARGE_VEL_MAX,
        "vanilla: launch power 0.7 with NORMAL aim noise (|noise| < σ·√3 = 0.0895, \
         Shoot.java:79 + Projectile.getMovementToShoot :169-171) → |v| ∈ \
         (0.62, 0.78) — got {speed}"
    );
    // Unattributed (the breeze fires from its chase position, not the
    // summon cell — round-4 stock: the cell-attributed lookup missed);
    // entity.breeze.shoot is breeze-exclusive.
    let shoots = sounds_named(&ev, "entity.breeze.shoot");
    assert!(
        shoots.iter().any(|(t, pkt)| {
            *t == t_f
                && matches!(&pkt, Cb::Sound { volume, pitch, .. }
                    if (*volume - 1.5).abs() < 1e-6 && (*pitch - 1.0).abs() < 1e-6)
        }),
        "vanilla: BREEZE_SHOOT 1.5/1.0 fires ON the fire tick (Shoot.java:80):\n{}",
        fmt_events(&ev)
    );
    // Pose rows: SHOOTING at t_s, nothing between, STANDING at t_s+21.
    // Existence within the cycle window — an EARLIER LongJump cycle may
    // have set pose rows before t_s (round-5 stock: INHALING at t32 before
    // the Shoot anchor at t70).
    let poses = pose_reports(&ev, s.id);
    assert!(
        poses.contains(&(t_s, POSE_SHOOTING)),
        "vanilla: Shoot.start sets pose SHOOTING (16) at t_s (Shoot.java:52) — rows {poses:?}, t_s {t_s}"
    );
    assert!(
        poses
            .iter()
            .all(|(t, _)| *t <= t_s || *t >= t_s + SHOOT_STOP_DELAY),
        "vanilla: no pose row between the fire and the stop tick:\n{poses:?}"
    );
    // t_s + 21: the stop tick (timeout 20, strict `>`).
    steps(b, SHOOT_STOP_DELAY - SHOOT_FIRE_DELAY).await;
    let ev2 = a.events_since(m0);
    let poses2 = pose_reports(&ev2, s.id);
    assert!(
        poses2
            .iter()
            .any(|(t, p)| *t == t_s + SHOOT_STOP_DELAY && *p == POSE_STANDING),
        "vanilla: Shoot.stop sets pose STANDING (0) at t_s+21 (timeout 20, \
         strict `>`, Shoot.java:60 + Behavior.java:81-83) — got {poses2:?}"
    );
    assert_eq!(
        added(&ev2, vanilla::entity_type("breeze_wind_charge")).len(),
        1,
        "vanilla: no second charge before the window ends"
    );
}
// ---------------------------------------------------------------------------
// B3 — wind-charge impact: ONE DamageEvent (wind_charge), op health 19.0,
// Cb::Explode radius 3.0 / knockback Some / LARGE particle, NO explosion
// damage
// ---------------------------------------------------------------------------

/// VANILLA: `AbstractWindCharge.onHitEntity :70-99` — direct
/// `damageSources().windCharge(...)` + `hurtServer(1.0F)` + `explode(pos)`;
/// `wind_charge` ∉ the NO_KNOCKBACK tag → default knockback applies; the
/// projectile's OWN `push()` is EMPTY (`:102`). Explosion
/// (`BreezeWindCharge.explode :26-28`, RADIUS 3.0) uses
/// `SimpleExplosionDamageCalculator(true, false, empty, immune)` —
/// `shouldDamageEntity` FALSE → NO explosion entity damage (so EXACTLY ONE
/// DamageEvent total is the no-explosion-damage contrast); knockback
/// multiplier 1.0 default (`ExplosionDamageCalculator.java:24-26`) →
/// `pushFromExplosion` (`ServerExplosion.java:189-211`); wire observable
/// `ClientboundExplodePacket` (`ServerLevel.java:1305-1315`): center,
/// radius, blockCount, playerKnockback Some, particle — radius 3.0 ≥ 2.0 &&
/// interacts → LARGE (`ServerExplosion.isSmall :351` +
/// `gust_emitter_large`, `generated/ids.rs:4147`). Direct damage 1.0 is
/// difficulty-invariant at EASY/NORMAL (`Player.java:689-701`).
/// PATH: same fixture as B2 (op 14 blocks east, NORMAL); anchor the charge AddEntity, window 60 ticks (flight ≈ 20 at 0.7/t).
/// EXPECT: EXACTLY one `Cb::DamageEvent` for the op at first-impact observation (source_type = the live wind_charge wire id 48 — the synced damage_type registry lacks the entry); the op's last `Cb::Health` == 19.0; an op-anchored `Cb::Explode` EXISTS (radius 3.0, knockback Some non-zero, particle `gust_emitter_large`, center within 2.0 of the op — every charge impact emits one, misses included, so the row is existence-anchored, round-8); the breeze stays at 30.0.
/// WHY: count == 1 proves `shouldDamageEntity false` (a second event would
/// be explosion damage); the Explode fields pin radius/knockback/particle;
/// 19.0 pins the 1.0 direct damage on the 20 HP pool.
/// DETECTS: explosion entity damage (count ≥ 2), wrong radius/knockback/
/// particle, wrong direct damage, owner self-hit.
/// LIMITS: block-destruction outcome UNTRACEABLE (Block.java truncated —
/// open question Q1); knockback vector DIRECTION is position-dependent.
async fn breeze_wind_charge_impact_one_damage_event_explode_no_explosion_dmg(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BR, OP_VOLLEY).await;
    set_difficulty_normal(b, &a).await;
    steps(b, 5).await; // drain the difficulty reply before the next mark
    let s = summon(b, &a, "breeze", BREEZE_CELL, "{PersistenceRequired:1b}").await;
    let m0 = a.mark();
    let charge_ev = await_event(
        b,
        &a,
        m0,
        850,
        "the breeze_wind_charge AddEntity (fire tick)",
        |ev| !added(ev, vanilla::entity_type("breeze_wind_charge")).is_empty(),
    )
    .await;
    let charges = added(&charge_ev, vanilla::entity_type("breeze_wind_charge"));
    assert_eq!(charges.len(), 1, "vanilla: one charge before impact");
    // Await the FIRST impact only — the breeze re-fires ~50t later (round-3
    // stock: a second DamageEvent at +50t in the fixed window); asserting
    // at first-impact observation proves count == 1 BEFORE the next cycle.
    let ev = await_event(
        b,
        &a,
        m0,
        90,
        "the wind-charge impact (first DamageEvent)",
        |ev| !damage_events_for(ev, a.st().entity).is_empty(),
    )
    .await;
    // Exactly ONE DamageEvent on the op, of the wind_charge type.
    let dmg = damage_events_for(&ev, a.st().entity);
    assert_eq!(
        dmg.len(),
        1,
        "vanilla: EXACTLY one DamageEvent — the direct 1.0 hit; the \
         explosion's shouldDamageEntity is FALSE (SimpleExplosionDamageCalculator(true, \
         false, …)) so a second event would be explosion damage — got {dmg:?}"
    );
    // The synced damage_type registry does NOT carry wind_charge (round-4
    // harness panic at edge_breed_support:347 — a registry-sync gap, see
    // the area doc's Harness issues); pin the live wire id observed in
    // rounds 3-4 (both wind-charge events carried source_type 48).
    assert_eq!(
        dmg[0].1, 48,
        "vanilla: the damage source type is wind_charge (DamageSources.windCharge; \
         live wire id 48, rounds 3-4 — the synced registry lacks the entry)"
    );
    // Op health 20 → 19 (1.0 direct damage, difficulty-invariant).
    assert_eq!(
        last_health(&ev),
        Some(19.0),
        "vanilla: the op takes exactly 1.0 (AbstractWindCharge.onHitEntity \
         :93 hurtServer(1.0F), EASY/NORMAL-invariant Player.java:689-701)"
    );
    // The explosion packet ANCHORED to the op impact: every charge impact
    // (op OR ground — a miss still explodes) emits an Explode, and the
    // corrected NORMAL noise bound (·3 factor, |noise| < 0.0895) no longer
    // guarantees a geometric hit (round-8: a missed first charge's ground
    // explosion sat in the window next to the hit's), so the count is an
    // op-anchored EXISTENCE row, not a stream count.
    let expl: Vec<(u64, [f64; 3], f32, Option<[f64; 3]>, String)> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Explode {
                center,
                radius,
                knockback,
                particle,
                ..
            } => Some((
                e.tick,
                *center,
                *radius,
                *knockback,
                particle.name().to_string(),
            )),
            _ => None,
        })
        .collect();
    let near_op: Vec<&(u64, [f64; 3], f32, Option<[f64; 3]>, String)> = expl
        .iter()
        .filter(|(_, center, _, _, _)| {
            let dc = [
                center[0] - OP_VOLLEY[0],
                center[1] - OP_VOLLEY[1],
                center[2] - OP_VOLLEY[2],
            ];
            (dc[0] * dc[0] + dc[1] * dc[1] + dc[2] * dc[2]).sqrt() < 2.0
        })
        .collect();
    assert!(
        !near_op.is_empty(),
        "vanilla: an explosion centers at the op impact (RADIUS 3.0, \
         BreezeWindCharge.java:15) — got {expl:?}"
    );
    let (_, _, radius, knockback, particle) = near_op[0];
    assert!(
        (*radius - WIND_CHARGE_EXPLOSION_RADIUS).abs() < 1e-6,
        "vanilla: explosion radius 3.0 — got {radius}"
    );
    let kb = knockback.expect(
        "vanilla: the explode packet carries the player knockback vector (playerKnockback Some)",
    );
    let kbn = (kb[0] * kb[0] + kb[1] * kb[1] + kb[2] * kb[2]).sqrt();
    assert!(
        kbn > 1e-6,
        "vanilla: the knockback vector is non-zero (multiplier 1.0, ExplosionDamageCalculator.java:24-26) — got {kb:?}"
    );
    assert_eq!(
        particle.as_str(),
        "gust_emitter_large",
        "vanilla: radius ≥ 2.0 && interactsWithBlocks → LARGE particle \
         (ServerExplosion.isSmall :351 + ServerLevel.java:1305)"
    );
    // Owner immunity: the breeze itself is untouched.
    assert_eq!(
        meta_float(&a, s.id, IDX_HEALTH),
        Some(BREEZE_MAX_HEALTH),
        "vanilla: the owner breeze takes NO charge damage (canHitEntity \
         owner branch, Projectile.java) — still 30.0"
    );
}

// ---------------------------------------------------------------------------
// B4 — long jump: charge → +11 jump (pose/sound) → land (pose/sound) →
// cooldown floor
// ---------------------------------------------------------------------------

/// VANILLA: `LongJump.start` sets pose INHALING (`:108`) + BREEZE_CHARGE
/// (`:109`, `level.playSound(null, sourceEntity, …)` → `Cb::SoundEntity`,
/// HOSTILE 1.0/1.0); BREEZE_JUMP_INHALING ttl 10 (`:105`) → jump at
/// charge+11 (MemorySlot arithmetic + `isFinishedInhaling :163-165` checked
/// in `tick :122`); the jump sets pose LONG_JUMPING (`:137`) + BREEZE_JUMP
/// (`:136`); landing sets pose STANDING (`:143`) + BREEZE_LAND (`:142`);
/// stop resets to STANDING (`:155`). The jump VECTOR is RNG (shuffled angles
/// {40,55,60,75,80} `:46,216`, maxJumpVelocity 0.058333334·24 = 1.4
/// `:44,227`) → only sequence invariants are asserted (all allowed angles
/// are 40-80° → vy > 0 for a same-plane target — a physics invariant). The
/// landing cooldown memory ttl 10 → no re-charge for 10 ticks after landing.
/// PATH: op 14 blocks east (< FOLLOW_RANGE 24 → aggro); anchor the observed BREEZE_CHARGE SoundEntity; window: +11 exact, landing ≤ 60 ticks.
/// EXPECT: pose INHALING at t_c; pose LONG_JUMPING + BREEZE_JUMP at t_c+11;
/// pose STANDING + BREEZE_LAND within the window; NO BREEZE_CHARGE in
/// (t_land, t_land+10].
/// WHY: the charge→jump delay is ttl arithmetic (exact); the pose/sound
/// SEQUENCE is RNG-free; the cooldown floor is deterministic post-landing.
/// DETECTS: wrong inhale duration, missing pose transitions, missing
/// charge/jump/land sounds, a missing landing cooldown.
/// LIMITS: jump direction/height and landing distance are RNG (never
/// asserted); the brain may interleave other behaviors inside the window
/// (the sequence rows tolerate it — they are existence rows, not adjacency).
/// The JUMP sound row is existence, not tick-pinned (the pose rows carry
/// the ticks).
async fn breeze_long_jump_charge11_pose_sound_sequence_land(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BR, OP_VOLLEY).await;
    let s = summon(b, &a, "breeze", BREEZE_CELL, "{PersistenceRequired:1b}").await;
    let m0 = a.mark();
    let charge_ev = await_event(
        b,
        &a,
        m0,
        800,
        "breeze BREEZE_CHARGE (LongJump.start)",
        |ev| !sound_entity_for(ev, "entity.breeze.charge", s.id).is_empty(),
    )
    .await;
    let charges = sound_entity_for(&charge_ev, "entity.breeze.charge", s.id);
    assert!(!charges.is_empty(), "vanilla: BREEZE_CHARGE observed");
    let t_c = charges[0].0;
    // Charge sound shape: HOSTILE source, 1.0/1.0 (Monster.java:37-40 +
    // SoundSource.java:5 + LongJump.java:109).
    let (_, c_src, c_vol, c_pit) = charges[0];
    assert_eq!(
        c_src, SOUND_SOURCE_HOSTILE,
        "vanilla: the charge sound carries the HOSTILE source (Monster.getSoundSource)"
    );
    assert!(
        (c_vol - 1.0).abs() < 1e-6 && (c_pit - 1.0).abs() < 1e-6,
        "vanilla: BREEZE_CHARGE 1.0/1.0 (LongJump.java:109) — got {c_vol}/{c_pit}"
    );
    // Pose INHALING at t_c (LongJump.start :108).
    let poses = pose_reports(&charge_ev, s.id);
    assert!(
        poses
            .iter()
            .any(|(t, p)| *t >= t_c && *t <= t_c + 1 && *p == POSE_INHALING),
        "vanilla: LongJump.start sets pose INHALING (17) at the charge tick (:108) — got {poses:?}"
    );
    // t_c + 11: the jump tick.
    steps(b, JUMP_DELAY).await;
    let ev = a.events_since(m0);
    let poses2 = pose_reports(&ev, s.id);
    assert!(
        poses2
            .iter()
            .any(|(t, p)| *t == t_c + JUMP_DELAY && *p == POSE_LONG_JUMPING),
        "vanilla: pose LONG_JUMPING (6) at charge+11 (ttl 10 clears at +11, \
         LongJump.java:105,137) — got {poses2:?}"
    );
    // Unattributed (the breeze jumps from its chase position, not the
    // summon cell — round-1 stock: pose rows landed, cell-attributed sound
    // did not): entity.breeze.jump is breeze-exclusive.
    let jumps = sounds_named(&ev, "entity.breeze.jump");
    assert!(
        !jumps.is_empty(),
        "vanilla: BREEZE_JUMP plays at the jump tick (LongJump.java:136):\n{}",
        fmt_events(&ev)
    );
    // Landing: pose STANDING + BREEZE_LAND within 60 ticks (flight 22-34+).
    let land_ev = await_event(
        b,
        &a,
        a.mark(),
        60,
        "the breeze landing (pose STANDING after the jump)",
        |ev| {
            pose_reports(ev, s.id)
                .iter()
                .any(|(_, p)| *p == POSE_STANDING)
        },
    )
    .await;
    let lands = sounds_named(&land_ev, "entity.breeze.land");
    assert!(
        !lands.is_empty(),
        "vanilla: the landing plays BREEZE_LAND (LongJump.java:142):\n{}",
        fmt_events(&land_ev)
    );
    // Cooldown floor: no re-charge for 10 ticks after the landing.
    let m3 = a.mark();
    steps(b, 10).await;
    let ev2 = a.events_since(m3);
    let recharges = sound_entity_for(&ev2, "entity.breeze.charge", s.id);
    assert!(
        recharges.is_empty(),
        "vanilla: the landing cooldown memory (ttl 10) blocks a re-charge \
         for 10 ticks — got {recharges:?}"
    );
}

// ---------------------------------------------------------------------------
// B5 — fall land sound over 3.0 with NO fall damage (FALL_DAMAGE_IMMUNE
// membership), ground summon = silent control
// ---------------------------------------------------------------------------

/// VANILLA: the landing chain is `LivingEntity → super.checkFallDamage`
/// (`Entity.java:1673-1691`: onGround && fallDistance > 0 →
/// `onState.getBlock().fallOn(..., fallDistance)`) → `Block.fallOn
/// :468-472` (`reducedFallDistance = fall·(1 − reduction)`; grass reduction
/// 0 → unchanged) → `causeFallDamage`. `Breeze.causeFallDamage :273-279`
/// plays BREEZE_LAND iff `fallDistance > 3.0` BEFORE any immunity check.
/// Damage: `minecraft:breeze` IS a member of
/// `unz/data/minecraft/tags/entity_type/fall_damage_immune.json` →
/// `LivingEntity.calculateFallDamage :1962-1965` returns 0 (and
/// `Entity.causeFallDamage :1695-1697` short-circuits) → the breeze NEVER
/// takes fall damage — the sound fires, the health does not move (round-6
/// stock live-verified: 7.5-fall land sound + health 30.0). Fresh health
/// 30.0 (`Breeze.java:66`). Falls: 3.5 → sound + 30.0; 7.5 → sound + 30.0
/// (immunity); ground summon → fallDistance 0 → no fallOn → no sound
/// (negative control). The 3.5 height keeps a 0.5 margin around the
/// 3.0 sound gate.
/// PATH: summon at BREEZE_CELL (ground), BREEZE_FALL_3 (y 67.5), BREEZE_FALL_7 (y 71.5); bounded fall windows (30/40 ticks).
/// EXPECT: ground → no land sound + 30.0; 3.5 fall → land sound +
/// 30.0; 7.5 fall → land sound + 30.0 (FALL_DAMAGE_IMMUNE membership).
/// WHY: the > 3.0 sound gate is exact arithmetic and the immunity-tag
/// membership has an observable consequence (health never moves);
/// the ground row is the sound-gate negative (no fall → no
/// causeFallDamage).
/// DETECTS: a land sound without a fall, missing land sounds on real falls,
/// fall damage where the FALL_DAMAGE_IMMUNE tag forbids it.
/// LIMITS: fall-distance accumulation wobble ±0.1 (margins absorb it); the
/// exact 3.0 boundary is ONE-SIDED (the gate is strict `>` — a fall of
/// exactly 3.0 is silent; not asserted, both heights are > 3.0); the
/// immunity row uses two heights (3.5/7.5), not a damage-magnitude matrix.
async fn breeze_fall_land_sound_over_3_no_damage_fall_damage_immune(b: &Backend) {
    b.freeze().await;
    // INSIDE the sound broadcast range (round-4 diagnosis: the round-3
    // "3.5-fall silence" was a 60-block range artifact, not a gate — the
    // fallOn chain fires for ANY fallDistance > 0; see the VANILLA block).
    let a = op_player(b, OP_BR, OP_VOLLEY).await;
    // Negative control: a grounded breeze never plays BREEZE_LAND.
    let g = summon(b, &a, "breeze", BREEZE_CELL, "{PersistenceRequired:1b}").await;
    let m0 = a.mark();
    steps(b, 30).await;
    let ev = a.events_since(m0);
    assert!(
        entity_sounds(&ev, "entity.breeze.land", BREEZE_CELL).is_empty(),
        "vanilla: a grounded breeze (fallDistance 0 ≤ 3.0) plays NO \
         BREEZE_LAND (Breeze.causeFallDamage :273-279):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        meta_float(&a, g.id, IDX_HEALTH),
        Some(BREEZE_MAX_HEALTH),
        "vanilla: the grounded breeze is undamaged (30.0)"
    );
    // Fall 3.5: causeFallDamage IS called (fallDistance > 0 → fallOn) and
    // the breeze sound gate passes (3.5 > 3.0) → BREEZE_LAND; damage NEVER
    // (FALL_DAMAGE_IMMUNE tag, fall_damage_immune.json:20).
    let f3 = summon(b, &a, "breeze", BREEZE_FALL_3, "{PersistenceRequired:1b}").await;
    let m1 = a.mark();
    let ev1 = await_event(b, &a, m1, 60, "the 3.5-fall BREEZE_LAND", |ev| {
        !sounds_named(ev, "entity.breeze.land").is_empty()
    })
    .await;
    assert!(
        !sounds_named(&ev1, "entity.breeze.land").is_empty(),
        "vanilla: a 3.5-block fall plays BREEZE_LAND (fallOn → causeFallDamage; \
         3.5 > 3.0, Breeze.causeFallDamage :273-279):\n{}",
        fmt_events(&ev1)
    );
    steps(b, 5).await; // the health metadata sync lags the sound packet
    assert_eq!(
        meta_float(&a, f3.id, IDX_HEALTH),
        Some(BREEZE_MAX_HEALTH),
        "vanilla: minecraft:breeze IS in fall_damage_immune.json:20 → NO fall
         damage at any height (health stays 30.0)"
    );
    // Fall 7.5: sound YES, damage NONE (FALL_DAMAGE_IMMUNE membership).
    let f7 = summon(b, &a, "breeze", BREEZE_FALL_7, "{PersistenceRequired:1b}").await;
    let m2 = a.mark();
    let ev2 = await_event(b, &a, m2, 60, "the 7.5-fall BREEZE_LAND", |ev| {
        !sounds_named(ev, "entity.breeze.land").is_empty()
    })
    .await;
    assert!(
        !sounds_named(&ev2, "entity.breeze.land").is_empty(),
        "vanilla: a 7.5-block fall plays BREEZE_LAND"
    );
    steps(b, 5).await; // the health metadata sync lags the sound packet
    assert_eq!(
        meta_float(&a, f7.id, IDX_HEALTH),
        Some(BREEZE_MAX_HEALTH),
        "vanilla: minecraft:breeze IS in the fall_damage_immune tag → \
         calculateFallDamage 0 → NO fall damage at any height (round-6 \
         stock: 7.5-fall land sound + health 30.0)"
    );
}
/// `/damage` by the op with a named killer (the blaze-slice `damage_by`
/// form): the killer attribution is what gates `dropExperience`
/// (`lastHurtByPlayerMemoryTime > 0`, `LivingEntity.java:1663-1667`).
fn damage_by(op: &str, kind: &str, amount: f64) -> String {
    format!("damage @e[type=minecraft:{kind},limit=1] {amount} minecraft:generic by {op}")
}

// ---------------------------------------------------------------------------
// B6 — breeze-MOB projectile deflection: BREEZE_DEFLECT SoundEntity + the
// exact REVERSE motion law
// ---------------------------------------------------------------------------

/// VANILLA: the breeze is the ONLY member of the DEFLECTS_PROJECTILES tag
/// (`unz/data/minecraft/tags/damage_type/deflects_projectiles.json` — the
/// `hitTargetOrDeflectSelf` path consults it); `Breeze.deflection`
/// (`Breeze.java:60-63`) plays BREEZE_DEFLECT via
/// `level.playSound(null, this, ...)` → `Cb::SoundEntity{id = breeze,
/// HOSTILE, 1.0/1.0}` (`ServerLevel.java:1131-1143`) and applies
/// `ProjectileDeflection.REVERSE.deflect` (`ProjectileDeflection.java
/// :13-19`): `setDeltaMovement(motion·(−power·0.5))` — with power (1,1,1)
/// the velocity law is EXACT (only yRot gets the RNG `170 + rand·20`, never
/// asserted). Motion law: `applyGravity` (−0.03, `Entity.java:1642-1648` +
/// ThrowableProjectile gravity 0.03) + `applyInertia` ·0.99
/// (`ThrowableProjectile.getAirDrag 0.99`) accumulate per tick; REVERSE
/// ·(−0.5) rewrites the CURRENT state, so the tick-independent exact form
/// is the consecutive-pair relation post == prev·(−0.5) (the pre-deflect
/// value is the accumulated state at the hit tick). The NoAI breeze keeps
/// the IDLE activity (no target → the slide sink never replaces the pose);
/// the snowball approaches from OUTSIDE the box (round-1 stock: an
/// INSIDE-spawned snowball's raycast never registered — no deflection
/// within 10 ticks).
/// PATH: NoAI breeze at BREEZE_CELL; op at OP_VOLLEY (14 blocks — INSIDE
/// the sound broadcast range; round-3 stock: the deflection motion pair was
/// observed at 60 blocks but the SoundEntity was not delivered); `/summon
/// minecraft:snowball` at SNOWBALL_APPROACH (z 12.5, outside the box edge
/// 10.8) with `{Motion:[0.0d,0.0d,-0.3d]}`; window 20 ticks (boundary
/// crossing ≈ tick 6).
/// EXPECT: one BREEZE_DEFLECT `Cb::SoundEntity{id = breeze, HOSTILE, 1.0/1.0}`; the snowball survives; the stream-position motion pair satisfies post ≈ −0.5·apply^k(prev), k ∈ {0..3} (sync-skip absorption), ± 3e-4.
/// WHY: the deflection velocity law is exact double arithmetic (the only
/// RNG in the path is the cosmetic yRot); the sound attribution by entity id
/// pins the sourceEntity overload; survival proves deflection-not-destruction.
/// DETECTS: a missing deflection sound, a non-REVERSE deflection (wrong
/// sign/scale), a projectile that dies on hit, a breeze outside the
/// deflecting set.
/// LIMITS: BREEZE_WHIRL / BREEZE_IDLE_GROUND / BREEZE_IDLE_AIR are NOT
/// assertable — they route through the EMPTY server-side `playLocalSound`
/// (`Level.java:400-402`; suite precedent `edge_breed_transform.rs:94,837-
/// 841`, `edge_targets_stands.rs:22`); no server packet exists (area-doc
/// exclusion X1). The snowball's own gravity/NBT-read path beyond Motion is
/// not asserted (Snowball.java has no tick override; the base Projectile
/// path is the traced one).
async fn breeze_deflect_snowball_reverse_motion_and_deflect_sound(b: &Backend) {
    b.freeze().await;
    // INSIDE the sound broadcast range (round-3 stock: the deflection
    // motion pair was observed at 60 blocks but the SoundEntity was not
    // delivered; B4 proves delivery at 14 blocks). NoAI keeps the breeze
    // non-targeting regardless of the observer distance.
    let a = op_player(b, OP_BR, OP_VOLLEY).await;
    let s = summon(
        b,
        &a,
        "breeze",
        BREEZE_CELL,
        "{NoAI:1b,PersistenceRequired:1b}",
    )
    .await;
    let snow = summon(
        b,
        &a,
        "snowball",
        SNOWBALL_APPROACH,
        "{Motion:[0.0d,0.0d,-0.3d]}",
    )
    .await;
    let m0 = a.mark();
    let defl_ev = await_event(
        b,
        &a,
        m0,
        20,
        "breeze BREEZE_DEFLECT (ProjectileDeflection.REVERSE)",
        |ev| !sound_entity_for(ev, "entity.breeze.deflect", s.id).is_empty(),
    )
    .await;
    let defs = sound_entity_for(&defl_ev, "entity.breeze.deflect", s.id);
    assert!(!defs.is_empty(), "vanilla: BREEZE_DEFLECT observed");
    let (_, d_src, d_vol, d_pit) = defs[0];
    assert_eq!(
        d_src, SOUND_SOURCE_HOSTILE,
        "vanilla: HOSTILE source (Monster.getSoundSource, Monster.java:37-40 + SoundSource.java:5)"
    );
    assert!(
        (d_vol - 1.0).abs() < 1e-6 && (d_pit - 1.0).abs() < 1e-6,
        "vanilla: BREEZE_DEFLECT 1.0/1.0 (Breeze.java:60-63) — got {d_vol}/{d_pit}"
    );
    // The snowball survives the deflection (deflected, not destroyed).
    assert!(
        removed_at(&defl_ev, snow.id).is_none(),
        "vanilla: a deflected snowball is NOT removed (ProjectileDeflection only rewrites the motion)"
    );
    // The REVERSE law in its tick-independent exact form: some consecutive
    // motion pair satisfies post == prev·(−0.5)
    // (ProjectileDeflection.java:13-19). The pre-deflect velocity is the
    // accumulated gravity/drag state at the hit tick (−0.03/tick, ·0.99
    // drag), so a CONSTANT post-deflect value is not assertable — the pair
    // relation is (round-1 stock: inside-spawn never hit; this approach
    // form crosses the box boundary at ~tick 6).
    let motions: Vec<(u64, [f64; 3])> = defl_ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityMotion { id, vel } if *id == snow.id => Some((e.tick, *vel)),
            _ => None,
        })
        .collect();
    // The deflection rewrites the state AFTER the hit tick's own
    // gravity/drag step (round-4 t26→t27 data: post = −0.5·((prev −
    // (0,0.03,0))·0.99) to 1.4e-4; sync rows can skip ticks, so anchor the
    // pair on the sound tick: prev = last motion row before it, post =
    // first motion row at/after it).
    let t_d = defs[0].0;
    let tol = 3e-4;
    // Pair by STREAM POSITION, not by tick: the deflection can land on the
    // SAME tick as its pre-state sync (round-9: both rows at t27) — the
    // pre-state is the element immediately before the first at/after-t_d
    // row. k absorbs skipped-tick syncs (round-6: k=1, round-7: k=2).
    let hit = match motions.iter().position(|(t, _)| *t >= t_d) {
        Some(i) if i > 0 => {
            let pv = motions[i - 1].1;
            let po = motions[i].1;
            (0..=3).any(|k| {
                let mut st = pv;
                for _ in 0..k {
                    st = [st[0] * 0.99, (st[1] - 0.03) * 0.99, st[2] * 0.99];
                }
                (0..3).all(|j| (po[j] + 0.5 * st[j]).abs() < tol)
            })
        }
        _ => false,
    };
    assert!(
        hit,
        "vanilla: REVERSE.deflect sets motion·(−power·0.5) — some consecutive \
         motion pair satisfies post == prev·(−0.5) (ProjectileDeflection.java \
         :13-19) — got {motions:?}"
    );
}

// ---------------------------------------------------------------------------
// B7 — player kill: EXACTLY two XP orbs (the 7+3 split), BREEZE_DEATH,
// removal; /kill negative: zero orbs
// ---------------------------------------------------------------------------

/// VANILLA: `xpReward = 10` (`Breeze.java:73`) → `ExperienceOrb.award`
/// splits DETERMINISTICALLY via `getExperienceValue` (`ExperienceOrb.java
/// :210-220,357-359`): 10 ≥ 7 → first orb 7, remainder 3 → EXACTLY two
/// orbs (no merge target at a fresh kill position, `tryMergeToExisting
/// :222-235` needs a pre-existing orb in 1×1×1). Death sound via
/// `makeSound` (`LivingEntity.java:1334` → `Entity.playSound` → positional,
/// voice-pitch jitter [0.8, 1.2) — only existence asserted). `/kill` has no
/// killer → `dropExperience` gate (`lastHurtByPlayerMemoryTime > 0`) fails →
/// ZERO orbs (and the `killed_by_player` loot pool condition fails — the rod
/// runtime is already covered by `edge_loot2_scenarios.rs::sc_breeze_gate`,
/// dedup).
/// PATH: op 5 blocks east of the kill cell (≤ 16 sound range); `/damage ... by <op>`; 30-tick window; then a second `/kill` breeze in a fresh window.
/// EXPECT: player kill → EXACTLY two `experience_orb` AddEntity + one
/// entity.breeze.death + removal; /kill → ZERO orbs.
/// WHY: the split function is deterministic (no RNG in the VALUES — orb
/// motion is RNG, positions never asserted); the /kill row is the gate
/// negative.
/// DETECTS: a single 10-orb (wrong split), a 7-only or 3-only award, missing
/// death sound, orbs on /kill (gate inversion).
/// LIMITS: orb pickup by the op is not controlled (orbs could be collected
/// before the window ends — the COUNT rows use the AddEntity stream, which
/// is emitted before any pickup can remove them within the window); the rod
/// drop itself is deduplicated to sc_breeze_gate.
async fn breeze_player_kill_two_xp_orbs_7_3_death_sound_kill_no_orbs(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_BR, OP_KILL).await;
    let orb = vanilla::entity_type("experience_orb");
    let s = summon(
        b,
        &a,
        "breeze",
        BREEZE_KILL_CELL,
        "{PersistenceRequired:1b}",
    )
    .await;
    let m0 = a.mark();
    cmd(
        b,
        &a,
        &damage_by(OP_BR, "breeze", 100.0),
        "commands.damage.success",
    )
    .await;
    steps(b, 30).await;
    let ev = a.events_since(m0);
    let orbs = added(&ev, orb);
    assert_eq!(
        orbs.len(),
        2,
        "vanilla: xpReward 10 (Breeze.java:73) awards EXACTLY two ExperienceOrb \
         entities — the deterministic getExperienceValue split 7 + 3 \
         (ExperienceOrb.java:210-220,357-359) — got {}:\n{}",
        orbs.len(),
        fmt_events(&ev)
    );
    assert!(
        !entity_sounds(&ev, "entity.breeze.death", BREEZE_KILL_CELL).is_empty(),
        "vanilla: a player-killed breeze plays entity.breeze.death (Breeze.java \
         :203-205 via LivingEntity.die → makeSound; observer 5 blocks ≤ 16):\n{}",
        fmt_events(&ev)
    );
    assert!(
        removed_at(&ev, s.id).is_some(),
        "vanilla: the dead breeze is removed within the 30-tick window"
    );
    // /kill negative: no killer → no orbs. (The first breeze is already
    // removed, so the selector matches only this one — the blaze-slice kill
    // form; a bare numeric id is NOT a valid selector: round-1 stock gave
    // `argument.entity.notfound.entity`.)
    let _k = summon(
        b,
        &a,
        "breeze",
        [20.5, 64.0, 30.5],
        "{PersistenceRequired:1b}",
    )
    .await;
    let m1 = a.mark();
    cmd(
        b,
        &a,
        "kill @e[type=minecraft:breeze,limit=1]",
        "commands.kill.success.single",
    )
    .await;
    steps(b, 30).await;
    let ev1 = a.events_since(m1);
    assert!(
        added(&ev1, orb).is_empty(),
        "vanilla: /kill has no killer → the dropExperience gate fails → ZERO \
         orbs (LivingEntity.java:1663-1667):\n{}",
        fmt_events(&ev1)
    );
}
