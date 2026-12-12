//! `edge_proj3` — PROJECTILE-ENTITY RESIDUALS, stock witnesses
//! (`#[ignore = "requires stock vanilla 26.3"]`, run with `-- --ignored`).
//! Status: Awaiting validation.
//!
//! These witnesses pin the vanilla side of contracts whose SmolMC-side rows
//! live in `edge_proj3_smolmc.rs` (dual rows + documented setup masks):
//! - J23 wind charge: the exact Motion-summon constant-velocity law (air AND
//!   water), the block-hit explode geometry, and the maxY+30 explosion;
//! - J21 dragon fireball: the inherited hurting-projectile flight law with
//!   `shouldBurn = false`, and the hit -> AreaEffectCloud + levelEvent 2006
//!   branch (SmolMC cannot summon it — `enum Summoned` has no variant);
//! - J24 shulker bullet: the homing steering hit contract (4.0
//!   mob_projectile damage + LEVITATION 200 + same-tick destroy);
//! - J25 llama spit: the drag 0.99 / gravity 0.06 per-tick flight law and
//!   the terminal block-contact discard.
//!
//! Server-side ground-truth sampling (`data get entity Pos[i]` after every
//! `tick step 1`) follows the committed `edge_proj_stock` W1 pattern
//! (ENT-edge_proj-12 fix): consecutive samples are consecutive server ticks
//! BY CONSTRUCTION, so no client-sync cadence assumption enters any law.
//! All vanilla paths are relative to `unz/net/minecraft/`.

use super::edge_evt_support::quiet;
use super::edge_proj_support::{first_on_fire_tick, has_explode, removed_tick};
use super::edge_proj3_support::*;
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla;

/// Summons `kind` with NBT `{Motion:[mx,my,mz]}` at `pos` on the stock
/// console and returns (id, AddEntity stamp), bounded at 3 steps.
/// `accel`: the `acceleration_power` NBT key, pinned EXPLICITLY for the wind
/// charge (0.0 = the AbstractWindCharge constructor value = thrown-charge
/// physics). /summon applies the NBT via `readAdditionalSaveData`
/// (AbstractHurtingProjectile.java:165-168), whose
/// `getDoubleOr("acceleration_power", 0.1D)` DEFAULT SILENTLY OVERWRITES the
/// AbstractWindCharge constructors' 0.0 (:36,42,47) with 0.1 when the key is
/// absent — observed 2026-12-11: the summoned charge accelerated +0.1/tick
/// (Motion z 1.0 -> 2.7000000000000015 after 17 additive f64 steps, exact;
/// maxY+30 explode center 350.6 = 349.5 + 1.1, one accel step before the
/// first move). The dragon fireball passes None: its natural acceleration IS
/// 0.1 (AbstractHurtingProjectile.java:29 field default, no override).
async fn motion_summon3(
    b: &Backend,
    obs: &Client,
    kind: &str,
    pos: [f64; 3],
    motion: [f64; 3],
    accel: Option<f64>,
) -> (i32, u64) {
    let Backend::Stock(s) = b else {
        panic!("motion_summon3 is stock-only");
    };
    let want = vanilla::entity_type(kind);
    let mark = obs.mark();
    let nbt = match accel {
        Some(a) => format!(
            "{{Motion:[{}d,{}d,{}d],acceleration_power:{}d}}",
            motion[0], motion[1], motion[2], a
        ),
        None => format!("{{Motion:[{}d,{}d,{}d]}}", motion[0], motion[1], motion[2]),
    };
    s.summon(&format!("minecraft:{kind}"), pos, Some(&nbt))
        .await;
    let mut found: Option<(i32, u64)> = None;
    for _ in 0..3 {
        s.step(1).await;
        s.quiet().await;
        let ev = obs.events_since(mark);
        found = ev.iter().find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == want => Some((id, e.tick)),
            _ => None,
        });
        if found.is_some() {
            break;
        }
    }
    found.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: /summon minecraft:{kind} {pos:?} {nbt} emitted the \
             AddEntity within 3 steps:\n{}",
            quiet(&obs.events_since(mark))
        )
    })
}

