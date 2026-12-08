//! Enchanted and unenchanted weapons held by mobs, and Fire Aspect on
//! fire-immune mobs (awaiting independent validation).
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `world/entity/Mob.java` `doHurtTarget`: damage = ATTACK_DAMAGE (held
//!   item modifiers included) → `EnchantmentHelper.modifyDamage`; `oldMovement
//!   = target.getDeltaMovement()`; `target.hurtServer(weapon.getDamageSource
//!   (this) = mob_attack)`; on success `causeExtraKnockback(target,
//!   getKnockback(target, source), …)`, `weaponItem.hurtEnemy(target, this)`,
//!   `EnchantmentHelper.doPostAttackEffects(level, target, source)`.
//! - `world/entity/LivingEntity.java` `getKnockback`:
//!   `EnchantmentHelper.modifyKnockback(level, weapon, target, source,
//!   ATTACK_KNOCKBACK = 0) / 2`; `causeExtraKnockback`: if > 0,
//!   `knockback(k, sin(yRot·0.017453292F), −cos(…))`.
//!   `data/minecraft/enchantment/knockback.json`: `minecraft:knockback` add
//!   linear(1, 1) → level L gives L / 2.
//! - `data/minecraft/enchantment/fire_aspect.json`: `post_attack` on the
//!   victim, `minecraft:ignite` duration linear(4, 4) seconds, requires
//!   `is_direct`; `world/item/enchantment/effects/Ignite.java` →
//!   `Entity.igniteForSeconds` → `igniteForTicks(floor(s·20))` (80 / 160).
//! - `world/item/ItemStack.java` `hurtEnemy` only calls `Item.hurtEnemy` (a
//!   no-op for swords and axes) and returns whether a WEAPON component
//!   exists; the durability cost (`Weapon.itemDamagePerAttack`) is applied by
//!   `postHurtEnemy`, which only `Player.attack` calls. A mob's weapon
//!   therefore never wears on hit; `LivingEntity.detectEquipmentUpdates`
//!   sends a ClientboundSetEquipmentPacket only when the stack changes.
//! - `world/entity/Entity.java` `baseTick` (fire, see `edge_mobcfg_support`),
//!   `world/entity/player/Player.java` `hurtServer` (EASY: `min(d/2 + 1, d)`;
//!   `on_fire` has no causing entity and is never scaled,
//!   `data/minecraft/damage_type/on_fire.json`).
//!
//! STOCK TIMING: under `tick freeze` players are not frozen
//! (`TickRateManager.isEntityFrozen`), so their fire ticks and damage window
//! run in real time on stock. The dual scenarios therefore assert counts and
//! ordered health sequences, which do not depend on how many player ticks
//! fall between two harness steps; the exact tick offsets are a SmolMC-only
//! test where the virtual clock drives every tick.
use super::edge_mobcfg_support::*;
use super::edge_mobs_support::*;
use super::formulas::lp_vec3_roundtrip;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// `/summon` NBT for a zombie holding `item`, optionally enchanted.
fn armed(item: &str, ench: Option<(&str, i32)>) -> String {
    let comps = match ench {
        Some((n, l)) => {
            format!(",components:{{\"minecraft:enchantments\":{{\"minecraft:{n}\":{l}}}}}")
        }
        None => String::new(),
    };
    format!(
        "{{PersistenceRequired:1b,equipment:{{mainhand:{{id:\"minecraft:{item}\",count:1{comps}}}}}}}"
    )
}

/// VANILLA: see module doc. An iron sword (8.0) with Fire Aspect L ignites
///   the victim for 80·L ticks in the zombie's hit (level phase of tick T).
///   The victim's own `baseTick` runs in the connection phase of the same
///   tick: remaining 80·L is a multiple of 20, so `hurtServer(onFire, 1)`
///   is attempted at once and rejected by the window the hit just opened
///   (`damageCooldownTime` 20 > 10, 1 ≤ lastHurt 5). Every later multiple of
///   20 (60, 40, 20 for L = 1) is ≥ 20 player ticks after the hit, so the
///   window has expired and each costs 1.0. When the zombie is removed right
///   after its first hit nothing else hurts the victim.
/// EXPECT: zombie hit 20 → 15 (EASY, min(5, 8)); the victim's on-fire bit
///   is sent set and later clear; exactly 4·L − 1 `on_fire` DamageEvents;
///   SetHealth sequence 15, 14, …, 15 − (4·L − 1).
/// DETECTS: Fire Aspect ignored on mob weapons, wrong duration per level,
///   fire damage that bypasses the window opened by the igniting hit, scaled
///   fire damage.
/// LIMITS: SmolMC cannot spawn an armed zombie (MISSING fixture); the
///   zombie is stopped with `/kill` (MISSING on SmolMC).
async fn fire_aspect_zombie(b: &Backend, level: i32) {
    let v = arena(b, Diff::Easy, &[]).await;
    let me = v.entity();
    let m = v.mark();
    let z = summon_configured(
        b,
        &v,
        "zombie",
        MOB_POS,
        &armed("iron_sword", Some(("fire_aspect", level))),
    )
    .await;
    let t = first_hit(b, &v, m, 200, "fire aspect zombie hit").await;
    let ev = v.events_since(m);
    assert_eq!(
        hits(&ev, me)
            .iter()
            .map(|h| (h.1, h.2, h.3))
            .collect::<Vec<_>>(),
        vec![(dmg_type(&v, "mob_attack"), z, z)],
        "first hit:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        health_sequence(&ev).first().copied(),
        Some(15.0),
        "zombie hit with an iron sword on EASY (tick {t}):\n{}",
        quiet(&ev)
    );
    kill_all(b, "zombie").await;
    b.until(&v, 4000, "victim's fire extinguished", move |st| {
        fire_window(&st.events[m..], me).1.is_some()
    })
    .await;
    b.tick(25).await;
    let ev = v.events_since(m);
    let (on, off) = fire_window(&ev, me);
    assert!(
        on.is_some() && off.is_some(),
        "on-fire bit set then cleared: {:?}",
        fire_flags(&ev, me)
    );
    let n = (4 * level - 1) as usize;
    assert_eq!(
        hits_of(&v, &ev, me, "on_fire").len(),
        n,
        "on_fire DamageEvents for Fire Aspect {level}:\n{}",
        quiet(&ev)
    );
    let want: Vec<f32> = (0..=n).map(|i| 15.0 - i as f32).collect();
    assert_eq!(
        health_sequence(&ev),
        want,
        "SetHealth sequence (zombie hit, then one per accepted fire tick)"
    );
    v.assert_healthy();
}

/// VANILLA: as `fire_aspect_zombie`, with exact ticks (virtual clock):
///   ignition in the level phase of T; fire checks in the connection phase
///   at remaining 80 (T, rejected), 60 (T+20), 40 (T+40), 20 (T+60); the
///   flag is set in T and sent by the next `ChunkMap` pass (T+1); remaining
///   reaches 0 in the connection phase of T+79 and the clear bit is sent at
///   T+80.
/// EXPECT: on_fire DamageEvents at T+20, T+40, T+60; on-fire bit sent set at
///   T+1 and clear at T+80.
/// DETECTS: off-by-one fire durations, fire damage on the ignition tick.
/// LIMITS: SmolMC only (stock players tick in real time under `tick freeze`).
#[tokio::test(start_paused = true)]
async fn fire_aspect_1_zombie_fire_ticks_exact() {
    let b = Backend::smolmc(Spec::survival()).await;
    let v = arena(&b, Diff::Easy, &[]).await;
    let me = v.entity();
    let m = v.mark();
    summon_configured(
        &b,
        &v,
        "zombie",
        MOB_POS,
        &armed("iron_sword", Some(("fire_aspect", 1))),
    )
    .await;
    let t = first_hit(&b, &v, m, 200, "fire aspect zombie hit").await;
    kill_all(&b, "zombie").await;
    b.tick(90).await;
    let ev = v.events_since(m);
    let fire: Vec<u64> = hits_of(&v, &ev, me, "on_fire")
        .iter()
        .map(|x| x - t)
        .collect();
    assert_eq!(
        fire,
        vec![20, 40, 60],
        "on_fire ticks after the igniting hit:\n{}",
        quiet(&ev)
    );
    let (on, off) = fire_window(&ev, me);
    assert_eq!(
        (on.map(|x| x - t), off.map(|x| x - t)),
        (Some(1), Some(80)),
        "on-fire bit (set, clear) after the hit: {:?}",
        fire_flags(&ev, me)
    );
    v.assert_healthy();
}

/// VANILLA: see module doc and `edge_mobcfg_support::mob_hit_motion`. A
///   zombie on the +x side walking along z = 0.5 faces −x (MoveControl:
///   `atan2(0, dx<0)·57.2957763671875 − 90` = 90°). Default knockback
///   (0.4 away from the zombie) then `knockback(L/2, sin 90°, −cos 90°)`,
///   both while the victim is on the ground, then the victim's own travel
///   step (`ServerPlayer.doTick` after the level phase), then the motion is
///   sent by the next `ChunkMap` pass (`syncVelocity`).
/// EXPECT: the first SetEntityMotion after the hit equals the LpVec3 wire
///   value of the port: L = 0 (unarmed zombie) (−0.2184, 0.275184, 0),
///   L = 1 (−0.3822, 0.3136, 0), L = 2 (−0.6552, 0.3136, 0).
/// WHY: tolerance 1e-4 per component: one LpVec3 quantum is ≤ 3.1e-5 for
///   these magnitudes, plus the `Mth.sin` table for a yaw within a fraction
///   of a degree of 90.
/// DETECTS: Knockback ignored on mob weapons, the extra knockback applied
///   without the /2, vertical capping skipped, the motion sent before the
///   victim's travel step (raw (−0.4, 0.3608, 0)).
/// LIMITS: SmolMC cannot spawn an armed zombie (L ≥ 1, MISSING fixture).
async fn knockback_zombie(b: &Backend, level: i32) {
    let v = arena(b, Diff::Easy, &[]).await;
    let me = v.entity();
    let m = v.mark();
    if level == 0 {
        let z = summon(b, &v, "zombie", MOB_POS, PLAIN).await;
        assert_eq!(mainhand(&v, z), "air", "PRECONDITION: unarmed zombie");
    } else {
        summon_configured(
            b,
            &v,
            "zombie",
            MOB_POS,
            &armed("iron_sword", Some(("knockback", level))),
        )
        .await;
    }
    let t = first_hit(b, &v, m, 200, "zombie hit").await;
    b.tick(3).await;
    let ev = v.events_since(m);
    let mo: Vec<_> = motions_at(&ev, me)
        .into_iter()
        .filter(|x| x.0 >= t)
        .collect();
    let want = lp_vec3_roundtrip(mob_hit_motion(f64::from(level) * 0.5, 90.0, 0.0));
    let got = mo
        .first()
        .map(|x| x.1)
        .unwrap_or_else(|| panic!("no SetEntityMotion after the hit at {t}:\n{}", quiet(&ev)));
    assert!(
        (0..3).all(|i| (got[i] - want[i]).abs() <= 1e-4),
        "Knockback {level}: vanilla motion {want:?}, got {got:?} (all after hit: {mo:?})"
    );
    v.assert_healthy();
}

/// VANILLA: see module doc (`ItemStack.hurtEnemy` vs `postHurtEnemy`).
/// EXPECT: after two hits the zombie's main hand is still the undamaged item
///   (pairing equipment without a `damage` component) and no
///   SetEquipment for it arrives after the first hit; health 20 − 2·scaled
///   (iron sword 8 → 10.0; iron axe 3 + 8 = 11 → 7.0 on EASY).
/// DETECTS: mobs wearing their weapons like players (1 per sword hit, 2 per
///   axe hit).
/// LIMITS: SmolMC cannot spawn an armed zombie (MISSING fixture).
async fn mob_weapon_never_wears(b: &Backend, item: &str, raw: f32) {
    let v = arena(b, Diff::Easy, &[]).await;
    let me = v.entity();
    let m = v.mark();
    let z = summon_configured(b, &v, "zombie", MOB_POS, &armed(item, None)).await;
    b.until(&v, 240, "two zombie hits", move |st| {
        hits(&st.events[m..], me).len() >= 2
    })
    .await;
    b.tick(3).await;
    let ev = v.events_since(m);
    let first = hits(&ev, me)[0].0;
    let ups = mainhand_updates(&ev, z);
    assert!(
        !ups.is_empty() && ups.iter().all(|u| u.1 == item && u.2.unwrap_or(0) == 0),
        "PRECONDITION/EXPECT: undamaged {item} in hand: {ups:?}"
    );
    assert!(
        ups.iter().all(|u| u.0 < first),
        "SetEquipment for the zombie after its first hit (weapon wear?): {ups:?}"
    );
    let d = scaled(raw, Diff::Easy);
    assert_health(
        &v,
        health_after(health_after(20.0, d), d),
        &format!("two {item} hits on EASY"),
    );
    v.assert_healthy();
}

/// VANILLA: `LivingEntity.hurtServer`: a fully blocked hit returns false
///   (`success = !blocked || damage > 0`), so `Mob.doHurtTarget` runs no
///   post-attack effects: Fire Aspect does not ignite. Wear: EASY 5.0 →
///   `floor(1 + 5)` = 6 (`BlocksAttacks.hurtBlockingItem`).
/// EXPECT: item.shield.block, no DamageEvent, health 20, shield damage 6
///   per blocked hit (one item.shield.block sound each; the zombie keeps
///   attacking during the watch), and the victim's on-fire bit is never sent
///   set within 30 ticks.
/// DETECTS: post-attack enchantments applied through a shield.
/// LIMITS: SmolMC cannot spawn an armed zombie (MISSING fixture).
async fn fire_aspect_blocked_by_shield(b: &Backend) {
    let v = arena(b, Diff::Easy, &[(OFFHAND, "shield", 1)]).await;
    raise_shield(b, &v).await;
    let me = v.entity();
    let m = v.mark();
    summon_configured(
        b,
        &v,
        "zombie",
        MOB_POS,
        &armed("iron_sword", Some(("fire_aspect", 2))),
    )
    .await;
    b.until(&v, 200, "zombie attack blocked or landed", move |st| {
        let ev = &st.events[m..];
        !hits(ev, me).is_empty() || !sound_ticks(ev, "item.shield.block").is_empty()
    })
    .await;
    b.tick(30).await;
    let ev = v.events_since(m);
    assert!(
        hits(&ev, me).is_empty(),
        "hit went through the shield:\n{}",
        quiet(&ev)
    );
    assert!(
        fire_flags(&ev, me).iter().all(|f| !f.1),
        "blocked Fire Aspect hit ignited the victim: {:?}",
        fire_flags(&ev, me)
    );
    assert_health(&v, 20.0, "blocked Fire Aspect hit");
    // The zombie keeps attacking (every 20 ticks) during the 30-tick watch;
    // every blocked hit wears the shield by the same 6 and plays one block
    // sound (stock: two blocks, damage 12).
    let blocks = sound_ticks(&ev, "item.shield.block").len() as i32;
    assert!(
        blocks >= 1,
        "PRECONDITION: at least one blocked hit:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        slot_damage(&v, OFFHAND),
        Some(blocks * shield_wear(scaled(8.0, Diff::Easy))),
        "shield after {blocks} blocked hits: {}",
        slot_show(&v, OFFHAND)
    );
    v.assert_healthy();
}

/// VANILLA: iron axe zombie (3 + 8 = 11; `LivingEntity
///   .getSecondsToDisableBlocking` = 5 from `Weapon(2, 5)`) against a raised
///   shield; the blocked damage is the scaled one (NORMAL 11, HARD 16.5), so
///   the wear `floor(1 + d)` is 12 / 17; `BlocksAttacks.disable`: cooldown
///   round(5·1·20) = 100 regardless of difficulty.
/// EXPECT: Cooldown(shield, 100), item.shield.break once, health 20, shield
///   damage 12 (NORMAL) / 17 (HARD).
/// DETECTS: wear from the unscaled damage, difficulty-dependent cooldown.
/// LIMITS: SmolMC: `/difficulty` (operator gate) and armed summon (MISSING).
async fn axe_disables_shield(b: &Backend, diff: Diff) {
    axe_mob_disables_shield(b, diff, "zombie", 11.0).await;
}

/// Shared body of the axe-vs-shield rows: `kind` holds an iron axe whose
///   raw mob damage is `raw` (zombie 3 + 8, vindicator 5 + 8).
async fn axe_mob_disables_shield(b: &Backend, diff: Diff, kind: &str, raw: f32) {
    let v = arena(b, diff, &[(OFFHAND, "shield", 1)]).await;
    raise_shield(b, &v).await;
    let me = v.entity();
    let m = v.mark();
    summon_configured(b, &v, kind, MOB_POS, &armed("iron_axe", None)).await;
    b.until(&v, 200, "axe zombie attack blocked or landed", move |st| {
        let ev = &st.events[m..];
        !hits(ev, me).is_empty() || !sound_ticks(ev, "item.shield.block").is_empty()
    })
    .await;
    b.tick(2).await;
    let ev = v.events_since(m);
    let cd: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Cooldown { group, ticks } => Some((group.clone(), *ticks)),
            _ => None,
        })
        .collect();
    assert_eq!(
        cd,
        vec![("minecraft:shield".to_string(), 100)],
        "shield cooldown:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        sound_ticks(&ev, "item.shield.break").len(),
        1,
        "shield break sound"
    );
    assert_health(&v, 20.0, "axe hit on a raised shield");
    assert_eq!(
        slot_damage(&v, OFFHAND),
        Some(shield_wear(scaled(raw, diff))),
        "{kind} axe, shield on {}: {}",
        diff.name(),
        slot_show(&v, OFFHAND)
    );
    v.assert_healthy();
}

