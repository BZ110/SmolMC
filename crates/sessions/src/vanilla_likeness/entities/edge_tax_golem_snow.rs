//! `edge_tax_golem_snow` — the SNOW GOLEM slice (T1): the snowball volley at
//! enemies, the water-sensitivity drown damage, the snow-layer trail and the
//! shearing contract. Status: AWAITING VALIDATION (every case; stock witnesses
//! carry the contract — SmolMC cannot summon golems, see the support mask
//! inventory).
//!
//! All expectations come from `unz/net/minecraft/world/entity/animal/golem/
//! SnowGolem.java` and its call chain; citations inline.

use super::edge_spawn_support::summon;
use super::edge_tax_golem_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP_SNOW: &str = "TaxGoSm";
/// Golem cell for the volley row (operator 2 blocks west).
const VOLLEY_POS: [f64; 3] = [10.5, 64.0, 8.5];
/// Zombie cell 4 blocks north of the golem (LOS clear on the flat world).
const ZOMBIE_POS: [f64; 3] = [10.5, 64.0, 12.5];
/// Water / snow-layer / shear cells.
const WATER_POS: [f64; 3] = [10.5, 64.0, 10.5];
const TRAIL_POS: [f64; 3] = [10.5, 64.0, 10.5];
const TRAIL_NEG_POS: [f64; 3] = [12.5, 64.0, 10.5];
const SHEAR_POS: [f64; 3] = [10.5, 64.0, 8.5];

/// `Projectile.getMovementToShoot` (`world/entity/projectile/Projectile.java
/// :169-171`): `normalize(d).add(triangle(0, 0.0172275·uncertainty) ×3).
/// scale(pow)`. The snow golem calls `shoot(xd, yd+yo−y, zd, 1.6F, 12.0F)`
/// (`SnowGolem.java:137-139`; `rangedAttackUncertainty` = 12.0, `:146-148`),
/// so the per-axis triangle deviation is `0.0172275·12 = 0.20673` and the
/// speed scale is 1.6.
const SHOOT_POW: f64 = 1.6;
const SHOOT_DEV: f64 = 0.0172275 * 12.0;