/// VANILLA: `world/entity/projectile/hurtingprojectile/windcharge/AbstractWindCharge.java`:
///   every constructor forces `accelerationPower = 0.0` (:36,:42,:47);
///   `getInertia() = 1.0F` (:140-142) and `getLiquidInertia() = getInertia()`
///   (:145-147). `AbstractHurtingProjectile.applyInertia`
///   (AbstractHurtingProjectile.java:102-120): `v' = (v + normalize(v)·accel)·inertia`
///   — with accel 0 and inertia 1.0 this is `v' = v` in AIR (:116) and in
///   WATER (:107-114, liquid branch) alike. No `applyGravity` exists in the
///   class (`Entity.tick` is baseTick only — Entity.java:538-540, the
///   committed edge_proj S-M1 fact). `shouldBurn() = false` (:130-132)
///   suppresses the base per-tick `igniteForSeconds(1.0F)` (:90-92) — the
///   ON_FIRE shared flag (index 0, bit 0x01, Entity.java:338,626-628) NEVER
///   appears, unlike SmallFireball. Water cells are not colliders
///   (`ClipContext.Fluid.NONE`, AbstractHurtingProjectile.java:77 +
///   ProjectileUtil) so the flight is uninterrupted through the column.
///   THE FLUID-CURRENT PUSH (observed 2026-12-11 — the first stock run of
///   this witness drifted +0.028 = 2 x 0.014 exactly): the charge's
///   `push()` no-op (:102) does NOT shield it from water currents, because
///   `Entity.baseTick` -> `updateFluidInteraction` (Entity.java:577 ->
///   :1772-1797) calls `fluidInteraction.applyCurrentTo(WATER, this, 0.014D)`
///   for every `isPushedByFluid()` entity in water — and the wind-charge
///   chain never overrides `isPushedByFluid()` (Entity default TRUE,
///   Entity.java:3626-3628; contrast AbstractArrow.java:382-384).
///   `EntityFluidInteraction.CurrentAccumulator.applyTo` (:254-275) then
///   writes `entity.addDeltaMovement(normalize(flow)·0.014)` — a channel
///   that bypasses `push()` entirely. `FlowingFluid.getFlow`
///   (FlowingFluid.java:59-95) derives the flow from NEIGHBOR HEIGHT
///   DIFFERENCES and accumulates ONLY `flowX`/`flowZ` (:60-61 — never a
///   y-component), so a balanced static column contributes zero flow, but
///   the fixture's sources spread into flowing frontier cells during the
///   stepped ticks and those push. The impulse magnitude is EXACTLY 0.014
///   (normalized·scale) whenever the accumulated flow is nonzero
///   (lengthSqr >= 1e-5, :255); the 0.0045 floor rule (:267-271) cannot
///   fire here (the charge's z-motion is 1.0 >= 0.003).
/// PATH: `summon minecraft:wind_charge 0.5 65.5 0.5 {Motion:[0,0,1],
///   acceleration_power:0}` on the frozen flat profile with water sources
///   at (0,65,8..=12) crossing the lane; SERVER-side
///   `data get entity Pos[i]` sampled after every `tick step 1` (16
///   samples), plus a `Motion` read after the flight.
/// EXPECT: SPLIT BY REGION + VELOCITY-CHANGE BOUND (the fluid push changes
///   the VELOCITY and — with inertia 1.0, no drag — the velocity carries
///   forward, so the through-water law is bounded on the CHANGE, not the
///   absolute delta; see VANILLA above + the body's CORRECTED note):
///   - GUARANTEED-AIR samples (END z <= 6.5 — the box can only touch block 6
///     there, and no water cell can exist at z <= 6 that early: spread
///     generation 1 reaches z=7 only after a fluid cycle, generation 2
///     z=6 later still): every per-tick z-delta is EXACTLY 1.0 (±1e-9) —
///     pins the initial velocity and the no-drag/no-accel air law.
///   - EVERY consecutive delta pair: |delta[i] - delta[i-1]| <= 0.014
///     (±1e-9) — the fluid-push cap on the per-tick velocity change
///     (Entity.java:1787 scale constant). Observed: 1.0 x10 (air + the
///     balanced static column), 1.014 (one push at the column's end), then
///     1.028 x4 (constant post-push velocity sustained PAST the water — no
///     drag to decay it); total velocity gain 0.028 = 2 pushes x 0.014.
///   - y stays EXACTLY 65.5 (±1e-9) EVERYWHERE — `getFlow` has no
///     y-component (FlowingFluid.java:60-61) and there is no gravity.
///   - x within 0.5 ± 0.014·k (exact in the air region); Final Motion:
///     x within ±0.014·k, y EXACTLY 0, z within 1.0 ± 0.014·k (k =
///     fluid-eligible sample count — a bound on the number of push ticks,
///     each contributing at most 0.014 to the velocity).
///   - >= 3 samples lie inside the placed water zone z ∈ [8,12] (the
///     liquid-inertia branch really ran), NO SetEntityData with the
///     index-0 0x01 (ON_FIRE) bit ever appears (a pure charge sends no
///     SetEntityData at all — see the NOTE in the body), and there is no
///     RemoveEntities and no Explode within the window.
/// WHY: with accel 0 the air recurrence has no variable term —
///   `d_{n+1} = d_n` exactly (double arithmetic on the server; the 1e-9
///   margin only absorbs the `data get` float display rounding). The
///   water-zone sample count is the positive evidence that the
///   liquid-inertia branch (:107-114) was exercised. The 0.014 cap is the
///   mechanism's own constant — NOT a fudge: `applyTo` normalizes the
///   accumulated flow and scales by EXACTLY 0.014 (:259-273), so ONE
///   in-water tick can change the charge's velocity by at most 0.014 per
///   axis; because there is no drag, that velocity (and every later delta)
///   carries it forward — hence the bound is on the consecutive-delta
///   CHANGE, and k bounds how many ticks could have pushed.
/// DETECTS: liquid inertia 0.8 (the SmallFireball value) or any drag != 1
///   (consecutive deltas would shrink by more than 0.014), a gravity term
///   (y would drift), an acceleration term (deltas would grow by more than
///   0.014/tick), a fluid push larger than the source-derived cap,
///   self-ignition (ON_FIRE bit), or a premature explode/removal.
/// LIMITS: `updateInterval(10)` (EntityTypes.java:342) makes CLIENT-side
///   per-tick sampling unreliable — the law is pinned server-side by
///   construction (ENT-edge_proj-12 lesson). The trail particle is
///   client-only (`getTrailParticle` null :150-152 feeds
///   `createParticleTrail` which runs `addParticle` — not wire-observable;
///   `unz/` has no client package). The water-zone bound absorbs the
///   fixture's spread timing (which frontier cells exist when the charge
///   passes is fluid-simulation-dependent) — the EXACT law is pinned by
///   the guaranteed-air region instead. The knockback/deflection and
///   damage branches are combat-covered.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_wind_charge_motion_summon_flies_constant_velocity_in_air_and_water_never_ignites() {
    let b = Backend::stock("smolmc-flat").await;
    let obs = observer(&b, "Gale3").await;
    b.freeze().await;
    place_observer(&b, &obs, "Gale3", OBS).await;
    for z in 8..=12 {
        b.set_block([0, 65, z], "water", &[("level", "0")]).await;
    }
    b.quiet().await;
    // Positive precondition: the client sees the water column entry cell.
    let water_state = vanilla::state("water", &[("level", "0")]);
    assert_eq!(
        obs.st().block([0, 65, 10]),
        Some(water_state),
        "PRECONDITION: water fixture cell (0,65,10) visible"
    );

    let (charge, _s) = motion_summon3(
        &b,
        &obs,
        "wind_charge",
        [0.5, 65.5, 0.5],
        [0.0, 0.0, 1.0],
        Some(0.0),
    )
    .await;
    let sel = "@e[type=minecraft:wind_charge,limit=1]";

    // NOTE (no initial-sync precondition): a pure wind charge carries ONLY
    // default synched values at spawn — Entity.java:338-345 defines the eight
    // base values and AbstractHurtingProjectile.defineSynchedData (:51) is
    // EMPTY — so ServerEntity's spawn snapshot (`trackedDataValues =
    // getNonDefaultValues()`, ServerEntity.java:97 +
    // SynchedEntityData.java:103-121 `isSetToDefault`) is null and the
    // tracking-start sync (:340-341) sends NO SetEntityData at all. The
    // ON_FIRE wire channel is therefore pinned by the NEGATIVE below: any
    // ignition would run `igniteForSeconds` -> `setSharedFlagOnFire`
    // (Entity.java:603,626-627) -> `set(DATA_SHARED_FLAGS_ID, 0x01)` ->
    // `set()` marks dirty on CHANGE (SynchedEntityData.java:65-75) -> a
    // visible SetEntityData with index 0 bit 0x01. Its absence across the
    // whole flight (plus the AddEntity + server-side Motion ground truth) is
    // the evidence; the initial packet cannot exist by construction.

    // 16 server-side per-tick samples (z for the law, x/y for the axis pins).
    const SAMPLES: usize = 16;
    let mut zs: Vec<f64> = Vec::new();
    let mut xs: Vec<f64> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    for _ in 0..SAMPLES {
        b.tick(1).await;
        b.quiet().await;
        zs.push(data_pos3_stock(&b, sel, 2).await);
        xs.push(data_pos3_stock(&b, sel, 0).await);
        ys.push(data_pos3_stock(&b, sel, 1).await);
    }

    // REGION SPLIT (doc block VANILLA/EXPECT): a sample with z <= 6.5 is
    // GUARANTEED AIR — its fluid box can only touch block 6 there, and no
    // water cell can exist at z <= 6 this early (spread generation 1
    // reaches z=7 only after a fluid cycle, generation 2 z=6 later still;
    // the charge starts at z=0.5 and flies 1 block/tick). Every sample
    // with z > 6.5 is FLUID-ELIGIBLE: the placed sources span z=8..=12 and
    // the fixture's spread can add frontier cells (z=7/13 first generation)
    // that push via the fluid current — observed +0.028 = 2 x 0.014 total
    // on the first stock run (Entity.java:1785-1789 +
    // EntityFluidInteraction.applyTo :254-275).
    //
    // The per-tick cap is the mechanism's OWN constant, not a fudge:
    // applyTo normalizes the accumulated flow and scales by EXACTLY 0.014
    // (Entity.java:1787; EntityFluidInteraction.java:259-273), the 0.0045
    // floor rule (:267-271) cannot fire (the charge's z-motion is ~1.0
    // >= 0.003), and `getFlow` accumulates only flowX/flowZ
    // (FlowingFluid.java:60-61) — so y is NEVER pushed and no single tick
    // moves the charge more than 0.014 per axis.
    const FLUID_PUSH_SCALE: f64 = 0.014;
    const EPS: f64 = 1e-9;
    let fluid_eligible: Vec<bool> = zs.iter().map(|z| *z > 6.5).collect();
    let k = fluid_eligible.iter().filter(|e| **e).count();
    let cap = FLUID_PUSH_SCALE * (k as f64) + EPS;

    // Motion ground truth after the 16-sample flight (the flight is inertia
    // 1.0 / accel 0 — pinned via acceleration_power:0.0d in the summon NBT,
    // see motion_summon3 — so Motion is the summon Motion for the whole
    // air phase; the /summon readAdditionalSaveData default of 0.1 would
    // otherwise accelerate it, AbstractHurtingProjectile.java:167).
    let Backend::Stock(s) = &b else {
        panic!("stock only");
    };
    let m0 = data_motion3(s, sel, 0).await;
    let m1 = data_motion3(s, sel, 1).await;
    let m2 = data_motion3(s, sel, 2).await;
    assert!(
        m0.abs() <= cap && m1.abs() <= EPS && (m2 - 1.0).abs() <= cap,
        "server-side Motion = ({m0},{m1},{m2}) after the 16-sample flight — \
         expected x,y,z within 1.0 ± {cap} (y EXACTLY 0): the air law is \
         v' = v (accel 0, inertia 1.0: AbstractWindCharge.java:36-47,140-147; \
         AbstractHurtingProjectile.java:102-120) and the only writer that can \
         deviate is the fluid-current push (Entity.java:1785-1789 + \
         EntityFluidInteraction.applyTo :254-275 — cap 0.014/tick x {k} \
         fluid-eligible samples); getFlow never carries a y-component \
         (FlowingFluid.java:60-61) and there is no gravity (Entity.tick \
         :538-540 is baseTick only)"
    );

    // The law (CORRECTED 2026-12-11 after the second stock run exposed the
    // CUMULATIVE-VELOCITY physics): delta[i] = z[i+1] - z[i] is the velocity
    // the charge flew DURING tick i+1. The fluid push (applyTo, capped at
    // 0.014/axis/tick) changes the VELOCITY, and with inertia 1.0 (no drag)
    // the velocity — hence every later delta — CARRIES that change forward:
    // observed deltas 1.0 x10 (air + the balanced static column), 1.014 (one
    // push at the water column's end), then 1.028 x4 (constant velocity at
    // the post-push speed, sustained PAST the water — no drag to decay it).
    // So the per-tick bound is on the velocity CHANGE, not the absolute
    // delta:
    //   - air-region deltas (END sample z <= 6.5): EXACTLY 1.0 — pins the
    //     initial velocity and the no-drag/no-accel/no-gravity air law;
    //   - every consecutive delta pair: |delta[i] - delta[i-1]| <= 0.014 —
    //     the fluid-push cap on the per-tick velocity change (only water
    //     ticks can be nonzero; a drag != 1 or an acceleration term would
    //     break it).
    let deltas: Vec<f64> = zs.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(deltas.len() >= SAMPLES - 1);
    for (i, d) in deltas.iter().enumerate() {
        if !fluid_eligible[i + 1] {
            // Air region (END sample z <= 6.5): velocity EXACTLY 1.0.
            assert!(
                (*d - 1.0).abs() <= EPS,
                "air per-tick z-delta #{i} = {d} != 1.0 — the wind charge \
                 flies at CONSTANT velocity in air (accel 0, inertia 1.0: \
                 AbstractWindCharge.java:36-47,140-147; \
                 AbstractHurtingProjectile.java:102-120); samples {zs:?}"
            );
        }
        if i > 0 {
            let pi = i - 1;
            let dv = (deltas[i] - deltas[pi]).abs();
            assert!(
                dv <= FLUID_PUSH_SCALE + EPS,
                "per-tick velocity change |delta#{i} - delta#{pi}| = {dv} > \
                 0.014 — the fluid push (EntityFluidInteraction.applyTo \
                 :254-275, cap 0.014/axis/tick via Entity.java:1787) is the \
                 ONLY writer that can change the velocity; a drag != 1 \
                 (AbstractWindCharge getInertia :140-142) or an acceleration \
                 term (accelerationPower != 0, \
                 AbstractHurtingProjectile.java:119) would exceed the cap; \
                 deltas {deltas:?}"
            );
        }
    }
    // Axis pins: y is EXACT everywhere (getFlow has no y-component,
    // FlowingFluid.java:60-61; no gravity); x is exact in the air region
    // and bounded in the fluid-eligible region (a frontier cell's flow can
    // carry an x-component through the spread cells' neighbor heights).
    for i in 0..SAMPLES {
        let xcap = if fluid_eligible[i] { cap } else { EPS };
        assert!(
            (xs[i] - 0.5).abs() <= xcap && (ys[i] - 65.5).abs() <= EPS,
            "wind charge left its level axis at sample {i}: x={} y={} — \
             y must be EXACTLY 65.5 (no vertical flow component, \
             FlowingFluid.java:60-61; no gravity: Entity.tick :538-540 is \
             baseTick only) and x exact in air / within {xcap} in the \
             fluid-eligible region",
            xs[i],
            ys[i]
        );
    }
    // Positive evidence the liquid branch ran: >= 3 samples inside the
    // PLACED water zone z ∈ [8,12] (the charge crosses it at ~1 block/tick;
    // the fluid push shifts z by at most 0.014·k << the zone edges' 0.5
    // margins, so the count is push-invariant).
    let in_water = zs.iter().filter(|z| **z >= 8.0 && **z <= 12.0).count();
    assert!(
        in_water >= 3,
        "expected >= 3 samples inside the water column z ∈ [8,12]; got \
         {in_water} from {zs:?} — the liquid-inertia branch was never \
         exercised"
    );

    // No self-ignition, no premature explode, no removal.
    let ev = obs.events_since(0);
    assert!(
        first_on_fire_tick(&ev, charge).is_none(),
        "the wind charge must NEVER gain the ON_FIRE flag (shouldBurn false, \
         AbstractWindCharge.java:130-132 — contrast SmallFireball's true at \
         AbstractHurtingProjectile.java:142-144):\n{}",
        quiet(&ev)
    );
    assert!(
        !has_explode(&ev),
        "a free wind charge over the clear lane must not explode \
         (only onHitBlock/onHitEntity/maxY+30 explode: \
         AbstractWindCharge.java:107-127,155-163):\n{}",
        quiet(&ev)
    );
    assert!(
        removed_tick(&ev, charge).is_none(),
        "a free wind charge has no lifetime and never touches ground here:\n{}",
        quiet(&ev)
    );
    obs.assert_healthy();
}

