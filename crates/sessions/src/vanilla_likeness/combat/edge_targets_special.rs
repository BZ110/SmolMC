//! Attacks on special entities: end crystals, hurting projectiles, shulker
//! bullets, display/marker/interaction entities, ender dragon parts, and
//! lightning strikes on players (Awaiting independent validation).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/player/Player.java` `attack`: `cannotAttack` (isAttackable /
//!   skipAttackInteraction), `onAttack`, then `deflectProjectile`: a
//!   `#redirectable_projectile` (`data/minecraft/tags/entity_type/
//!   redirectable_projectile.json`: fireball, wind_charge,
//!   breeze_wind_charge) is deflected with `ProjectileDeflection.AIM_DEFLECT`
//!   (motion = attacker `getLookAngle()` × 1.0, `needsSync`), new owner, and
//!   PLAYER_ATTACK_NODAMAGE; nothing else happens. Otherwise a false
//!   `hurtOrSimulate` → NODAMAGE; true → the normal effects.
//! - `projectile/hurtingprojectile/AbstractHurtingProjectile.java`
//!   `hurtServer` → false (small_fireball, dragon_fireball, wither_skull do
//!   not override it); `onDeflection(byAttack)` → accelerationPower 0.1.
//! - `projectile/ShulkerBullet.java` `hurtServer`: `entity.shulker_bullet.hurt`,
//!   CRIT particles ×15, `destroy()` (discard), true.
//! - `Display.java`, `Marker.java`: `hurtServer` is final and false; markers
//!   are never sent to clients (`Marker.getAddEntityPacket` throws) but
//!   `getEntityOrPart` finds them by id.
//! - `Interaction.java` `skipAttackInteraction(player)`: records
//!   `attack = PlayerAction(uuid, gameTime)` (saved as `attack:{player:
//!   [I;..], timestamp:..}`) before returning `!response`.
//! - `boss/enderdragon/EndCrystal.java` `hurtServer`: not invulnerable, not
//!   dragon → remove, then (non-explosion source)
//!   `level.explode(this, explosion(this, source.getEntity()), null, x, y,
//!   z, 6.0F, false, BLOCK)` → true.
//! - `world/level/ServerExplosion.java` `hurtEntities` (before blocks):
//!   damage `ExplosionDamageCalculator.getEntityDamageAmount`, knockback
//!   `normalize(eye − center) × (1 − dist) × exposure` (players: the per
//!   player `ClientboundExplodePacket` knockback).
//! - `boss/enderdragon/EnderDragon.java`: parts are constructed right after
//!   the dragon (ids dragon+1..+8: head, neck, body, tail×3, wing×2);
//!   `aiStep` with NoAI never calls `tickPart`, so the parts of a NoAI dragon
//!   stay at the origin where they were constructed. `hurt(part)`: parts other
//!   than head/neck take `damage / 4 + min(damage, 1)`; a player source →
//!   `reallyHurt` → `LivingEntity.hurtServer` on the dragon (200 max health,
//!   no armor). `EnderDragonPart.hurtServer` delegates. Parts are not
//!   LivingEntity (no crit) but `itemAttackInteraction` wears the weapon on
//!   the parent.
//! - `LightningBolt.java` `tick`: hits `Entity::isAlive` entities in
//!   `AABB(x±3, y−3..y+9, z±3)` via `Entity.thunderHit`: fire ticks + 1
//!   (ignite 8 s only if that makes them exactly 0) and `hurtServer(
//!   lightningBolt(), 5.0F)`; `lightning_bolt` scales only when caused by a
//!   living non-player (`damage_type/lightning_bolt.json`) → 5 unscaled.
//!   A server player not on fire is reset to `-getFireImmuneTicks()` = −20
//!   every tick (`Entity.applyEffectsFromBlocks`), so a strike leaves it at
//!   −19: not ignited.
use super::edge_melee_support::*;
use super::edge_targets_support::*;
use super::formulas::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const NODAMAGE: &str = "entity.player.attack.nodamage";
const STRONG: &str = "entity.player.attack.strong";

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// VANILLA: punching an end crystal at (6.5, 64, 0.5) (box 2×2, eye-to-box
///   5.0 ≤ 6): removed, explosion power 6 at its feet, damage source
///   `player_explosion` (direct crystal, cause A). A's feet are 6.0 from the
///   center: dist 6 / 12 = 0.5, exposure 1.0 (center on the grass top, see
///   `edge_mobs_explosions`), damage (0.25 + 0.5) / 2 · 7 · 12 + 1 = 32.5,
///   EASY `min(32.5 / 2 + 1, 32.5)` = 17.25 → 2.75 health. Knockback =
///   normalize((0.5, 64 + 1.62F, 0.5) − center) × 0.5.
/// EXPECT: sounds `[strong]`; RemoveEntities(crystal); one Explode with
///   center (6.5, 64, 0.5), radius 6.0, knockback exactly as above; one
///   DamageEvent(player_explosion, cause A, direct crystal); A at 2.75.
/// DETECTS: crystals that do not explode on attack, wrong power/attribution,
///   damage not scaled by difficulty.
async fn crystal(b: &Backend) {
    let f = solo(b, &[]).await;
    if b.is_stock() {
        assert_eq!(
            f.a.observed_difficulty(),
            Some(1),
            "PRECONDITION: EASY (dedicated default)"
        );
    }
    let center = [6.5, 64.0, 0.5];
    let (c, _) = summon(b, &f.a, "end_crystal", center, "{}").await;
    let ev = hit(b, &f.a, c).await;
    assert_eq!(attack_sounds(&ev), s(&[STRONG]));
    assert!(removed(&ev, c), "crystal removed:\n{}", quiet(&ev));
    let eye = [A_POS[0], A_POS[1] + f64::from(EYE_STANDING), A_POS[2]];
    let dir = normalize([eye[0] - center[0], eye[1] - center[1], eye[2] - center[2]]);
    let kb = [dir[0] * 0.5, dir[1] * 0.5, dir[2] * 0.5];
    let explodes: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Explode {
                center,
                radius,
                knockback,
                ..
            } => Some((*center, *radius, *knockback)),
            _ => None,
        })
        .collect();
    assert_eq!(
        explodes,
        vec![(center, 6.0f32, Some(kb))],
        "explosion packet"
    );
    let ty =
        f.a.st()
            .registry_index("minecraft:damage_type", "minecraft:player_explosion")
            .expect("player_explosion");
    let got: Vec<_> = damage_events(&ev, f.a.entity())
        .into_iter()
        .map(|(t, cause, direct, _)| (t, cause, direct))
        .collect();
    assert_eq!(got, vec![(ty, f.a.entity(), c)], "A's DamageEvent");
    let dmg = super::edge_mobs_support::explosion_damage(center, A_POS, 6.0, 1.0);
    let want = super::edge_mobs_support::health_after(
        20.0,
        super::edge_mobs_support::scaled(dmg, super::edge_mobs_support::Diff::Easy),
    );
    assert_eq!(want, 2.75, "ROW SELF-CHECK");
    assert_health(&f.a, want, "A after its own crystal explosion");
    f.a.assert_healthy();
}

