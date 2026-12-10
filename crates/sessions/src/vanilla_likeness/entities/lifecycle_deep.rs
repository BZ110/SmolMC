//! Deep lifecycle tests: baby growth, feeding acceleration, age lock, despawn
//! invariants (penned negative + WATER_AMBIENT fish), XP orb lifetime, the
//! residual damage window (`damageCooldownTime`/`lastHurt`), and burn ticks.
//!
//! Status: Awaiting validation.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/entity/AgeableMob.java`: `BABY_START_AGE = -24000` (32, 260-262); `aiStep`
//!   increments age once per server tick when `canAgeUp()` (196-223); `setAge` flips
//!   `DATA_BABY_ID` (index 16) on sign crossing (145-154); `AGE_LOCKED` is the second
//!   AgeableMob accessor (31, index 17 by define order: Entity 8 + LivingEntity 7 +
//!   Mob 1 accessors precede it); golden dandelion gate (69-81), `setAgeLockedData`
//!   resets age and sets `ageLockParticleTimer = 40` (83-87); HAPPY_VILLAGER at
//!   `forcedAgeTimer % 4 == 0` then decrement (201-207, timer set to 40 in `ageUp`,
//!   128-133); PAUSE_MOB_GROWTH/RESET_MOB_GROWTH at `% 2 == 0` then decrement (229-243);
//!   `getSpeedUpSecondsWhenFeeding = (int)((float)(ticksUntilAdult / 20) * 0.1F)` (277-279);
//!   `Age` NBT read in `readAdditionalSaveData` (176-184).
//! - `world/entity/animal/Animal.java`: `mobInteract` food path — baby: `usePlayerItem` +
//!   `ageUp(getSpeedUpSecondsWhenFeeding(-age), true)` (144-174); breeding spawns the
//!   offspring via `spawnChildFromBreeding` → `setBaby(true)` (215-224).
//! - `world/entity/Mob.java`: `checkDespawn` (754-780): instant branch
//!   `!isPersistent && distSqr > despawnDistance² && removeWhenFarAway` → discard; random
//!   branch `noActionTime > 600 && nextInt(800) == 0 && distSqr > noDespawnDistance²`;
//!   else-branch resets `noActionTime` when `distSqr < noDespawnDistance²`.
//! - `world/entity/MobCategory.java`: `WATER_AMBIENT(..., 64)` despawnDistance (8);
//!   `noDespawnDistance = 32` (16).
//! - `world/entity/animal/fish/AbstractFish.java`: `removeWhenFarAway = !fromBucket && !hasCustomName` (55-57).
//! - `world/entity/EntityTypes.java`: `COD` is `MobCategory.WATER_AMBIENT` (194);
//!   `EXPERIENCE_ORB` `clientTrackingRange(6)` (221).
//! - `world/entity/ExperienceOrb.java`: `LIFETIME = 6000` (34); `++age; age >= 6000 → discard`
//!   (153-156); `followNearbyPlayer` magnet `getNearestPlayer(this, 8.0)` (166-176).
//! - `world/entity/LivingEntity.java`: `hurtServer` residual window (1291-1310):
//!   `(float)damageCooldownTime > 10 && !BYPASSES_COOLDOWN` → `damage <= lastHurt` returns
//!   false (nothing broadcast); else `actuallyHurt(damage - lastHurt)` with
//!   `tookFullDamage = false`; the full branch sets `lastHurt = damage`,
//!   `damageCooldownTime = 20`. `broadcastDamageEvent` + knockback only under
//!   `tookFullDamage` (1311-1330). Cooldown decrements once per tick for non-players
//!   (472-474).
//! - `unz/data/minecraft/tags/damage_type/bypasses_cooldown.json`: `"values": []` (empty).
//! - `world/entity/player/Player.java`: attack damage = ATTACK_DAMAGE attribute
//!   (`1.0 + 6.0` for a diamond sword: Player.java:210 base, Items.java:1322
//!   `sword(ToolMaterial.DIAMOND, 3.0F, -2.4F)` + ToolMaterial.java:26 DIAMOND bonus 3.0,
//!   ADD_VALUE modifier ToolMaterial.java:50-52) scaled by `baseDamageScaleFactor =
//!   0.2 + s²·0.8` (1167-1171) with `s = clamp((ticker+0.5)/delay)` (1801-1803),
//!   `delay = 20/attack_speed` (1790-1792); attack_speed default 4.0 (Attributes.java:16)
//!   minus the sword's 2.4 → 12.5 ticks; ticker increments per tick (Player.java:267) and
//!   resets on EVERY attack attempt via `onAttack` (928, 1815-1822).
//! - `world/damagesource/CombatRules.java`: `getDamageAfterAbsorb` (20-46):
//!   `toughness = 2 + toughnessAttr/4`; `realArmor = clamp(armor - dmg/toughness, armor*0.2, 20)`;
//!   `damage *= 1 - realArmor/25`. Zombie ARMOR = 2.0 (`world/entity/monster/zombie/Zombie.java:137`),
//!   toughness default 0 → a full 7.0 hit deals `7 × (1 - 0.4/25) = 6.888`.
//!   `player_attack` is NOT in `unz/data/minecraft/tags/damage_type/bypasses_armor.json`;
//!   an unenchanted sword leaves the fraction unchanged
//!   (`world/item/enchantment/EnchantmentHelper.java` `modifyArmorEffectiveness`).
//! - `world/entity/Entity.java`: burn ticks (582-591): `remainingFireTicks > 0 && !fireImmune`
//!   → at `% 20 == 0 && !isInLava` `hurtServer(damageSources().onFire(), 1.0F)`, then decrement
//!   by 1 every tick; `Fire` short NBT read in `load` (2342). `world/damagesource/DamageSources.java:52,100`
//!   (`onFire` → `DamageTypes.ON_FIRE`). Cow has no armor modifier and `on_fire` is in
//!   `bypasses_armor.json`, so each tick of fire deals exactly 1.0.
//! - `server/commands/SummonCommand.java`: `/summon <type> <pos> <nbt>` loads the entity from
//!   NBT via `EntityType.loadEntityRecursive` → `entity.load(input)` (47-78), which is where
//!   `Age`/`Fire` are parsed.

