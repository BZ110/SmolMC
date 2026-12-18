//! Zombie melee against players, per difficulty (awaiting independent validation).
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `world/entity/monster/zombie/Zombie.java` `createAttributes`:
//!   ATTACK_DAMAGE 3.0, no ATTACK_KNOCKBACK (attribute default 0).
//!   `doHurtTarget` adds only a fire roll for burning, empty-handed zombies.
//! - `world/entity/Mob.java` `doHurtTarget`: damage = ATTACK_DAMAGE attribute
//!   (held-item modifiers included) → `EnchantmentHelper.modifyDamage` →
//!   `target.hurtServer(weapon.getDamageSource(this))`; an empty hand gives
//!   `LivingEntity.createDamageSource` = `mob_attack` with direct = cause =
//!   the zombie. On success: `causeExtraKnockback(getKnockback = 0 / 2)` (no
//!   effect), `hurtEnemy`, post-attack enchantment effects, `setLastHurtMob`.
//! - `world/entity/ai/goal/MeleeAttackGoal.java`: `start` sets
//!   `ticksUntilNextAttack = 0` and `setAggressive(true)`; `tick` decrements
//!   then `checkAndPerformAttack`: when in range and time is up,
//!   `resetAttackCooldown` (`adjustedTickDelay(20)` = 20 because
//!   `requiresUpdateEveryTick`), `swingForAttack(MAIN_HAND)` (a
//!   `ClientboundSwingAnimationPacket` to trackers), `doHurtTarget`.
//!   `canContinueToUse` is false for creative/spectator targets; `stop`
//!   clears the target and `setAggressive(false)`.
//! - `world/entity/player/Player.java` `hurtServer` (difficulty scaling,
//!   `mob_attack` is `when_caused_by_living_non_player`):
//!   3.0 → EASY 2.5, NORMAL 3.0, HARD 4.5.
//! - `world/entity/LivingEntity.java` `hurtServer` (damage window
//!   `damageCooldownTime > 10`, `applyItemBlocking`, `dealDefaultKnockback`
//!   with power 0.4000000059604645 away from the source position),
//!   `server/level/ServerPlayer.java` `tick` (decrements `damageCooldownTime`
//!   once per tick; players tick in the level entity list before mobs that
//!   were added later).
use super::edge_mobs_support::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Zombie spawn: 3 blocks in front of the victim, on the +x axis.
const ZOMBIE_POS: [f64; 3] = [3.5, 64.0, 0.5];
const PLAIN: &str = "{PersistenceRequired:1b}";

/// Summons a zombie and waits until it has hit the victim `n` times.
/// Returns (victim, zombie id, mark before the summon).
async fn zombie_hits(
    b: &Backend,
    diff: Diff,
    items: &[(usize, &str, i32)],
    nbt: Option<&str>,
    n: usize,
) -> (Client, i32, usize) {
    let v = arena(b, diff, items).await;
    let m = v.mark();
    let z = match nbt {
        None => summon(b, &v, "zombie", ZOMBIE_POS, PLAIN).await,
        Some(nbt) => summon_configured(b, &v, "zombie", ZOMBIE_POS, nbt).await,
    };
    if nbt.is_none() {
        assert_eq!(
            mainhand(&v, z),
            "air",
            "PRECONDITION: the zombie is unarmed"
        );
    }
    let me = v.entity();
    b.until(
        &v,
        200 + 20 * n as u64,
        "zombie melee hits on the victim",
        move |st| hits(&st.events[m..], me).len() >= n,
    )
    .await;
    (v, z, m)
}