/// Stock-only `data get` convenience wrapper (keeps the call sites terse).
async fn data_pos3_stock(b: &Backend, sel: &str, axis: usize) -> f64 {
    let Backend::Stock(s) = b else {
        panic!("stock only");
    };
    data_pos3(s, sel, axis).await
}

/// VANILLA: `AbstractWindCharge.onHitBlock` (:107-118): `super.onHitBlock`,
///   then on the server `collisionNormal = hitResult.getDirection().getUnitVec3i()`,
///   `scaledNormal = Vec3.atLowerCornerOf(collisionNormal)·0.25`,
///   `explosionPos = hitResult.getLocation() + scaledNormal`, `explode(explosionPos)`
///   and `discard()` (:114-115). `WindCharge.explode` (WindCharge.java:58-60)
///   calls `level.explode(..., 1.2F, false, TRIGGER, ...)` with
///   `RADIUS = 1.2F` (:27) — the `ClientboundExplodePacket` center is the
///   exact double position, the radius the exact float.
///   Geometry: a charge with Motion (0,0,1) from (0.5, 65.5, 0.5) at the
///   stone wall face z=10.0 hits the wall's NORTH face (outward normal
///   (0,0,-1)): clip location = (0.5, 65.5, 10.0) exactly (pure +Z ray onto
///   an axis plane), so explosionPos = (0.5, 65.5, 10.0) + (0,0,-0.25) =
///   (0.5, 65.5, 9.75).
/// PATH: wall fixture z=10 (x -1..1, y 64..67), Motion summon as above,
///   bounded 15-step poll for the Explode packet.
/// EXPECT: exactly one Explode with center == (0.5, 65.5, 9.75) (± 1e-9),
///   radius == 1.2 (± 1e-6), and the charge removed within [E, E+2]
///   (`onHitBlock` :115 discards in the same tick as the explode).
/// WHY: the quarter-block push-out along the hit-face normal is the vanilla
///   geometry; a charge-position explode (z ~ 10.5 past the face is impossible
///   — the clip stops AT the face) or a block-centre explode (z 10.5) or a
///   missing push-out (z 10.0) all differ by >= 0.25, far outside 1e-9.
/// DETECTS: a missing explode on block hit, the wrong offset (none / double /
///   wrong axis / wrong sign), the wrong radius, or a charge surviving its
///   own explosion.
/// LIMITS: the explosion's block-damage content is not asserted (the
///   `blocks_wind_charge_explosions` tag lists barrier + bedrock only,
///   `unz/data/minecraft/tags/block/`); the entity-hit explode
///   (`onHitEntity` :97 `explode(this.position())`) has a non-exact position
///   (entity-surface dependent) and its damage is combat-covered; the 5-tick
///   no-deflect grace (WindCharge.java:29,46-55) is combat-covered.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_wind_charge_block_hit_explodes_a_quarter_block_out_of_the_hit_face() {
    let b = Backend::stock("smolmc-flat").await;
    let obs = observer(&b, "Gale3").await;
    b.freeze().await;
    place_observer(&b, &obs, "Gale3", OBS).await;
    for x in -1..=1 {
        for y in 64..=67 {
            b.set_block([x, y, 10], "stone", &[]).await;
        }
    }
    b.quiet().await;
    let stone = vanilla::default_state("stone");
    assert_eq!(
        obs.st().block([0, 65, 10]),
        Some(stone),
        "PRECONDITION: wall face cell (0,65,10) visible"
    );

    let (charge, _s) = motion_summon3(
        &b,
        &obs,
        "wind_charge",
        [0.5, 65.5, 0.5],
        [0.0, 0.0, 1.0],
        Some(0.0),
    )
    .await;
    let mark = obs.mark();

    // Bounded poll for the explode: the wall face is 9.5 blocks ahead at
    // 1.0/tick -> impact inside ~10 ticks.
    let mut boom: Option<(u64, [f64; 3], f32)> = None;
    for _ in 0..15 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        boom = ev.iter().find_map(|e| match &e.pkt {
            Cb::Explode { center, radius, .. } => Some((e.tick, *center, *radius)),
            _ => None,
        });
        if boom.is_some() {
            break;
        }
    }
    let (boom_tick, center, radius) = boom.unwrap_or_else(|| {
        panic!(
            "the wind charge #{charge} must explode on the wall hit within 15 \
             ticks (AbstractWindCharge.java:107-118):\n{}",
            quiet(&obs.events_since(mark))
        )
    });
    let ev = obs.events_since(mark);
    let booms = explodes(&ev);
    assert_eq!(
        booms.len(),
        1,
        "exactly one Explode packet for the block hit: {booms:?}"
    );
    let expected = [0.5_f64, 65.5, 9.75];
    for axis in 0..3 {
        assert!(
            (center[axis] - expected[axis]).abs() <= 1e-9,
            "explode center axis {axis} = {} — expected exactly {} = the wall \
             face z 10.0 (clip location) + 0.25·unitNormal (0,0,-1) \
             (AbstractWindCharge.java:110-114; the Explode packet carries \
             exact doubles)",
            center[axis],
            expected[axis]
        );
    }
    assert!(
        (radius - 1.2_f32).abs() <= 1e-6,
        "explode radius = {radius} — expected 1.2 (WindCharge.java:27,59)"
    );

    let mut removed: Option<u64> = None;
    for _ in 0..3 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        removed = removed_tick(&ev, charge);
        if removed.is_some() {
            break;
        }
    }
    let removed = removed.unwrap_or_else(|| {
        panic!(
            "the exploded charge #{charge} must be discarded (onHitBlock :115) \
             within 3 steps of the explosion at {boom_tick}:\n{}",
            quiet(&obs.events_since(mark))
        )
    });
    assert!(
        removed >= boom_tick && removed <= boom_tick + 2,
        "removal {removed} outside [explode, explode+2] = [{boom_tick}, {})",
        boom_tick + 2
    );
    obs.assert_healthy();
}