use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_sb as sb};

/// Walks the client to `target` in ≤4-block steps, one tick each (pattern from
/// `mobs_deep.rs`).
async fn walk_to(s: &Server, client: &Client, target: [f64; 3]) {
    let start = client.position();
    let dx = target[0] - start[0];
    let dy = target[1] - start[1];
    let dz = target[2] - start[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    let steps = (dist / 4.0).ceil().max(1.0) as usize;
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let p = [start[0] + dx * t, start[1] + dy * t, start[2] + dz * t];
        {
            client.st().position = Some(p);
        }
        client.send_all(vec![out::move_pos(p, true), out::client_tick_end()]);
        s.tick(1).await;
    }
}

/// Advances ticks until `s.now() >= target`, bounded by `max` iterations.
async fn advance_to(s: &Server, target: u64, max: u64) {
    for _ in 0..max {
        if s.now() >= target {
            return;
        }
        s.tick(1).await;
    }
}

fn damage_type_id(c: &Client, entry: &str) -> i32 {
    c.st()
        .registry_index("minecraft:damage_type", entry)
        .unwrap_or_else(|| panic!("synced minecraft:damage_type registry missing {entry}"))
}

/// Last value of a BOOLEAN synched-data index for `target` in `ev` (newest first).
fn entity_meta_bool(ev: &[Event], target: i32, idx: u8) -> Option<bool> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == target => {
            values.iter().find_map(|(k, v)| match (k, v) {
                (k, MetaValue::Bool(b)) if *k == idx => Some(*b),
                _ => None,
            })
        }
        _ => None,
    })
}

/// All FLOAT health (index 9) updates for `target` in `ev`, oldest first.
fn health_updates(ev: &[Event], target: i32) -> Vec<f32> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == target => {
                values.iter().find_map(|(k, v)| match (k, v) {
                    (9, MetaValue::Float(h)) => Some(*h),
                    _ => None,
                })
            }
            _ => None,
        })
        .collect()
}

/// Count of `DamageEvent` packets for victim `target` with damage type `ty`.
fn count_damage_events(ev: &[Event], target: i32, ty: i32) -> usize {
    ev.iter()
        .filter(|e| {
            matches!(
                &e.pkt,
                Cb::DamageEvent { id, source_type, .. } if *id == target && *source_type == ty
            )
        })
        .count()
}

fn count_particles(ev: &[Event], name: &str) -> usize {
    ev.iter()
        .filter(|e| matches!(&e.pkt, Cb::Particles { particle, .. } if particle.name() == name))
        .count()
}

/// Summons `kind` at `pos` through operator `/summon` with an NBT compound
/// (`SummonCommand.java:47-50`: type + pos + nbt). Returns (entity id, AddEntity tick).
async fn summon_nbt(s: &Server, op: &Client, kind: &str, pos: [f64; 3], nbt: &str) -> (i32, u64) {
    let want_kind = vanilla::entity_type(kind);
    let mark = op.mark();
    let cmd = format!(
        "summon minecraft:{kind} {} {} {} {nbt}",
        pos[0], pos[1], pos[2]
    );
    s.command_feedback(op, &cmd, "commands.summon.success[", 5)
        .await;
    s.tick(2).await;
    op.events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == want_kind => Some((id, e.tick)),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!("`/summon minecraft:{kind} … {nbt}` succeeded without AddEntity for {kind}")
        })
}

/// `creative_slot_named` from `mobs_deep.rs`: a creative-slot packet carrying an item
/// with a `custom_name` component (NBT TAG_String payload).
fn creative_slot_named(slot: i16, item: &str, name: &str) -> Vec<u8> {
    let mut payload = Wr::default();
    payload.u8(8); // NBT TAG_String
    payload.raw(&(name.len() as u16).to_be_bytes());
    payload.raw(name.as_bytes());

    let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
    w.i16(slot)
        .varint(1)
        .varint(vanilla::item_id(item))
        .varint(1)
        .varint(0)
        .varint(vanilla::component_id("custom_name"))
        .varint(payload.0.len() as i32)
        .raw(&payload.0);
    w.finish()
}