/// VANILLA: see module doc. First hit of an unarmed zombie on an unarmoured
///   survival player: `mob_attack` (cause = direct = zombie, no source
///   position), preceded in the same tick by the zombie's swing, damage
///   3.0 scaled by `Player.hurtServer`.
/// EXPECT: exactly one DamageEvent (mob_attack, zombie, zombie); a
///   SwingAnimation from the zombie in the same tick; health 17.5 (EASY),
///   17.0 (NORMAL), 15.5 (HARD).
/// WHY: `20 - min(3/2 + 1, 3)`, `20 - 3`, `20 - 3·3/2`, all exact in float.
/// DETECTS: unscaled mob damage, PvP scaling rules applied to mobs, wrong
///   damage type or attribution, missing attack swing.
/// LIMITS: the zombie is summoned with NBT on stock (no `finalizeSpawn`
///   equipment roll); on SmolMC an empty main hand is checked instead.
async fn zombie_first_hit(b: &Backend, diff: Diff) {
    let (v, z, m) = zombie_hits(b, diff, &[], None, 1).await;
    b.tick(2).await;
    let ev = v.events_since(m);
    assert_health(
        &v,
        health_after(20.0, scaled(3.0, diff)),
        &format!("zombie first hit on {}", diff.name()),
    );
    let got = hits(&ev, v.entity());
    let mob_attack = dmg_type(&v, "mob_attack");
    assert_eq!(
        got.iter().map(|h| (h.1, h.2, h.3)).collect::<Vec<_>>(),
        vec![(mob_attack, z, z)],
        "DamageEvent(type, cause, direct):\n{}",
        quiet(&ev)
    );
    let hit_tick = got[0].0;
    assert!(
        swings(&ev).contains(&(z, hit_tick)),
        "vanilla swings (SwingAnimation zombie) in the hit tick {hit_tick}; swings {:?}",
        swings(&ev)
    );
    v.assert_healthy();
}

/// VANILLA: `MeleeAttackGoal.resetAttackCooldown` → 20 ticks; the victim's
///   damage window (`damageCooldownTime` 20, rejecting while > 10) has
///   expired by then, so the second hit deals full damage again.
/// EXPECT: the second DamageEvent arrives exactly 20 ticks after the first;
///   health 15.0 (EASY), 14.0 (NORMAL), 11.0 (HARD).
/// DETECTS: wrong melee interval, hits absorbed by the window, damage
///   accumulating differently on later hits.
/// LIMITS: the victim does not move (the harness client does not apply
///   knockback), so the zombie stays in reach and in line of sight.
async fn zombie_second_hit_after_20_ticks(b: &Backend, diff: Diff) {
    let (v, z, m) = zombie_hits(b, diff, &[], None, 2).await;
    b.tick(2).await;
    let ev = v.events_since(m);
    // Every DamageEvent here is from the zombie (nothing else can hurt the
    // victim); attribution is asserted by `zombie_first_hit`.
    let got = hits(&ev, v.entity());
    let _ = z;
    assert_eq!(
        got[1].0 - got[0].0,
        20,
        "ticks between zombie hits:\n{}",
        quiet(&ev)
    );
    let d = scaled(3.0, diff);
    assert_health(
        &v,
        health_after(health_after(20.0, d), d),
        &format!("two zombie hits on {}", diff.name()),
    );
    v.assert_healthy();
}

/// VANILLA: `LivingEntity.hurtServer` → `dealDefaultKnockback` (power
///   0.4000000059604645 from the zombie's position) and `markHurt`;
///   `ServerEntity.sendChanges` sends a ClientboundSetEntityMotionPacket for a
///   `hurtMarked` player to the player itself (`broadcastAndSend`).
/// EXPECT: a SetEntityMotion for the victim within 2 ticks of the hit.
/// DETECTS: mob melee without knockback.
/// LIMITS: the motion value is not asserted: it is `old/2 − 0.4·u`, and the
///   stock witness showed a non-zero server-side `old` for a stationary
///   victim (open question in the area doc).
async fn zombie_knockback_sent(b: &Backend) {
    let (v, _, m) = zombie_hits(b, Diff::Easy, &[], None, 1).await;
    b.tick(2).await;
    let ev = v.events_since(m);
    let hit_tick = hits(&ev, v.entity())[0].0;
    let me = v.entity();
    let mo: Vec<(u64, [f64; 3])> = ev
        .iter()
        .filter(|e| e.tick >= hit_tick && e.tick <= hit_tick + 2)
        .filter_map(|e| match e.pkt {
            Cb::EntityMotion { id, vel } if id == me => Some((e.tick, vel)),
            _ => None,
        })
        .collect();
    assert!(
        !mo.is_empty(),
        "no SetEntityMotion for the victim within 2 ticks of the zombie hit at {hit_tick}:\n{}",
        quiet(&ev)
    );
    v.assert_healthy();
}