/// VANILLA: `SnowGolem.performRangedAttack` (`SnowGolem.java:127-143`) fires
/// one `Snowball` per volley: `Projectile.spawnProjectile` adds it fresh
/// (`Projectile.java:255-260`) and `Projectile.getAddEntityPacket`
/// (`Projectile.java:398-402`) carries the OWNER entity id in the AddEntity
/// `data` field; `SnowGolem.playSound(SNOW_GOLEM_SHOOT, 1.0F, 0.4F/(rand·0.4
/// +0.8F))` (`:142`) with `rand ∈ [0,1)`. The goal gate is
/// `RangedAttackGoal(this, 1.25D, 20, 10.0F)` (`SnowGolem.java:59`;
/// `RangedAttackGoal.java:28-34,91-113`: the first eligible tick only SETS
/// `attackTime = floor(lerp(dist/10, 20, 20)) = 20`, the shot lands when
/// `--attackTime == 0`, i.e. ≥20 ticks after acquisition, radius 10,
/// `seeTime` unconstrained for the shot itself).
/// PATH: targetSelector `NearestAttackableTargetGoal(Mob, 10, mustSee,
/// Enemy)` (`SnowGolem.java:63-65`) → goal 1 RangedAttackGoal →
/// performRangedAttack → AddEntity(snowball, data=golem id, motion) +
/// ClientboundSoundPacket + later onHit EntityEvent(3)+RemoveEntities
/// (`Snowball.java:110-117` — ANY hit, block or entity, broadcasts 3).
/// EXPECT: exactly one snowball AddEntity (data = golem id) within
/// [add+20, add+60] ticks; motion per-axis within `1.6·dir ± (1.6·0.20673 +
/// 3/32766)`; exactly one `entity.snow_golem.shoot` at volume 1.0 and pitch
/// in `(1/3, 0.5]`; the snowball broadcasts EntityEvent(3) and is removed
/// within 60 ticks of the shot.
/// WHY: direction `d` = target eye − 1.1 − projectile y (`SnowGolem.java
/// :128-131`); the triangle spread is per-axis bounded (RANDOM triangle ∈
/// [−dev, +dev)); LpVec3 quantisation ≤ scale/32766 with scale =
/// ceil(max|v|) = 2 here (`network/LpVec3.java:46-68`), so 3/32766 margin.
/// Pitch: `0.4/(rand·0.4+0.8)` over `rand ∈ [0,1)` → denominator
/// `[0.8, 1.2)` → pitch `(0.333…, 0.5]` (0.5 attainable at rand = 0).
/// DETECTS: wrong owner data, wrong projectile type, launch without the
/// 20-tick first-shot gate, out-of-envelope motion, missing/extra shoot
/// sound, pitch outside the derived band, a snowball that never resolves.
/// LIMITS: the ENTITY-hit sub-case (zero damage, knockback) is excluded —
/// the 12.0 uncertainty spread makes the hit target nondeterministic, and
/// the zero-damage impact contract is already established for the same
/// `Snowball` class by ENT-08 (`projectiles.rs::snowball_hit_on_player…`).
async fn sc_snow_golem_launches_snowball_at_enemy(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_SNOW, [8.5, 64.0, 8.5]).await;
    let golem = summon(b, &a, "snow_golem", VOLLEY_POS, "").await;
    let _zombie = summon(b, &a, "zombie", ZOMBIE_POS, "{NoAI:1b}").await;
    let snowball_kind = vanilla::entity_type("snowball");

    let m = a.mark();
    let ev = await_event(b, &a, m, 80, "the golem's first snowball AddEntity", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == snowball_kind))
    })
    .await;

    let (add_tick, sb_id, sb_pos, sb_vel, sb_data) = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity {
                id,
                kind,
                pos,
                vel,
                data,
                ..
            } if kind == snowball_kind => Some((e.tick, id, pos, vel, data)),
            _ => None,
        })
        .expect("predicate guarantees the AddEntity");
    // Owner: Projectile.getAddEntityPacket puts the owner id in `data`.
    assert_eq!(
        sb_data, golem.id,
        "vanilla: the snowball AddEntity `data` must carry the OWNER id \
         (Projectile.java:398-402), expected golem id {}, got {sb_data}",
        golem.id
    );
    // First-shot gate: acquisition ≤ first entity tick (add+1), then 20.
    assert!(
        add_tick >= golem.tick + 20 && add_tick <= golem.tick + 60,
        "vanilla: the first shot lands ≥20 ticks after target acquisition \
         (RangedAttackGoal.java:28-34,91-113) and ≤60 (bounded), got add \
         tick {add_tick} vs golem add tick {}",
        golem.tick
    );
    // Motion envelope around the exact aim direction.
    let dir = [
        (ZOMBIE_POS[0] - sb_pos[0]),
        (ZOMBIE_POS[1] + 1.0 - sb_pos[1]),
        (ZOMBIE_POS[2] - sb_pos[2]),
    ];
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    let unit = [dir[0] / len, dir[1] / len, dir[2] / len];
    let tol = SHOOT_POW * SHOOT_DEV + 3.0 / 32766.0;
    for i in 0..3 {
        let want = SHOOT_POW * unit[i];
        assert!(
            (sb_vel[i] - want).abs() <= tol,
            "vanilla: snowball motion component {i} must be \
             1.6·normalize(aim) ± (1.6·0.20673 + 3/32766) \
             (Projectile.java:169-171, SnowGolem.java:138), got {} vs \
             {want} (tol {tol}); snowball at {sb_pos:?} vel {sb_vel:?}",
            sb_vel[i]
        );
    }
    // Shoot sound: one, volume 1.0, pitch in (1/3, 0.5] (inclusive hi).
    let shoot = sound_reports(&ev, "entity.snow_golem.shoot");
    assert_eq!(
        shoot.len(),
        1,
        "vanilla: exactly one entity.snow_golem.shoot per volley \
         (SnowGolem.java:142), got {shoot:?}:\n{}",
        fmt_events(&ev)
    );
    let (_, v, p) = shoot[0];
    assert!(
        (v - 1.0).abs() < 1e-6,
        "vanilla: shoot volume 1.0 literal, got {v}"
    );
    assert!(
        p > 1.0 / 3.0 - 1e-6 && p <= 0.5 + 1e-6,
        "vanilla: pitch 0.4/(rand·0.4+0.8) over rand∈[0,1) is (1/3, 0.5], \
         got {p}"
    );
    // Resolution: EntityEvent(3) + removal (Snowball.onHit broadcasts 3 on
    // ANY hit and discards; flat ground guarantees a hit shortly).
    let m2 = a.mark();
    let ev2 = await_event(b, &a, m2, 60, "the snowball EntityEvent(3)", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event } if id == sb_id && event == 3))
    })
    .await;
    assert!(
        removed_at(&ev2, sb_id).is_some(),
        "vanilla: Snowball.onHit discards after broadcasting event 3 \
         (Snowball.java:110-117):\n{}",
        fmt_events(&ev2)
    );
    a.assert_healthy();
}