/// Re-syncs the player next to `target` when knockback/pursuit drifted them out of attack
/// range, so a melee assertion cannot pass vacuously on a silently dropped attack packet.
/// Vanilla reach: eye → target AABB ≤ entity_interaction_range (3.0) + 3.0 buffer with no
/// hitbox margin for a swordless ATTACK_RANGE component (`Player.java:1990-1992`,
/// `AttackRange.java:41-44,96-107`, `Attributes.java:24`). Panics if the target is still
/// unreachable after one re-sync walk (fixture drift, not a vanilla result).
async fn ensure_reach(s: &Server, a: &Client, target: i32) {
    let dist = |z: [f64; 3], p: [f64; 3]| ((z[0] - p[0]).powi(2) + (z[2] - p[2]).powi(2)).sqrt();
    for attempt in 0..2 {
        let (zpos, ppos) = {
            let st = a.st();
            (st.entities.get(&target).map(|e| e.pos), st.position)
        };
        let (Some(z), Some(p)) = (zpos, ppos) else {
            panic!("ensure_reach: target #{target} or player position missing (fixture drift)");
        };
        if dist(z, p) <= 4.0 {
            return;
        }
        if attempt == 1 {
            panic!(
                "ensure_reach: target #{target} still {} blocks away after re-sync — \
                 the attack would be out of range and the assertion vacuous (fixture drift)",
                dist(z, p)
            );
        }
        walk_to(s, a, [z[0], p[1], z[2]]).await;
    }
}

// ============================================================================
// 1. Baby growth (`AgeableMob.aiStep` age increment)
// ============================================================================

/// VANILLA: `world/entity/AgeableMob.java:32,260-262` (`BABY_START_AGE = -24000`),
///   `aiStep` (196-223): once per server tick, `canAgeUp()` (baby && !ageLocked) does
///   `++age; setAge(age)`; `setAge` (145-154) flips `DATA_BABY_ID` (index 16) to false
///   when the age crosses from negative to >= 0. The calf is created through the vanilla
///   save-data path: `/summon minecraft:cow … {Age:-24000}` → `EntityType.loadEntityRecursive`
///   → `Entity.load` → `AgeableMob.readAdditionalSaveData` (`AgeableMob.java:176-184`,
///   `setAge(input.getIntOr("Age", 0))`). Breeding was the alternative trigger, but cow
///   breeding currently spawns no offspring in this tree (the pre-existing
///   `mobs_deep::breeding_two_cows_with_wheat_spawns_baby_xp_and_sets_6000_tick_cooldown`
///   fails the same way), so the summon path isolates growth from that defect.
/// EXPECT: the summoned calf shows index 16 = true; it is still baby at t0+23998 and
///   adult (index 16 false) by t0+24002, where t0 is the AddEntity tick.
/// WHY: ±2 ticks around 24000 absorbs first-tick ambiguity (the entity may be added
///   mid-forEach, so its first age increment can land one tick before/after the client's
///   AddEntity stamp); 23998 < 24000 <= 24002 brackets the crossing for either alignment.
/// DETECTS: missing per-tick age increment, wrong BABY_START_AGE, index-16 never flipping,
///   or `Age` NBT ignored at summon (then the calf is an adult from the start and the
///   first assertion fails).
#[tokio::test(start_paused = true)]
async fn baby_cow_grows_to_adult_after_24000_ticks() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("CowGrowth").await;
    s.grant_operator(&a).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let (baby_id, t0) = summon_nbt(&s, &a, "cow", [2.5, 64.0, 0.5], "{Age:-24000}").await;

    let ev_early = a.events_since(0);
    assert_eq!(
        entity_meta_bool(&ev_early, baby_id, 16),
        Some(true),
        "vanilla: /summon cow {{Age:-24000}} loads Age via AgeableMob.readAdditionalSaveData \
         (AgeableMob.java:179) and setAge flips DATA_BABY_ID (index 16) to true (AgeableMob.java:150); \
         the calf must be flagged baby right after AddEntity at tick {t0}:\n{}",
        fmt_events(&ev_early)
    );

    // Still baby just before the 24000-tick crossing.
    advance_to(&s, t0 + 23998, 24100).await;
    let ev_23998 = a.events_since(0);
    assert_eq!(
        entity_meta_bool(&ev_23998, baby_id, 16),
        Some(true),
        "vanilla: age starts at -24000 and increments once per tick (AgeableMob.java:212-214), \
         so at t0+23998 the calf is still baby (index 16 true):\n{}",
        fmt_events(&ev_23998)
    );

    // Adult just after the crossing.
    advance_to(&s, t0 + 24002, 24100).await;
    let ev_24002 = a.events_since(0);
    assert_eq!(
        entity_meta_bool(&ev_24002, baby_id, 16),
        Some(false),
        "vanilla: after 24000 age increments the calf reaches age 0 and setAge flips \
         DATA_BABY_ID (index 16) to false (AgeableMob.java:145-154); by t0+24002 it must be adult:\n{}",
        fmt_events(&ev_24002)
    );

    a.assert_healthy();
}

// ============================================================================
// 2. Feeding acceleration + HAPPY_VILLAGER particles
// ============================================================================