/// VANILLA: `AbstractWindCharge.tick` (:155-163): on the server, when
///   `getBlockY() > level.getMaxY() + 30` the charge `explode(this.position())`
///   and `discard()` INSTEAD of ticking normally. `getMaxY() = getMinY() +
///   getHeight() - 1` (LevelHeightAccessor.java:12-14); the overworld
///   dimension type carries `min_y = -64`, `height = 384`
///   (`unz/data/minecraft/dimension_type/overworld.json`) -> maxY = 319 ->
///   the threshold is blockY > 349.
///   A charge summoned at (0.5, 349.5, 0.5) with Motion (0,1,0): entity tick
///   1 sees blockY 349 (not > 349) and moves to 350.5; entity tick 2 sees
///   blockY 350 > 349 and explodes AT the current position (0.5, 350.5, 0.5)
///   + discards.
/// PATH: Motion summon at y = 349.5 (within the summonable height bounds,
///   Level.java:171-187: |y| < 20000000); the observer is parked in creative
///   at (10.5, 330.5, 0.5) because the Explode packet reaches only players
///   within 64 blocks of the center (ServerLevel.java:1306-1317); bounded
///   6-step poll.
/// EXPECT: exactly one Explode with center == (0.5, 350.5, 0.5) (± 1e-9)
///   within the window, and the charge removed within [E-1, E+2].
/// WHY: the explode position is the charge's position at the FIRST tick whose
///   blockY crosses 349 — with Motion (0,1,0) from 349.5 that is exactly
///   350.5 after one movement tick; the derivation pins both the threshold
///   (maxY+30 = 349) and the no-movement-on-the-explode-tick order (the
///   check runs BEFORE super.tick(), :155-161).
/// DETECTS: the branch never firing (the charge would keep climbing forever),
///   firing one tick early/late (center y 349.5/351.5), a wrong threshold
///   (e.g. maxY+1), or an explode at the wrong position.
/// LIMITS: the explosion at y > world top has no blocks to interact with;
///   the witness verifies the packet + removal, not any block effect. If the
///   stock server rejects the setup (summon bounds, explode over unloaded
///   sections), that is an environment finding to investigate — never a
///   reason to weaken the position assertion.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_wind_charge_explodes_thirty_blocks_above_max_y() {
    let b = Backend::stock("smolmc-flat").await;
    let obs = observer(&b, "Gale3").await;
    // The ClientboundExplodePacket reaches ONLY players within 64 blocks of
    // the center (ServerLevel.java:1306-1317: `distanceToSqr(center) <
    // 4096.0`), and this contract's explosion happens at y ~ 350 — a ground
    // observer would be ~286 blocks away and NEVER receive it. Park the
    // observer in creative at (10.5, 330.5, 0.5): dist^2 to the explode
    // center = 10^2 + 20^2 = 500 < 4096 with margin for the bounded fall
    // during the window; creative removes fall-damage noise.
    let Backend::Stock(s0) = &b else {
        panic!("stock only");
    };
    s0.gamemode("creative", "Gale3").await;
    b.freeze().await;
    b.move_player(&obs, "Gale3", [10.5, 330.5, 0.5], None).await;

    let (charge, s) = motion_summon3(
        &b,
        &obs,
        "wind_charge",
        [0.5, 349.5, 0.5],
        [0.0, 1.0, 0.0],
        Some(0.0),
    )
    .await;
    let mark = obs.mark();

    let mut boom: Option<(u64, [f64; 3])> = None;
    for _ in 0..6 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        boom = explodes(&ev).into_iter().next();
        if boom.is_some() {
            break;
        }
    }
    let (boom_tick, center) = boom.unwrap_or_else(|| {
        panic!(
            "the wind charge #{charge} (AddEntity S={s}) must explode when \
             blockY > 349 = maxY(319)+30 within 6 steps of the AddEntity \
             (AbstractWindCharge.java:155-163; LevelHeightAccessor.java:12-14; \
             dimension_type/overworld.json height 384, min_y -64):\n{}",
            quiet(&obs.events_since(mark))
        )
    });
    let expected = [0.5_f64, 350.5, 0.5];
    for axis in 0..3 {
        assert!(
            (center[axis] - expected[axis]).abs() <= 1e-9,
            "maxY+30 explode center axis {axis} = {} — expected exactly {} \
             (the position at the first tick whose blockY crosses 349: one \
             Movement tick of (0,1,0) from 349.5, checked BEFORE super.tick \
             at AbstractWindCharge.java:155-161)",
            center[axis],
            expected[axis]
        );
    }
    let mut removed: Option<u64> = None;
    for _ in 0..3 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        removed = removed_tick(&ev, charge);
        if removed.is_some() {
            break;
        }
    }
    let removed = removed.unwrap_or_else(|| {
        panic!(
            "the exploded charge #{charge} must be discarded (:158) within 3 \
             steps of the explosion at {boom_tick}:\n{}",
            quiet(&obs.events_since(mark))
        )
    });
    assert!(
        removed >= boom_tick.saturating_sub(1) && removed <= boom_tick + 2,
        "removal {removed} outside [explode-1, explode+2]"
    );
    obs.assert_healthy();
}