/// VANILLA: `MeleeAttackGoal.canContinueToUse` returns false for a creative
///   target; `GoalSelector.tick` (every tick or every other tick, see
///   `Mob.serverAiStep`) then calls `stop` → `setTarget(null)`,
///   `setAggressive(false)`. `NearestAttackableTargetGoal` cannot reacquire
///   it (`Player.canBeSeenAsEnemy` is false while `abilities.invulnerable`).
///   `ZombieAttackGoal.tick` raises the arms (`setAggressive(true)`) only
///   while `ticksUntilNextAttack < 10`, i.e. from 11 ticks after a hit, and
///   lowers them right after each hit.
/// EXPECT: 12 ticks after its first hit the zombie is aggressive (Mob flags
///   bit 4); after the switch to creative (8 ticks before the next attack
///   would be due) the zombie never swings or hits again in the next 60
///   ticks (health unchanged) and the bit is clear within 3 ticks.
/// DETECTS: mobs continuing to attack (or swing at) creative players, stale
///   aggression state.
/// LIMITS: the switch happens 12 ticks after a hit, so the next attack
///   (8 ticks away) cannot fire before the goal stops (≤ 2 ticks).
async fn zombie_stops_after_creative(b: &Backend) {
    let (v, z, _) = zombie_hits(b, Diff::Easy, &[], None, 1).await;
    b.tick(12).await;
    let flags_attacking = mob_flags(&v, z);
    let after_hit = health(&v);
    set_mode(b, &v, "creative", 1).await;
    let m2 = v.mark();
    b.tick(3).await;
    let flags_after = mob_flags(&v, z);
    b.tick(60).await;
    let ev = v.events_since(m2);
    assert_eq!(
        swings(&ev).iter().filter(|s| s.0 == z).count(),
        0,
        "zombie swung at a creative player:\n{}",
        quiet(&ev)
    );
    assert!(
        hits(&ev, v.entity()).is_empty(),
        "creative victim hit:\n{}",
        quiet(&ev)
    );
    assert_health(&v, after_hit, "creative victim");
    assert_ne!(
        flags_attacking & MOB_FLAG_AGGRESSIVE,
        0,
        "zombie must raise its arms (Mob flags {flags_attacking:#x}) 12 ticks after its hit"
    );
    assert_eq!(
        flags_after & MOB_FLAG_AGGRESSIVE,
        0,
        "zombie still aggressive 3 ticks after its target became creative (flags {flags_after:#x})"
    );
    v.assert_healthy();
}

/// VANILLA: `Mob.doHurtTarget` reads the ATTACK_DAMAGE attribute including
///   the main-hand modifier (`ToolMaterial.createSwordAttributes`: iron sword
///   3 + 2 = +5 → 8.0), then `EnchantmentHelper.modifyDamage` (Sharpness V:
///   `enchantment/sharpness.json` linear 1 + 0.5·4 = +3 → 11.0). The held
///   item's damage source is still `mob_attack` (no DAMAGE_TYPE component).
/// EXPECT: first hit: iron sword 15.0 (EASY, min(5, 8)), 12.0 (NORMAL),
///   8.0 (HARD, 12); Sharpness V iron sword on NORMAL 9.0.
/// DETECTS: mobs ignoring held weapons or their enchantments, or scaling the
///   item bonus differently from the base damage.
/// LIMITS: SmolMC cannot spawn an armed zombie (MISSING fixture).
async fn armed_zombie_first_hit(b: &Backend, diff: Diff, nbt: &str, raw: f32) {
    let (v, z, m) = zombie_hits(b, diff, &[], Some(nbt), 1).await;
    b.tick(2).await;
    assert_eq!(
        mainhand(&v, z),
        "iron_sword",
        "PRECONDITION: zombie holds the iron sword"
    );
    let ev = v.events_since(m);
    let got = hits(&ev, v.entity());
    assert_eq!(
        (got[0].1, got[0].2, got[0].3),
        (dmg_type(&v, "mob_attack"), z, z),
        "armed zombie DamageEvent"
    );
    assert_health(
        &v,
        health_after(20.0, scaled(raw, diff)),
        &format!("armed zombie ({nbt}) on {}", diff.name()),
    );
    v.assert_healthy();
}
const IRON_SWORD: &str =
    "{PersistenceRequired:1b,equipment:{mainhand:{id:\"minecraft:iron_sword\",count:1}}}";