/// VANILLA: `world/entity/animal/Animal.java:163-168`: feeding a baby (`canAgeUp()`) its
///   food (`wheat`, `unz/data/minecraft/tags/item/cow_food.json`) consumes one item and
///   calls `ageUp(getSpeedUpSecondsWhenFeeding(-age), true)`; the formula
///   `(int)((float)(ticksUntilAdult / 20) * 0.1F)` (`AgeableMob.java:277-279`) maps
///   24000 remaining ticks to 120 seconds = +2400 ticks, leaving age -21600 (still baby);
///   `ageUp(_, forced=true)` sets `forcedAgeTimer = 40` (`AgeableMob.java:128-133`) and
///   `aiStep` emits one HAPPY_VILLAGER particle per tick while `forcedAgeTimer % 4 == 0`,
///   decrementing after each check (`AgeableMob.java:201-207`): timers 40,36,…,4 emit —
///   exactly 10 particles over the next 40 server ticks.
/// EXPECT: feeding a freshly summoned calf ({Age:-24000}) wheat consumes exactly 1 wheat,
///   emits exactly 10 `happy_villager` Cb::Particles within 45 ticks, and index 16 stays
///   true (the calf is still baby: -24000 + 2400 = -21600 < 0).
/// DETECTS: missing feeding acceleration, wrong particle cadence/count, premature
///   adulthood from feeding, or wheat not consumed.
#[tokio::test(start_paused = true)]
async fn feeding_baby_cow_wheat_emits_10_happy_villager_particles_and_accelerates_growth() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("CalfFeeder").await;
    s.grant_operator(&a).await;
    s.fixture_inventory(&a, &[(36, "wheat", 8)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let (baby_id, _t0) = summon_nbt(&s, &a, "cow", [2.5, 64.0, 0.5], "{Age:-24000}").await;
    assert_eq!(
        entity_meta_bool(&a.events_since(0), baby_id, 16),
        Some(true),
        "setup gate: the summoned calf must be flagged baby (index 16) before feeding"
    );

    let before = a.st().inventory[36].count;
    let m_feed = a.mark();
    a.send(out::interact(baby_id, 0, [0.0, 0.4, 0.0], false));
    s.tick(45).await;
    let ev = a.events_since(m_feed);

    assert_eq!(
        a.st().inventory[36].count,
        before - 1,
        "vanilla: Animal.mobInteract calls usePlayerItem before ageUp (Animal.java:164-165); \
         feeding the calf must consume exactly 1 wheat"
    );

    let happy = count_particles(&ev, "happy_villager");
    assert_eq!(
        happy,
        10,
        "vanilla: forcedAgeTimer=40 emits HAPPY_VILLAGER at %4==0 then decrements \
         (AgeableMob.java:201-207) — timers 40,36,…,4 give exactly 10 particles over 40 ticks; \
         got {happy} within 45 ticks:\n{}",
        fmt_events(&ev)
    );

    assert_eq!(
        entity_meta_bool(&ev, baby_id, 16),
        Some(true),
        "vanilla: ageUp(+120s) leaves age -21600 (AgeableMob.java:116-139,277-279); \
         the calf must still be baby (index 16 true) after feeding:\n{}",
        fmt_events(&ev)
    );

    a.assert_healthy();
}

// ============================================================================
// 3. Age lock (golden dandelion)
// ============================================================================

/// VANILLA: `world/entity/AgeableMob.java:66-99`: `mobInteract` with GOLDEN_DANDELION on a
///   baby whose `ageLockParticleTimer == 0` and which is not in
///   `#minecraft:cannot_be_age_locked` (`unz/data/minecraft/tags/entity_type/cannot_be_age_locked.json`
///   lists only zombie_horse, skeleton_horse, villager — cows qualify) calls
///   `setAgeLockedData` (83-87): toggles AGE_LOCKED (index 17), resets age to -24000 and
///   sets `ageLockParticleTimer = 40`; the item is consumed (91). `makeAgeLockedParticle`
///   (229-243) then emits one PAUSE_MOB_GROWTH particle per tick while `% 2 == 0`,
///   decrementing after each check: timers 40,38,…,2 emit — exactly 20 particles.
/// EXPECT: golden dandelion on a freshly summoned calf consumes 1 item, sets index 17 true,
///   emits exactly 20 `pause_mob_growth` Cb::Particles within 45 ticks, and the calf stays
///   baby (index 16 true; age reset to -24000).
/// DETECTS: missing golden-dandelion interaction, wrong AGE_LOCKED index, wrong particle
///   cadence/count, or growth continuing while locked.
#[tokio::test(start_paused = true)]
async fn golden_dandelion_on_baby_cow_locks_age_and_emits_20_pause_particles() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("AgeLocker").await;
    s.grant_operator(&a).await;
    s.fixture_inventory(&a, &[(36, "golden_dandelion", 4)])
        .await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let (baby_id, _t0) = summon_nbt(&s, &a, "cow", [2.5, 64.0, 0.5], "{Age:-24000}").await;
    assert_eq!(
        entity_meta_bool(&a.events_since(0), baby_id, 16),
        Some(true),
        "setup gate: the summoned calf must be flagged baby (index 16) before age locking"
    );

    let before = a.st().inventory[36].count;
    let m_lock = a.mark();
    a.send(out::interact(baby_id, 0, [0.0, 0.4, 0.0], false));
    s.tick(45).await;
    let ev = a.events_since(m_lock);

    assert_eq!(
        a.st().inventory[36].count,
        before - 1,
        "vanilla: AgeableMob.setAgeLocked consumes the dandelion (AgeableMob.java:91)"
    );

    assert_eq!(
        entity_meta_bool(&ev, baby_id, 17),
        Some(true),
        "vanilla: setAgeLockedData toggles AGE_LOCKED (index 17) to true (AgeableMob.java:83-87,156-158):\n{}",
        fmt_events(&ev)
    );

    let pause = count_particles(&ev, "pause_mob_growth");
    assert_eq!(
        pause,
        20,
        "vanilla: ageLockParticleTimer=40 emits PAUSE_MOB_GROWTH at %2==0 then decrements \
         (AgeableMob.java:229-243) — timers 40,38,…,2 give exactly 20 particles over 40 ticks; \
         got {pause} within 45 ticks:\n{}",
        fmt_events(&ev)
    );

    assert_eq!(
        entity_meta_bool(&ev, baby_id, 16),
        Some(true),
        "vanilla: setAgeLockedData resets age to BABY_START_AGE=-24000 (AgeableMob.java:85); \
         the calf must still be baby (index 16 true):\n{}",
        fmt_events(&ev)
    );

    a.assert_healthy();
}