/// VANILLA: `Invulnerable:1b` crystal, survival: `isInvulnerableToBase` →
///   false → NODAMAGE; no explosion, crystal kept.
/// EXPECT: `[nodamage]`, no Explode, no removal, A at 20.
/// DETECTS: invulnerable crystals exploding.
async fn invulnerable_crystal(b: &Backend) {
    let f = solo(b, &[]).await;
    let (c, _) = summon(
        b,
        &f.a,
        "end_crystal",
        [6.5, 64.0, 0.5],
        "{Invulnerable:1b}",
    )
    .await;
    let ev = hit(b, &f.a, c).await;
    assert_eq!(attack_sounds(&ev), s(&[NODAMAGE]));
    assert!(
        !ev.iter().any(|e| matches!(e.pkt, Cb::Explode { .. })),
        "no explosion"
    );
    assert!(!removed(&ev, c));
    assert_health(&f.a, 20.0, "no damage");
    f.a.assert_healthy();
}

/// VANILLA: a resting (zero motion) redirectable projectile in reach is
///   deflected (fireball, breeze_wind_charge; wind_charge has a 5-tick
///   grace, see `wind_charge_grace`): motion = A's look angle (yaw −90, pitch 0) from
///   `Entity.calculateViewVector`, sent by the next `sendChanges` (before the
///   projectile ticks), with NODAMAGE.
/// EXPECT: sounds `[nodamage]`; first SetEntityMotion of the projectile =
///   LpVec3 round trip of the look angle; projectile not removed.
/// WHY: LpVec3 quantisation is the only error.
/// DETECTS: projectiles hurt/destroyed by melee, deflection along the old
///   motion (REVERSE) instead of the attacker's aim.
async fn deflect(b: &Backend, kind: &str) {
    let f = solo(b, &[]).await;
    let (pr, _) = summon(b, &f.a, kind, [2.5, 65.0, 0.5], "{}").await;
    let ev = hit(b, &f.a, pr).await;
    assert_eq!(attack_sounds(&ev), s(&[NODAMAGE]), "{kind}");
    let want = lp_vec3_roundtrip(look_angle(0.0, YAW_POS_X));
    assert_eq!(
        first_motion(&ev, pr),
        Some(want),
        "{kind} deflected along the look angle:\n{}",
        quiet(&ev)
    );
    assert!(!removed(&ev, pr), "{kind} survives the deflection");
    f.a.assert_healthy();
}