/// VANILLA: `world/entity/monster/illager/Vindicator.java`
///   `createAttributes`: ATTACK_DAMAGE 5.0; `registerGoals`:
///   `NearestAttackableTargetGoal(Player)` and `MeleeAttackGoal`; no
///   `doHurtTarget` override, so `Mob.doHurtTarget` deals ATTACK_DAMAGE with
///   the held item's modifiers: `Items.IRON_AXE` =
///   `axe(ToolMaterial.IRON, 6.0F, …)` → modifier 6 + IRON bonus 2 = 8
///   (`ToolMaterial.IRON`), total 13.0 as `mob_attack` (cause = direct = the
///   vindicator), scaled by `Player.hurtServer`: EASY min(7.5, 13) = 7.5,
///   NORMAL 13, HARD 19.5. Summoned with an NBT argument there is no
///   `finalizeSpawn`, so the configured axe is the only equipment and no
///   enchantment is rolled.
/// EXPECT: first DamageEvent (mob_attack, vindicator, vindicator); first
///   SetHealth 12.5 / 7.0 / 0.5.
/// DETECTS: vindicators ignoring their axe (5 → 7.0 / 5.0 / 12.5), the axe
///   counted with the player base (+1), unscaled mob damage.
/// LIMITS: SmolMC: armed summon (and `/difficulty`) MISSING.
async fn vindicator_axe(b: &Backend, diff: Diff) {
    let v = arena(b, diff, &[]).await;
    let me = v.entity();
    let m = v.mark();
    let vi = summon_configured(b, &v, "vindicator", MOB_POS, &armed("iron_axe", None)).await;
    assert_eq!(
        mainhand(&v, vi),
        "iron_axe",
        "PRECONDITION: the vindicator holds the iron axe"
    );
    first_hit(b, &v, m, 200, "vindicator hit").await;
    b.tick(1).await;
    let ev = v.events_since(m);
    assert_eq!(
        hits(&ev, me)
            .iter()
            .map(|h| (h.1, h.2, h.3))
            .take(1)
            .collect::<Vec<_>>(),
        vec![(dmg_type(&v, "mob_attack"), vi, vi)],
        "first hit:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        health_sequence(&ev).first().copied(),
        Some(health_after(20.0, scaled(13.0, diff))),
        "iron-axe vindicator hit on {}:\n{}",
        diff.name(),
        quiet(&ev)
    );
    v.assert_healthy();
}