// ============================================================================
// 4. Despawn invariants
// ============================================================================

/// VANILLA: `world/entity/Mob.java:754-780` (`checkDespawn`): the instant branch needs
///   `distSqr > despawnDistance²` (128² for MONSTER, `MobCategory.java:8`) and the random
///   branch needs `noActionTime > 600 && nextInt(800) == 0 && distSqr > noDespawnDistance²`
///   (`noDespawnDistance = 32`, `MobCategory.java:16`); while `distSqr < 32²` the else-branch
///   resets `noActionTime` every tick (776). A zombie walled into a stone pen with the
///   player ~4 blocks away can satisfy neither distance condition, for any seed and any
///   duration.
/// EXPECT: after ≥5000 ticks no `RemoveEntities` for the penned zombie arrives.
/// WHY: deterministic negative — every vanilla branch is gated on distances that the pen
///   fixture makes impossible, so the expected outcome holds for all seeds.
/// DETECTS: an always-despawn implementation, or despawn ignoring the distance gates.
#[tokio::test(start_paused = true)]
async fn zombie_penned_near_player_never_despawns_over_5000_ticks() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("PenWatcher").await;
    s.fixture_time(18_000, true).await;
    a.move_to([4.5, 64.0, 0.5], true);
    s.tick(1).await;

    // Stone pen: ring of |x|==2 or |z|==2 columns, y 64..=66, around the zombie spot.
    for x in -2i32..=2 {
        for z in -2i32..=2 {
            if x.abs() == 2 || z.abs() == 2 {
                for y in 0..3 {
                    s.fixture_block([x, 64 + y, z], "stone", &[]).await;
                }
            }
        }
    }

    let zid = s.fixture_mob("zombie", [0.5, 64.0, 0.5]).await;
    s.tick(2).await;
    assert!(
        a.st().entities.contains_key(&zid),
        "setup gate: the penned zombie must be tracked"
    );

    let mark = a.mark();
    s.tick(5000).await;
    let ev = a.events_since(mark);

    let removed = ev.iter().any(|e| {
        matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&zid))
            || matches!(&e.pkt, Cb::EntityEvent { id, event: 3 } if *id == zid)
    });
    assert!(
        !removed,
        "vanilla: with the player ~4 blocks away (distSqr < 32² = noDespawnDistance², \
         Mob.java:773-777) and far below the 128² instant-despawn distance (Mob.java:764-767), \
         a penned zombie must never be discarded over 5000 ticks:\n{}",
        fmt_events(&ev)
    );

    a.assert_healthy();
}

/// VANILLA: `world/entity/MobCategory.java:8`: WATER_AMBIENT (the COD category,
///   `EntityTypes.java:194`) has `despawnDistance = 64`; `Mob.checkDespawn` instant branch
///   (`Mob.java:763-768`) discards when `!isPersistent && distSqr > 64² && removeWhenFarAway`;
///   `world/entity/animal/fish/AbstractFish.java:55-57`: `removeWhenFarAway = !fromBucket
///   && !hasCustomName`, so an unnamed cod beyond 64 blocks despawns while a named one does not.
/// EXPECT: an unnamed cod summoned at [0.5, 64, 0.5] is gone after the player walks to
///   [70.5, 64, 0.5] (>64 blocks) and back; a second cod named with a name tag survives the
///   same trip. Despawning is distance-only here — the fish is never hurt, so flee behaviour
///   cannot interfere.
/// DETECTS: wrong WATER_AMBIENT despawn distance (e.g. reusing 128), or ignoring the
///   custom-name persistence check.
#[tokio::test(start_paused = true)]
async fn unnamed_cod_despawns_beyond_64_blocks_but_named_persists() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("FishWatcher").await;
    s.grant_operator(&a).await;
    s.fixture_game_mode(&a, 1).await;
    a.move_to([2.5, 64.0, 0.5], true);
    s.tick(1).await;

    let cod_kind = vanilla::entity_type("cod");

    // Unnamed cod: summoned through the vanilla command path (SummonCommand.java:47-50).
    let mark = a.mark();
    s.command_feedback(
        &a,
        "summon minecraft:cod 0.5 64.0 0.5",
        "commands.summon.success[",
        5,
    )
    .await;
    s.tick(2).await;
    let cod1 = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == cod_kind => Some(id),
            _ => None,
        })
        .expect("`/summon minecraft:cod` succeeded without AddEntity for cod");
    assert!(
        a.st().entities.contains_key(&cod1),
        "setup gate: cod tracked near player"
    );

    walk_to(&s, &a, [70.5, 64.0, 0.5]).await;
    s.tick(5).await;
    walk_to(&s, &a, [2.5, 64.0, 0.5]).await;
    s.tick(5).await;

    assert!(
        !a.st().entities.contains_key(&cod1),
        "vanilla: an unnamed cod (AbstractFish.removeWhenFarAway == true) beyond the \
         WATER_AMBIENT despawnDistance of 64 blocks (MobCategory.java:8, Mob.java:763-768) \
         must be discarded and not reappear on return"
    );

    // Named cod: same trip must not remove it.
    let mark2 = a.mark();
    s.command_feedback(
        &a,
        "summon minecraft:cod -2.5 64.0 0.5",
        "commands.summon.success[",
        5,
    )
    .await;
    s.tick(2).await;
    let cod2 = a
        .events_since(mark2)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == cod_kind => Some(id),
            _ => None,
        })
        .expect("`/summon minecraft:cod` (second) succeeded without AddEntity for cod");

    // Name it: creative-slot name_tag with a custom_name component, then interact
    // (NameTagItem path; pattern proven by mobs_deep's named-hostile test).
    a.send(creative_slot_named(36, "name_tag", "PersistentCod"));
    s.tick(2).await;
    a.send(out::interact(cod2, 0, [0.0, 1.0, 0.0], false));
    s.tick(3).await;

    walk_to(&s, &a, [70.5, 64.0, 0.5]).await;
    s.tick(5).await;
    walk_to(&s, &a, [-2.5, 64.0, 0.5]).await;
    s.tick(10).await;

    assert!(
        a.st().entities.contains_key(&cod2),
        "vanilla: AbstractFish.removeWhenFarAway returns false for a named fish \
         (AbstractFish.java:55-57), so the named cod must persist beyond 64 blocks"
    );

    a.assert_healthy();
}