/// VANILLA: `WindCharge.noDeflectTicks` starts at 5 for every new instance
///   (no NBT: `/summon` constructs it fresh), is decremented after each of
///   its own ticks (`WindCharge.tick`), and `WindCharge.deflect` returns
///   false while it is > 0. `Player.deflectProjectile` then falls through
///   to the damage branch: fist 1.0 → `hurtOrSimulate` →
///   `AbstractHurtingProjectile.hurtServer` false → NODAMAGE, motion
///   untouched. Entity ticks: under stock `tick freeze` only stepped ticks
///   run entities; `summon` steps 1 tick after the console command
///   (handled in `tickConnection`, after the level tick), so the charge has
///   ticked `1 + extra` times when the attack (handled while frozen)
///   arrives. extra 3 → noDeflectTicks 1 → refused; extra 4 → 0 →
///   AIM_DEFLECT along A's look angle (`breeze_wind_charge` has no such
///   counter and is deflected at once, row above).
/// EXPECT: sounds `[nodamage]` in both rows; extra 3: no SetEntityMotion
///   for the charge; extra 4: first SetEntityMotion = LpVec3 round trip of
///   the look angle. The charge survives both.
/// WHY: LpVec3 quantisation is the only error.
/// DETECTS: fresh wind charges deflectable at once (no 5-tick grace), the
///   grace measured in wall time or never ending, off-by-one in the counter.
async fn wind_charge_grace(b: &Backend, extra: u64) {
    let f = solo(b, &[]).await;
    let (pr, _) = summon(b, &f.a, "wind_charge", [2.5, 65.0, 0.5], "{}").await;
    b.tick_bulk(extra).await;
    let ev = hit(b, &f.a, pr).await;
    assert_eq!(
        attack_sounds(&ev),
        s(&[NODAMAGE]),
        "wind_charge after 1 + {extra} ticks"
    );
    let want = (extra >= 4).then(|| lp_vec3_roundtrip(look_angle(0.0, YAW_POS_X)));
    assert_eq!(
        first_motion(&ev, pr),
        want,
        "wind_charge after 1 + {extra} own ticks:\n{}",
        quiet(&ev)
    );
    assert!(!removed(&ev, pr), "wind_charge survives");
    f.a.assert_healthy();
}

/// VANILLA: hurting projectiles outside `#redirectable_projectile` are not
///   deflected; `hurtServer` is false → NODAMAGE; motion unchanged (zero).
/// EXPECT: `[nodamage]`, no SetEntityMotion for it, not removed.
/// DETECTS: every fireball treated as deflectable, projectiles destroyed.
async fn not_deflected(b: &Backend, kind: &str) {
    let f = solo(b, &[]).await;
    let (pr, _) = summon(b, &f.a, kind, [2.5, 65.0, 0.5], "{}").await;
    let ev = hit(b, &f.a, pr).await;
    assert_eq!(attack_sounds(&ev), s(&[NODAMAGE]), "{kind}");
    assert_eq!(first_motion(&ev, pr), None, "{kind} keeps its zero motion");
    assert!(!removed(&ev, pr), "{kind} survives");
    f.a.assert_healthy();
}