/// VANILLA: `hurtingprojectile/DragonFireball.java` overrides only `onHit`
///   (:32-73), `getTrailParticle` (:76-78) and `shouldBurn` (:81-83 -> false);
///   the flight law is therefore the INHERITED `AbstractHurtingProjectile`
///   one: `accelerationPower = 0.1` (AbstractHurtingProjectile.java:23,29 —
///   no DragonFireball override) with air inertia 0.95 (:150-152) and NO
///   gravity (`Entity.tick` baseTick only, Entity.java:538-540) — the
///   committed edge_proj S-M1 recurrence `d' = 0.95·d + 0.095`, fixed point
///   1.9 (every true delta strictly < 1.9). `shouldBurn = false` suppresses
///   the base per-tick `igniteForSeconds(1.0F)` (:90-92) — unlike
///   SmallFireball (shouldBurn true :142-144) the ON_FIRE flag never appears.
/// PATH: `summon minecraft:dragon_fireball 0.5 65.5 0.5 {Motion:[0,0,1]}`
///   over the clear lane; 16 SERVER-side per-tick samples.
/// EXPECT: every per-tick z-delta satisfies d' = (d + 0.1)·0.95F (± 1e-9 —
///   the inertia is the float 0.95 widened to double at the call site,
///   0.9500000190734863; the accel is a true double 0.1), every delta ∈
///   (0, 1.91) (the widened fixed point ~1.9000008, never reached within the
///   window), x == 0.5 and y == 65.5 exactly (± 1e-9), NO SetEntityData with
///   the index-0 0x01 (ON_FIRE) bit ever appears (a pure fireball sends no
///   SetEntityData at all — see the NOTE in the body), and there is no
///   removal and no Explode in the window (DragonFireball never explodes —
///   `onHit` spawns the cloud, and nothing is hit over the clear lane).
/// WHY: the recurrence mirrors the call-site operation order exactly
///   (`(v + v̂·accel)·(double)inertia`, AbstractHurtingProjectile.java:118);
///   the 1e-9 margin only absorbs the `data get` display rounding. The
///   no-ON_FIRE negative is backed by the flying charge plus the server-side
///   Motion ground truth (any ignition would necessarily dirty index 0 —
///   SynchedEntityData.java:65-75).
/// DETECTS: SmallFireball-style self-ignition (ON_FIRE bit), gravity or drag
///   applied to the dragon fireball, a wrong acceleration/inertia constant,
///   or a premature explode.
/// LIMITS: CLIENT-side cadence is unreliable (updateInterval(10),
///   EntityTypes.java:209) — server-side sampling by construction
///   (ENT-edge_proj-12). The trail particle (DRAGON_BREATH :76-78) is
///   client-only. The `onHit` cloud branch is witnessed separately below;
///   the wither-style "dragon breath" AoE application is combat-adjacent and
///   not asserted here.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_dragon_fireball_motion_summon_flies_with_the_hurting_projectile_law_and_never_ignites()
 {
    let b = Backend::stock("smolmc-flat").await;
    let obs = observer(&b, "Gale3").await;
    b.freeze().await;
    place_observer(&b, &obs, "Gale3", OBS).await;

    let (fireball, _s) = motion_summon3(
        &b,
        &obs,
        "dragon_fireball",
        [0.5, 65.5, 0.5],
        [0.0, 0.0, 1.0],
        None,
    )
    .await;
    let sel = "@e[type=minecraft:dragon_fireball,limit=1]";

    // NOTE (no initial-sync precondition): same construction as the wind
    // charge — DragonFireball adds no synched data (AbstractHurtingProjectile
    // .defineSynchedData is EMPTY, :51), so every value is at its
    // define-time default (Entity.java:338-345), the spawn snapshot
    // `trackedDataValues` (ServerEntity.java:97) is null, and the pairing
    // sync (:340-341) sends NO SetEntityData. The ON_FIRE negative below is
    // the wire evidence: an ignition would mark index 0 dirty on CHANGE
    // (SynchedEntityData.java:65-75 via Entity.setSharedFlagOnFire :603,
    // :626-627) and produce a visible 0x01 packet.

    const SAMPLES: usize = 16;
    let mut zs: Vec<f64> = Vec::new();
    let mut xs: Vec<f64> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    for _ in 0..SAMPLES {
        b.tick(1).await;
        b.quiet().await;
        zs.push(data_pos3_stock(&b, sel, 2).await);
        xs.push(data_pos3_stock(&b, sel, 0).await);
        ys.push(data_pos3_stock(&b, sel, 1).await);
    }
    let deltas: Vec<f64> = zs.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(deltas.len() >= SAMPLES - 1);
    // The inertia constant is `getInertia() = 0.95F` (:150-152) CAST to
    // double at the call site (:118 `.scale((double) inertia)`) — i.e.
    // 0.9500000190734863, NOT the double 0.95 (using 0.95 fails the first
    // pair by ~1.9e-8, far outside 1e-9). The acceleration is a true double
    // (`public double accelerationPower = 0.1` :25,29). The expectation
    // mirrors the call-site operation order exactly:
    // v' = (v + v̂·accel)·inertia — for pure +Z motion d' = (d + 0.1)·I.
    const FIREBALL_INERTIA: f64 = 0.95_f32 as f64;
    for (i, pair) in deltas.windows(2).enumerate() {
        let expected = (pair[0] + 0.1) * FIREBALL_INERTIA;
        assert!(
            (pair[1] - expected).abs() <= 1e-9,
            "per-tick delta pair #{i}: {pair:?} -> next delta must be \
             (d + 0.1)·0.95F = {expected} — the dragon fireball inherits the \
             hurting-projectile law verbatim (accelerationPower 0.1 double \
             AbstractHurtingProjectile.java:25,29; air inertia 0.95F :150-152 \
             widened at :118; no DragonFireball override): deltas {deltas:?}"
        );
    }
    for (i, d) in deltas.iter().enumerate() {
        // The float-widened fixed point is 0.1·I/(1-I) = 1.90000076... (the
        // ideal-real bound 1.9 is approached from below and never exceeded
        // within the 16-sample window: v_15 ~ 1.48); the 1.91 ceiling keeps
        // the bound honest for the widened constant.
        assert!(
            *d > 0.0 && *d < 1.91,
            "per-tick delta #{i} = {d} outside (0, 1.91) — the speed sequence \
             v_n = d* - (d*-1)·I^n converges to the widened fixed point \
             d* = 0.1·0.9500000190734863/0.0499999809265137 ~ 1.9000008 \
             (committed edge_proj S-M1 derivation, float-corrected): \
             {deltas:?}"
        );
    }
    for i in 0..SAMPLES {
        assert!(
            (xs[i] - 0.5).abs() <= 1e-9 && (ys[i] - 65.5).abs() <= 1e-9,
            "dragon fireball left its level axis at sample {i}: x={} y={} — \
             no gravity applies (Entity.tick :538-540 is baseTick only)",
            xs[i],
            ys[i]
        );
    }
    let ev = obs.events_since(0);
    assert!(
        first_on_fire_tick(&ev, fireball).is_none(),
        "the dragon fireball must NEVER gain the ON_FIRE flag (shouldBurn \
         false, DragonFireball.java:81-83 — contrast SmallFireball's true at \
         AbstractHurtingProjectile.java:142-144):\n{}",
        quiet(&ev)
    );
    assert!(
        !has_explode(&ev),
        "the dragon fireball never explodes (its onHit spawns the \
         AreaEffectCloud, DragonFireball.java:32-73):\n{}",
        quiet(&ev)
    );
    assert!(
        removed_tick(&ev, fireball).is_none(),
        "the free dragon fireball must not be removed over the clear lane:\n{}",
        quiet(&ev)
    );
    obs.assert_healthy();
}

/// VANILLA: `DragonFireball.onHit` (:32-73): for a hit that is NOT an owned
///   entity hit (:35 — a console-summoned fireball has owner null, so
///   `ownedBy` is false and the branch runs): `getEntitiesOfClass(LivingEntity,
///   bbox.inflate(4,2,4))` (:37), a NEW `AreaEffectCloud` at the fireball
///   position (:38) with owner = the fireball's owner when living (:41-45),
///   custom DRAGON_BREATH particle (:47), radius 3.0 (:48), duration 600
///   (:49), radiusPerTick (7-3)/600 (:50), potionDurationScale 0.25 (:51),
///   `INSTANT_DAMAGE` amplifier-1 effect (:52), repositioned onto the first
///   living entity within dist² < 16 (:53-65), `levelEvent(2006,
///   blockPosition, isSilent ? -1 : 1)` (:67), `addFreshEntity(cloud)` (:68)
///   and `this.discard()` (:69).
///   Flight to the target: Motion (0,0,1) from (0.5, 65.5, 0.5) with the
///   inherited law (v_1 = 1.045, v_2 = 1.08775, v_3 = 1.128125...) — the
///   player box front face at z = 4.2 (0.6 width centred 4.5) is reached
///   inside ticks 3-4; the fireball has NO `onHitEntity` override, so the
///   hit deals no direct damage.
/// PATH: victim player at (0.5, 64, 4.5); Motion summon as above; bounded
///   12-step poll for the fireball removal.
/// EXPECT: the fireball is removed within the window (the hit tick); an
///   `area_effect_cloud` AddEntity arrives within [removal-1, removal+1]
///   EXACTLY at the re-targeted victim position (0.5, 64.0, 4.5) ± 1e-3; a
///   `LevelEvent` kind 2006 with data 1 (not silent, :66) arrives within
///   [removal-1, removal+2].
/// WHY: the cloud is created at the fireball's position (:38) but then
///   RE-TARGETED: :51-62 walk the LivingEntities in the fireball box inflated
///   by (4, 2, 4) and `setPos(entity.getX/Y/Z)` for the FIRST with
///   dist^2 < 16 — the victim (dist^2 ~2.3) is the only candidate in range
///   (the observer at x=10.5 is outside the box), so the AddEntity position
///   is deterministic; levelEvent 2006 + data 1 are the source-exact
///   emission (:66, `levelEvent(2006, blockPosition(), isSilent ? -1 : 1)`).
/// DETECTS: a hit dragon fireball that does not spawn the cloud, spawns it
///   far from the impact, skips the discard, or skips the level event; also
///   a fireball that deals direct damage (no onHitEntity override exists).
/// LIMITS: the cloud's own synched parameters (radius/duration/effect) are
///   not index-decoded here (AreaEffectCloud data layout not independently
///   derived in this slice); the cloud's AoE application (INSTANT_DAMAGE to
///   entities in radius) is combat-adjacent and not asserted; the victim may
///   legitimately take cloud effect damage shortly after — no victim-health
///   assertion is made.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_dragon_fireball_hit_discards_and_spawns_an_area_effect_cloud() {
    let b = Backend::stock("smolmc-flat").await;
    let obs = observer(&b, "Gale3").await;
    let victim = b.join("Victim3").await;
    b.freeze().await;
    place_observer(&b, &obs, "Gale3", OBS).await;
    b.move_player(&victim, "Victim3", [0.5, 64.0, 4.5], Some((0.0, 0.0)))
        .await;

    let (fireball, _s) = motion_summon3(
        &b,
        &obs,
        "dragon_fireball",
        [0.5, 65.5, 0.5],
        [0.0, 0.0, 1.0],
        None,
    )
    .await;
    let mark = obs.mark();

    let mut removed: Option<u64> = None;
    for _ in 0..12 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        removed = removed_tick(&ev, fireball);
        if removed.is_some() {
            break;
        }
    }
    let ev = obs.events_since(mark);
    let removed = removed.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the dragon fireball #{fireball} must hit the \
             victim at z=4.5 and discard within 12 steps \
             (DragonFireball.java:69 discard; flight ticks 3-4):\n{}",
            quiet(&ev)
        )
    });

    // No direct damage: DragonFireball has no onHitEntity override.
    let direct = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == victim.entity()))
        .count();
    assert_eq!(
        direct, 0,
        "the dragon fireball deals NO direct damage on the hit (no \
         onHitEntity override; DragonFireball.java:20-83): {direct} DamageEvents \
         on the victim within the window"
    );

    // The cloud: AddEntity area_effect_cloud near the impact.
    let cloud_kind = vanilla::entity_type("area_effect_cloud");
    let cloud = ev.iter().find_map(|e| match e.pkt {
        Cb::AddEntity {
            id, kind: k, pos, ..
        } if k == cloud_kind => Some((id, e.tick, pos)),
        _ => None,
    });
    let (cloud_id, cloud_tick, cloud_pos) = cloud.unwrap_or_else(|| {
        panic!(
            "the hit must spawn the AreaEffectCloud within the window \
             (DragonFireball.java:38,68 addFreshEntity; fireball removed at \
             {removed}):\n{}",
            quiet(&ev)
        )
    });
    assert!(
        cloud_tick >= removed.saturating_sub(1) && cloud_tick <= removed + 1,
        "the cloud AddEntity at {cloud_tick} must coincide with the fireball \
         removal at {removed} (same entity tick: :68 addFreshEntity then :69 \
         discard)"
    );
    // RE-TARGET branch: DragonFireball.java:51-62 moves the cloud to the
    // FIRST living entity with dist^2 < 16 inside the inflated box — the
    // victim (dist^2 ~2.3) is the only candidate (the observer at x=10.5 is
    // outside the box), so the AddEntity position is the VICTIM's position.
    assert!(
        (cloud_pos[0] - 0.5).abs() <= 1e-3
            && (cloud_pos[1] - 64.0).abs() <= 1e-3
            && (cloud_pos[2] - 4.5).abs() <= 1e-3,
        "the cloud position must be the RE-TARGETED victim position \
         (0.5, 64.0, 4.5) — DragonFireball.java:51-62 setPos(entity.getX/Y/Z) \
         for the first living entity with dist^2 < 16. Got {cloud_pos:?} — a \
         fireball-axis position (y 65.5) would mean the re-target branch did \
         not run"
    );

    // levelEvent 2006 with data 1 (not silent).
    let events_2006: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::LevelEvent { kind, data, .. } if *kind == 2006 => Some((e.tick, *data)),
            _ => None,
        })
        .collect();
    assert!(
        !events_2006.is_empty(),
        "the hit must emit levelEvent 2006 (DragonFireball.java:67):\n{}",
        quiet(&ev)
    );
    for (t, data) in &events_2006 {
        assert_eq!(
            *data, 1,
            "levelEvent 2006 data = {data} at {t} — expected 1 (isSilent \
             false, DragonFireball.java:67)"
        );
        assert!(
            *t >= removed.saturating_sub(1) && *t <= removed + 2,
            "levelEvent 2006 at {t} outside [removal-1, removal+2]"
        );
    }
    // Sanity: the cloud is the only new projectile-family entity here.
    let _ = cloud_id;
    victim.assert_healthy();
    obs.assert_healthy();
}