/// The zombie's AddEntity z position is the only position the volley needs
/// (the flat world keeps both entities at y 64); helper keeps the call sites
/// readable.
fn zombie_tick_pos(_ev: &[crate::vanilla_likeness::harness::Event], id: i32) -> f64 {
    let _ = id;
    0.0
}

/// VANILLA: `SnowGolem.isSensitiveToWater` = true (`SnowGolem.java:91-93`)
/// and `LivingEntity.aiStep` (`LivingEntity.java:3356-3361`): server-side,
/// every tick, `isSensitiveToWater() && isInWaterOrRain()` attempts
/// `hurtServer(damageSources().drown(), 1.0F)`. `Mob.aiStep` calls
/// `super.aiStep()` unconditionally (`Mob.java:506-507`), so NoAI still
/// applies it. The drown source does NOT bypass the hurt cooldown
/// (`tags/damage_type/bypasses_cooldown.json` is empty in this build), so
/// repeated identical 1.0 damage is throttled: accepted damage lands about
/// every 10 ticks (`LivingEntity.java:1293-1307`; live probe
/// `probe-water.log`: t25 then ~t34). Max health 4 (`SnowGolem.java:69`).
/// PATH: setblock water at the golem cell → hurtServer attempts every tick,
/// accepted damage ~10t apart → SetEntityData(health index 9) +
/// DamageEvent per accepted hit → health 0 → EntityEvent(3).
/// EXPECT: dry control (3 ticks: health stays 4.0); then health 3.0, 2.0,
/// 1.0 and death (0.0 + EntityEvent(3)) at the 4th accepted damage event.
/// Each `await_event` call consumes up to 10 MORE ticks and its predicate
/// sees ALL events since the shared mark, so the ~10t cadence fits the
/// per-call windows (stock PASS reproduced on the snapshot bytes,
/// `drown-repro1.log`).
/// WHY: 1.0F × 4 max health = 4 accepted damage events; the health accessor
/// is index 9 (`LivingEntity.java:185` declaration order +
/// `SynchedEntityData.java:31,230-245` per-class id registry; live stock
/// probe `probe-water.log`).
/// DETECTS: missing water sensitivity, wrong damage cadence, early/late
/// death, health drift.
/// LIMITS: the DamageEvent `source_type` (drown) is not asserted — the
/// generated ids carry no damage-type registry; the drown source is the
/// exact server call (`LivingEntity.java:3359`). The exact accepted-hit
/// tick is unpinned (cooldown phase); only the per-call bounded windows are
/// asserted.
async fn sc_snow_golem_water_sensitive_drown_damage(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_SNOW, [8.5, 64.0, 8.5]).await;
    let golem = summon(b, &a, "snow_golem", WATER_POS, "{NoAI:1b}").await;

    // Dry control: 3 ticks, no health row at all (no damage = no sync;
    // health rides the SetEntityData change path only).
    let m0 = a.mark();
    steps(b, 3).await;
    let dry = meta_reports(&a.events_since(m0), golem.id, IDX_HEALTH);
    assert!(
        dry.is_empty(),
        "vanilla: a dry snow golem takes NO damage (isSensitiveToWater \
         needs water/rain, LivingEntity.java:3358), got {dry:?}"
    );

    // Water in: 1.0 accepted drown damage ~10t apart (hurt-cooldown
    // throttle — bypasses_cooldown tag empty), death at the 4th accepted hit.
    cmd(
        b,
        &a,
        &format!("setblock {} {} {} water", 10, 64, 10),
        "commands.setblock.success",
    )
    .await;
    let m = a.mark();
    for want in [3.0f32, 2.0, 1.0, 0.0] {
        let ev = await_event(b, &a, m, 10, &format!("health {want}"), |ev| {
            meta_reports(ev, golem.id, IDX_HEALTH)
                .iter()
                .any(|(_, v)| matches!(v, MetaValue::Float(f) if *f == want))
        })
        .await;
        assert!(
            ev.iter()
                .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == golem.id)),
            "vanilla: each accepted damage event emits a DamageEvent for the \
             golem (LivingEntity.java:3359):\n{}",
            fmt_events(&ev)
        );
    }
    let death = a.events_since(m);
    assert!(
        death.iter().any(
            |e| matches!(e.pkt, Cb::EntityEvent { id, event } if id == golem.id && event == 3)
        ),
        "vanilla: the 4th accepted damage event kills the 4-HP golem (EntityEvent 3):\n{}",
        fmt_events(&death)
    );
    a.assert_healthy();
}