/// VANILLA: a shulker bullet (`NoGravity:1b`, no target) is destroyed by a
///   punch: `entity.shulker_bullet.hurt`, CRIT×15, discard; true →
///   `[strong]`.
/// EXPECT: removal, one hurt sound, one CRIT particle packet with count 15,
///   attack sounds `[strong]`.
/// DETECTS: bullets immune to melee or treated as deflectable.
async fn shulker_bullet(b: &Backend) {
    let f = solo(b, &[]).await;
    let (pr, _) = summon(
        b,
        &f.a,
        "shulker_bullet",
        [2.5, 65.0, 0.5],
        "{NoGravity:1b}",
    )
    .await;
    let ev = hit(b, &f.a, pr).await;
    assert_eq!(attack_sounds(&ev), s(&[STRONG]));
    assert!(removed(&ev, pr), "bullet destroyed:\n{}", quiet(&ev));
    assert_eq!(sound_count(&ev, "entity.shulker_bullet.hurt"), 1);
    assert_eq!(
        particles(&ev, "crit")
            .iter()
            .map(|p| p.0)
            .collect::<Vec<_>>(),
        vec![15]
    );
    f.a.assert_healthy();
}

/// VANILLA: display entities are attackable but `hurtServer` is false →
///   NODAMAGE; no disconnect, nothing removed.
/// EXPECT: `[nodamage]`, not removed, connection healthy.
/// DETECTS: display entities kicking the attacker or being destroyed.
async fn display(b: &Backend, kind: &str) {
    let f = solo(b, &[]).await;
    let (d, _) = summon(b, &f.a, kind, [2.5, 64.5, 0.5], "{}").await;
    let ev = hit(b, &f.a, d).await;
    assert_eq!(attack_sounds(&ev), s(&[NODAMAGE]), "{kind}");
    assert!(!removed(&ev, d));
    f.a.assert_healthy();
}

/// VANILLA: a marker is never sent but has an id between two interaction
///   entities summoned around it (`ServerLevel.getNextEntityId`,
///   ServerLevel.java:284: global counter + per-level `hasEntityWithId`
///   scan, so a quiet level's ids are contiguous in summon order);
///   attacking that id reaches `Player.attack` → `Marker.hurtServer`
///   false → NODAMAGE.
/// EXPECT: the two interaction ids differ by 2 (precondition), no
///   AddEntity for the marker, sounds `[nodamage]`, no disconnect.
/// DETECTS: markers rejected as invalid targets (disconnect) or ignored.
/// LIMITS: SmolMC allocates sim-entity ids from a process-global counter
///   (`NEXT_SIM`, replication/entities.rs:18) shared by every test in the
///   libtest process, so a concurrently running test can allocate between
///   the marker and the second interaction and break the strict adjacency
///   (observed: i2 = i1 + 3 under full-suite load; green standalone). The
///   loop below re-summons the id-sensitive triple (bounded) until the
///   level's ids are uncontaminated; every assertion stays exact, and
///   exhausted retries fail loudly. Vanilla's per-level scan has no such
///   cross-world interference.
async fn marker(b: &Backend) {
    const MAX_ATTEMPTS: u32 = 6;
    let f = solo(b, &[]).await;
    let m = f.a.mark();
    let mut attempt = 0u32;
    let (i1, i2) = loop {
        let (i1, _) = summon(b, &f.a, "interaction", [6.5, 64.0, 6.5], "{}").await;
        op(
            b,
            &f.a,
            "summon minecraft:marker 2.5 64.5 0.5",
            "Summoned new",
            "commands.summon.success[",
        )
        .await;
        b.tick_bulk(1).await;
        let (i2, _) = summon(b, &f.a, "interaction", [6.5, 64.0, 8.5], "{}").await;
        if i2 == i1 + 2 {
            break (i1, i2);
        }
        attempt += 1;
        assert!(
            attempt < MAX_ATTEMPTS,
            "PRECONDITION: marker id is between the interaction ids: vanilla \
             ServerLevel.getNextEntityId is sequential within a quiet level \
             (ServerLevel.java:284), but the ids seen are not contiguous \
             (i1={i1}, i2={i2}, expected i2 = i1 + 2 on attempt {attempt}). \
             In this process the sim-id counter (NEXT_SIM, \
             replication/entities.rs:18) is shared with every parallel test, \
             the usual cause; a broken id allocation would fail the same way."
        );
    };
    let marker_kind = vanilla::entity_type("marker");
    assert!(
        !f.a.events_since(m)
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == marker_kind)),
        "markers are never sent"
    );
    let ev = hit(b, &f.a, i1 + 1).await;
    assert_eq!(attack_sounds(&ev), s(&[NODAMAGE]));
    f.a.assert_healthy();
}