const SHARP_SWORD: &str = "{PersistenceRequired:1b,equipment:{mainhand:{id:\"minecraft:iron_sword\",count:1,components:{\"minecraft:enchantments\":{\"minecraft:sharpness\":5}}}}}";

/// VANILLA: shield (`Items.SHIELD` BlocksAttacks: 90° full reduction,
///   `ItemDamageFunction(3, 1, 1)`) raised towards the zombie. The damage
///   that reaches `applyItemBlocking` is already difficulty-scaled
///   (`Player.hurtServer` runs first), so the wear is
///   EASY 2.5 < 3 → 0, NORMAL floor(1 + 3) = 4, HARD floor(1 + 4.5) = 5.
///   A fully blocked hit plays item.shield.block and sends no DamageEvent.
/// EXPECT: block sound, no DamageEvent, health 20, shield damage 0 / 4 / 5.
/// DETECTS: shields ignoring mob melee, wear from the unscaled damage, the
///   threshold applied before scaling.
async fn zombie_vs_shield(b: &Backend, diff: Diff) {
    let v = arena(b, diff, &[(OFFHAND, "shield", 1)]).await;
    raise_shield(b, &v).await;
    let m = v.mark();
    let z = summon(b, &v, "zombie", ZOMBIE_POS, PLAIN).await;
    let me = v.entity();
    b.until(&v, 200, "zombie attack blocked or landed", move |st| {
        let ev = &st.events[m..];
        !hits(ev, me).is_empty() || !sound_ticks(ev, "item.shield.block").is_empty()
    })
    .await;
    b.tick(2).await;
    let ev = v.events_since(m);
    assert!(
        hits(&ev, me).is_empty(),
        "zombie hit went through the shield:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        sound_ticks(&ev, "item.shield.block").len(),
        1,
        "one block sound"
    );
    assert_health(&v, 20.0, "shield-blocked zombie hit");
    // `LivingEntity.actuallyHurt`: `fullyBlocked` skips
    // `dealDefaultKnockback` (LivingEntity.java:1324-1328).
    assert!(
        !ev.iter()
            .any(|e| matches!(&e.pkt, Cb::EntityMotion { id, .. } if *id == me)),
        "a fully blocked zombie hit must not knock the victim back:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        slot_damage(&v, OFFHAND),
        Some(shield_wear(scaled(3.0, diff))),
        "shield after blocking a zombie on {}: {}",
        diff.name(),
        slot_show(&v, OFFHAND)
    );
    let _ = z;
    v.assert_healthy();
}

/// VANILLA: a zombie holding an iron axe (`Item.Properties.axe` →
///   `Weapon(2, disableBlockingForSeconds 5)`; damage 3 + 8 = 11, EASY
///   min(6.5, 11) = 6.5). `LivingEntity.getSecondsToDisableBlocking` = 5
///   because the axe is the zombie's active item; `Player.blockUsingItem` →
///   `BlocksAttacks.disable`: cooldown round(5·1·20) = 100 on the shield,
///   `stopUsingItem`, item.shield.break. Wear floor(1 + 6.5) = 7 is applied
///   first by `hurtBlockingItem`.
/// EXPECT: Cooldown("minecraft:shield", 100), shield damage 7, health 20,
///   one item.shield.break sound.
/// DETECTS: mob axes not disabling shields, wrong cooldown or wear.
/// LIMITS: SmolMC cannot spawn an armed zombie (MISSING fixture).
async fn axe_zombie_disables_shield(b: &Backend) {
    let v = arena(b, Diff::Easy, &[(OFFHAND, "shield", 1)]).await;
    raise_shield(b, &v).await;
    let m = v.mark();
    let z = summon_configured(
        b,
        &v,
        "zombie",
        ZOMBIE_POS,
        "{PersistenceRequired:1b,equipment:{mainhand:{id:\"minecraft:iron_axe\",count:1}}}",
    )
    .await;
    let me = v.entity();
    b.until(&v, 200, "axe zombie attack blocked or landed", move |st| {
        let ev = &st.events[m..];
        !hits(ev, me).is_empty() || !sound_ticks(ev, "item.shield.block").is_empty()
    })
    .await;
    b.tick(2).await;
    assert_eq!(
        mainhand(&v, z),
        "iron_axe",
        "PRECONDITION: zombie holds the iron axe"
    );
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
        Some(7),
        "shield: {}",
        slot_show(&v, OFFHAND)
    );
    v.assert_healthy();
}