dual! {
    /// Fire Aspect I: 3 accepted fire ticks, 15 → 12.
    fire_aspect_1_zombie_ignites_victim / stock_fire_aspect_1_zombie_ignites_victim => fire_aspect_zombie(1);
    /// Fire Aspect II: 7 accepted fire ticks, 15 → 8.
    fire_aspect_2_zombie_ignites_victim / stock_fire_aspect_2_zombie_ignites_victim => fire_aspect_zombie(2);
    /// Unarmed zombie: exact knockback motion after the travel step.
    zombie_knockback_motion_exact / stock_zombie_knockback_motion_exact => knockback_zombie(0);
    /// Knockback I sword.
    knockback_1_zombie_motion / stock_knockback_1_zombie_motion => knockback_zombie(1);
    /// Knockback II sword.
    knockback_2_zombie_motion / stock_knockback_2_zombie_motion => knockback_zombie(2);
    /// Iron sword never wears on mob hits.
    zombie_iron_sword_never_wears / stock_zombie_iron_sword_never_wears => mob_weapon_never_wears("iron_sword", 8.0);
    /// Iron axe never wears on mob hits.
    zombie_iron_axe_never_wears / stock_zombie_iron_axe_never_wears => mob_weapon_never_wears("iron_axe", 11.0);
    /// Blocked Fire Aspect hit does not ignite.
    fire_aspect_zombie_blocked_by_shield_no_fire / stock_fire_aspect_zombie_blocked_by_shield_no_fire => fire_aspect_blocked_by_shield();
    /// Axe zombie on NORMAL: wear 12.
    axe_zombie_disables_shield_normal_wear_12 / stock_axe_zombie_disables_shield_normal_wear_12 => axe_disables_shield(Diff::Normal);
    /// Axe zombie on HARD: wear 17.
    axe_zombie_disables_shield_hard_wear_17 / stock_axe_zombie_disables_shield_hard_wear_17 => axe_disables_shield(Diff::Hard);
    /// Iron-axe vindicator EASY: 13 → 7.5, health 12.5.
    vindicator_iron_axe_easy / stock_vindicator_iron_axe_easy => vindicator_axe(Diff::Easy);
    /// Iron-axe vindicator NORMAL: 13, health 7.
    vindicator_iron_axe_normal / stock_vindicator_iron_axe_normal => vindicator_axe(Diff::Normal);
    /// Iron-axe vindicator HARD: 19.5, health 0.5.
    vindicator_iron_axe_hard / stock_vindicator_iron_axe_hard => vindicator_axe(Diff::Hard);
    /// Iron-axe vindicator vs a raised shield on EASY: cooldown 100, wear floor(1 + 7.5) = 8.
    vindicator_axe_disables_shield_easy_wear_8 / stock_vindicator_axe_disables_shield_easy_wear_8 => axe_mob_disables_shield(Diff::Easy, "vindicator", 13.0);
}