/// VANILLA: attacking an interaction entity (`response:0b`, silent) records
///   `attack.player` = A's UUID (`Interaction.skipAttackInteraction`).
///   `/data get entity @e[type=minecraft:interaction,limit=1] attack.player`
///   prints it as an int array (`UUIDUtil.uuidToIntArray`).
/// EXPECT: no attack sound; the query result contains `[I; a, b, c, d]` of
///   A's UUID.
/// DETECTS: attacks on interaction entities not recorded.
async fn interaction_records(b: &Backend) {
    let f = solo(b, &[]).await;
    let (i, _) = summon(
        b,
        &f.a,
        "interaction",
        [2.5, 64.0, 0.5],
        "{width:1f,height:1f,response:0b}",
    )
    .await;
    let ev = hit(b, &f.a, i).await;
    assert!(
        attack_sounds(&ev).is_empty(),
        "silent interaction, got {:?}",
        attack_sounds(&ev)
    );
    let want = uuid_int_array(f.a.uuid());
    let cmd = "data get entity @e[type=minecraft:interaction,limit=1] attack.player";
    let text = match b {
        Backend::Stock(s) => s.run(cmd, "has the following entity data").await,
        Backend::SmolMc(s) => {
            s.grant_operator(&f.a).await;
            let ev = s
                .command_feedback(&f.a, cmd, "commands.data.entity.query[", 10)
                .await;
            ev.iter()
                .find_map(|e| match &e.pkt {
                    Cb::SystemChat { text, .. }
                        if text.translate_key() == Some("commands.data.entity.query") =>
                    {
                        Some(text.plain())
                    }
                    _ => None,
                })
                .unwrap_or_default()
        }
    };
    assert!(text.contains(&want), "recorded attacker {want} in `{text}`");
    f.a.assert_healthy();
}

/// VANILLA: dragon parts of a NoAI dragon stay at the origin. A stands on a
///   stone block at (3, 0, 0) (feet (3.5, 1, 0.5)); every part box is in
///   reach. A fist (1.0) on part `offset` (1 head, 2 neck, 3 body, 7 wing):
///   head/neck → 1.0, others → 1/4 + min(1, 1) = 1.25 on the dragon's 200
///   health. A diamond sword (7.0) on the body → 7/4 + 1 = 2.75, sword wear
///   1 (`itemAttackInteraction` uses the parent), `[sweep]`.
/// EXPECT: dragon health (DATA_HEALTH_ID 9) 200 − expected; one DamageEvent
///   for the dragon id (not the part id); fist sounds `[strong]`.
/// DETECTS: part ids unresolved by `getEntityOrPart`, part damage factor
///   missing, damage applied to the part instead of the dragon.
async fn dragon_part(b: &Backend, offset: i32, sword: bool) {
    let items: Vec<(usize, &str, i32)> = if sword {
        vec![(HOTBAR0, "diamond_sword", 1)]
    } else {
        vec![]
    };
    let f = solo(b, &items).await;
    b.set_block([3, 0, 0], "stone", &[]).await;
    let spot = [3.5, 1.0, 0.5];
    b.move_player(&f.a, NA, spot, Some((YAW_NEG_X, 0.0))).await;
    f.a.send_all(mv(&f.a, spot, YAW_NEG_X, true));
    b.quiet().await;
    b.tick_bulk(2).await;
    let (dragon, _) = summon(b, &f.a, "ender_dragon", [0.5, 80.0, 40.5], "{NoAI:1b}").await;
    b.tick_bulk(CHARGE).await;
    let ev = hit(b, &f.a, dragon + offset).await;
    let base = if sword { 7.0f32 } else { 1.0 };
    let dealt = if offset <= 2 {
        base
    } else {
        base / 4.0 + base.min(1.0)
    };
    let hp = data_floats(&ev, dragon, 9);
    assert_eq!(
        hp.last(),
        Some(&(200.0 - dealt)),
        "dragon health after hitting part +{offset}: {hp:?}\n{}",
        quiet(&ev)
    );
    assert_eq!(
        damage_events(&ev, dragon).len(),
        1,
        "one DamageEvent for the dragon"
    );
    assert!(
        damage_events(&ev, dragon + offset).is_empty(),
        "no DamageEvent addressed to the part"
    );
    if sword {
        assert_eq!(attack_sounds(&ev), s(&["entity.player.attack.sweep"]));
        b.refresh_inventory(&f.a).await;
        assert_eq!(
            slot_damage(&f.a, HOTBAR0),
            Some(1),
            "sword wear via the parent: {}",
            slot_show(&f.a, HOTBAR0)
        );
    } else {
        assert_eq!(attack_sounds(&ev), s(&[STRONG]));
    }
    f.a.assert_healthy();
}

