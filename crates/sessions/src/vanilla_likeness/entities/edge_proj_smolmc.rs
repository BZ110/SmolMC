//! `edge_proj` SmolMC side — hurting-projectile (SmallFireball) entity
//! mechanics reached through the SmolMC FireCharge throw, plus the designed
//! reds for the masked entities (ghast spawn egg, eye of ender, firework
//! rocket). All expected values come only from `unz/net/minecraft/**` and
//! `unz/data/minecraft/**`; every test cites its source paths. The stock
//! witnesses for the stock-reachable contracts live in `edge_proj_stock.rs`.
//!
//! Reachability findings this slice establishes (see the area doc):
//! - Vanilla has NO player throw path for the fire charge: `FireChargeItem`
//!   overrides only `useOn` (FireChargeItem.java:33-60); the base
//!   `Item.use` returns `InteractionResult.PASS` for a plain item with no
//!   consumable/equippable/blocks_attacks/kinetic component
//!   (Item.java:~230-252, PASS at :251). SmolMC's throw
//!   (replication/combat.rs:4522-4600, speed 1.1 at :4568) is therefore a
//!   SmolMC policy invention; the vanilla-faithful entity contracts below
//!   still apply to the `small_fireball` (id 121) entity it spawns.
//! - The spawned entity IS ticked by SmolMC (`sim_tick_throwables`,
//!   replication/entities.rs:640+), but its flight model is constant-velocity:
//!   the FireCharge kind is explicitly excluded from both the 0.99 drag and
//!   the 0.03 gravity (replication/entities.rs:853-861), and no acceleration,
//!   fluid inertia, self-ignition or owner-removal logic exists. Each missing
//!   vanilla branch is a separate designed red below.
//!
//! Status: Awaiting validation. Designed reds stay red — they are defect
//! reports, never weakened or ignored.