/// VANILLA: `world/entity/projectile/ShulkerBullet.java`:
///   homing steering (:204-220): while the final target is alive and not a
///   spectator, `targetDelta` grows `clamp(td·1.025, -1, 1)` per axis (:210-212)
///   and `v += (td - v)·0.2` (:213-214) — the bullet ONLY moves through this
///   steering term (the constructor never sets a delta movement; the gravity
///   branch (:215-217) is skipped while the target lives).
///   First waypoint (:106-182 `selectNextMoveDirection`): with the default
///   attach face DOWN (Axis.Y avoided, Shulker.java:87,149 + :705 passing
///   `getAttachFace().getAxis()`), a target due +Z at 6 blocks and open air
///   south leaves exactly ONE option (SOUTH, :142-148) -> the first leg is
///   deterministically +Z; `flightSteps = 10 + nextInt(5)·10` (:181) bounds
///   the reselection cadence.
///   Hit (:288-320 `onHitEntity`): `damageSources().mobProjectile(this,
///   livingOwner)` at EXACTLY 4.0F via `hurtOrSimulate` (:302) + LEVITATION
///   `MobEffectInstance(LEVITATION, 200)` on the LivingEntity target (:316);
///   `onHit` (:340-343) -> `destroy()` (:334-337 discard) runs through
///   `hitTargetOrDeflectSelf` in the SAME tick (:229-231).
///   Owner exemption: the bullet spawns at the shulker's box centre but
///   `Projectile.canHitEntity` exempts the owner reflexively (same-vehicle
///   check — the committed edge_proj trap 2), so it cannot hit its own
///   shooter.
/// PATH: shulker summoned (AI on, finalize) at (0.5, 64, 0.5); victim player
///   at (0.5, 64, 6.5) (6 blocks, LOS, within the attack goal's radius 20 —
///   Shulker.java:700-706 fires when `attackTime <= 0` after the initial 20
///   (:678)); bounded 250-step poll for the bullet, 150-step poll for the
///   hit.
/// EXPECT: one `shulker_bullet` AddEntity with data = the shulker's entity id
///   (owner); the bullet displaces >= 0.3 within 10 steps of its spawn (the
///   steering term is the ONLY source of motion — direction-agnostic: the
///   first waypoint pick is random among open-axis options and the shulker
///   may re-attach); the victim receives exactly one DamageEvent
///   `(mob_projectile, causing = shulker, direct = bullet)`; an UpdateMobEffect levitation
///   amplifier 0 duration 200 for the victim (read from the VICTIM's own
///   connection window — UpdateMobEffect is NOT tracker-broadcast,
///   ServerPlayer.java:1850-1853); the victim's save-NBT Health = 16.0
///   (20 - 4.0) under the pinned fixture (difficulty normal +
///   natural_health_regeneration false — see the body); the bullet is
///   removed within [hit, hit+2].
/// WHY: 4.0 is the literal damage (:302); 200 the literal effect duration
///   (:316, wire duration in ticks); 16.0 = 20 - 4 with the fixture pinned
///   (difficulty normal removes the EASY scaling of Player.hurtServer
///   :694-696; the gamerule removes both FoodData.tick regen branches
///   :51,:61 — observed drift without the pin: 17.833334 = (20 - 3.0) +
///   5/6 exactly, decomposed in the body comment). The steering-motion bound (>= 0.3 in 10
///   steps at |v| -> 0.15 growing) proves the homing branch executed —
///   without it the bullet would hover at zero velocity forever.
/// DETECTS: a bullet that never homes (no steering), a bullet that deals
///   direct/other damage, missing levitation, a bullet that survives its hit
///   (missing destroy), or a bullet that hits its own shulker.
/// LIMITS: the shulker AI attack cadence is randomized (`attackTime` reset
///   20 + nextInt(10)·20/2, :704) — only the FIRST shot is witnessed; the
///   reselection RNG (`flightSteps`, direction picks among options) is not
///   asserted; the bullet's `hurtServer` invulnerability-to-everything-except
///   branch (:356-361) and the PEACEFUL `checkDespawn` (:184-190) are out of
///   scope; the cloud... n/a. Stock wall-time estimate: ~60-120 s (250-step
///   worst-case poll).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_shulker_bullet_homes_onto_its_target_dealing_four_and_levitation() {
    let b = Backend::stock("smolmc-flat").await;
    let obs = observer(&b, "Gale3").await;
    let victim = b.join("Victim3").await;
    b.freeze().await;
    place_observer(&b, &obs, "Gale3", OBS).await;
    b.move_player(&victim, "Victim3", [0.5, 64.0, 6.5], Some((0.0, 0.0)))
        .await;

    // The shulker: summoned WITHOUT NBT so finalizeSpawn runs (a full mob).
    let shulker_kind = vanilla::entity_type("shulker");
    let mark = obs.mark();
    let Backend::Stock(s) = &b else {
        panic!("stock only");
    };
    // FIXTURE PRECONDITIONS — the stock world is `difficulty=easy`
    // (server.properties), and TWO vanilla mechanics would otherwise make
    // the exact health read nondeterministic (both observed 2026-12-11 —
    // health read 17.833334 = the decomposition below, EXACTLY):
    //  (1) Player.hurtServer (:689-703): on EASY a source whose scaling is
    //      WHEN_CAUSED_BY_LIVING_NON_PLAYER — mob_projectile caused by the
    //      shulker — deals min(4.0/2+1, 4.0) = 3.0 (health 17.0);
    //  (2) FoodData.tick (:51-59, called every player tick,
    //      ServerPlayer.java:750): while natural_health_regeneration
    //      (DEFAULT TRUE, GameRules.java:57) and the player is hurt with
    //      food 20 + saturation > 0, heal min(saturation, 6)/6 every 10
    //      ticks — a fresh player's saturation is 5.0 (FoodData.java:88),
    //      so +5/6 per event, and this branch has NO difficulty check.
    //      17.0 + 5/6 = 17.833334 exactly (the steering poll's 10 ticks put
    //      the read on the first regen event).
    // Pin BOTH: difficulty normal (no scaling branch -> full 4.0F) +
    // natural_health_regeneration false (both FoodData regen branches :51,
    // :61 are gated on this gamerule) -> Health is exactly 20 - 4.0 = 16.0
    // regardless of hit->read elapsed ticks.
    s.difficulty("normal").await;
    s.run(
        "gamerule natural_health_regeneration false",
        "is now set to",
    )
    .await;
    s.summon("minecraft:shulker", [0.5, 64.0, 0.5], None).await;
    let mut shulker: Option<(i32, u64)> = None;
    for _ in 0..3 {
        s.step(1).await;
        s.quiet().await;
        shulker = obs.events_since(mark).iter().find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == shulker_kind => Some((id, e.tick)),
            _ => None,
        });
        if shulker.is_some() {
            break;
        }
    }
    let (shulker_id, _shulker_s) = shulker.expect("PRECONDITION: shulker AddEntity");

    // Bounded poll for the first shot (attackTime starts at 20, :678; the
    // target scan adds a bounded delay; 250 steps is generous).
    let bullet_kind = vanilla::entity_type("shulker_bullet");
    let mark = obs.mark();
    let mut bullet: Option<(i32, u64, [f64; 3], i32)> = None;
    for _ in 0..250 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        bullet = ev.iter().find_map(|e| match e.pkt {
            Cb::AddEntity {
                id,
                kind: k,
                pos,
                data,
                ..
            } if k == bullet_kind => Some((id, e.tick, pos, data)),
            _ => None,
        });
        if bullet.is_some() {
            break;
        }
    }
    let (bullet_id, bullet_s, bullet_pos, bullet_owner) = bullet.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the shulker must fire a shulker_bullet at the \
             victim 6 blocks away within 250 steps (Shulker.java:700-706):\n{}",
            quiet(&obs.events_since(mark))
        )
    });
    assert_eq!(
        bullet_owner, shulker_id,
        "the bullet's owner data must be the shulker's entity id \
         (ShulkerBullet constructor :54-63 setOwner; the AddEntity data field \
         carries the owner — the committed pvp_crossbow pattern)"
    );

    // Steering evidence: the bullet MOVES at all — its delta movement starts
    // at ZERO and the homing steering (:210-214) is the ONLY motion source
    // while the target lives (the gravity branch :215-217 is skipped), so any
    // displacement proves the steering term ran. Direction-agnostic: the
    // first waypoint pick is random among the open-axis options (:150-157)
    // and the shulker may have re-attached (teleportSomewhere :410-430).
    let spawn_pos = { obs.st().entities.get(&bullet_id).map(|e| e.pos) };
    let mut moved: Option<[f64; 3]> = None;
    for _ in 0..10 {
        b.tick(1).await;
        b.quiet().await;
        let pos = { obs.st().entities.get(&bullet_id).map(|e| e.pos) };
        if let (Some(p), Some(sp)) = (pos, spawn_pos) {
            let dist =
                ((p[0] - sp[0]).powi(2) + (p[1] - sp[1]).powi(2) + (p[2] - sp[2]).powi(2)).sqrt();
            if dist >= 0.3 {
                moved = Some(p);
                break;
            }
        }
    }
    assert!(
        moved.is_some(),
        "the shulker_bullet #{bullet_id} must displace >= 0.3 within 10 steps \
         of its spawn at {bullet_pos:?} — its delta movement starts at ZERO \
         and the homing steering (ShulkerBullet.java:210-214, targetDelta \
         growth + v += (td-v)·0.2) is the ONLY motion source while the target \
         lives (:209-217); a bullet that never moves has no homing at all"
    );

    // The hit: DamageEvent + levitation + health + removal.
    let damage_type = obs
        .st()
        .registry_index("minecraft:damage_type", "minecraft:mob_projectile")
        .expect("PRECONDITION mob_projectile damage registry");
    let levitation = vanilla::mob_effect("levitation");
    let vmark = victim.mark();
    let mut hit: Option<u64> = None;
    for _ in 0..150 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        hit = ev.iter().find_map(|e| match &e.pkt {
            Cb::DamageEvent { id, .. } if *id == victim.entity() => Some(e.tick),
            _ => None,
        });
        if hit.is_some() {
            break;
        }
    }
    let ev = obs.events_since(mark);
    let hit = hit.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the homing bullet #{bullet_id} must hit the victim \
             within 150 steps of its spawn at {bullet_s} \
             (ShulkerBullet.java:229-231,288-320):\n{}",
            quiet(&ev)
        )
    });
    let dmg = {
        use super::edge_proj_support::damage_events;
        damage_events(&ev, victim.entity())
    };
    assert_eq!(
        dmg.len(),
        1,
        "the victim must receive exactly one DamageEvent within the window \
         (the bullet is destroyed by its own hit; the shulker may re-fire \
         later, outside it):\n{}",
        quiet(&ev)
    );
    let (_, src, cause, direct) = dmg[0];
    assert_eq!(
        (src, cause, direct),
        (damage_type, shulker_id, bullet_id),
        "the DamageEvent must be (mob_projectile, causing = the shulker \
         owner, direct = the bullet) — ShulkerBullet.java:301-302 \
         mobProjectile(this, livingOwner) at 4.0F"
    );
    // The effect packet goes to the AFFECTED player's OWN connection only —
    // `ServerPlayer.onEffectAdded` (:1850-1853 `connection.send`), with NO
    // tracker broadcast anywhere (the committed edge_evt_stock header records
    // the same "no effect packets to trackers" fact) — so the levitation
    // UpdateMobEffect is read from the VICTIM's window, not the observer's.
    let lev = effects(&victim.events_since(vmark), victim.entity())
        .into_iter()
        .find(|(_, e, _, _)| *e == levitation);
    let (_, _, amplifier, duration) = lev.unwrap_or_else(|| {
        panic!(
            "the hit must apply LEVITATION to the victim (ShulkerBullet.java \
             :316 MobEffectInstance(LEVITATION, 200); the packet travels on \
             the victim's OWN connection, ServerPlayer.java:1850-1853):\n{}",
            quiet(&victim.events_since(vmark))
        )
    });
    assert_eq!(amplifier, 0, "levitation amplifier 0 (:316 default)");
    assert_eq!(
        duration, 200,
        "levitation duration 200 ticks on the wire (ShulkerBullet.java:316; \
         the packet carries the instance duration in ticks)"
    );

    // Health: exactly 4.0 damage under the pinned fixture (difficulty
    // normal + natural_health_regeneration false — see the body comment for
    // the observed 17.833334 drift decomposition). The victim is a PLAYER:
    // `@e` excludes players, so the health read goes by name.
    let hp = data_health_name3(s, "Victim3").await;
    assert_eq!(
        hp, 16.0,
        "the victim's save-NBT Health must be 16.0 = 20 - 4.0 \
         (ShulkerBullet.java:302 hurtOrSimulate(..., 4.0F) at full strength: \
         difficulty normal removes the EASY scaling of Player.hurtServer \
         :694-696, and natural_health_regeneration false removes both \
         FoodData.tick regen branches :51,:61 — without the pin the observed \
         drift was 17.833334 = (20 - 3.0) + 5/6 exactly)"
    );

    let mut removed: Option<u64> = None;
    for _ in 0..3 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        removed = removed_tick(&ev, bullet_id);
        if removed.is_some() {
            break;
        }
    }
    let removed = removed.unwrap_or_else(|| {
        panic!(
            "the bullet #{bullet_id} must be destroyed by its own hit within \
             3 steps of the hit at {hit} (onHit :340-343 -> destroy :334-337 \
             discard, via hitTargetOrDeflectSelf :229-231):\n{}",
            quiet(&obs.events_since(mark))
        )
    });
    assert!(
        removed >= hit && removed <= hit + 2,
        "bullet removal {removed} outside [hit, hit+2] = [{hit}, {})",
        hit + 2
    );
    victim.assert_healthy();
    obs.assert_healthy();
}