// ============================================================================
// 5. XP orb lifetime
// ============================================================================

/// VANILLA: `world/entity/ExperienceOrb.java:34,153-156`: every tick does `++age` and
///   `age >= LIFETIME (6000)` discards the orb; `followNearbyPlayer` (166-176) only pulls
///   an orb toward a player within `getNearestPlayer(this, 8.0)` — 8 blocks. An orb spawned
///   12 blocks away and never approached is neither attracted nor picked up, so its only
///   possible end is the lifetime discard.
/// EXPECT: RemoveEntities for the orb between t0+5995 and t0+6010 (t0 = AddEntity tick);
///   still tracked at t0+5995.
/// WHY: the ±window absorbs first-tick ambiguity (the orb may start ageing one tick before
///   or after the client's AddEntity stamp); vanilla discards on the 6000th age increment.
/// DETECTS: missing lifetime discard, wrong LIFETIME, or orbs being collected/despawned early.
#[tokio::test(start_paused = true)]
async fn experience_orb_discards_after_6000_ticks_when_not_approached() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("OrbWatcher").await;
    s.grant_operator(&a).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    // 12 blocks away: outside the 8-block magnet radius (ExperienceOrb.java:168), well
    // inside clientTrackingRange(6) chunks (EntityTypes.java:221). The player never moves.
    let orb_kind = vanilla::entity_type("experience_orb");
    let mark = a.mark();
    s.command_feedback(
        &a,
        "summon minecraft:experience_orb 12.5 64.0 0.5",
        "commands.summon.success[",
        5,
    )
    .await;
    s.tick(2).await;
    let (orb_id, t0) = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == orb_kind => Some((id, e.tick)),
            _ => None,
        })
        .expect("`/summon minecraft:experience_orb` succeeded without AddEntity for the orb");
    assert!(
        a.st().entities.contains_key(&orb_id),
        "setup gate: the XP orb must be tracked after summon"
    );

    advance_to(&s, t0 + 5995, 6100).await;
    assert!(
        a.st().entities.contains_key(&orb_id),
        "vanilla: ExperienceOrb discards at age >= 6000 (ExperienceOrb.java:153-156); \
         the orb must still exist at t0+5995 (now {})",
        s.now()
    );

    advance_to(&s, t0 + 6010, 100).await;
    let ev = a.events_since(mark);
    assert!(
        !a.st().entities.contains_key(&orb_id),
        "vanilla: the untouched orb must be discarded by t0+6010 (LIFETIME = 6000, \
         ExperienceOrb.java:34,153-156); now {}:\n{}",
        s.now(),
        fmt_events(&ev)
    );

    a.assert_healthy();
}

// ============================================================================
// 6. Residual damage window (damageCooldownTime / lastHurt)
// ============================================================================