dual! {
    /// EASY: 17.5.
    zombie_first_hit_easy / stock_zombie_first_hit_easy => zombie_first_hit(Diff::Easy);
    /// NORMAL: 17.0.
    zombie_first_hit_normal / stock_zombie_first_hit_normal => zombie_first_hit(Diff::Normal);
    /// HARD: 15.5.
    zombie_first_hit_hard / stock_zombie_first_hit_hard => zombie_first_hit(Diff::Hard);
    /// EASY: 15.0 after two hits 20 ticks apart.
    zombie_second_hit_after_20_ticks_easy / stock_zombie_second_hit_after_20_ticks_easy => zombie_second_hit_after_20_ticks(Diff::Easy);
    /// NORMAL: 14.0.
    zombie_second_hit_after_20_ticks_normal / stock_zombie_second_hit_after_20_ticks_normal => zombie_second_hit_after_20_ticks(Diff::Normal);
    /// HARD: 11.0.
    zombie_second_hit_after_20_ticks_hard / stock_zombie_second_hit_after_20_ticks_hard => zombie_second_hit_after_20_ticks(Diff::Hard);
    /// Knockback motion is sent to the victim.
    zombie_hit_sends_knockback_motion / stock_zombie_hit_sends_knockback_motion => zombie_knockback_sent();
    /// Creative target ends the attack.
    zombie_stops_attacking_after_target_turns_creative / stock_zombie_stops_attacking_after_target_turns_creative => zombie_stops_after_creative();
    /// Iron sword EASY: 15.0.
    iron_sword_zombie_first_hit_easy / stock_iron_sword_zombie_first_hit_easy => armed_zombie_first_hit(Diff::Easy, IRON_SWORD, 8.0);
    /// Iron sword NORMAL: 12.0.
    iron_sword_zombie_first_hit_normal / stock_iron_sword_zombie_first_hit_normal => armed_zombie_first_hit(Diff::Normal, IRON_SWORD, 8.0);
    /// Iron sword HARD: 8.0.
    iron_sword_zombie_first_hit_hard / stock_iron_sword_zombie_first_hit_hard => armed_zombie_first_hit(Diff::Hard, IRON_SWORD, 8.0);
    /// Sharpness V iron sword NORMAL: 9.0.
    sharpness_v_sword_zombie_first_hit_normal / stock_sharpness_v_sword_zombie_first_hit_normal => armed_zombie_first_hit(Diff::Normal, SHARP_SWORD, 11.0);
    /// Shield wear 0 on EASY.
    shield_blocks_zombie_easy_no_wear / stock_shield_blocks_zombie_easy_no_wear => zombie_vs_shield(Diff::Easy);
    /// Shield wear 4 on NORMAL.
    shield_blocks_zombie_normal_wear_4 / stock_shield_blocks_zombie_normal_wear_4 => zombie_vs_shield(Diff::Normal);
    /// Shield wear 5 on HARD.
    shield_blocks_zombie_hard_wear_5 / stock_shield_blocks_zombie_hard_wear_5 => zombie_vs_shield(Diff::Hard);
    /// Axe zombie disables the shield.
    axe_zombie_disables_raised_shield_easy / stock_axe_zombie_disables_raised_shield_easy => axe_zombie_disables_shield();
}

// ---- Shared damage window between mob melee and player attacks ----------