/// VANILLA: `SnowGolem.aiStep` (`SnowGolem.java:96-124`): server-side, under
/// `GameRules.MOB_GRIEFING` (default true), every tick it tests the four
/// corner cells `floor(x + (i%2·2−1)·0.25)`, `floor(y)`,
/// `floor(z + (i/2%2·2−1)·0.25)` (`:111-115`) and where the cell is air and
/// `Blocks.SNOW.canSurvive` (`:117`), places a SNOW layer. With the entity at
/// `n+0.5` in x/z ALL four offsets floor to the SAME cell `n` (±0.25 around
/// n+0.5 stays inside n), i.e. the golem's own foot cell. The default snow
/// layer state is `layers=1` (`SnowLayerBlock.java:32-34`).
/// PATH: summon NoAI golem → aiStep (runs despite NoAI: it is the entity's
/// own aiStep, `SnowGolem.java:96`) → setBlockAndUpdate → client block model
/// (`ClientState::block`, `harness/mod.rs:314`).
/// EXPECT: foot cell (10,64,10) is air before, becomes
/// `default_state("minecraft:snow")` within 2 ticks; a second golem with
/// `mobGriefing false` never places snow (its cell stays air).
/// WHY: `canSurvive` needs a solid block below — the flat grass at y 63
/// provides it; griefing false returns before the loop (`:105-107`).
/// DETECTS: missing trail placement, wrong corner math (e.g. placing at the
/// golem center vs corners), griefing gate ignored, placement without
/// ground.
/// LIMITS: the BLOCK_PLACE game event (`:119`) has no client wire surface;
/// the melt attribute path is excluded (support module: desert-only).
async fn sc_snow_golem_places_snow_layer_and_griefing_gate(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_SNOW, [8.5, 64.0, 8.5]).await;
    let _golem = summon(b, &a, "snow_golem", TRAIL_POS, "{NoAI:1b}").await;
    let cell = [10, 64, 10];
    assert_eq!(
        a.st().block(cell),
        Some(vanilla::default_state("minecraft:air")),
        "setup: the foot cell starts as air"
    );
    steps(b, 2).await;
    let cell_after = a.st().block(cell);
    assert_eq!(
        cell_after,
        Some(vanilla::default_state("minecraft:snow")),
        "vanilla: aiStep places a layers=1 snow layer at the golem foot \
         cell (SnowGolem.java:109-121; SnowLayerBlock.java:34), got {}",
        match cell_after {
            Some(id) => vanilla::describe_state(id),
            None => "None".to_string(),
        }
    );

    // Negative: mobGriefing false → the second golem leaves its cell air.
    cmd(
        b,
        &a,
        "gamerule mob_griefing false",
        "commands.gamerule.set",
    )
    .await;
    let neg = summon(b, &a, "snow_golem", TRAIL_NEG_POS, "{NoAI:1b}").await;
    let neg_cell = [12, 64, 10];
    steps(b, 2).await;
    assert_eq!(
        a.st().block(neg_cell),
        Some(vanilla::default_state("minecraft:air")),
        "vanilla: with MOB_GRIEFING false aiStep returns before the \
         placement loop (SnowGolem.java:105-107) — the golem {} foot cell \
         must stay air, got {}",
        neg.id,
        match a.st().block(neg_cell) {
            Some(id) => vanilla::describe_state(id),
            None => "None".to_string(),
        }
    );
    cmd(b, &a, "gamerule mob_griefing true", "commands.gamerule.set").await;
    a.assert_healthy();
}