/// VANILLA: `world/entity/LivingEntity.java:1291-1310` (`hurtServer`): while
///   `(float)damageCooldownTime > 10` and the type is not in the EMPTY
///   `bypasses_cooldown` tag (`unz/data/minecraft/tags/damage_type/bypasses_cooldown.json`),
///   a hit with `damage <= lastHurt` returns false — no health change, and because
///   `broadcastDamageEvent`/knockback only run under `tookFullDamage` (1311-1330), no
///   DamageEvent either; the cooldown decrements once per tick for non-players (472-474).
///   Damage amounts: a fully charged diamond sword hit deals ATTACK_DAMAGE = 1.0 (player
///   base, Player.java:210) + 6.0 (sword modifier, Items.java:1322 + ToolMaterial.java:26)
///   = 7.0 before armor; the zombie's ARMOR 2.0 (Zombie.java:137) with toughness 0 gives
///   `realArmor = clamp(2 - 7/2, 0.4, 20) = 0.4` → `damage = 7 × (1 - 0.4/25) = 6.888`
///   (`world/damagesource/CombatRules.java:20-46`; player_attack is not in bypasses_armor,
///   and an unenchanted sword leaves the fraction unchanged). Charge state matters for the
///   FINAL hit only: `baseDamageScaleFactor = 0.2 + s²·0.8` (Player.java:1167-1171) with
///   `s = (ticker+0.5)/12.5` (delay = 20/(4.0-2.4), Player.java:1790-1792, Attributes.java:16);
///   every attack attempt resets the ticker via `onAttack` (Player.java:928,1815-1822), and
///   suppressed hits still deal ≤ 7.0 ≤ lastHurt so they stay suppressed at any charge.
/// EXPECT: hit 1 at T (fully charged): health 20 → 13.112 (±0.01 for f32 wire rounding of
///   6.888) + exactly 1 DamageEvent(player_attack). Hits sent at ~T+4 and ~T+6 (server-side
///   processing lands by T+9 under either in-tick ordering): fully suppressed — no index-9
///   update, no DamageEvent. Hit at ≥T+23 (ticker recharged ≥13 ticks after the last attempt,
///   cooldown expired at T+20): health → 6.224 (±0.01) + exactly 1 DamageEvent.
///   Total: 2 DamageEvents, index-9 trajectory [13.112, 6.224].
/// WHY: the suppression boundary itself (cooldown exactly 10 at T+10) depends on whether the
///   per-tick decrement runs before or after hurt checks in one tick, so hits 2/3 are sent
///   with ≥2 ticks of margin; any hit *processed* by T+9 is suppressed under both orderings.
/// DETECTS: missing invulnerability window, suppression that still broadcasts health or
///   DamageEvents, cooldown never expiring, or armor/charge math diverging from vanilla.
#[tokio::test(start_paused = true)]
async fn zombie_damage_cooldown_suppresses_identical_hits_within_10_ticks() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("CooldownTester").await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    s.fixture_time(18_000, true).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let zid = s.fixture_mob("zombie", [2.5, 64.0, 0.5]).await;
    s.tick(2).await;

    // Charge the attack ticker: delay is 12.5 ticks, so ≥13 idle ticks guarantee s = 1.
    s.tick(14).await;

    let player_attack = damage_type_id(&a, "minecraft:player_attack");
    let mark = a.mark();

    // Hit 1 at T (full charge): 7.0 raw → 6.888 after armor → health 13.112 + DamageEvent.
    a.send(out::attack(zid));
    s.settle().await;
    s.tick(3).await;
    let ev1 = a.events_since(mark);
    let h1 = health_updates(&ev1, zid);
    assert_eq!(
        h1.len(),
        1,
        "vanilla: the first fully charged hit must produce exactly one index-9 health update:\n{}",
        fmt_events(&ev1)
    );
    assert!(
        (h1[0] - 13.112).abs() <= 0.01,
        "vanilla: 20 HP zombie minus 7×(1-0.4/25)=6.888 armor-reduced damage = 13.112 \
         (CombatRules.java:20-46, Zombie.java:137); got {}",
        h1[0]
    );
    assert_eq!(
        count_damage_events(&ev1, zid, player_attack),
        1,
        "vanilla: broadcastDamageEvent runs under tookFullDamage (LivingEntity.java:1311-1325):\n{}",
        fmt_events(&ev1)
    );
    let t_hit = ev1
        .iter()
        .find(|e| {
            matches!(
                &e.pkt,
                Cb::DamageEvent { id, source_type, .. } if *id == zid && *source_type == player_attack
            )
        })
        .map(|e| e.tick)
        .expect("DamageEvent tick anchor");

    // Hit 2 sent at ~T+4 (processed by T+5..6, cooldown ≈ 14-15 > 10): damage ≤ lastHurt=7.0
    // at any charge level → suppressed. Re-sync next to the zombie first so the attack
    // cannot be silently dropped by the range check (which would pass vacuously).
    advance_to(&s, t_hit + 4, 20).await;
    ensure_reach(&s, &a, zid).await;
    let m2 = a.mark();
    a.send(out::attack(zid));
    s.settle().await;
    s.tick(1).await;
    let ev2 = a.events_since(m2);
    assert!(
        health_updates(&ev2, zid).is_empty(),
        "vanilla: damage <= lastHurt returns false before any health change (LivingEntity.java:1296-1299):\n{}",
        fmt_events(&ev2)
    );
    assert_eq!(
        count_damage_events(&ev2, zid, player_attack),
        0,
        "vanilla: a suppressed hit broadcasts no DamageEvent (tookFullDamage stays false, \
         LivingEntity.java:1311-1325):\n{}",
        fmt_events(&ev2)
    );

    // Hit 3 sent at ~T+6 (processed by T+7..8 at the latest, cooldown ≥ 12 > 10): suppressed.
    advance_to(&s, t_hit + 6, 20).await;
    ensure_reach(&s, &a, zid).await;
    let m3 = a.mark();
    a.send(out::attack(zid));
    s.settle().await;
    s.tick(1).await;
    let ev3 = a.events_since(m3);
    assert!(
        health_updates(&ev3, zid).is_empty(),
        "vanilla: near the end of the window (cooldown still > 10) the hit must be suppressed:\n{}",
        fmt_events(&ev3)
    );
    assert_eq!(
        count_damage_events(&ev3, zid, player_attack),
        0,
        "vanilla: no DamageEvent for a suppressed hit near the window edge:\n{}",
        fmt_events(&ev3)
    );

    // Hit 4 at ≥T+23: the ticker was reset by the last attempt's onAttack (Player.java:928),
    // so ≥13 more ticks restore full charge; the cooldown (set to 20 at T, decremented per
    // tick) expired at T+20. Full 7.0 raw → 6.888 → health 6.224 + DamageEvent.
    advance_to(&s, t_hit + 23, 40).await;
    ensure_reach(&s, &a, zid).await;
    let m4 = a.mark();
    a.send(out::attack(zid));
    s.settle().await;
    s.tick(3).await;
    let ev4 = a.events_since(m4);
    let h4 = health_updates(&ev4, zid);
    assert_eq!(
        h4.len(),
        1,
        "vanilla: once the cooldown expires the hit lands in full — exactly one index-9 update:\n{}",
        fmt_events(&ev4)
    );
    assert!(
        (h4[0] - 6.224).abs() <= 0.01,
        "vanilla: 13.112 - 6.888 = 6.224 after the second full armor-reduced hit; got {}",
        h4[0]
    );
    assert_eq!(
        count_damage_events(&ev4, zid, player_attack),
        1,
        "vanilla: the expired-cooldown hit broadcasts DamageEvent(player_attack):\n{}",
        fmt_events(&ev4)
    );

    // Whole-window invariants: exactly two health updates and two DamageEvents.
    let all = a.events_since(mark);
    let traj = health_updates(&all, zid);
    assert_eq!(
        traj.len(),
        2,
        "vanilla: only the two full-damage hits may change index-9 health; got {traj:?}:\n{}",
        fmt_events(&all)
    );
    assert_eq!(
        count_damage_events(&all, zid, player_attack),
        2,
        "vanilla: exactly two DamageEvents (the suppressed hits broadcast nothing):\n{}",
        fmt_events(&all)
    );

    a.assert_healthy();
}