/// Striker B stands 2 blocks behind the victim (both face +x, towards the
/// zombie), so the zombie's nearest target is A.
const STRIKER_POS: [f64; 3] = [-1.5, 64.0, 0.5];

/// A is hit by a zombie (EASY), then B attacks A `k` ticks after the tick
/// of the zombie hit. Returns the fight and A's health right after the
/// zombie hit.
async fn zombie_then_player(k: u64, weapon: Option<&str>) -> (Fight, f32, usize) {
    let w: Vec<(usize, &str, i32)> = weapon.map(|w| vec![(HOTBAR0, w, 1)]).unwrap_or_default();
    let f = fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &[]),
        at(STRIKER_POS, YAW_POS_X, &w),
        None,
    )
    .await;
    // `Conflict`: control is already enabled for this service.
    let _ = f.s.service.enable_control();
    f.s.fixture_time(18_000, true).await;
    let m = f.a.mark();
    let z = f.s.fixture_mob("zombie", ZOMBIE_POS).await;
    let me = f.a.entity();
    // Only the zombie can hurt A here (B has not attacked yet).
    f.s.until(&f.a, 200, "zombie hits A", move |st| {
        !hits(&st.events[m..], me).is_empty()
    })
    .await;
    let _ = z;
    let after_zombie = health(&f.a);
    assert!(after_zombie < 20.0, "PRECONDITION: the zombie hit landed");
    f.s.tick(k).await;
    let mb = f.b.mark();
    f.b.send(out::attack(me));
    f.s.tick(2).await;
    (f, after_zombie, mb)
}

/// VANILLA: the window is per victim, not per attacker: the zombie hit sets
///   `lastHurt` = its scaled damage L and `damageCooldownTime` = 20 in the
///   zombie's entity tick T. A (added to the entity list first) already
///   ticked in T, so a packet handled `k` ticks later sees 20 − k:
///   k = 9 → 11 > 10 (window), k = 10 → 10 (no window). In the window a
///   stronger hit deals only `damage − lastHurt`; an equal or weaker one is
///   rejected (`return false`, PLAYER_ATTACK_NODAMAGE for the attacker).
/// EXPECT: diamond sword (7.0, PvP: never scaled) 9 ticks after the zombie
///   hit → health = H − (7 − L); 10 ticks after → H − 7; fist (1.0 ≤ L) 9
///   ticks after → H unchanged, where H is A's health after the zombie hit
///   and L = 20 − H (2.5 on EASY).
/// DETECTS: separate windows per attacker or per damage type, window
///   started at the wrong tick, mob hits not recording `lastHurt`.
/// LIMITS: SmolMC only: on stock players tick in real time while mobs are
///   frozen, so `k` cannot be pinned (see `pvp_support`).
#[tokio::test(start_paused = true)]
async fn sword_9_ticks_after_zombie_hit_deals_difference() {
    let (f, h, _) = zombie_then_player(9, Some("diamond_sword")).await;
    assert_health(
        &f.a,
        h - (7.0 - (20.0 - h)),
        "sword inside the window opened by the zombie",
    );
    f.a.assert_healthy();
}
/// See `sword_9_ticks_after_zombie_hit_deals_difference`.
#[tokio::test(start_paused = true)]
async fn sword_10_ticks_after_zombie_hit_deals_full() {
    let (f, h, _) = zombie_then_player(10, Some("diamond_sword")).await;
    assert_health(&f.a, h - 7.0, "sword after the window opened by the zombie");
    f.a.assert_healthy();
}
/// See `sword_9_ticks_after_zombie_hit_deals_difference`.
#[tokio::test(start_paused = true)]
async fn fist_9_ticks_after_zombie_hit_rejected() {
    let (f, h, mb) = zombie_then_player(9, None).await;
    assert_health(&f.a, h, "fist inside the window opened by the zombie");
    assert!(
        has_sound(&f.b.events_since(mb), "entity.player.attack.nodamage"),
        "rejected hit plays nodamage to the attacker; sounds {:?}",
        sound_names(&f.b.events_since(mb))
    );
    f.a.assert_healthy();
}