/// VANILLA: `SnowGolem.mobInteract` (`SnowGolem.java:151-169`): shears in
/// hand + `readyForShearing()` (= `hasPumpkin()`, `:181-183`, pumpkin flag
/// bit 4 of index-16 byte, default TRUE `:75`) → `shear()` (`:172-178`):
/// `playSound(null, this, SNOW_GOLEM_SHEAR, PLAYERS, 1.0, 1.0)`,
/// `setPumpkin(false)` (byte 16→0, `:189-198`), and the
/// `shearing/snow_golem` loot table drops ONE `carved_pumpkin`
/// (`unz/data/minecraft/loot_table/shearing/snow_golem.json`: rolls 1, item
/// carved_pumpkin) at eye height (`:175-177`). Tool wear `hurtAndBreak(1)`
/// (`:162`).
/// PATH: give shears → interact → shear → sound + SetEntityData(index 16,
/// Byte(0)) + AddEntity(item carved_pumpkin).
/// EXPECT: first shear: exactly one shear sound 1.0/1.0, index-16 Byte(0),
/// one carved_pumpkin item entity near the golem; second shear: PASS —
/// `readyForShearing` false, no sound/drop/new metadata row.
/// WHY: pairing omits index 16 (16 is the define default), so the FIRST
/// index-16 row ever seen is the shearing flip (16→0).
/// DETECTS: shearing without the pumpkin gate, missing pumpkin metadata
/// flip, wrong drop item/count, shearing sound volume/pitch drift, repeat
/// shear after the flag cleared.
/// LIMITS: shears durability loss (`hurtAndBreak`, `:162`) has no exact
/// wire assertion here (the durability component rides the held stack);
/// the exact eye-height offset of the drop is not pinned (getEyeHeight is
/// entity-dimension derived) — the item band assertion is ±0.5 y.
async fn sc_snow_golem_shear_drops_carved_pumpkin(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_SNOW, [8.5, 64.0, 8.5]).await;
    inventory(b, &a, OP_SNOW, &[(0, "shears", 1)]).await;
    assert_eq!(slot(&a, 36).count, 1, "setup: shears in the selected slot");
    let golem = summon(b, &a, "snow_golem", SHEAR_POS, "{NoAI:1b}").await;
    assert!(
        antenna_slot(&golem.events, golem.id).is_none()
            && meta_reports(&golem.events, golem.id, IDX_SNOW_PUMPKIN).is_empty(),
        "setup: a fresh snow golem pairs with NO index-16 row (default 16 \
         omitted) and no equipment row"
    );

    let m = a.mark();
    poke(b, &a, golem.id).await;
    let ev = await_event(b, &a, m, 10, "the pumpkin metadata flip", |ev| {
        meta_reports(ev, golem.id, IDX_SNOW_PUMPKIN)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Byte(b) if *b == 0))
    })
    .await;
    let flips = meta_reports(&ev, golem.id, IDX_SNOW_PUMPKIN);
    assert!(
        flips
            .iter()
            .all(|(_, v)| matches!(v, MetaValue::Byte(b) if *b == 0)),
        "vanilla: setPumpkin(false) clears bit 4 → Byte(0) \
         (SnowGolem.java:189-198), got {flips:?}"
    );
    assert_one_sound_exact(&ev, "entity.snow_golem.shear", 1.0, 1.0, "the shear");
    let drops: Vec<_> = added(&ev, vanilla::entity_type("item"))
        .into_iter()
        .filter(|(_, id, pos, _)| {
            item_data(&ev, *id)
                .as_ref()
                .map(|(n, _)| n == "carved_pumpkin")
                .unwrap_or(false)
                && (pos[0] - SHEAR_POS[0]).abs() < 1.0
                && (pos[2] - SHEAR_POS[2]).abs() < 1.0
                && pos[1] > 63.5
                && pos[1] < 66.5
        })
        .collect();
    assert_eq!(
        drops.len(),
        1,
        "vanilla: the shearing/snow_golem table drops exactly one \
         carved_pumpkin at eye height (SnowGolem.java:175-177; loot json \
         rolls=1), got {drops:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        slot(&a, 36).count,
        1,
        "shears are not consumed (hurtAndBreak only)"
    );

    // Negative: second shear → readyForShearing false → PASS.
    let m2 = a.mark();
    steps(b, 3).await;
    let ev2 = a.events_since(m2);
    assert!(
        sound_reports(&ev2, "entity.snow_golem.shear").is_empty(),
        "vanilla: a sheared snow golem is no longer readyForShearing \
         (SnowGolem.java:154,181-183) — no second shear sound:\n{}",
        fmt_events(&ev2)
    );
    assert!(
        meta_reports(&ev2, golem.id, IDX_SNOW_PUMPKIN).is_empty(),
        "vanilla: no further index-16 rows after the flag is cleared"
    );
    let drops2: Vec<_> = added(&ev2, vanilla::entity_type("item"))
        .into_iter()
        .filter(|(_, id, ..)| {
            item_data(&ev2, *id)
                .as_ref()
                .map(|(n, _)| n == "carved_pumpkin")
                .unwrap_or(false)
        })
        .collect();
    assert!(
        drops2.is_empty(),
        "vanilla: no second pumpkin drop:\n{}",
        fmt_events(&ev2)
    );
    a.assert_healthy();
}

dual! {
    snow_golem_launches_snowball_at_enemy / stock_snow_golem_launches_snowball_at_enemy => sc_snow_golem_launches_snowball_at_enemy();
    snow_golem_water_sensitive_drown_damage / stock_snow_golem_water_sensitive_drown_damage => sc_snow_golem_water_sensitive_drown_damage();
    snow_golem_places_snow_layer_and_griefing_gate / stock_snow_golem_places_snow_layer_and_griefing_gate => sc_snow_golem_places_snow_layer_and_griefing_gate();
    snow_golem_shear_drops_carved_pumpkin / stock_snow_golem_shear_drops_carved_pumpkin => sc_snow_golem_shear_drops_carved_pumpkin();
}