// ============================================================================
// 7. Burn ticks (`Entity.baseTick` fire damage)
// ============================================================================

/// VANILLA: `world/entity/Entity.java:582-591` (`baseTick`): while
///   `remainingFireTicks > 0` and not fire immune, at `remainingFireTicks % 20 == 0` (and
///   not in lava) the entity takes `hurtServer(damageSources().onFire(), 1.0F)`, then the
///   counter decrements by 1 every tick. `Fire:160` therefore damages at remaining =
///   160,140,…,20 — exactly 8 hits of 1.0 (cow has no armor and `on_fire` is in
///   `unz/data/minecraft/tags/damage_type/bypasses_armor.json`) — leaving health 10 → 2,
///   with the fire out after ~160 ticks. The 20-tick spacing also keeps every hit outside
///   the residual damage window (cooldown ≤ 1 by the next hit, LivingEntity.java:472-474),
///   so all 8 are full hits with DamageEvents. The Fire value enters through the vanilla
///   save-data path: `Entity.load` reads `getShortOr("Fire", 0)` (Entity.java:2342) via
///   `/summon … {Fire:160}` (`SummonCommand.java:47-50`).
/// EXPECT: exactly 8 DamageEvents with source `minecraft:on_fire` for the cow, ~20-tick
///   spacing, final health 2.0, and no further damage after the fire expires.
/// DETECTS: Fire NBT ignored at summon (then zero events and health stays 10.0 — the
///   AddEntity/flag stream shows whether the fire state ever existed), missing burn-tick
///   logic, wrong spacing/damage, or fire damage leaking into the invulnerability window.
#[tokio::test(start_paused = true)]
async fn cow_summoned_with_fire_nbt_burns_for_8_ticks_of_damage() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("BurnTester").await;
    s.grant_operator(&a).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let on_fire = damage_type_id(&a, "minecraft:on_fire");
    let mark = a.mark();

    let (cid, _t0) = summon_nbt(&s, &a, "cow", [2.5, 64.0, 0.5], "{Fire:160}").await;
    assert!(
        a.st().entities.contains_key(&cid),
        "setup gate: the summoned cow must be tracked"
    );

    // 8 hits span remaining=160..20 → ~140 ticks; watch 170 to also see the fire end.
    s.tick(170).await;
    let ev = a.events_since(mark);

    let fires: Vec<&Event> = ev
        .iter()
        .filter(|e| {
            matches!(
                &e.pkt,
                Cb::DamageEvent { id, source_type, .. } if *id == cid && *source_type == on_fire
            )
        })
        .collect();

    assert_eq!(
        fires.len(),
        8,
        "vanilla: Fire:160 damages at remaining%20==0 → remaining 160,140,…,20 = exactly \
         8 on_fire hits of 1.0 (Entity.java:582-591); got {} — if 0, either the summon \
         ignored the Fire NBT (Entity.java:2342) or burn ticks are not implemented:\n{}",
        fires.len(),
        fmt_events(&ev)
    );

    // Spacing: consecutive hits ~20 ticks apart (allow ±2 for tick-boundary alignment).
    for w in fires.windows(2) {
        let gap = w[1].tick as i64 - w[0].tick as i64;
        assert!(
            (18..=22).contains(&gap),
            "vanilla: burn hits fire every 20 ticks (Entity.java:586-590); gap {gap} between \
             ticks {} and {}:\n{}",
            w[0].tick,
            w[1].tick,
            fmt_events(&ev)
        );
    }

    let healths = health_updates(&ev, cid);
    assert!(
        healths.iter().any(|h| (*h - 2.0).abs() <= 0.001),
        "vanilla: 8 hits of 1.0 leave the 10 HP cow at 2.0 (Entity.java:586-589); \
         health updates {healths:?}:\n{}",
        fmt_events(&ev)
    );

    // Fire ends: no on_fire damage after the 8th hit (~first + 140 ticks).
    let fires_after_window = fires
        .iter()
        .filter(|e| e.tick as i64 > fires[0].tick as i64 + 145)
        .count();
    assert_eq!(
        fires_after_window, 0,
        "vanilla: after remainingFireTicks reaches 0 the burn stops (Entity.java:582-591)"
    );

    a.assert_healthy();
}