use super::edge_proj_support::*;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// VANILLA: `world/entity/projectile/hurtingprojectile/AbstractHurtingProjectile.java`
///   `applyInertia` (:102-120): every server tick the delta movement becomes
///   `(movement + normalize(movement) * accelerationPower) * inertia` with
///   `accelerationPower = 0.1` (:23, :29 — it NEVER grows; it only changes on
///   deflection, :180-189) and, in air, `inertia = getInertia() = 0.95F`
///   (:150-152). `tick` (:70-100) applies it FIRST (:73) and never calls
///   `applyGravity` — `Entity.tick` is `baseTick` only (Entity.java:538-540),
///   so a SmallFireball flies without gravity and without drag loss: for pure
///   +z motion the per-tick displacement obeys `d_{k+1} = 0.95 * (d_k + 0.1)`
///   (direction is invariant because `v + v̂*0.1` stays parallel to `v`).
/// PATH: use_item (fire charge) → SmolMC spawns `small_fireball` (id 121,
///   replication/entities.rs:81) → `sim_tick_throwables` moves it by
///   `position += velocity` with the FireCharge kind excluded from the 0.99
///   drag and 0.03 gravity (replication/entities.rs:853-861) → per-tick
///   position+velocity broadcast to viewers (replication/entities.rs:880-885).
/// EXPECT: consecutive single-tick z-deltas of the thrown fireball satisfy
///   `d_{k+1} = 0.95*(d_k + 0.1)` within 2/4096 for the whole airborne phase
///   (>= 4 consecutive samples), with zero x/y drift (no gravity, no lateral).
/// WHY: the recurrence is exact per tick; MoveEntity deltas carry <= 0.5/4096
///   quantisation each, so one step errs by < 1.5/4096 (projectile_matrix
///   precedent); TOL = 2/4096. SmolMC's constant-velocity model (1.1/tick)
///   predicts `d_{k+1} = d_k = 1.1` where vanilla predicts 1.14 — a 0.04 gap,
///   80x the tolerance, so this test is red on current SmolMC by design.
/// DETECTS: constant-velocity fireballs (SmolMC today), ThrowableProjectile
///   drag 0.99 or gravity 0.03 leaking into the class, acceleration applied
///   with the wrong constant or order, gravity making the ball fall.
/// LIMITS: flat open air south of the thrower (nothing to hit within the
///   window); the launch speed itself is SmolMC policy (vanilla has no throw
///   path — file header), so only the post-spawn recurrence is asserted.
#[tokio::test(start_paused = true)]
async fn fire_charge_small_fireball_flies_with_vanilla_acceleration_and_inertia() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("PyroGrapher").await;
    s.fixture_inventory(&a, &[(36, "fire_charge", 2)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    // Positive trigger: the throw really spawns the entity, owned by the
    // thrower, and consumes exactly one fire charge.
    let (fb, _spawn_tick, owner) = launch_fire_charge(&s, &a, 0.0, 0.0, 1).await;
    assert_eq!(
        owner,
        a.entity(),
        "AddEntity data must carry the thrower's id"
    );
    assert_eq!(
        a.st().inventory[36].count,
        1,
        "one fire_charge must be consumed by the throw"
    );

    let samples = per_tick_positions(&s, &a, fb, 12).await;
    // Single-tick deltas with the end-sample tick.
    let mut d_tick: Vec<u64> = Vec::new();
    let mut d_val: Vec<[f64; 3]> = Vec::new();
    for i in 1..samples.len() {
        if samples[i].1 - samples[i - 1].1 == 1 {
            d_tick.push(samples[i].1);
            d_val.push([
                samples[i].0[0] - samples[i - 1].0[0],
                samples[i].0[1] - samples[i - 1].0[1],
                samples[i].0[2] - samples[i - 1].0[2],
            ]);
        }
    }
    let start = d_val.iter().position(|d| d[2] > 0.5).unwrap_or_else(|| {
        panic!(
            "small_fireball #{fb}: no southward motion in samples {samples:?}; the \
                 vanilla entity accelerates south from its launch delta \
                 (AbstractHurtingProjectile.java:102-120)"
        )
    });
    let mut moving: Vec<[f64; 3]> = vec![d_val[start]];
    for k in start + 1..d_val.len() {
        if d_tick[k] - d_tick[k - 1] != 1 || d_val[k][2] <= 0.5 {
            break;
        }
        moving.push(d_val[k]);
    }
    assert!(
        moving.len() >= 4,
        "small_fireball #{fb}: only {} consecutive moving deltas before the flight \
         ended (samples {samples:?}); the vanilla SmallFireball has no gravity and \
         flies level forever until it hits something (AbstractHurtingProjectile.java \
         :70-100 never calls applyGravity; Entity.tick is baseTick only, \
         Entity.java:538-540)",
        moving.len()
    );
    for k in 0..moving.len() {
        let (x, y) = (moving[k][0], moving[k][1]);
        // No gravity and no lateral drift: x/y deltas stay zero.
        assert!(
            x.abs() <= REC_TOL && y.abs() <= REC_TOL,
            "small_fireball #{fb}: delta {k} ({}, {}, {}) has x/y drift; \
             vanilla applies no gravity and no lateral motion to a SmallFireball \
             (AbstractHurtingProjectile.tick :70-100; Entity.tick :538-540)",
            moving[k][0],
            moving[k][1],
            moving[k][2]
        );
    }
    for k in 0..moving.len() - 1 {
        let z = moving[k][2];
        let nz = moving[k + 1][2];
        let expected = 0.95 * (z + 0.1);
        assert!(
            (nz - expected).abs() <= REC_TOL,
            "small_fireball #{fb}: z-delta recurrence broken at step {k}: observed \
             {nz} expected 0.95*({z}+0.1) = {expected} (tol {REC_TOL}; vanilla \
             AbstractHurtingProjectile.applyInertia :102-120 with accelerationPower \
             0.1 (:23) and air inertia 0.95 (:150-152). SmolMC's constant-velocity \
             guard (replication/entities.rs:853-861 excludes FireCharge from drag \
             and gravity) predicts {z} here — that is the reported defect)"
        );
    }
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/hurtingprojectile/AbstractHurtingProjectile.java`
///   `applyInertia` (:102-120): when `isInWater()` the inertia is
///   `getLiquidInertia() = 0.8F` (:154-156) INSTEAD of the air `0.95F`
///   (:150-152) — the acceleration term `normalize(movement)*accelerationPower`
///   still applies, and 4 BUBBLE particles spawn per tick (:107-114). Fluids
///   are not colliders for this class (`getHitResultOnMoveVector` clips with
///   `ClipContext.Fluid.NONE`, ProjectileUtil.java:53-58 + getHitResult), so
///   the ball keeps flying through water at the liquid-law recurrence
///   `d_{k+1} = 0.8*(d_k + 0.1)`.
/// PATH: fire-charge throw south across a water column at the fireball's own
///   height (y=65 cells, z=10..20) → per-tick position samples → classify each
///   consecutive delta pair by the boundary sample's cell (same classification
///   shape as `projectile_matrix::arrow_water_column_applies_vanilla_water_inertia`).
/// EXPECT: at least one water-classified pair satisfies `0.8*(d+0.1)` and at
///   least one air-classified pair satisfies `0.95*(d+0.1)`, both within
///   2/4096.
/// WHY: at d ≈ 1.1-1.4 the two laws predict 0.96-1.20 vs 1.14-1.43 — the
///   bands are far apart relative to the 2/4096 quantisation tolerance, so
///   air-drag-everywhere (SmolMC's constant 1.1 fails BOTH laws) is caught in
///   both directions.
/// DETECTS: water ignored for hurting projectiles, wrong liquid inertia, or
///   the air inertia leaking into water.
/// LIMITS: unsupported level-0 water sources (fixture: the behaviour under
///   test is the flight law inside them); a 14-tick sampling window; the
///   water cells may spread slightly within the window (fluid ticks) — the
///   classification uses the fixed column region as the arrow-water precedent
///   does, and any contamination would fail the law assertions, never pass
///   them silently.
#[tokio::test(start_paused = true)]
async fn fire_charge_small_fireball_water_applies_liquid_inertia_08() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("HydroPyro").await;
    s.fixture_inventory(&a, &[(36, "fire_charge", 1)]).await;
    // Water column at the fireball's flight height (spawn y = eye 65.52).
    for z in 10..=20 {
        s.fixture_block([0, 65, z], "water", &[("level", "0")])
            .await;
    }
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let (fb, _t, _o) = launch_fire_charge(&s, &a, 0.0, 0.0, 1).await;
    let samples = per_tick_positions(&s, &a, fb, 14).await;
    assert!(
        samples.len() >= 6,
        "small_fireball #{fb} produced only {} samples; vanilla flies it ~1-1.6 \
         blocks/tick so the 10..20 water column must be crossed well inside 14 \
         ticks:\n{:?}",
        samples.len(),
        samples
    );

    // Delta pairs with the end-sample tick; classify by the boundary sample.
    let mut d_tick: Vec<u64> = Vec::new();
    let mut d_val: Vec<[f64; 3]> = Vec::new();
    for j in 1..samples.len() {
        if samples[j].1 - samples[j - 1].1 == 1 {
            d_tick.push(samples[j].1);
            d_val.push([
                samples[j].0[0] - samples[j - 1].0[0],
                samples[j].0[1] - samples[j - 1].0[1],
                samples[j].0[2] - samples[j - 1].0[2],
            ]);
        }
    }
    let in_column = |p: [f64; 3]| p[2] >= 10.0 && p[2] < 21.0 && p[1] >= 65.0 && p[1] < 66.0;
    // Walk every consecutive moving delta pair; the NEW delta is classified by
    // the boundary sample (the cell the fireball occupies at the start of the
    // tick that produced it — `isInWater` is evaluated there) and checked
    // against that region's law using the actual previous delta.
    let mut checked_water: Vec<(u64, f64, f64)> = Vec::new();
    let mut checked_air: Vec<(u64, f64, f64)> = Vec::new();
    for k in 1..d_val.len() {
        if d_tick[k] - d_tick[k - 1] != 1 || d_val[k - 1][2] < 0.5 || d_val[k][2] < 0.5 {
            continue;
        }
        let boundary = samples
            .iter()
            .find(|(_, t)| *t == d_tick[k] - 1)
            .map(|(p, _)| *p)
            .expect("boundary sample exists by construction");
        let (prev, nz) = (d_val[k - 1][2], d_val[k][2]);
        if in_column(boundary) {
            let expected = 0.8 * (prev + 0.1);
            assert!(
                (nz - expected).abs() <= REC_TOL,
                "small_fireball #{fb} inside WATER must follow d' = 0.8*(d+0.1) \
                 (AbstractHurtingProjectile.java:107-117 liquid inertia, \
                 :154-156 getLiquidInertia = 0.8F): at tick {} observed {nz} \
                 expected {expected} (prev {prev}, tol {REC_TOL}); all water \
                 checks: {:?}",
                d_tick[k],
                checked_water
            );
            checked_water.push((d_tick[k], nz, expected));
        } else {
            let expected = 0.95 * (prev + 0.1);
            assert!(
                (nz - expected).abs() <= REC_TOL,
                "small_fireball #{fb} in AIR must follow d' = 0.95*(d+0.1) \
                 (AbstractHurtingProjectile.java:119,150-152): at tick {} \
                 observed {nz} expected {expected} (prev {prev}, tol \
                 {REC_TOL}); all air checks: {:?}",
                d_tick[k],
                checked_air
            );
            checked_air.push((d_tick[k], nz, expected));
        }
    }
    assert!(
        !checked_water.is_empty(),
        "no delta pair started inside the water column (z=10..20, y=65..66); \
         samples: {samples:?}; air checks: {:?}",
        checked_air
    );
    assert!(
        !checked_air.is_empty(),
        "no airborne delta pair before the water column; samples: {samples:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/hurtingprojectile/AbstractHurtingProjectile.java`
///   `tick` (:90-92): `if (this.shouldBurn()) this.igniteForSeconds(1.0F)` —
///   and `shouldBurn()` is `true` (:142-144), so EVERY SmallFireball is
///   re-ignited to 20 fire ticks every tick. `Entity.igniteForSeconds`
///   (Entity.java:685-691) sets `remainingFireTicks`, and `baseTick`
///   (Entity.java:555+, :603) broadcasts the shared-flags byte (index 0,
///   defined for every entity in the Entity constructor, Entity.java:337-347)
///   with the ON_FIRE bit (0x01) via `setSharedFlagOnFire` (Entity.java:626-628).
///   The self-fire damage every 20 ticks (Entity.java:588-591) is absorbed by
///   `hurtServer → false` (AbstractHurtingProjectile.java:133-135), so the
///   flag is the only wire trace.
/// PATH: fire-charge throw → `small_fireball` AddEntity → within ~2-3 server
///   ticks the fire flag becomes dirty (tick 1 ignites, tick 2's baseTick sets
///   the flag) → EntityData broadcast (ServerEntity.sendChanges flushes dirty
///   data, ServerEntity.java:147).
/// EXPECT: EntityData for the fireball with index 0 having bit 0x01 set,
///   within 6 ticks of the AddEntity.
/// WHY: ignition is unconditional per tick (`shouldBurn` = true, no branch),
///   so the first possible flag tick is spawn+2 server-side; the +6 window
///   absorbs the dirty-data flush ordering (entity-phase change flushed on the
///   next sendChanges pass, ServerEntity.java:147 + ent_stock_witness_arrows
///   module note).
/// DETECTS: a fireball entity that never ignites itself (SmolMC today — its
///   throwable sync sends position+velocity only, replication/entities.rs:880-885,
///   with no entity-data channel for FireCharge since `item()` is None at
///   replication/entities.rs:90), or a wrong ignite duration leaking as extra
///   observable state.
/// LIMITS: the flag's exact stamp depends on the dirty-flush ordering; only
///   presence within the window is asserted, not the tick. The trailing
///   `lit >= spawn_tick` sanity check is near-tautological by construction
///   (`mark` is taken after the spawn-waiting launch helper returns, so the
///   ordering holds structurally; validator finding F11, accepted as a cheap
///   diagnostics tripwire — the real assertion is the `until` + presence).
#[tokio::test(start_paused = true)]
async fn fire_charge_small_fireball_ignites_itself_from_the_second_tick() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("SelfIgniter").await;
    s.fixture_inventory(&a, &[(36, "fire_charge", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let (fb, spawn_tick, _o) = launch_fire_charge(&s, &a, 0.0, 0.0, 1).await;
    let mark = a.mark();
    s.until(
        &a,
        6,
        "small_fireball gains the shared-flags ON_FIRE bit (index 0, 0x01)",
        |st| first_on_fire_tick(&st.events[mark..], fb).is_some(),
    )
    .await;
    let ev = a.events_since(mark);
    let lit = first_on_fire_tick(&ev, fb).expect("until just observed the ON_FIRE bit");
    assert!(
        lit >= spawn_tick,
        "the ON_FIRE bit (tick {lit}) predates the spawn (tick {spawn_tick}) — \
         impossible; diagnostics follow"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/hurtingprojectile/SmallFireball.java`
///   `onHitEntity` (:35-54): on hitting an entity the fireball ignites it for
///   5 seconds (`igniteForSeconds(5.0F)`, :44), then deals EXACTLY 5.0 damage
///   with `damageSources().fireball(this, owner)` (:45, :47) — DamageSources.java:232-233
///   maps a fireball WITH an owner to damage type `minecraft:fireball` with
///   direct = the fireball and causing = the owner (data:
///   `data/minecraft/damage_type/fireball.json`). `onHit` (:76-82) discards the
///   fireball server-side. No explosion exists anywhere in `SmallFireball` —
///   only `LargeFireball.onHit` (LargeFireball.java:33-44) explodes, and that
///   class is the GHAST fireball, not this one.
/// PATH: A throws a fire charge due south at B standing 3 blocks away; the
///   fireball's 3rd tick crosses B's box (front face z=3.2) → impact →
///   vanilla: 5.0 fireball damage + 5 s ignition + discard.
/// EXPECT: exactly one DamageEvent on B with (type = minecraft:fireball,
///   cause = A, direct = fireball id); B at 15.0 HP (food 17 isolates regen);
///   B shows the ON_FIRE flag; the fireball is removed; NO ClientboundExplode
///   reaches B.
/// WHY: 20.0 − 5.0 = 15.0 exactly (no armor, no difficulty scaling on the
///   `fireball` type for a player-vs-player throw... the type's scaling does
///   not apply to player causes — the established
///   `combat/edge_mobcfg_hostiles::small_fireball` stock twin pins the same
///   5.0 on stock); the first accepted fire tick lands at ignite+20 ticks
///   (mobcfg trace: the ignite-tick check is rejected by the 20-tick damage
///   cooldown window), far outside the assertion window.
/// DETECTS: SmolMC's AOE impact model instead of the direct hit — its
///   FireCharge branch damages only PLAYERS within 2.5 blocks by
///   `exposure*4.0 <= 4.0` with the `in_fire` type and knockback plus an
///   explode packet (replication/entities.rs:790-850), i.e. wrong amount
///   (<= 4.0 != 5.0), wrong type (in_fire != fireball), missing ignition and
///   a spurious explosion packet.
/// LIMITS: the entity-hit contract itself is already pinned on stock by
///   `combat/edge_mobcfg_hostiles.rs::blaze_small_fireball_easy` (summoned
///   fireball twin, stock-verified); THIS test re-pins it through the only
///   SmolMC-reachable spawn path (the fire-charge throw), which is setup-
///   masked there (NBT summons missing). No stock twin here: vanilla has no
///   fire-charge throw path (file header) and blaze aim noise (+-17 deg at 6
///   blocks, Blaze.java:238-241) cannot deterministically hit a player.
#[tokio::test(start_paused = true)]
async fn fire_charge_small_fireball_hit_on_player_deals_five_fireball_damage_and_ignites() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("PyroThrower").await;
    let b = s.join("InfernoTarget").await;
    s.fixture_inventory(&a, &[(36, "fire_charge", 1)]).await;
    s.fixture_vitals(&b, 20.0, 17, 0.0, 0.0).await;
    a.move_to([0.5, 64.0, 0.5], true);
    b.move_to([0.5, 64.0, 3.5], true);
    s.tick(1).await;

    let (fb, _t, _o) = launch_fire_charge(&s, &a, 0.0, 0.0, 1).await;
    let mark_a = a.mark();
    let mark_b = b.mark();
    // Read into a local first: `entity()` re-locks ClientState, which the
    // `until` predicate's own guard would deadlock against.
    let b_id = b.entity();
    s.until(
        &b,
        12,
        "small_fireball impact registers a DamageEvent on player B",
        |st| !damage_events(&st.events[mark_b..], b_id).is_empty(),
    )
    .await;
    let ev_b = b.events_since(mark_b);
    let ev_a = a.events_since(mark_a);
    let hits = damage_events(&ev_b, b.entity());
    assert_eq!(
        hits.len(),
        1,
        "exactly one DamageEvent on B expected (the fireball discards after the \
         hit, SmallFireball.java:76-82): {hits:?}\n{}",
        fmt_events(&ev_b)
    );
    let (_, src, cause, direct) = hits[0];
    let fireball_type = b
        .st()
        .registry_index("minecraft:damage_type", "minecraft:fireball")
        .expect("minecraft:fireball missing from the synced minecraft:damage_type registry");
    assert_eq!(
        (src, cause, direct),
        (fireball_type, a.entity(), fb),
        "vanilla SmallFireball.onHitEntity must deal damageSources().fireball(fb, \
         owner): type minecraft:fireball, cause A, direct the fireball \
         (SmallFireball.java:45-47; DamageSources.java:232-233)"
    );
    let hp = b.st().health.map(|h| h.0);
    assert_eq!(
        hp,
        Some(15.0),
        "the fireball hit must deal exactly 5.0 (SmallFireball.java:47): \
         SmolMC's AOE branch deals exposure*4.0 <= 4.0 with the in_fire type \
         (replication/entities.rs:790-850)\n{}",
        fmt_events(&ev_b)
    );
    assert!(
        first_on_fire_tick(&ev_b, b.entity()).is_some(),
        "SmallFireball.onHitEntity ignites the victim for 5 s (SmallFireball.java:44) \
         — B must show the ON_FIRE flag:\n{}",
        fmt_events(&ev_b)
    );
    assert!(
        removed_tick(&ev_a, fb).is_some() || removed_tick(&ev_b, fb).is_some(),
        "SmallFireball.onHit discards the fireball server-side (SmallFireball.java:76-82)"
    );
    assert!(
        !has_explode(&ev_b),
        "vanilla SmallFireball NEVER explodes (only LargeFireball.onHit does, \
         LargeFireball.java:33-44); SmolMC's explode packet (replication/entities.rs:843) \
         must not reach the victim:\n{}",
        fmt_events(&ev_b)
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `world/entity/projectile/hurtingprojectile/SmallFireball.java`
///   `onHitBlock` (:57-73): after `super.onHitBlock` (Projectile.java:358-362,
///   block-state interaction), when the owner is NOT a Mob (a player owner
///   passes; `!(entity instanceof Mob)`, :64) the fireball places fire at
///   `hitResult.getBlockPos().relative(hitResult.getDirection())` — the air
///   cell directly in front of the face it hit — but ONLY if
///   `this.level().isEmptyBlock(pos)` (LevelReader.java:93-95: the cell must
///   be AIR), using `BaseFireBlock.getState` (BaseFireBlock.java:43-47; with
///   no flammable neighbour and a non-sturdy below the result is the default
///   fire state, FireBlock.getStateForPlacement :95-118). `onHit` (:76-82)
///   then discards the fireball. No damage and no explosion accompanies a
///   block hit.
///   SUSTAINABILITY: `setBlockAndUpdate` (flags 3, LevelWriter.java:13-15)
///   triggers `LevelChunk.setBlockState`'s `state.onPlace(...)` (LevelChunk.
///   java:355, gate `!isClientSide && (flags & 512) == 0`), and
///   `BaseFireBlock.onPlace` (:153) removes the fire IN THE SAME TICK when
///   `!state.canSurvive(level, pos)` (:164-166); `FireBlock.canSurvive`
///   (:120-124) needs a face-sturdy block below OR a flammable neighbour.
///   Fuel-less fire over air is therefore VANILLA-UNSTABLE — this control
///   places the (0,64,3) support stone so the placed fire is vanilla-
///   SUSTAINABLE (sturdy below ⇒ canSurvive true) and the parity claim is
///   true on both backends. The fuel-less divergence is reported separately
///   by `..._leaves_no_fuel_less_fire_over_air` (red) + the stock twin.
/// PATH: stone wall at z=4 (x -1..1, y 64..67) + support stone at (0,64,3);
///   fire charge thrown due south at the fireball's height (y 65.52) → block
///   hit on (0,65,4)'s north face → fire at (0,65,3) + discard. The support
///   is geometrically safe: the fireball box bottom is 65.52 − 0.15625 =
///   65.36 > 65.0 (the stone top); W2 proves the same geometry on stock.
/// EXPECT: `fire` (default state) visible at (0,65,3) and the fireball removed,
///   within 15 ticks.
/// WHY: the throw is level (no gravity in this class), so the hit cell row is
///   exactly y=65; `relative(NORTH)` of the wall face is the traversed air
///   cell — the same cell SmolMC tracks as its last replaceable probe cell
///   (replication/entities.rs air_cell bookkeeping), so this is a parity
///   control expected GREEN on a VANILLA-SUSTAINABLE fire cell; it pins the
///   entity-path fire placement, which the existing
///   `projectiles::fire_charge_on_solid_block_places_fire_and_consumes_item`
///   covers only for the useOn item path.
/// DETECTS: fire placed on the wrong cell (e.g. inside the wall), no placement
///   at all, or the fireball surviving a block hit instead of discarding.
/// LIMITS: the placed-state equality relies on the no-flammable-neighbour
///   derivation above; the wall geometry mirrors the established
///   `projectile_matrix::stone_wall_setup`; fire SPREAD/decay behaviour
///   beyond the canSurvive derivation is out of scope.
#[tokio::test(start_paused = true)]
async fn fire_charge_small_fireball_block_hit_places_fire_and_discards() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("WallPyro").await;
    s.fixture_inventory(&a, &[(36, "fire_charge", 1)]).await;
    for y in 64..=67 {
        for x in -1..=1 {
            s.fixture_block([x, y, 4], "stone", &[]).await;
        }
    }
    // Support stone below the fire cell: vanilla removes fuel-less fire in
    // the SAME tick as placement (BaseFireBlock.onPlace:164-166 +
    // FireBlock.canSurvive:120-124); with the sturdy block below, canSurvive
    // is true and the fire is vanilla-SUSTAINABLE — the parity control is
    // then true on both backends (validator finding F1, 2026-12-12).
    s.fixture_block([0, 64, 3], "stone", &[]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let (fb, _t, _o) = launch_fire_charge(&s, &a, 0.0, 0.0, 1).await;
    let fire_state = vanilla::default_state("fire");
    let mark = a.mark();
    s.until(
        &a,
        15,
        "the fireball impacts the wall (RemoveEntities)",
        |st| removed_tick(&st.events[mark..], fb).is_some(),
    )
    .await;
    // The placement and the discard happen in the same server tick; give the
    // block-update flush two ticks before reading the cell.
    s.tick(2).await;
    let ev = a.events_since(mark);
    // Read into a local first: a nested `a.st()` inside the assert message
    // would re-lock the guard of the first argument on the failure branch
    // (HARNESS DEADLOCK GUARD) and mask the real assertion.
    let cell = a.st().block([0, 65, 3]);
    assert_eq!(
        cell,
        Some(fire_state),
        "vanilla places fire at the face-relative cell when it is air \
         (SmallFireball.java:65-69 + LevelReader.java:93-95); expected the \
         default fire state at (0,65,3), got {}\n{}",
        match cell {
            Some(id) => vanilla::describe_state(id),
            None => "None".to_string(),
        },
        fmt_events(&ev)
    );
    assert!(
        removed_tick(&ev, fb).is_some(),
        "SmallFireball.onHit discards the fireball after a block hit \
         (SmallFireball.java:76-82):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        a.st().inventory[36].count,
        0,
        "the throw consumed the charge"
    );
    a.assert_healthy();
}

/// VANILLA: the fuel-less-fire persistence divergence (validator finding F1,
///   2026-12-12). `SmallFireball.onHitBlock` (:57-73) places fire via
///   `setBlockAndUpdate` (flags 3, LevelWriter.java:13-15 — no SKIP_ON_PLACE)
///   → `LevelChunk.setBlockState` calls `state.onPlace(...)` (LevelChunk.java:355,
///   gate `!isClientSide && (flags & 512) == 0`) → `BaseFireBlock.onPlace`
///   (:153) removes the fire IN THE SAME TICK when `!state.canSurvive(level, pos)`
///   (:164-166); `FireBlock.canSurvive` (:120-124) needs a face-sturdy block
///   below OR a flammable neighbour (`isValidFireLocation` :252-265). With AIR
///   below the fire cell and no flammable neighbour, vanilla leaves NO fire —
///   the placement and the removal coalesce into a single AIR block update on
///   the wire (empirically verified: diag logs `edge_proj_diag3/4/5.log` —
///   console `setblock ... minecraft:fire` over air printed "Changed the block
///   at" but `execute if block ... minecraft:fire` was false and the client
///   received only `BlockUpdate state 0`).
/// PATH: stone wall at z=4 (x -1..1, y 64..67) with NO support under the fire
///   cell; fire charge thrown due south at the fireball's height (y 65.52) →
///   block hit on (0,65,4)'s north face → vanilla: fire placed at (0,65,3)
///   and removed the same tick → the cell stays air + the fireball discards.
/// EXPECT: after the fireball is removed (impact control), the cell (0,65,3)
///   is NOT fire (air).
/// WHY: SmolMC's FireCharge impact branch places `Material::Fire` into the
///   last replaceable probe cell with NO canSurvive/onPlace logic
///   (replication/entities.rs:790-812) and the fire then persists — the
///   divergence is red BY DESIGN against current SmolMC and turns green for a
///   faithful backend. This is the runnable companion of the fuel-less-fire
///   defect row (ENT-edge_proj-11); the stock twin
///   `stock_small_fireball_fuel_less_fire_over_air_is_removed` pins the
///   vanilla side.
/// DETECTS: a backend that leaves fuel-less fire burning over air (SmolMC
///   today), or one that fails to place/discard around the impact at all.
/// LIMITS: the assertion reads the cell AFTER the impact + a 2-tick flush;
///   a transient fire state that is removed before the flush cannot flip it
///   (the wire coalesces same-tick place+remove to the final AIR state —
///   diag evidence above); the impact control (removal) keeps a miss from
///   passing vacuously.
#[tokio::test(start_paused = true)]
async fn fire_charge_small_fireball_leaves_no_fuel_less_fire_over_air() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("WallPyroFuel").await;
    s.fixture_inventory(&a, &[(36, "fire_charge", 1)]).await;
    for y in 64..=67 {
        for x in -1..=1 {
            s.fixture_block([x, y, 4], "stone", &[]).await;
        }
    }
    // NOTE: deliberately NO support stone under (0,65,3) — this is the
    // fuel-less configuration vanilla cannot sustain (onPlace:164-166).
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let (fb, _t, _o) = launch_fire_charge(&s, &a, 0.0, 0.0, 1).await;
    let mark = a.mark();
    // Impact control: the fireball must really reach the wall and discard.
    s.until(
        &a,
        15,
        "the fireball impacts the wall (RemoveEntities)",
        |st| removed_tick(&st.events[mark..], fb).is_some(),
    )
    .await;
    s.tick(2).await;
    let ev = a.events_since(mark);
    // Read into a local first (nested st() in the message would deadlock on
    // the failure branch — trap 16).
    let cell = a.st().block([0, 65, 3]);
    assert_ne!(
        cell,
        Some(vanilla::default_state("fire")),
        "vanilla removes fuel-less fire in the SAME tick as placement \
         (BaseFireBlock.onPlace:164-166 + FireBlock.canSurvive:120-124 + \
         LevelChunk.setBlockState:355, flags 3 via LevelWriter:13-15): the \
         cell (0,65,3) must NOT end up burning. SmolMC places Material::Fire \
         with no canSurvive logic (replication/entities.rs:790-812) and the \
         fire persists — that is the reported defect (ENT-edge_proj-11). \
         Cell = {}\n{}",
        match cell {
            Some(id) => vanilla::describe_state(id),
            None => "None".to_string(),
        },
        fmt_events(&ev)
    );
    assert!(
        removed_tick(&ev, fb).is_some(),
        "impact control: SmallFireball.onHit discards the fireball \
         (SmallFireball.java:76-82):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        a.st().inventory[36].count,
        0,
        "the throw consumed the charge (positive trigger)"
    );
    a.assert_healthy();
}

/// VANILLA: same `onHitBlock` path as the previous test, boundary case: the
///   placement cell is WATER, not air. `SmallFireball.onHitBlock` (:67)
///   requires `isEmptyBlock(pos)` and `LevelReader.isEmptyBlock`
///   (LevelReader.java:93-95) is `getBlockState(pos).isAir()` — a water cell
///   is NOT empty, so vanilla places NO fire there (the fireball simply flies
///   through, fluids not being colliders, and hits the wall behind; the cell
///   stays water).
/// PATH: stone wall at z=4; a water source at (0,65,3) (the exact cell the
///   fireball's face-relative placement would target) with stone beneath at
///   (0,64,3) so the source cannot drip; fire charge thrown due south → the
///   ball passes through the water cell → block hit → vanilla: no fire.
/// EXPECT: after the fireball is removed (impact control), the cell (0,65,3)
///   is still water — never fire.
/// WHY: SmolMC tracks the last REPLACEABLE probe cell and places fire there
///   unconditionally (replication/entities.rs air_cell bookkeeping + the
///   FireCharge impact branch at :790-812), and water IS replaceable — so
///   SmolMC places fire INTO the water cell where vanilla refuses. This is the
///   exact air-vs-replaceable divergence, source-backed on both sides.
/// DETECTS: fire placed into a non-air cell (replaceable-vs-air confusion),
///   or the fireball failing to reach the wall at all.
/// LIMITS: single-cell level-0 source, stone-supported (no drip/spread within
///   the window); the impact control (removal) proves the trigger fired in
///   this same scenario before the negative cell assertion.
#[tokio::test(start_paused = true)]
async fn fire_charge_small_fireball_does_not_place_fire_into_a_water_cell() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("DousePyro").await;
    s.fixture_inventory(&a, &[(36, "fire_charge", 1)]).await;
    for y in 64..=67 {
        for x in -1..=1 {
            s.fixture_block([x, y, 4], "stone", &[]).await;
        }
    }
    s.fixture_block([0, 64, 3], "stone", &[]).await;
    s.fixture_block([0, 65, 3], "water", &[("level", "0")])
        .await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;
    // Positive precondition: the water cell is real and visible.
    let water_state = vanilla::state("water", &[("level", "0")]);
    assert_eq!(
        a.st().block([0, 65, 3]),
        Some(water_state),
        "PRECONDITION: the water source cell must be visible to the client"
    );

    let (fb, _t, _o) = launch_fire_charge(&s, &a, 0.0, 0.0, 1).await;
    let mark = a.mark();
    s.until(
        &a,
        15,
        "the fireball impacts the wall behind the water cell",
        |st| removed_tick(&st.events[mark..], fb).is_some(),
    )
    .await;
    s.tick(2).await;
    let cell = a.st().block([0, 65, 3]);
    assert_ne!(
        cell,
        Some(vanilla::default_state("fire")),
        "vanilla places NO fire when the face-relative cell is not air \
         (SmallFireball.java:67 + LevelReader.java:93-95: isEmptyBlock is \
         isAir()); the water cell must stay water. SmolMC places fire into \
         replaceable cells (replication/entities.rs:790-812 air_cell + \
         try_system_edit), which water is — that is the reported defect. \
         Cell (0,65,3) = {}",
        match cell {
            Some(id) => vanilla::describe_state(id),
            None => "None".to_string(),
        }
    );
    a.assert_healthy();
}

/// VANILLA (26.3, source-verified — PARITY CONTROL, green expected):
///   `AbstractHurtingProjectile.tick` (:73-75) discards when
///   `owner != null && owner.isRemoved() || !level().hasChunkAt(pos)`. For a
///   DISCONNECTED owner the first disjunct is UNREACHABLE in 26.3:
///   `Projectile.getOwner()` (Projectile.java:92-94) resolves through
///   `EntityReference.getEntity` (EntityReference.java:58-82), which never
///   returns a removed entity (the stored branch downgrades to the UUID when
///   the stored entity is removed; the UUID branch returns only
///   `!isRemoved()` resolutions), and after a full disconnect the lookup
///   itself fails (`PlayerList.remove` :308-340 — `removePlayerImmediately`
///   + `playersByUUID` removal). `getOwner()` returns NULL → both disjuncts
///   false (chunk loaded) → vanilla KEEPS the fireball flying. The only
///   owner-disconnect cleanup for thrown entities is the explicit
///   ThrownEnderpearl special case (`PlayerList.remove` :326-332), pinned by
///   the stock twin `stock_ender_pearl_is_despawned_when_its_owner_disconnects`.
/// PATH: A throws a fire charge straight UP (pitch -90; the class has no
///   gravity, so it rises forever in open air) from [0.5, 64, 0.5]; watcher W
///   4 blocks east observes the AddEntity and the rising motion, then A
///   disconnects; 10 more ticks.
/// EXPECT: W observes NO `RemoveEntities` for the fireball within the 10
///   post-disconnect ticks; the fireball is still tracked and still rising
///   (>= 1 block of y advance) — SmolMC's behavior (no owner-removal logic;
///   only the 30 s wall-clock `despawn_at`, replication/entities.rs:646, and
///   `y < -128`; a leaving viewer is merely unsubscribed, `remove_viewer`,
///   :185-199) MATCHES 26.3 vanilla, so this control is GREEN.
/// WHY: parity controls pin behavior that ALREADY matches — if a future
///   change adds an owner-removal despawn to SmolMC throwables (e.g. after
///   reading pre-26.3 sources or older versions' behavior), this test turns
///   RED and forces re-verification against the 26.3 trace above. The
///   earlier reading of :73-75 ("discard on owner disconnect") was WRONG for
///   26.3 and is corrected here (gate-3 run 1 witnessed the vanilla server
///   keeping the fireball flying after the owner left).
/// DETECTS: an owner-removal despawn that contradicts 26.3 semantics, or a
///   removal driven by the wrong cause (e.g. viewer departure — W stays
///   connected throughout).
/// LIMITS: the stock twin is
///   `edge_proj_stock::stock_small_fireball_outlives_its_owner_disconnect`
///   (deterministic via summon+Owner NBT); this test's entry point (the
///   fire-charge throw) exists only on SmolMC. Upward flight keeps the ball
///   clear of every collider and of W's own hitbox inside the window; the
///   30 s despawn wall-clock is far outside the 10-tick window.
#[tokio::test(start_paused = true)]
async fn fire_charge_small_fireball_is_not_discarded_when_its_owner_disconnects() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("UpwardPyro").await;
    let w = s.join("RemovalWatcher").await;
    s.fixture_inventory(&a, &[(36, "fire_charge", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    w.move_to([4.5, 64.0, 0.5], true);
    s.tick(1).await;

    // Pitch -90 => direction (0, ~1, 0) at SmolMC's launch speed.
    let (fb, _t, _o) = launch_fire_charge(&s, &a, 0.0, -90.0, 1).await;
    // Positive trigger observed by the WATCHER: the entity exists and rises.
    let w_mark = w.mark();
    let first = per_tick_positions(&s, &w, fb, 3).await;
    assert!(
        first.len() >= 2,
        "watcher must see the rising fireball before the disconnect; samples {first:?}"
    );
    assert!(
        first.last().map(|(p, _)| p[1]).unwrap_or(0.0) > first[0].0[1],
        "the fireball must be RISING before the owner disconnects (vanilla has \
         no gravity for this class): samples {first:?}"
    );
    // Height at the disconnect, read into a local (no guard across ticks).
    let y_before = w.st().entities.get(&fb).map(|e| e.pos[1]);
    assert!(
        y_before.is_some(),
        "PRECONDITION the watcher must track the fireball before the disconnect"
    );
    a.disconnect().await;
    // 10 bounded ticks: the parity window.
    for _ in 0..10 {
        s.tick(1).await;
    }
    let ev = w.events_since(w_mark);
    assert!(
        removed_tick(&ev, fb).is_none(),
        "vanilla 26.3 does NOT discard the fireball when its owner \
         disconnects (EntityReference never returns a removed owner; the \
         :74 owner branch is unreachable — see docstring), and SmolMC matches \
         this: NO RemoveEntities may appear within the 10 post-disconnect \
         ticks (fireball #{fb}):\n{}",
        fmt_events(&ev)
    );
    let tracked = w.st().entities.get(&fb).map(|e| e.pos);
    assert!(
        tracked.is_some(),
        "the watcher must still track the fireball after the owner disconnect"
    );
    if let Some(p) = tracked {
        let y0 = y_before.unwrap_or(p[1]);
        assert!(
            p[1] - y0 >= 1.0,
            "the fireball must keep RISING after the owner disconnect \
             (y {y0:.3} -> {:.3}, expected >= 1 block of advance — no gravity \
             in this class): {}",
            p[1],
            fmt_events(&ev)
        );
    }
    w.assert_healthy();
}

/// VANILLA: `world/entity/projectile/throwableitemprojectile/Snowball.java`
///   `onHit` (:67-74): on ANY hit — block or entity — the server side
///   broadcasts entity event 3 (`broadcastEntityEvent(this, (byte) 3)`) for
///   the break particles (`handleEntityEvent`, :46-55) and discards the
///   snowball. The block-hit leg is not asserted by any existing test:
///   `combat/edge_proj_throwables::zero_damage_throw` pins event 3 for the
///   ENTITY hit on a player, and `projectiles_deep` pins the cow ENTITY hit
///   (DamageEvent + HP) without the event.
/// PATH: snowball thrown flat (pitch 0, power 1.5, gravity 0.03 + drag 0.99
///   per `ThrowableProjectile.tick` :46-67) from [0.5, 64, 0.5] → airborne
///   ~10-12 ticks → ground contact → event 3 + removal.
/// EXPECT: EntityEvent(snowball, 3) and RemoveEntities for the snowball
///   within 20 ticks of the throw, after the flight was observed.
/// WHY: the broadcast is unconditional on the hit type (:70); the removal
///   control proves the impact trigger fired in the same scenario before the
///   event assertion (AUTHORING negative/positive pairing).
/// DETECTS: snowballs that vanish on a block hit without the break event
///   (SmolMC today — its Snowball|Egg impact branch only acts when a target
///   was found, replication/entities.rs:727-760, and despawns unconditionally
///   at :848), or a late/missing discard.
/// LIMITS: the landing tick is drag/gravity dependent (~10-12); the 20-tick
///   bound absorbs both models' ordering (SmolMC applies drag before gravity,
///   entities.rs:853-861; vanilla gravity before inertia,
///   ThrowableProjectile.java:48-49).
#[tokio::test(start_paused = true)]
async fn snowball_block_hit_breaks_with_entity_event_three_and_is_removed() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("SnowBreaker").await;
    s.fixture_inventory(&a, &[(36, "snowball", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let kind = vanilla::entity_type("snowball");
    let mark = a.mark();
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 0.0, 0.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::use_item(0, 1, 0.0, 0.0));
    s.settle().await;
    s.until(&a, 5, "snowball spawns after use", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == kind))
    })
    .await;
    let sb = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == kind => Some(id),
            _ => None,
        })
        .expect("until just observed the snowball");
    // Control: the flight really happened and ended in an impact removal.
    let moved = per_tick_positions(&s, &a, sb, 6).await;
    assert!(
        moved.len() >= 3,
        "the snowball must be observed in flight before it lands: {moved:?}"
    );
    s.until(
        &a,
        20,
        "the landed snowball is removed (impact control)",
        |st| removed_tick(&st.events[mark..], sb).is_some(),
    )
    .await;
    let ev = a.events_since(mark);
    assert!(
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::EntityEvent { id, event } if *id == sb && *event == 3)),
        "vanilla broadcasts entity event 3 on EVERY snowball hit, block \
         included (Snowball.java:67-74 + handleEntityEvent :46-55); SmolMC's \
         impact branch only handles found targets \
         (replication/entities.rs:727-760) and despawns without the event \
         (:848):\n{}",
        fmt_events(&ev)
    );
    assert!(removed_tick(&ev, sb).is_some());
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/throwableitemprojectile/Snowball.java`
///   `onHitEntity` (:58-64): `int damage = entity instanceof Blaze ? 3 : 0;`
///   then `entity.hurt(this.damageSources().thrown(this, this.getOwner()),
///   damage)` — DamageSources.thrown maps to damage type `minecraft:thrown`
///   with direct = the snowball and causing = the owner (DamageSources.java
///   `thrown`; data: `data/minecraft/damage_type/thrown.json`). For a
///   non-Blaze LivingEntity the 0.0 damage still reaches
///   `LivingEntity.hurtServer`, which broadcasts a DamageEvent with no
///   zero-damage early return (LivingEntity.java:1254-1325, broadcast at
///   :1317) while the health stays unchanged.
/// PATH: snowball thrown at the proven cow geometry of
///   `projectiles_deep::snowball_hit_on_cow_registers_but_deals_zero_damage`
///   (cow at [-2.5, 64, 0.5], yaw 90, pitch 15 — the cow box is crossed on
///   tick 2 under any spread).
/// EXPECT: exactly one DamageEvent on the cow with
///   (type = minecraft:thrown, cause = thrower, direct = snowball id) and the
///   cow health unchanged (10.0 or no update).
/// WHY: the existing cow test (`projectiles_deep`) asserts only the event's
///   PRESENCE and the HP; the DamageSource tuple (type/cause/direct) is
///   asserted nowhere for snowballs — the blaze twin (`projectiles_deep:397`)
///   is fixture-masked on SmolMC (blaze is not in `MobKind`, replication/mobs.rs)
///   and checks only HP there too. VERIFIED 2026-12-11 by running the existing
///   cow test: it is RED (DEFECTS.md ENT-08) — SmolMC's mob leg calls
///   `mob_hurt(target, 0.01, ...)` (replication/entities.rs:738-739), and
///   `hurt_mob` pushes `pvp::hurt` (HurtAnimation) + `pvp::metadata`
///   (health 9.99) but NO DamageEvent (replication/mobs.rs:685-734). So on
///   current SmolMC this test's `until` fails first (the missing broadcast is
///   the ENT-08 surface); the tuple and exact-HP assertions are the additive
///   surface that fires once the broadcast exists.
/// DETECTS: the missing/zero-damage DamageEvent broadcast on a non-Blaze mob
///   hit (ENT-08), a wrong damage amount (SmolMC's 0.01 -> 9.99 health), or a
///   wrong source attribution.
/// LIMITS: cow health 10 (vanilla `EntityTypes.COW`); unchanged health may
///   arrive as no EntityData at all (the existing cow test's `is_none_or`
///   pattern); the broadcast assumes a FRESH cow — `hurtServer`'s cooldown
///   branch (LivingEntity.java:1295-1299) would drop a 0.0 hit on a target
///   hurt within the last 10 ticks.
#[tokio::test(start_paused = true)]
async fn snowball_on_cow_deals_zero_with_the_thrown_damage_source_tuple() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("FrostAudit").await;
    s.fixture_inventory(&a, &[(36, "snowball", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;
    let cow = s.fixture_mob("cow", [-2.5, 64.0, 0.5]).await;

    let mark = a.mark();
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 90.0, 15.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::use_item(0, 1, 90.0, 15.0));
    s.settle().await;
    // Geometry control 1: the throw really spawns the snowball.
    let snowball_kind = vanilla::entity_type("snowball");
    s.until(&a, 5, "snowball spawns after use", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == snowball_kind))
    })
    .await;
    // Geometry control 2 (implementation-neutral): the snowball IMPACTS.
    // Vanilla discards it on the hit (Snowball.java:71); SmolMC despawns it on
    // any hit (replication/entities.rs:850). This proves the flight ended, so
    // the registration failure below is not a geometry artifact.
    s.until(&a, 14, "the snowball impacts (removal control)", |st| {
        let sb = st.events[mark..]
            .iter()
            .find_map(|e| match e.pkt {
                Cb::AddEntity { id, kind, .. } if kind == snowball_kind => Some(id),
                _ => None,
            })
            .expect("the spawn control just observed the snowball");
        removed_tick(&st.events[mark..], sb).is_some()
    })
    .await;
    // The contract under test: the impact on the cow registers a DamageEvent.
    s.until(&a, 5, "snowball registers a DamageEvent on the cow", |st| {
        !damage_events(&st.events[mark..], cow).is_empty()
    })
    .await;
    let ev = a.events_since(mark);
    let hits = damage_events(&ev, cow);
    assert_eq!(
        hits.len(),
        1,
        "exactly one DamageEvent on the cow expected (the snowball discards \
         after the hit, Snowball.java:67-74): {hits:?}\n{}",
        fmt_events(&ev)
    );
    let thrown_type = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:thrown")
        .expect("minecraft:thrown missing from the synced minecraft:damage_type registry");
    let snowball_id = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("snowball") => Some(id),
            _ => None,
        })
        .expect("snowball spawned");
    let (_, src, cause, direct) = hits[0];
    assert_eq!(
        (src, cause, direct),
        (thrown_type, a.entity(), snowball_id),
        "vanilla Snowball.onHitEntity hurts with damageSources().thrown(sb, \
         owner): type minecraft:thrown, cause the thrower, direct the snowball \
         (Snowball.java:63; DamageSources.thrown). SmolMC's mob leg deals \
         0.01 through mob_hurt (replication/entities.rs:738-739) — the \
         reported defect surface\n{}",
        fmt_events(&ev)
    );
    let hp = latest_cow_health(&ev, cow);
    assert!(
        hp.is_none_or(|h| (h - 10.0).abs() < 1e-4),
        "snowball must deal 0 damage to a non-Blaze (Snowball.java:61): cow \
         health update {hp:?} outside 10.0 — SmolMC's 0.01 mob_hurt leaves \
         9.99, that is the reported defect"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/throwableitemprojectile/ThrownEnderpearl.java`
///   `onHitEntity` (:97-100): `hitResult.getEntity().hurt(this.damageSources()
///   .thrown(this, this.getOwner()), 0.0F)` — the PEARL registers a 0.0-damage
///   hit on whatever entity it struck (a non-player LivingEntity sees the
///   DamageEvent — LivingEntity.java:1254-1325; a PLAYER target would get
///   nothing because `Player.hurtServer` early-returns on 0.0 damage, the
///   mirror-image contract `combat/edge_proj_throwables::pearl_on_player`
///   already pins). The owner-side consequences (teleport + 5.0 ender_pearl
///   damage + discard) are covered by `projectiles::ender_pearl_impact_...`
///   and are deliberately NOT re-asserted here.
/// PATH: pearl thrown at the proven cow geometry (yaw 90, pitch 15, cow at
///   [-2.5, 64, 0.5]; identical physics to the snowball — same power 1.5,
///   gravity 0.03, drag 0.99).
/// EXPECT: exactly one DamageEvent on the cow with
///   (type = minecraft:thrown, cause = thrower, direct = pearl id) and the
///   cow health unchanged (10.0 or no update).
/// WHY: no existing test throws a pearl at a NON-player entity —
///   `projectiles.rs:219` and `projectiles_deep.rs:705` cover the owner and
///   the creative/offline/void edges; `combat/pearl_on_player` covers the
///   player target (which must NOT see an event). The cow leg is the
///   uncovered `onHitEntity` registration branch.
/// DETECTS: pearls that pass through mobs without registering the hit
///   (SmolMC today — its EnderPearl impact branch only touches the OWNER,
///   replication/entities.rs:712-726: teleport + 5.0 fall-type damage +
///   despawn, no mob interaction at all), or a wrong source tuple.
/// LIMITS: the owner-side teleport + 5.0 damage happen in this scenario too
///   (ThrownEnderpearl.onHit) but are covered contracts and are not
///   re-asserted; the impact control uses the projectile's removal, which
///   BOTH implementations share (vanilla onHit discard; SmolMC despawn on any
///   hit), so a geometry artifact cannot masquerade as the registration red;
///   the 5% endermite spawn chance on owner teleport
///   (ThrownEnderpearl.java:123) is RNG and unasserted.
#[tokio::test(start_paused = true)]
async fn ender_pearl_on_cow_registers_zero_damage_with_the_thrown_source_tuple() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("PearlAudit").await;
    s.fixture_inventory(&a, &[(36, "ender_pearl", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;
    let cow = s.fixture_mob("cow", [-2.5, 64.0, 0.5]).await;

    let mark = a.mark();
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 90.0, 15.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::use_item(0, 1, 90.0, 15.0));
    s.settle().await;
    // Geometry control 1: the throw really spawns the pearl.
    let pearl_kind = vanilla::entity_type("ender_pearl");
    s.until(&a, 5, "pearl spawns after use", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == pearl_kind))
    })
    .await;
    // Geometry control 2 (implementation-neutral): the pearl IMPACTS. Vanilla
    // discards it on the hit (ThrownEnderpearl.onHit); SmolMC despawns it on
    // any hit (replication/entities.rs:850) and runs its owner-side effects.
    // This proves the flight ended, so the registration failure below is not
    // a geometry artifact.
    s.until(&a, 14, "the pearl impacts (removal control)", |st| {
        let pr = st.events[mark..]
            .iter()
            .find_map(|e| match e.pkt {
                Cb::AddEntity { id, kind, .. } if kind == pearl_kind => Some(id),
                _ => None,
            })
            .expect("the spawn control just observed the pearl");
        removed_tick(&st.events[mark..], pr).is_some()
    })
    .await;
    // The contract under test: the impact on the cow registers a DamageEvent.
    s.until(&a, 5, "pearl registers a DamageEvent on the cow", |st| {
        !damage_events(&st.events[mark..], cow).is_empty()
    })
    .await;
    let ev = a.events_since(mark);
    let hits = damage_events(&ev, cow);
    assert_eq!(
        hits.len(),
        1,
        "ThrownEnderpearl.onHitEntity must register the hit on the struck \
         entity (ThrownEnderpearl.java:97-100): {hits:?}\n{}",
        fmt_events(&ev)
    );
    let thrown_type = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:thrown")
        .expect("minecraft:thrown missing from the synced minecraft:damage_type registry");
    let pearl_id = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("ender_pearl") => {
                Some(id)
            }
            _ => None,
        })
        .expect("pearl spawned");
    let (_, src, cause, direct) = hits[0];
    assert_eq!(
        (src, cause, direct),
        (thrown_type, a.entity(), pearl_id),
        "vanilla pearl hit uses damageSources().thrown(pearl, owner): type \
         minecraft:thrown, cause the thrower, direct the pearl \
         (ThrownEnderpearl.java:99; DamageSources.thrown)\n{}",
        fmt_events(&ev)
    );
    let hp = latest_cow_health(&ev, cow);
    assert!(
        hp.is_none_or(|h| (h - 10.0).abs() < 1e-4),
        "the registered pearl hit deals 0.0 (ThrownEnderpearl.java:99): cow \
         health update {hp:?} outside 10.0"
    );
    a.assert_healthy();
}

/// VANILLA: `world/item/SpawnEggItem.java` `useOn` (:45-50): a spawn egg used
///   on a valid block spawns the egg's `EntityType` (`getType(itemStack)`,
///   gated by `type.canSpawn(level)`) at the face-relative spawn position and
///   consumes the egg in survival — the established
///   `entities/edge_spawn_eggs.rs` rows pin that machinery for the supported
///   mobs. The ghast egg resolves to `EntityTypes.GHAST` (vanilla 26.3
///   registry; `unz/data/minecraft` item/entity registries), and a ghast runs
///   `GhastShootFireballGoal` (Ghast.java:60-67, :438-500) firing
///   `LargeFireball`s (entity type `fireball`, id 53) at its target — the
///   deeper contract of this slice's masked family.
/// PATH: ghast_spawn_egg in hotbar slot 36 → use on the top face of the grass
///   at (0,63,3) → vanilla: one ghast AddEntity + one egg consumed.
/// EXPECT: a ghast AddEntity within 5 ticks and the egg stack emptied.
/// WHY: the egg→mob→(fireball) chain is the ONLY vanilla spawn path for the
///   ghast family; SmolMC has no ghast at all — its mob enum is exactly
///   Cow/Pig/Sheep/Zombie/Skeleton/Creeper (replication/mobs.rs `MobKind`),
///   the spawn-egg branch resolves through `MobKind::from_entity_type` and
///   falls through for unknown types (replication/combat.rs:2884-2886), and
///   `ENTITY_FIREBALL` (53) is defined but never used in production
///   (crates/protocol-777/src/pvp.rs:387).
/// DETECTS: ghast eggs silently doing nothing (the current SmolMC behaviour,
///   if the item is representable at all), or a wrong-mob spawn.
/// LIMITS: DOUBLE MASK — if `ghast_spawn_egg` is not representable in the
///   SmolMC item layer, `fixture_inventory` panics with MISSING FUNCTIONALITY
///   first (the CMB-01 item family); either failure is the defect report.
///   The ghast's exact spawn coordinates are NOT asserted (the vertical
///   offset derivation for a 4x4x4 mob is not re-derived here; the contract
///   pinned is egg→mob). The ghast→LargeFireball leg stays uncovered on the
///   SmolMC side (no ghast AI exists); the stock witness
///   `edge_proj_stock::stock_ghast_spawn_egg_spawns_ghast_which_fires_a_fireball`
///   witnesses the vanilla chain.
#[tokio::test(start_paused = true)]
async fn ghast_spawn_egg_spawns_a_ghast() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("EggPlacer").await;
    s.fixture_inventory(&a, &[(36, "ghast_spawn_egg", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let ghast_kind = vanilla::entity_type("ghast");
    let mark = a.mark();
    a.send_all(vec![
        out::use_item_on(0, [0, 63, 3], 1, [0.5, 1.0, 0.5], false, 1),
        out::client_tick_end(),
    ]);
    s.settle().await;
    s.until(
        &a,
        5,
        "ghast_spawn_egg use spawns a ghast AddEntity",
        |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == ghast_kind))
        },
    )
    .await;
    let ev = a.events_since(mark);
    assert_eq!(
        a.st().inventory[36].count,
        0,
        "survival spawn-egg use consumes one egg:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/item/EnderEyeItem.java` `use` (:85-121): using an eye of
///   ender in the air (not at an end portal frame, :89-90) starts the use
///   (:92), then — SERVER-side — finds the nearest `EYE_OF_ENDER_LOCATED`
///   structure within 100 blocks (:95; the tag
///   `data/minecraft/tags/worldgen/structure/eye_of_ender_located.json`
///   contains ONLY `minecraft:stronghold`). On a flat world the search
///   returns NULL → `:98 return InteractionResult.CONSUME` — NO entity, NO
///   consumption. The spawn branch (:101-120: EyeOfEnder at mid-height,
///   signalTo, launch sound, consume(1)) requires a stronghold within 100
///   blocks and is UNOBSERVABLE in this profile.
/// DECISION (validator finding F2, 2026-12-12 — option (b) taken): the
///   spawn-branch red is NOT runnable on flat. Option (a) (stronghold
///   fixture) is infeasible on the SmolMC side: SmolMC production has no
///   `place structure` implementation (grep of crates/sessions/src outside
///   vanilla_likeness: zero matches — the world-area tests referencing it
///   exercise the STOCK backend), and the flat generator places no
///   structures. A red expecting the eye entity could never turn green on a
///   faithful backend in this world (vanilla takes the CONSUME branch), and
///   would go GREEN on a backend spawning eyes unconditionally — rewarding
///   the wrong behavior. This test is therefore reclassified as the
///   CONSUME-branch PARITY CONTROL (mirroring the stock witness W4); the
///   missing SmolMC use branch is recorded as the LATENT source-traced gap
///   ENT-edge_proj-07 with no runnable red in this profile.
/// PATH: ender_eye in hotbar slot 36 → look up (pitch -80, open sky — POV hit
///   MISS, not a portal frame) → use_item → 10 bounded ticks.
/// EXPECT: NO eye_of_ender AddEntity within the window; the stack still
///   exactly 1 (the CONSUME branch does not consume); client healthy.
/// WHY: pins the branch that IS executable on flat on BOTH backends. The
///   absence assertion has teeth in both directions: a backend spawning the
///   eye unconditionally (ignoring the structure search) fails the first
///   assertion; a backend consuming the item on the null branch fails the
///   second. SmolMC today has no ender_eye use path at all (the serverbound
///   use dispatch — replication/combat.rs:4522-4600 — handles only
///   potions/snowballs/eggs/fire charges/pearls/bows/rods/food), so nothing
///   happens and this control is GREEN.
/// DETECTS: unconditional eye spawning, consumption on the null branch, or
///   any other deviation from the CONSUME branch.
/// LIMITS: the use-processing itself is unobservable (the CONSUME branch
///   sends no packets — validator finding F10, accepted); the spawn-branch
///   contract (EnderEyeItem.java:101-120 + EyeOfEnder.java:37-40,77-89,109-117)
///   stays SOURCE-TRACED (area doc open question 1); the stock twin
///   `stock_eye_of_ender_flat_world_spawns_nothing_and_consumes_nothing` (W4)
///   pins the same branch on vanilla.
#[tokio::test(start_paused = true)]
async fn eye_of_ender_air_use_on_flat_spawns_nothing_and_consumes_nothing() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("EyeLocator").await;
    s.fixture_inventory(&a, &[(36, "ender_eye", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let eye_kind = vanilla::entity_type("eye_of_ender");
    let mark = a.mark();
    // Look straight up (open sky) so the POV hit is MISS, not a portal frame.
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 0.0, -80.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::use_item(0, 1, 0.0, -80.0));
    s.settle().await;
    // 10 bounded ticks, then assert the ABSENCE of any eye spawn.
    for _ in 0..10 {
        s.tick(1).await;
    }
    let ev = a.events_since(mark);
    assert!(
        !ev.iter()
            .any(|e| matches!(&e.pkt, Cb::AddEntity { kind, .. } if *kind == eye_kind)),
        "vanilla's flat-world ender_eye use takes the CONSUME branch \
         (EnderEyeItem.java:95-98: no EYE_OF_ENDER_LOCATED structure within \
         100 blocks on a flat world → NO entity) — an eye_of_ender AddEntity \
         here means the backend spawns unconditionally, ignoring the \
         structure search (validator finding F2):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        a.st().inventory[36].count,
        1,
        "the CONSUME branch does not consume the item \
         (EnderEyeItem.java:97-98 — consume(1) at :116 belongs to the spawn \
         branch):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/item/FireworkRocketItem.java` `useOn` (:30-50): using a
///   firework rocket on a block (while not fall-flying) spawns a
///   `FireworkRocketEntity` at `clickLocation + direction.step * 0.15`
///   (:43, owner = the player), consumes one (:44) and returns SUCCESS. The
///   entity (FireworkRocketEntity.java:56-72) launches with delta
///   `(triangle(0, 0.002297), 0.05, triangle(0, 0.002297))` and a lifetime of
///   `10*flightCount + nextInt(6) + nextInt(7)` ticks, after which it explodes
///   (entity event 17) and discards (:178-194) — the lifetime explosion
///   itself is already pinned on stock by
///   `entities/edge_evt_stock::firework_rocket_explodes_after_lifetime`.
/// PATH: firework_rocket in hotbar slot 36 → use on the top face of the grass
///   at (0,63,3) → vanilla: one firework_rocket AddEntity (owner = player) +
///   one rocket consumed.
/// EXPECT: a firework_rocket AddEntity within 5 ticks.
/// WHY: the item-use spawn path is the rocket's only non-crossbow,
///   non-dispenser entry point; SmolMC's serverbound dispatch has no
///   firework handling at all (replication/combat.rs:4522-4600), and
///   `ENTITY_FIREWORK_ROCKET` has no production producer.
/// DETECTS: silent no-op on block use (the current SmolMC behaviour) or a
///   wrong-entity spawn.
/// LIMITS: NO fixture mask — CORRECTED by execution (validator finding F3):
///   `firework_rocket` IS fixture-representable; `fixture_inventory` accepted
///   it in every gate-2 run (2-4) without a MISSING FUNCTIONALITY panic —
///   this test fails at the AddEntity `until`, which IS the defect report
///   (true missing-feature gap, ENT-edge_proj-08). The earlier CMB-01 mask
///   prediction (item family "cannot represent") was refuted by the runs.
///   The crossbow contact-explosion cases are owned by `combat/pvp_ammo.rs`
///   and are NOT repeated here.
#[tokio::test(start_paused = true)]
async fn firework_rocket_block_use_spawns_a_rocket_entity() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Rocketeer").await;
    s.fixture_inventory(&a, &[(36, "firework_rocket", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let rocket_kind = vanilla::entity_type("firework_rocket");
    let mark = a.mark();
    a.send_all(vec![
        out::use_item_on(0, [0, 63, 3], 1, [0.5, 1.0, 0.5], false, 1),
        out::client_tick_end(),
    ]);
    s.settle().await;
    s.until(
        &a,
        5,
        "firework_rocket block use spawns a FireworkRocketEntity AddEntity",
        |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == rocket_kind))
        },
    )
    .await;
    let ev = a.events_since(mark);
    assert_eq!(
        a.st().inventory[36].count,
        0,
        "vanilla consumes one rocket on block use (FireworkRocketItem.java:44):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}