/// VANILLA: `/summon lightning_bolt` at `x` (y 64, z 0.5): the bolt's first
///   tick hits entities whose box intersects x ± 3 (`AABB.intersects`,
///   strict). A's box spans x 0.2..0.8 (half width 0.3F): bolt x 3.75 →
///   minX 0.75 < 0.8 → hit; 3.85 → 0.85 → miss. A hit: DamageEvent
///   (lightning_bolt, no cause/direct), 20 → 15 unscaled, A never set on
///   fire (fire ticks −20 + 1 ≠ 0).
/// EXPECT: hit rows: first health update 15.0, first DamageEvent
///   (lightning_bolt, −1, −1); A's shared flags never carry the on-fire bit
///   within 40 ticks. Miss row: no DamageEvent, health 20.
/// LIMITS: a re-flash (random) may hit again after the 10-tick window; only
///   the first strike's values are asserted.
/// DETECTS: wrong strike radius, scaled or wrong-type lightning damage,
///   players ignited by the strike itself.
async fn lightning(b: &Backend, x: f64, hits: bool) {
    let f = solo(b, &[]).await;
    let m = f.a.mark();
    let cmd = format!("summon minecraft:lightning_bolt {x:?} 64.0 0.5");
    op(b, &f.a, &cmd, "Summoned new", "commands.summon.success[").await;
    b.tick_bulk(40).await;
    let ev = f.a.events_since(m);
    let me = f.a.entity();
    let healths: Vec<f32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::Health { health, .. } => Some(health),
            _ => None,
        })
        .collect();
    let dmg = damage_events(&ev, me);
    let fire = ev.iter().any(|e| matches!(&e.pkt, Cb::EntityData { id, values } if *id == me && values.iter().any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(b) if b & 1 != 0))));
    assert!(!fire, "a lightning strike does not ignite a server player");
    if hits {
        let ty =
            f.a.st()
                .registry_index("minecraft:damage_type", "minecraft:lightning_bolt")
                .expect("lightning_bolt");
        assert_eq!(
            dmg.first().map(|d| (d.0, d.1, d.2)),
            Some((ty, -1, -1)),
            "first DamageEvent:\n{}",
            quiet(&ev)
        );
        assert_eq!(
            healths.first(),
            Some(&15.0),
            "first health update after the strike: {healths:?}"
        );
    } else {
        assert!(dmg.is_empty(), "bolt at x {x}: A outside x±3, got {dmg:?}");
        assert_health(&f.a, 20.0, "missed strike");
    }
    f.a.assert_healthy();
}

dual_cases! {
    end_crystal_punch_explodes_and_hurts_attacker: crystal();
    invulnerable_end_crystal_nodamage: invulnerable_crystal();
    punch_deflects_fireball_along_look: deflect("fireball");
    wind_charge_after_4_ticks_not_deflected: wind_charge_grace(3);
    wind_charge_after_5_ticks_deflected_along_look: wind_charge_grace(4);
    punch_deflects_breeze_wind_charge_along_look: deflect("breeze_wind_charge");
    small_fireball_not_deflected_nodamage: not_deflected("small_fireball");
    dragon_fireball_not_deflected_nodamage: not_deflected("dragon_fireball");
    wither_skull_not_deflected_nodamage: not_deflected("wither_skull");
    punch_destroys_shulker_bullet: shulker_bullet();
    block_display_nodamage: display("block_display");
    item_display_nodamage: display("item_display");
    text_display_nodamage: display("text_display");
    unsent_marker_id_nodamage: marker();
    interaction_records_attacker_uuid: interaction_records();
    dragon_head_part_full_damage: dragon_part(1, false);
    dragon_neck_part_full_damage: dragon_part(2, false);
    dragon_body_part_quarter_plus_one: dragon_part(3, false);
    dragon_wing_part_quarter_plus_one: dragon_part(7, false);
    dragon_body_part_sword_wears_weapon: dragon_part(3, true);
    lightning_3_25_blocks_away_hits_for_5: lightning(3.75, true);
    lightning_3_35_blocks_away_misses: lightning(3.85, false);
    lightning_2_blocks_away_hits_for_5: lightning(2.5, true);
}