/// VANILLA: `world/entity/projectile/LlamaSpit.java`:
///   `getDefaultGravity() = 0.06` (:35-37); `tick` (:40-62): the movement is
///   captured at the TOP (:42), the position advance uses the OLD movement
///   (:46-48, :60 `setPos(x, y, z)`), and only AFTER that the velocity is
///   updated: `setDeltaMovement(movement.scale(getAirDrag()))` with
///   `getAirDrag() = 0.99F` (:58, :65-67) then `applyGravity()` (:59 —
///   `v += (0, -0.06, 0)`, Entity.java:1642-1647). Hence for consecutive
///   server-side positions: `delta_{n+1} = 0.99·delta_n + (0, -0.06, 0)`
///   exactly (delta_n = v_n). Terminal branches: discard when the box touches
///   no air (:51-54), in water (:55-57), or on a block hit (`onHitBlock`
///   :89-95 — the flat-ground contact of this geometry). The entity-hit
///   branch (:70-86, 1.0F spit damage) is RNG-dependent (the llama aims with
///   uncertainty 10, Llama.java:443-445) and is NOT asserted here.
/// PATH: a real (AI, finalized) llama at (0.5, 64, 8.5); the attacker player
///   at (0.5, 64, 7.5) (point-blank) punches it once, then teleports to
///   (0.5, 64, -3.5) — 12 blocks, inside the `RangedAttackGoal(this, 1.25,
///   40, 20.0)` radius — BEFORE the first spit (~41 ticks: attackTime -1 ->
///   40 countdown, RangedAttackGoal.java:29,91-103; the llama holds position
///   at d <= 20 via navigation.stop :84-86 and has no MeleeAttackGoal).
///   `LlamaHurtByTargetGoal` makes the llama target its attacker;
///   `performRangedAttack` :438-440 -> `spit` :349-365 throws with speed 1.5
///   and uncertainty 10 (always-upward dir_y: base +0.196 minus the +-0.172
///   triangle spread — Projectile.getMovementToShoot + RandomSource.triangle
///   :62-65); the spit's SERVER-side Pos is sampled every tick until removal
///   (bounded 15 steps, race-tolerant probe).
/// EXPECT: exactly one `llama_spit` AddEntity; >= 3 position samples forming
///   >= 2 consecutive per-tick deltas satisfying `delta_{n+1} = 0.99F·delta_n
///   - 0.06` on y and `0.99F·delta_n` on x/z (± 1e-9 — the float 0.99 widened
///   to double, 0.9900000095367432, per LlamaSpit.java:58's explicit
///   `(double)` cast); the spit removed within 15 steps of its spawn (the
///   flat-ground/attacker contact).
/// WHY: the law is exact double arithmetic on server-side ground truth; the
///   order (position with the OLD velocity, then drag+gravity) is the
///   source-verbatim recurrence. The removal bound is the vanilla-guaranteed
///   terminal discard on a flat dry world.
/// DETECTS: gravity 0.05 (the arrow value) or drag 0.99 applied in the wrong
///   order (position with the NEW velocity — that variant predicts
///   delta_{n+1} = 0.99·(delta_n + g), off by 0.0006 on y per step and
///   growing), missing gravity (y deltas constant), or a spit that never
///   terminates.
/// LIMITS: the aim spread (uncertainty 10 — Llama.java:443-445) makes the
///   exact trajectory and the player-hit outcome RNG: no direction
///   assertion, no DamageEvent assertion (the hit branch :70-86 stays
///   source-traced); the llama's own movement goals do not affect the spit's
///   flight law. Stock wall-time estimate: ~30-60 s.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_llama_spit_follows_the_drag_point_nine_nine_gravity_law() {
    let b = Backend::stock("smolmc-flat").await;
    let obs = observer(&b, "Gale3").await;
    let attacker = b.join("Attacker3").await;
    b.freeze().await;
    place_observer(&b, &obs, "Gale3", OBS).await;
    // Point-blank: the punch must be within melee reach (attack validation),
    // and the spit range (RangedAttackGoal radius 20) trivially covers it.
    b.move_player(&attacker, "Attacker3", [0.5, 64.0, 7.5], Some((0.0, 0.0)))
        .await;

    // A real, AI-enabled llama (summoned WITHOUT NBT -> finalizeSpawn).
    let llama_kind = vanilla::entity_type("llama");
    let Backend::Stock(s) = &b else {
        panic!("stock only");
    };
    let mark = obs.mark();
    s.summon("minecraft:llama", [0.5, 64.0, 8.5], None).await;
    let mut llama: Option<i32> = None;
    for _ in 0..3 {
        s.step(1).await;
        s.quiet().await;
        llama = obs.events_since(mark).iter().find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == llama_kind => Some(id),
            _ => None,
        });
        if llama.is_some() {
            break;
        }
    }
    let llama_id = llama.expect("PRECONDITION: llama AddEntity");

    // Anger it: one punch -> LlamaHurtByTargetGoal targets the attacker.
    let spit_kind = vanilla::entity_type("llama_spit");
    attacker.send(crate::vanilla_likeness::harness::packets::out::attack(
        llama_id,
    ));
    b.quiet().await;
    b.tick(2).await;
    // Give the spit flight room BEFORE the first shot: RangedAttackGoal's
    // attackTime starts at -1 and counts down to 40 (floor(lerp(d/20, 40, 40))
    // = 40 for any d <= 20 — RangedAttackGoal.java:29,91-103), so the first
    // spit is ~41 ticks after target acquisition and the llama holds position
    // inside the radius (navigation.stop, :84-86; no MeleeAttackGoal exists —
    // Llama.registerGoals). At 12 blocks the arc (always-upward dir_y: the
    // base +0.196 minus the +-0.172 triangle spread — Projectile.java
    // getMovementToShoot + RandomSource.triangle :62-65) keeps >= 4 clean
    // per-tick samples before ground/attacker termination.
    b.move_player(&attacker, "Attacker3", [0.5, 64.0, -3.5], Some((0.0, 0.0)))
        .await;
    let mark = obs.mark();
    let mut spit: Option<(i32, u64)> = None;
    for _ in 0..120 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        spit = ev.iter().find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == spit_kind => Some((id, e.tick)),
            _ => None,
        });
        if spit.is_some() {
            break;
        }
    }
    let (spit_id, spit_s) = spit.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the angered llama #{llama_id} must spit \
             (llama_spit AddEntity) within 120 steps of the punch \
             (Llama.java performRangedAttack :438-440 -> spit :349-365; \
             RangedAttackGoal interval 40):\n{}",
            quiet(&obs.events_since(mark))
        )
    });

    // Server-side per-tick samples until removal (bounded 15).
    let sel = "@e[type=minecraft:llama_spit,limit=1]";
    let mut samples: Vec<[f64; 3]> = Vec::new();
    let mut removed: Option<u64> = None;
    for _ in 0..15 {
        b.tick(1).await;
        b.quiet().await;
        let ev = obs.events_since(mark);
        removed = removed_tick(&ev, spit_id);
        if removed.is_some() {
            break;
        }
        // Race-tolerant probe: the spit may already be discarded server-side
        // (this tick's entity phase) while the observer's RemoveEntities
        // only arrives at the next sendChanges — a dead selector would fail
        // the plain data-get. None = skip this tick's sample; the removal
        // packet ends the loop next iteration.
        if let Some(x) = data_pos3_opt(s, sel, 0).await {
            let y = data_pos3(s, sel, 1).await;
            let z = data_pos3(s, sel, 2).await;
            samples.push([x, y, z]);
        }
    }
    let removed = removed.unwrap_or_else(|| {
        panic!(
            "the llama_spit #{spit_id} (spawn {spit_s}) must terminate on the \
             flat dry ground within 15 steps (LlamaSpit.java:51-57,89-95 \
             discard branches):\n{}",
            quiet(&obs.events_since(mark))
        )
    });
    assert!(
        removed <= spit_s + 16,
        "removal {removed} vs spawn {spit_s}: outside the 15-step window"
    );
    assert!(
        samples.len() >= 3,
        "expected >= 3 position samples to form TWO recurrence pairs (the \
         loop below needs deltas.windows(2)); got {samples:?} (removal at \
         {removed})"
    );
    let deltas: Vec<[f64; 3]> = samples
        .windows(2)
        .map(|w| [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]])
        .collect();
    assert!(
        !deltas.is_empty(),
        "internal: at least one delta from {samples:?}"
    );
    // The drag constant is `getAirDrag() = 0.99F` (LlamaSpit.java:65-67)
    // CAST to double at the call site (:58 `movement.scale((double)
    // this.getAirDrag())`) — i.e. 0.9900000095367432, NOT the double 0.99;
    // the gravity is `getDefaultGravity() = 0.06D` (:35-37, a true double).
    // Using the wrong constant fails the FIRST pair by ~1.1e-9 (observed
    // 2026-12-11: -0.11884395511251492 vs 0.99·d = -0.11884395396768234).
    const SPIT_DRAG: f64 = 0.99_f32 as f64;
    for (i, pair) in deltas.windows(2).enumerate() {
        for axis in 0..3 {
            let gravity = if axis == 1 { -0.06 } else { 0.0 };
            let expected = SPIT_DRAG * pair[0][axis] + gravity;
            let (d0, d1) = (pair[0][axis], pair[1][axis]);
            assert!(
                (d1 - expected).abs() <= 1e-9,
                "spit delta pair #{i} axis {axis}: {d0} -> {d1} != 0.99·d \
                 {gravity:+} = {expected} (LlamaSpit.java:42-60: position \
                 advances with the OLD movement, then v·0.99 (:58,65-67) + \
                 gravity 0.06 (:35-37,59; Entity.java:1642-1647)): samples \
                 {samples:?}"
            );
        }
    }
    attacker.assert_healthy();
    obs.assert_healthy();
}