// ---- Fire Aspect against fire-immune mobs (player attacker) -------------

use super::edge_enchant_support as ench;

/// VANILLA: `fire_aspect.json` → `Ignite.apply` → `igniteForSeconds(8)`
///   on the target regardless of immunity; the target's next `baseTick`
///   sees `fireImmune()` (`EntityTypes.BLAZE` / `WITHER_SKELETON`
///   `.fireImmune()`) and calls `clearFire()` before
///   `setSharedFlagOnFire(remainingFireTicks > 0)`, so the on-fire bit is
///   never set and no `on_fire` damage is dealt. Damage: diamond sword 7 at
///   full strength, no armour (blaze, wither skeleton: armour 0, max health
///   20) → 13.
/// EXPECT: health 13 after the hit; for 40 ticks no on-fire bit for the mob
///   and exactly one DamageEvent (player_attack) for it.
/// DETECTS: fire-immune mobs burning (or taking fire ticks) from Fire Aspect.
/// LIMITS: SmolMC cannot spawn a blaze or wither skeleton (MISSING fixture).
async fn fire_aspect_on_fire_immune(b: &Backend, kind: &'static str) {
    let ar = ench::arena(b, false, false).await;
    ench::arm(
        b,
        &ar,
        ench::kit("diamond_sword", &[("fire_aspect", 2)]),
        &[],
    )
    .await;
    let id = b.summon_mob(&ar.a, kind, B_POS).await;
    b.until(
        &ar.a,
        10,
        "PRECONDITION: mob tracked with health",
        move |st| {
            st.entities
                .get(&id)
                .is_some_and(|e| matches!(e.meta.get(&9), Some(MetaValue::Float(_))))
        },
    )
    .await;
    assert_eq!(
        tracked_health(&ar.a, id),
        Some(20.0),
        "PRECONDITION: fresh {kind}"
    );
    let m = ar.a.mark();
    ar.a.send_all(vec![out::attack(id), out::client_tick_end()]);
    b.quiet().await;
    b.tick(40).await;
    let ev = ar.a.events_since(m);
    assert_eq!(
        tracked_health(&ar.a, id),
        Some(13.0),
        "{kind} health after a Fire Aspect II diamond sword hit"
    );
    assert!(
        fire_flags(&ev, id).iter().all(|f| !f.1),
        "fire-immune {kind} shown burning: {:?}",
        fire_flags(&ev, id)
    );
    let types: Vec<i32> = damage_events(&ev, id).iter().map(|e| e.0).collect();
    assert_eq!(
        types,
        vec![player_attack_type(&ar.a)],
        "{kind}: only the melee DamageEvent (no on_fire):\n{}",
        quiet(&ev)
    );
    ar.a.assert_healthy();
}

dual! {
    /// Blaze: Fire Aspect does not burn it.
    fire_aspect_does_not_burn_blaze / stock_fire_aspect_does_not_burn_blaze => fire_aspect_on_fire_immune("blaze");
    /// Wither skeleton: Fire Aspect does not burn it.
    fire_aspect_does_not_burn_wither_skeleton / stock_fire_aspect_does_not_burn_wither_skeleton => fire_aspect_on_fire_immune("wither_skeleton");
}
