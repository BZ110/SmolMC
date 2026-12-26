//! Deep vanilla 26.3 parity tests for mob despawning, breeding & growth,
//! sheep dyeing/shearing, wolf taming/sitting/combat, golem construction,
//! slime & magma cube splitting, and hostile mob special effects & weaknesses.
//!
//! Status: Awaiting validation.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/entity/Mob.java`: `checkDespawn` (754-779), `aiStep` / `burnUndead` /
//!   `isSunBurnTick` (506-568); `world/entity/MobCategory.java` (`despawnDistance = 128`).
//! - `world/entity/animal/Animal.java`: `PARENT_AGE_AFTER_BREEDING = 6000` (47),
//!   `removeWhenFarAway` (132-134), `mobInteract` (144-174), `setInLove` (`EntityEvent(18)`,
//!   182-189), `spawnChildFromBreeding` / `finalizeSpawnChildFromBreeding` (215-242).
//! - `world/entity/AgeableMob.java`: `DATA_BABY_ID` (30, index 16), `AGE_LOCKED` (31, index 17).
//! - `world/entity/ai/goal/BreedGoal.java` (54-60).
//! - `world/entity/animal/cow/AbstractCow.java` (`COW_FOOD`), `pig/Pig.java` (`PIG_FOOD`),
//!   `chicken/Chicken.java` (`CHICKEN_FOOD`); `data/minecraft/tags/item/{cow,pig,chicken}_food.json`.
//! - `world/entity/animal/sheep/Sheep.java`: `DATA_WOOL_ID` (64, index 18), `mobInteract`
//!   (145-166), `shear` (169-187), `getColor`/`setColor` (223-230).
//! - `world/item/DyeItem.java` (20-35) & `world/item/DyeColor.java` (`RED = 14`, 33).
//! - `world/entity/TamableAnimal.java`: `DATA_FLAGS_ID` (42, index 18; bit 0x01 sitting,
//!   bit 0x04 tame), `DATA_OWNERUUID_ID` (43, index 19), `tame` (178-185).
//! - `world/entity/animal/wolf/Wolf.java`: `applyTamingSideEffects` (420-428, max health 40),
//!   `mobInteract` / `tryToTame` (441-507, `EntityEvent(7)` tame / `EntityEvent(6)` smoke).
//! - `world/level/block/CarvedPumpkinBlock.java`: `trySpawnGolem` (61-97),
//!   `clearPatternBlocks` (129-139), `getOrCreateSnowGolemFull` (170-176),
//!   `getOrCreateIronGolemFull` (186-192).
//! - `world/entity/monster/cubemob/AbstractCubeMob.java`: `ID_SIZE` (44, index 18),
//!   `readAdditionalSaveData` (110-114, `Size` NBT 0-indexed), `remove` (191-221);
//!   `Slime.java`, `MagmaCube.java`.
//! - `world/entity/monster/zombie/Husk.java`: `isSunSensitive` (41-43), `doHurtTarget`
//!   (66-76, `HUNGER`, `140 * (int)effectiveDifficulty`); `world/DifficultyInstance.java`.
//! - `world/entity/monster/skeleton/Stray.java`: `getArrow` (58-66, `SLOWNESS` 600t).
//! - `world/entity/monster/skeleton/Bogged.java`: `getArrow` (114-122, `POISON` 100t).
//! - `world/entity/monster/skeleton/WitherSkeleton.java`: `doHurtTarget` (92-104, `WITHER` 200t).
//! - `world/entity/monster/Blaze.java`: `isSensitiveToWater` (106-108);
//!   `world/entity/projectile/throwableitemprojectile/Snowball.java`: `onHitEntity` (58-64, 3 dmg).
//! - `world/entity/monster/Enderman.java`: `isSensitiveToWater` (234-236), `hurtServer`
//!   (367-404, projectile teleport); `LivingEntity.java:3358-3360` (`drown()`, 1.0F).
//! - `world/entity/monster/spider/Spider.java`: `SpiderTargetGoal.canUse` (213-225, `br >= 0.5F`).
//! - `world/entity/monster/Phantom.java` + `data/minecraft/tags/entity_type/burn_in_daylight.json`.
//! - `world/entity/monster/Creeper.java`: `DATA_IS_POWERED` (49, index 17), `explodeCreeper`
//!   (237-250, radius `3.0` vs `6.0`).
//! - `world/entity/monster/zombie/Zombie.java` (`DATA_DROWNED_CONVERSION_ID` index 18, 84,
//!   `drowningTracker` 600 + 300 ticks, 104-108) & `world/entity/ConversionTracker.java` (44-68).
//! - `world/entity/EntityTypes.java`: `.fireImmune()` on `BLAZE` (177), `MAGMA_CUBE` (256),
//!   `WITHER_SKELETON` (345).

use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_sb as sb};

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

fn has_sound(ev: &[Event], name: &str) -> bool {
    let full = format!("minecraft:{name}");
    let id = vanilla::sound(name);
    ev.iter().any(|e| match &e.pkt {
        Cb::Sound { sound, inline, .. } | Cb::SoundEntity { sound, inline, .. } => {
            *sound == id || inline.as_deref() == Some(full.as_str())
        }
        _ => false,
    })
}

fn damage_type_id(c: &Client, entry: &str) -> i32 {
    c.st()
        .registry_index("minecraft:damage_type", entry)
        .unwrap_or_else(|| panic!("synced minecraft:damage_type registry missing {entry}"))
}

fn has_damage_type(c: &Client, ev: &[Event], victim: i32, entry: &str) -> bool {
    let want = damage_type_id(c, entry);
    ev.iter().any(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == victim && source_type == want))
}

fn has_entity_event(ev: &[Event], target: i32, code: i8) -> bool {
    ev.iter()
        .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event } if id == target && event == code))
}

fn entity_health(c: &Client, id: i32) -> Option<f32> {
    match c.st().entities.get(&id)?.meta.get(&9)? {
        MetaValue::Float(h) => Some(*h),
        _ => None,
    }
}

fn entity_flags(c: &Client, id: i32) -> Option<i8> {
    match c.st().entities.get(&id)?.meta.get(&0)? {
        MetaValue::Byte(b) => Some(*b),
        _ => None,
    }
}

fn entity_meta_byte(ev: &[Event], target: i32, idx: u8) -> Option<i8> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == target => {
            values.iter().find_map(|(k, v)| match (k, v) {
                (k, MetaValue::Byte(b)) if *k == idx => Some(*b),
                _ => None,
            })
        }
        _ => None,
    })
}

fn entity_meta_int(ev: &[Event], target: i32, idx: u8) -> Option<i32> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == target => {
            values.iter().find_map(|(k, v)| match (k, v) {
                (k, MetaValue::Int(n)) if *k == idx => Some(*n),
                _ => None,
            })
        }
        _ => None,
    })
}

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

/// Summons a mob with explicit NBT via operator `/summon` (`SummonCommand.java:89`).
async fn summon_nbt(s: &Server, op: &Client, kind: &str, pos: [f64; 3], nbt: &str) -> i32 {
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
            Cb::AddEntity { id, kind, .. } if kind == want_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("`/summon {kind}` succeeded without AddEntity for {kind}"))
}

/// Feeds `bone`s to `wid` (1/3 chance per bone; 32 tries has failure probability < 2.3e-6)
/// until `TamableAnimal.DATA_FLAGS_ID` (index 18) sets bit `0x04` (tame).
async fn tame_wolf(s: &Server, a: &Client, wid: i32) -> Vec<Event> {
    s.fixture_inventory(a, &[(36, "bone", 64)]).await;
    let mark = a.mark();
    let mut tamed = false;
    for _ in 0..32 {
        a.send(out::interact(wid, 0, [0.0, 0.5, 0.0], false));
        s.settle().await;
        s.tick(2).await;
        let flags = a
            .st()
            .entities
            .get(&wid)
            .and_then(|e| match e.meta.get(&18) {
                Some(MetaValue::Byte(b)) => Some(*b),
                _ => None,
            })
            .unwrap_or(0);
        if flags & 0x04 != 0 {
            tamed = true;
            break;
        }
    }
    let ev = a.events_since(mark);
    assert!(
        tamed,
        "feeding up to 32 bones to wolf #{wid} must set TamableAnimal DATA_FLAGS_ID (index 18) bit 0x04:\n{}",
        fmt_events(&ev)
    );
    ev
}

// ============================================================================
// 1. Despawn Rules (`Mob.checkDespawn`)
// ============================================================================

/// VANILLA: `world/entity/Mob.java:754-768` (`checkDespawn`): for `MONSTER`
/// (`MobCategory.java:8`, `despawnDistance = 128`), when `!isPersistent &&
/// distSqr > 128*128 && removeWhenFarAway`, the mob calls `this.discard()` immediately.
/// EXPECT: spawning a `zombie` at `[0.5, 64, 0.5]`, walking the sole player past 128 blocks
///   (`[135.5, 64, 0.5]`), and walking back shows the `zombie` has been discarded and does
///   not reappear.
/// DETECTS: hostile mobs failing to despawn past 128 blocks.
#[tokio::test(start_paused = true)]
async fn hostile_zombie_instantly_despawns_beyond_128_blocks() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("DespawnHostile").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_time(18_000, true).await;
    a.move_to([2.5, 64.0, 0.5], true);
    s.tick(1).await;

    let zid = s.fixture_mob("zombie", [0.5, 64.0, 0.5]).await;
    s.tick(2).await;
    assert!(
        a.st().entities.contains_key(&zid),
        "zombie must be tracked near player"
    );

    walk_to(&s, &a, [135.5, 64.0, 0.5]).await;
    s.tick(5).await;
    walk_to(&s, &a, [2.5, 64.0, 0.5]).await;
    s.tick(5).await;

    assert!(
        !a.st().entities.contains_key(&zid),
        "unnamed hostile zombie must despawn beyond 128 blocks and not reappear on return"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/Mob.java:755-756` (`checkDespawn`):
/// `if (this.level().getDifficulty() == Difficulty.PEACEFUL && !this.getType().isAllowedInPeaceful())
/// this.discard();`.
/// EXPECT: switching difficulty to `peaceful` (id `0`) via operator `/difficulty peaceful`
///   immediately discards a live `zombie` (`RemoveEntities`) while keeping a passive `cow` alive.
/// DETECTS: hostile mobs surviving on Peaceful difficulty, or peaceful discarding passive animals.
#[tokio::test(start_paused = true)]
async fn peaceful_difficulty_discards_hostile_zombie_but_keeps_cow() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("PeacefulOp").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_time(18_000, true).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let zid = s.fixture_mob("zombie", [2.5, 64.0, 0.5]).await;
    let cid = s.fixture_mob("cow", [-2.5, 64.0, 0.5]).await;
    s.tick(2).await;

    let mark = a.mark();
    s.set_difficulty(&a, "peaceful", 0).await;
    s.tick(3).await;
    let ev = a.events_since(mark);

    assert!(
        !a.st().entities.contains_key(&zid),
        "zombie must be discarded in Peaceful difficulty:\n{}",
        fmt_events(&ev)
    );
    assert!(
        a.st().entities.contains_key(&cid),
        "passive cow must survive Peaceful difficulty"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/Animal.java:132-134` (`removeWhenFarAway` returns `false`):
/// passive animals never despawn by distance in `Mob.checkDespawn`.
/// EXPECT: a `cow` at `[0.5, 64, 0.5]` remains alive and re-tracks after the player walks
///   to `[135.5, 64, 0.5]` (> 128 blocks) and returns.
/// DETECTS: despawning passive animals past 128 blocks.
#[tokio::test(start_paused = true)]
async fn passive_cow_persists_beyond_128_blocks() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("CowWatcher").await;
    s.fixture_game_mode(&a, 1).await;
    a.move_to([2.5, 64.0, 0.5], true);
    s.tick(1).await;

    let cid = s.fixture_mob("cow", [0.5, 64.0, 0.5]).await;
    s.tick(2).await;

    walk_to(&s, &a, [135.5, 64.0, 0.5]).await;
    s.tick(5).await;
    walk_to(&s, &a, [2.5, 64.0, 0.5]).await;
    s.tick(10).await;

    assert!(
        a.st().entities.contains_key(&cid),
        "passive cow (Animal.removeWhenFarAway == false) must not despawn past 128 blocks"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/Mob.java:758,766` (`!isPersistent` guard; `NameTagItem` sets
/// `persistenceRequired = true`) and `world/entity/animal/Animal.java:132-134`
/// (`TamableAnimal` extends `Animal`, `removeWhenFarAway == false`).
/// EXPECT: both a named `zombie` (tagged with `name_tag`) and a tamed `wolf` survive a trip
///   past 128 blocks and re-track on return.
/// DETECTS: despawning persistent/named hostiles or tamed animals beyond 128 blocks.
#[tokio::test(start_paused = true)]
async fn tamed_wolf_and_named_hostile_persist_beyond_128_blocks() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Keeper").await;
    s.fixture_time(18_000, true).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let wid = s.fixture_mob("wolf", [2.0, 64.0, 0.5]).await;
    tame_wolf(&s, &a, wid).await;

    // Name a zombie with a named name_tag in creative mode.
    s.fixture_game_mode(&a, 1).await;
    a.send(creative_slot_named(36, "name_tag", "PersistentZed"));
    s.tick(2).await;
    let zid = s.fixture_mob("zombie", [-2.0, 64.0, 0.5]).await;
    a.send(out::interact(zid, 0, [0.0, 1.0, 0.0], false));
    s.tick(3).await;

    walk_to(&s, &a, [135.5, 64.0, 0.5]).await;
    s.tick(5).await;
    walk_to(&s, &a, [0.5, 64.0, 0.5]).await;
    s.tick(10).await;

    assert!(
        a.st().entities.contains_key(&wid),
        "tamed wolf must persist beyond 128 blocks"
    );
    assert!(
        a.st().entities.contains_key(&zid),
        "named zombie must persist beyond 128 blocks"
    );
    a.assert_healthy();
}

// ============================================================================
// 2. Mob Breeding & Growth (`Animal.mobInteract` / `BreedGoal`)
// ============================================================================

/// VANILLA: `world/entity/animal/Animal.java:47,144-189,215-242` (`setInLove` broadcasts
/// `EntityEvent(18)`, `finalizeSpawnChildFromBreeding` sets both parents' age to `6000`,
/// spawns `ExperienceOrb(1..=7)`, and spawns baby with `AgeableMob.DATA_BABY_ID` index `16 = true`);
/// `world/entity/animal/cow/AbstractCow.java:55-57` (`COW_FOOD` = `wheat`);
/// `world/entity/ai/goal/BreedGoal.java:54-60`.
/// EXPECT: feeding `wheat` to two nearby `cow`s emits `EntityEvent(18)` on both, spawns a
///   baby `cow` with `DATA_BABY_ID (16) == true`, spawns an `experience_orb`, and prevents
///   re-entering love when fed `wheat` again immediately (6000-tick cooldown).
/// DETECTS: missing cow breeding, missing `DATA_BABY_ID`, missing XP orb, or missing 6000t cooldown.
#[tokio::test(start_paused = true)]
async fn breeding_two_cows_with_wheat_spawns_baby_xp_and_sets_6000_tick_cooldown() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("CowBreeder").await;
    s.fixture_inventory(&a, &[(36, "wheat", 16)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let c1 = s.fixture_mob("cow", [2.0, 64.0, 0.5]).await;
    let c2 = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
    s.tick(2).await;

    let cow_kind = vanilla::entity_type("cow");
    let xp_kind = vanilla::entity_type("experience_orb");
    let mark = a.mark();
    a.send(out::interact(c1, 0, [0.0, 0.5, 0.0], false));
    a.send(out::interact(c2, 0, [0.0, 0.5, 0.0], false));
    s.settle().await;

    s.until(&a, 120, "two cows breed and spawn a baby cow", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { id, kind, .. } if kind == cow_kind && id != c1 && id != c2))
    })
    .await;
    s.tick(3).await;

    let ev = a.events_since(mark);
    assert!(
        has_entity_event(&ev, c1, 18),
        "cow 1 must emit EntityEvent(18) love hearts"
    );
    assert!(
        has_entity_event(&ev, c2, 18),
        "cow 2 must emit EntityEvent(18) love hearts"
    );
    let baby_id = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == cow_kind && id != c1 && id != c2 => Some(id),
            _ => None,
        })
        .expect("baby cow must spawn");
    assert_eq!(
        entity_meta_bool(&ev, baby_id, 16),
        Some(true),
        "baby cow must set AgeableMob DATA_BABY_ID (index 16) = true:\n{}",
        fmt_events(&ev)
    );
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == xp_kind)),
        "breeding must spawn an experience_orb:\n{}",
        fmt_events(&ev)
    );

    // 6000-tick breeding cooldown: re-feeding parent c1 immediately must NOT emit EntityEvent(18).
    let wheat_before = a.st().inventory[36].count;
    let m2 = a.mark();
    a.send(out::interact(c1, 0, [0.0, 0.5, 0.0], false));
    s.tick(5).await;
    let ev2 = a.events_since(m2);
    assert!(
        !has_entity_event(&ev2, c1, 18),
        "parent cow on 6000-tick cooldown must not re-enter love:\n{}",
        fmt_events(&ev2)
    );
    assert_eq!(
        a.st().inventory[36].count,
        wheat_before,
        "cooldown parent must not consume wheat"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/pig/Pig.java:279-281` (`PIG_FOOD` includes `carrot`);
/// `Animal.java:182-242` (`EntityEvent(18)`, baby `DATA_BABY_ID = true`, `ExperienceOrb`).
/// EXPECT: feeding `carrot` to two nearby `pig`s emits `EntityEvent(18)`, spawns a baby
///   `pig` with `DATA_BABY_ID (16) == true`, and spawns an `experience_orb`.
/// DETECTS: missing pig food matching (`carrot`) or broken pig breeding offspring.
#[tokio::test(start_paused = true)]
async fn breeding_two_pigs_with_carrot_spawns_baby_pig_and_xp() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("PigBreeder").await;
    s.fixture_inventory(&a, &[(36, "carrot", 8)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let p1 = s.fixture_mob("pig", [2.0, 64.0, 0.5]).await;
    let p2 = s.fixture_mob("pig", [2.5, 64.0, 0.5]).await;
    s.tick(2).await;

    let pig_kind = vanilla::entity_type("pig");
    let xp_kind = vanilla::entity_type("experience_orb");
    let mark = a.mark();
    a.send(out::interact(p1, 0, [0.0, 0.5, 0.0], false));
    a.send(out::interact(p2, 0, [0.0, 0.5, 0.0], false));
    s.settle().await;

    s.until(&a, 120, "two pigs breed and spawn a baby pig", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { id, kind, .. } if kind == pig_kind && id != p1 && id != p2))
    })
    .await;
    s.tick(3).await;

    let ev = a.events_since(mark);
    assert!(
        has_entity_event(&ev, p1, 18) && has_entity_event(&ev, p2, 18),
        "both pigs must emit EntityEvent(18)"
    );
    let baby_id = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == pig_kind && id != p1 && id != p2 => Some(id),
            _ => None,
        })
        .expect("baby pig must spawn");
    assert_eq!(
        entity_meta_bool(&ev, baby_id, 16),
        Some(true),
        "baby pig must set DATA_BABY_ID (16) = true"
    );
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == xp_kind))
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/chicken/Chicken.java:199-201` (`CHICKEN_FOOD` includes
/// `wheat_seeds`); `Animal.java:182-242`.
/// EXPECT: feeding `wheat_seeds` to two nearby `chicken`s emits `EntityEvent(18)`, spawns
///   a baby `chicken` with `DATA_BABY_ID (16) == true`, and spawns an `experience_orb`.
/// DETECTS: missing chicken seed food matching or broken chicken breeding offspring.
#[tokio::test(start_paused = true)]
async fn breeding_two_chickens_with_wheat_seeds_spawns_baby_chicken_and_xp() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("ChickenBreeder").await;
    s.fixture_inventory(&a, &[(36, "wheat_seeds", 8)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let ch1 = s.fixture_mob("chicken", [2.0, 64.0, 0.5]).await;
    let ch2 = s.fixture_mob("chicken", [2.5, 64.0, 0.5]).await;
    s.tick(2).await;

    let chicken_kind = vanilla::entity_type("chicken");
    let xp_kind = vanilla::entity_type("experience_orb");
    let mark = a.mark();
    a.send(out::interact(ch1, 0, [0.0, 0.4, 0.0], false));
    a.send(out::interact(ch2, 0, [0.0, 0.4, 0.0], false));
    s.settle().await;

    s.until(&a, 120, "two chickens breed and spawn a baby chicken", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { id, kind, .. } if kind == chicken_kind && id != ch1 && id != ch2))
    })
    .await;
    s.tick(3).await;

    let ev = a.events_since(mark);
    assert!(
        has_entity_event(&ev, ch1, 18) && has_entity_event(&ev, ch2, 18),
        "both chickens must emit EntityEvent(18)"
    );
    let baby_id = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == chicken_kind && id != ch1 && id != ch2 => {
                Some(id)
            }
            _ => None,
        })
        .expect("baby chicken must spawn");
    assert_eq!(
        entity_meta_bool(&ev, baby_id, 16),
        Some(true),
        "baby chicken must set DATA_BABY_ID (16) = true"
    );
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == xp_kind))
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/Animal.java:147-166`: when `age < 0` (baby), `mobInteract`
/// skips `setInLove` (`age == 0`) and instead consumes 1 food item to call `ageUp(...)`.
/// EXPECT: feeding `wheat` to a newly bred baby `cow` consumes 1 `wheat` and does NOT emit
///   `EntityEvent(18)` on the baby.
/// DETECTS: allowing babies to enter love mode or rejecting baby growth feeding.
#[tokio::test(start_paused = true)]
async fn baby_cow_fed_wheat_consumes_food_without_entering_love() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("CalfFeeder").await;
    s.fixture_inventory(&a, &[(36, "wheat", 8)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let c1 = s.fixture_mob("cow", [2.0, 64.0, 0.5]).await;
    let c2 = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
    let cow_kind = vanilla::entity_type("cow");
    let mark = a.mark();
    a.send(out::interact(c1, 0, [0.0, 0.5, 0.0], false));
    a.send(out::interact(c2, 0, [0.0, 0.5, 0.0], false));
    s.until(&a, 120, "baby cow spawns", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { id, kind, .. } if kind == cow_kind && id != c1 && id != c2))
    })
    .await;
    let baby_id = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == cow_kind && id != c1 && id != c2 => Some(id),
            _ => None,
        })
        .expect("baby cow id");
    s.tick(2).await;

    let before = a.st().inventory[36].count;
    let m_feed = a.mark();
    a.send(out::interact(baby_id, 0, [0.0, 0.4, 0.0], false));
    s.tick(3).await;
    let ev = a.events_since(m_feed);

    assert_eq!(
        a.st().inventory[36].count,
        before - 1,
        "feeding baby cow must consume 1 wheat for growth"
    );
    assert!(
        !has_entity_event(&ev, baby_id, 18),
        "baby cow must not emit EntityEvent(18) love hearts:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

// ============================================================================
// 3. Sheep Dyeing & Shearing
// ============================================================================

/// VANILLA: `world/item/DyeItem.java:20-35` (`interactLivingEntity` on unsheared `Sheep`
/// with different color calls `sheep.setColor(dyeColor)` and `itemStack.shrink(1)`);
/// `world/item/DyeColor.java:33` (`RED = 14`); `Sheep.java:64,227-230`
/// (`DATA_WOOL_ID` index `18`, low 4 bits = color id).
/// EXPECT: using `red_dye` on a sheep sets `DATA_WOOL_ID (18) & 0x0f == 14` and consumes 1
///   `red_dye`; using `red_dye` a second time on the already-red sheep consumes 0 dye.
/// DETECTS: missing sheep dyeing, wrong `DATA_WOOL_ID` index/color bitmask, or wasting dye on same color.
#[tokio::test(start_paused = true)]
async fn dyeing_sheep_with_red_dye_updates_wool_color_metadata_and_consumes_dye() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Dyer").await;
    s.fixture_inventory(&a, &[(36, "red_dye", 4)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let sid = s.fixture_mob("sheep", [2.0, 64.0, 0.5]).await;
    s.tick(2).await;

    let m1 = a.mark();
    a.send(out::interact(sid, 0, [0.0, 0.5, 0.0], false));
    s.tick(3).await;
    let ev1 = a.events_since(m1);

    let wool = entity_meta_byte(&ev1, sid, 18)
        .expect("sheep must sync DATA_WOOL_ID (index 18) after dyeing");
    assert_eq!(
        wool & 0x0f,
        14,
        "DyeColor.RED id is 14, got wool byte {wool:#04x}"
    );
    assert_eq!(
        a.st().inventory[36].count,
        3,
        "dyeing sheep must consume 1 red_dye"
    );

    // Re-dyeing already-red sheep must consume 0 dye.
    a.send(out::interact(sid, 0, [0.0, 0.5, 0.0], false));
    s.tick(3).await;
    assert_eq!(
        a.st().inventory[36].count,
        3,
        "dyeing sheep with its current color must not consume dye"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/sheep/Sheep.java:145-187` (`shear` sets `DATA_WOOL_ID`
/// bit `0x10` preserving low 4 color bits, drops `1..=3` wool matching `getColor()`, wears
/// `shears` by `1` durability, and refuses re-shearing while `isSheared()`).
/// EXPECT: shearing a red-dyed sheep sets `DATA_WOOL_ID (18) == 0x1e` (sheared + red 14),
///   drops `1..=3` `red_wool` items, wears `shears` by `1`, and a second shear drops 0 wool
///   with no durability wear.
/// DETECTS: shearing dropping white_wool instead of dyed color, missing `0x10` flag, or re-shearing.
#[tokio::test(start_paused = true)]
async fn shearing_red_sheep_drops_1_to_3_red_wool_wears_shears_and_refuses_reshear() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("RedShearer").await;
    s.fixture_inventory(&a, &[(36, "red_dye", 2), (37, "shears", 1)])
        .await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let sid = s.fixture_mob("sheep", [2.0, 64.0, 0.5]).await;
    s.tick(1).await;
    a.send(out::interact(sid, 0, [0.0, 0.5, 0.0], false)); // dye red
    s.tick(2).await;

    a.send(out::set_carried_item(1)); // select shears (hotbar 1 = slot 37)
    s.tick(1).await;

    let m1 = a.mark();
    a.send(out::interact(sid, 0, [0.0, 0.5, 0.0], false));
    s.tick(3).await;
    let ev1 = a.events_since(m1);

    let wool_byte =
        entity_meta_byte(&ev1, sid, 18).expect("sheep must sync DATA_WOOL_ID (18) on shear");
    assert_eq!(
        wool_byte & 0x1f,
        0x10 | 14,
        "sheared red sheep must have bit 0x10 | 14, got {wool_byte:#04x}"
    );

    let item_kind = vanilla::entity_type("item");
    let mut red_wool_count = 0;
    for e in &ev1 {
        if let Cb::AddEntity { id: eid, kind, .. } = e.pkt
            && kind == item_kind
        {
            if let Some((name, n)) = ev1.iter().find_map(|d| match &d.pkt {
                Cb::EntityData { id: did, values } if *did == eid => {
                    values.iter().find_map(|(k, v)| match (k, v) {
                        (8, MetaValue::Stack(st)) => Some((st.name().to_string(), st.count)),
                        _ => None,
                    })
                }
                _ => None,
            }) {
                assert_eq!(
                    name, "red_wool",
                    "shearing red sheep must drop red_wool, got {name}"
                );
                red_wool_count += n;
            }
        }
    }
    assert!(
        (1..=3).contains(&red_wool_count),
        "expected 1..=3 red_wool, got {red_wool_count}"
    );
    assert_eq!(
        a.st().inventory[37].damage(),
        Some(1),
        "shears must wear by 1 durability"
    );

    // Second shear must be refused.
    let m2 = a.mark();
    a.send(out::interact(sid, 0, [0.0, 0.5, 0.0], false));
    s.tick(3).await;
    let ev2 = a.events_since(m2);
    assert!(
        !has_sound(&ev2, "entity.sheep.shear"),
        "already-sheared sheep must not play shear sound"
    );
    assert!(
        !ev2.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == item_kind))
    );
    assert_eq!(
        a.st().inventory[37].damage(),
        Some(1),
        "refused re-shear must not wear shears"
    );
    a.assert_healthy();
}

// ============================================================================
// 4. Wolf Taming, Sitting & Owner Combat
// ============================================================================

/// VANILLA: `world/entity/animal/wolf/Wolf.java:420-427,487-506` (`tryToTame`: 1/3 chance per
/// `bone`; on success calls `tame(player)`, `setOrderedToSit(true)`, broadcasts `EntityEvent(7)`,
/// and `applyTamingSideEffects` sets `MAX_HEALTH` and health to `40.0`);
/// `world/entity/TamableAnimal.java:42-43` (`DATA_FLAGS_ID` index `18`: bit `0x04` tame,
/// bit `0x01` sitting; `DATA_OWNERUUID_ID` index `19`).
/// EXPECT: feeding `bone`s to a wild `wolf` sets `DATA_FLAGS_ID (18)` bits `0x04 | 0x01`,
///   sets `DATA_OWNERUUID_ID (19)` to `Some(player.uuid())`, emits `EntityEvent(7)`, and
///   raises the wolf's health (`DATA_HEALTH_ID` index `9`) to `40.0`.
/// DETECTS: missing wolf taming, wrong `TamableAnimal` flags/owner UUID, or wrong tamed health.
#[tokio::test(start_paused = true)]
async fn feeding_bone_tames_wolf_sets_tamable_flags_owner_and_40_health() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("WolfTamer").await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let wid = s.fixture_mob("wolf", [2.0, 64.0, 0.5]).await;
    s.tick(2).await;

    let ev = tame_wolf(&s, &a, wid).await;
    assert!(
        has_entity_event(&ev, wid, 7),
        "taming wolf must emit EntityEvent(7) hearts:\n{}",
        fmt_events(&ev)
    );
    assert!(
        a.st().inventory[36].count < 64,
        "taming must consume at least 1 bone"
    );

    let (flags, owner, hp) = {
        let st = a.st();
        let e = st.entities.get(&wid).expect("wolf tracked");
        (
            e.meta.get(&18).cloned(),
            e.meta.get(&19).cloned(),
            e.meta.get(&9).cloned(),
        )
    };
    assert!(
        matches!(flags, Some(MetaValue::Byte(b)) if b & 0x05 == 0x05),
        "tamed wolf must have DATA_FLAGS_ID (18) tame(0x04)|sit(0x01), got {flags:?}"
    );
    assert_eq!(
        owner,
        Some(MetaValue::OptUuid(Some(a.uuid()))),
        "tamed wolf must set DATA_OWNERUUID_ID (19) to owner UUID"
    );
    assert_eq!(
        hp,
        Some(MetaValue::Float(40.0)),
        "tamed wolf health must rise to 40.0"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/wolf/Wolf.java:469-475` (`setOrderedToSit(!isOrderedToSit())`)
/// and `TamableAnimal.java:150-163` (`DATA_FLAGS_ID` index `18`, bit `0x01` sitting).
/// EXPECT: bare-hand interacting with a newly tamed (sitting) `wolf` clears bit `0x01`
///   (standing), and interacting a second time sets bit `0x01` back to sitting.
/// DETECTS: sitting toggle ignored or stuck in one pose.
#[tokio::test(start_paused = true)]
async fn interacting_with_tamed_wolf_toggles_sitting_flag() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("SitToggle").await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let wid = s.fixture_mob("wolf", [2.0, 64.0, 0.5]).await;
    tame_wolf(&s, &a, wid).await;
    s.fixture_inventory(&a, &[]).await; // bare hand

    // Newly tamed wolf starts sitting (bit 0x01 = 1); first interact -> stand (bit 0x01 = 0).
    let m1 = a.mark();
    a.send(out::interact(wid, 0, [0.0, 0.5, 0.0], false));
    s.tick(4).await;
    let ev1 = a.events_since(m1);
    let f1 = entity_meta_byte(&ev1, wid, 18).expect("wolf must sync DATA_FLAGS_ID on stand");
    assert_eq!(
        f1 & 0x01,
        0,
        "first interact must clear sitting bit 0x01, got {f1:#04x}"
    );

    // Second interact -> sit (bit 0x01 = 1).
    let m2 = a.mark();
    a.send(out::interact(wid, 0, [0.0, 0.5, 0.0], false));
    s.tick(4).await;
    let ev2 = a.events_since(m2);
    let f2 = entity_meta_byte(&ev2, wid, 18).expect("wolf must sync DATA_FLAGS_ID on sit");
    assert_eq!(
        f2 & 0x01,
        1,
        "second interact must set sitting bit 0x01, got {f2:#04x}"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/wolf/Wolf.java:132` (`OwnerHurtTargetGoal`) and
/// `TamableAnimal.java:196-198`: a standing tamed `wolf` targets and melee-attacks a mob
/// that its owner attacks.
/// EXPECT: after taming a `wolf`, standing it up, and punching a nearby `sheep` once (1.0 fist
///   damage, leaving 7.0 HP), the `wolf` attacks the `sheep` (`DamageEvent` with `cause == wid`
///   or further health drop below 7.0).
/// DETECTS: missing `OwnerHurtTargetGoal` or tamed wolf refusing to attack owner's target.
#[tokio::test(start_paused = true)]
async fn standing_tamed_wolf_attacks_owners_target() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("PackLeader").await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let wid = s.fixture_mob("wolf", [1.8, 64.0, 0.5]).await;
    tame_wolf(&s, &a, wid).await;
    s.fixture_inventory(&a, &[]).await;
    // Stand wolf up.
    a.send(out::interact(wid, 0, [0.0, 0.5, 0.0], false));
    s.tick(4).await;

    let target = s.fixture_mob("sheep", [2.5, 64.0, 1.5]).await;
    s.tick(2).await;

    let mark = a.mark();
    a.send(out::attack(target)); // owner punches sheep once (8.0 -> 7.0 HP)
    s.until(&a, 100, "tamed wolf attacks owner's punched sheep", |st| {
        st.events[mark..].iter().any(
            |e| matches!(e.pkt, Cb::DamageEvent { id, cause, .. } if id == target && cause == wid),
        )
    })
    .await;
    a.assert_healthy();
}

// ============================================================================
// 5. Golem Construction (`CarvedPumpkinBlock.trySpawnGolem`)
// ============================================================================

/// VANILLA: `world/level/block/CarvedPumpkinBlock.java:62-71,129-139,170-176`:
/// placing `carved_pumpkin` atop two vertical `snow_block`s clears all 3 blocks to `air`
/// and spawns a `snow_golem` entity.
/// EXPECT: placing `carved_pumpkin` onto `[2, 65, 0]` (with `snow_block` at `[2, 64, 0]` and
///   `[2, 65, 0]`) spawns a `snow_golem` (`AddEntity`) and replaces `[2, 64..=66, 0]` with `air`.
/// DETECTS: missing snow golem multiblock pattern detection or leftover pattern blocks.
#[tokio::test(start_paused = true)]
async fn carved_pumpkin_on_two_snow_blocks_spawns_snow_golem() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("SnowBuilder").await;
    s.fixture_inventory(&a, &[(36, "carved_pumpkin", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    s.fixture_block([2, 64, 0], "snow_block", &[]).await;
    s.fixture_block([2, 65, 0], "snow_block", &[]).await;
    s.tick(2).await;

    let golem_kind = vanilla::entity_type("snow_golem");
    let mark = a.mark();
    // Place carved_pumpkin on top face (UP = 1) of [2, 65, 0] -> [2, 66, 0].
    a.send(out::use_item_on(
        0,
        [2, 65, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    s.tick(4).await;

    let ev = a.events_since(mark);
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == golem_kind)),
        "carved_pumpkin on 2 snow_blocks must spawn snow_golem:\n{}",
        fmt_events(&ev)
    );
    let air = vanilla::default_state("air");
    for y in 64..=66 {
        assert_eq!(
            a.st().block([2, y, 0]),
            Some(air),
            "snow golem block at [2, {y}, 0] must clear to air"
        );
    }
    a.assert_healthy();
}

/// VANILLA: `world/level/block/CarvedPumpkinBlock.java:73-83,129-139,186-192`:
/// placing `carved_pumpkin` atop a T-shape of 4 `iron_block`s (with air under the arms)
/// clears all 5 pattern blocks to `air` and spawns a player-created `iron_golem`.
/// EXPECT: placing `carved_pumpkin` onto `[2, 65, 0]` (with `iron_block` at `[2, 64, 0]`,
///   `[2, 65, 0]`, `[2, 65, -1]`, `[2, 65, 1]`) spawns an `iron_golem` (`AddEntity`) and
///   clears all 5 pattern positions to `air`.
/// DETECTS: missing iron golem T-pattern detection or leftover iron blocks.
#[tokio::test(start_paused = true)]
async fn carved_pumpkin_on_iron_t_shape_spawns_iron_golem() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("IronBuilder").await;
    s.fixture_inventory(&a, &[(36, "carved_pumpkin", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let iron_blocks = [[2, 64, 0], [2, 65, 0], [2, 65, -1], [2, 65, 1]];
    for p in iron_blocks {
        s.fixture_block(p, "iron_block", &[]).await;
    }
    s.tick(2).await;

    let golem_kind = vanilla::entity_type("iron_golem");
    let mark = a.mark();
    a.send(out::use_item_on(
        0,
        [2, 65, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    s.tick(4).await;

    let ev = a.events_since(mark);
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == golem_kind)),
        "carved_pumpkin on T-shaped 4 iron_blocks must spawn iron_golem:\n{}",
        fmt_events(&ev)
    );
    let air = vanilla::default_state("air");
    for p in [[2, 64, 0], [2, 65, 0], [2, 65, -1], [2, 65, 1], [2, 66, 0]] {
        assert_eq!(
            a.st().block(p),
            Some(air),
            "iron golem pattern block at {p:?} must clear to air"
        );
    }
    a.assert_healthy();
}

// ============================================================================
// 6. Slime & MagmaCube Splitting (`AbstractCubeMob.remove`)
// ============================================================================

/// VANILLA: `world/entity/monster/cubemob/AbstractCubeMob.java:44,80-114,191-221`:
/// NBT `Size` is 0-indexed (`setSize(Size + 1, false)` -> `Size:3` gives `ID_SIZE = 4` at
/// metadata index `18`). On death (`remove`), `size > 1` spawns `2..=4` child slimes with
/// `ID_SIZE == size / 2` (`2`).
/// EXPECT: killing a size-4 `slime` spawns `2..=4` new `slime` entities each carrying
///   `ID_SIZE (18) == 2`.
/// DETECTS: broken slime splitting, wrong split count bounds, or wrong halved child size.
#[tokio::test(start_paused = true)]
async fn slime_size_4_splits_into_2_to_4_size_2_slimes() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("SlimeSplitter").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    s.grant_operator(&a).await;
    let slime_kind = vanilla::entity_type("slime");
    let sid = summon_nbt(&s, &a, "slime", [2.5, 64.0, 0.5], "{Size:3}").await;

    let mark = a.mark();
    for _ in 0..8 {
        if !a.st().entities.contains_key(&sid) {
            break;
        }
        a.send(out::attack(sid));
        s.tick(12).await;
    }
    s.tick(25).await;

    let ev = a.events_since(mark);
    assert!(
        !a.st().entities.contains_key(&sid),
        "size-4 slime must be removed after death"
    );
    let children: Vec<i32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == slime_kind && id != sid => Some(id),
            _ => None,
        })
        .collect();
    assert!(
        (2..=4).contains(&children.len()),
        "killing size-4 slime must spawn 2..=4 children, got {}:\n{}",
        children.len(),
        fmt_events(&ev)
    );
    for child in children {
        assert_eq!(
            entity_meta_int(&ev, child, 18),
            Some(2),
            "size-4 slime child #{child} must have ID_SIZE (18) == 2"
        );
    }
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/cubemob/AbstractCubeMob.java:194`:
/// `if (!level.isClientSide() && size > 1 && isDeadOrDying())` -> size-1 slimes (`Size:0`)
/// NEVER split on death.
/// EXPECT: killing a size-1 `slime` spawns `0` child `slime` entities.
/// DETECTS: infinite splitting or splitting size-1 slimes into size-0/size-1 children.
#[tokio::test(start_paused = true)]
async fn slime_size_1_splits_into_zero_slimes() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("TinySlime").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    s.grant_operator(&a).await;
    let slime_kind = vanilla::entity_type("slime");
    let sid = summon_nbt(&s, &a, "slime", [2.5, 64.0, 0.5], "{Size:0}").await;

    let mark = a.mark();
    a.send(out::attack(sid));
    s.tick(25).await;

    let ev = a.events_since(mark);
    assert!(
        !a.st().entities.contains_key(&sid),
        "size-1 slime must die in 1 diamond sword hit"
    );
    let spawned = ev
        .iter()
        .filter(
            |e| matches!(e.pkt, Cb::AddEntity { id, kind, .. } if kind == slime_kind && id != sid),
        )
        .count();
    assert_eq!(
        spawned, 0,
        "killing size-1 slime must spawn 0 children, got {spawned}"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/cubemob/MagmaCube.java:32` extends `AbstractCubeMob`
/// (splits size-4 -> 2..=4 size-2 on death) and `world/entity/EntityTypes.java:256`
/// registers `MAGMA_CUBE` with `.fireImmune()`.
/// EXPECT:
///   (a) Killing a size-4 `magma_cube` spawns `2..=4` size-2 `magma_cube`s.
///   (b) A `magma_cube` standing in `lava` takes zero damage.
/// DETECTS: magma cube failing to split or taking lava/fire damage.
#[tokio::test(start_paused = true)]
async fn magma_cube_size_4_splits_and_is_fire_immune() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("MagmaHunter").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    // Part A: fire immunity in lava.
    s.fixture_block([-3, 64, 0], "lava", &[]).await;
    let lava_cube = s.fixture_mob("magma_cube", [-2.5, 64.0, 0.5]).await;
    s.tick(2).await;
    let hp_before = entity_health(&a, lava_cube);
    let m_lava = a.mark();
    s.tick(30).await;
    let ev_lava = a.events_since(m_lava);
    assert!(
        !ev_lava
            .iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == lava_cube)),
        "fire-immune magma_cube must take no lava damage:\n{}",
        fmt_events(&ev_lava)
    );
    assert_eq!(
        entity_health(&a, lava_cube),
        hp_before,
        "magma_cube health must not drop in lava"
    );

    // Part B: size-4 splitting.
    s.grant_operator(&a).await;
    let mc_kind = vanilla::entity_type("magma_cube");
    let mid = summon_nbt(&s, &a, "magma_cube", [2.5, 64.0, 0.5], "{Size:3}").await;
    let m_split = a.mark();
    for _ in 0..10 {
        if !a.st().entities.contains_key(&mid) {
            break;
        }
        a.send(out::attack(mid));
        s.tick(12).await;
    }
    s.tick(25).await;

    let ev_split = a.events_since(m_split);
    assert!(
        !a.st().entities.contains_key(&mid),
        "size-4 magma_cube must die"
    );
    let children: Vec<i32> = ev_split
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == mc_kind && id != mid => Some(id),
            _ => None,
        })
        .collect();
    assert!(
        (2..=4).contains(&children.len()),
        "killing size-4 magma_cube must spawn 2..=4 children, got {}",
        children.len()
    );
    for child in children {
        assert_eq!(
            entity_meta_int(&ev_split, child, 18),
            Some(2),
            "child magma_cube must have ID_SIZE == 2"
        );
    }
    a.assert_healthy();
}

// ============================================================================
// 7. Hostile Special Effects & Weaknesses
// ============================================================================

/// VANILLA: `world/entity/monster/zombie/Husk.java:41-43,66-76` (`isSunSensitive() == false`,
/// `doHurtTarget` applies `MobEffects.HUNGER` for `140 * (int)effectiveDifficulty`);
/// `world/DifficultyInstance.java:42-56`: on `NORMAL` (id 2) at day 0, `effectiveDifficulty = 1.5F`,
/// so `(int) 1.5F == 1` -> `140` ticks of Hunger; `burn_in_daylight.json` omits `husk`.
/// EXPECT:
///   (a) At midday (`time = 6000`) under open sky, `husk` does NOT catch fire (`FLAG_ONFIRE == 0`).
///   (b) On `normal` difficulty, when `husk` melee-hits survival player, player receives
///       `hunger` (`UpdateMobEffect`, amp `0`, duration `140`).
/// DETECTS: husk burning in sunlight or husk melee failing to inflict Hunger.
#[tokio::test(start_paused = true)]
async fn husk_inflicts_hunger_on_melee_and_does_not_burn_in_daylight() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("DesertPrey").await;
    s.fixture_time(6_000, true).await; // midday
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.set_difficulty(&a, "normal", 2).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let hid = s.fixture_mob("husk", [2.0, 64.0, 0.5]).await;
    let hunger_id = vanilla::mob_effect("hunger");
    let mark = a.mark();
    s.until(&a, 80, "husk hits player and inflicts hunger", |st| {
        st.effects.contains_key(&hunger_id)
    })
    .await;
    s.tick(40).await;

    let ev = a.events_since(mark);
    let hunger = a
        .st()
        .effects
        .get(&hunger_id)
        .copied()
        .expect("hunger effect active");
    assert_eq!(hunger.0, 0, "husk Hunger must be amp 0 (Hunger I)");
    assert_eq!(
        hunger.1, 140,
        "husk Hunger on Normal difficulty must advertise 140 ticks"
    );
    assert_eq!(
        entity_flags(&a, hid).unwrap_or(0) & 0x01,
        0,
        "husk must NOT catch fire in midday sunlight:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/skeleton/Stray.java:58-66` (`getArrow` calls
/// `arrow.addEffect(new MobEffectInstance(MobEffects.SLOWNESS, 600))`).
/// EXPECT: a `stray` shooting a survival player at night inflicts `slowness`
///   (`UpdateMobEffect`, amp `0`, duration `600`).
/// DETECTS: stray firing plain arrows without Slowness (600t).
#[tokio::test(start_paused = true)]
async fn stray_arrow_inflicts_slowness_for_600_ticks() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("StrayTarget").await;
    s.fixture_time(18_000, true).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let _sid = s.fixture_mob("stray", [5.5, 64.0, 0.5]).await;
    let slow_id = vanilla::mob_effect("slowness");
    s.until(&a, 140, "stray arrow hits player with slowness", |st| {
        st.effects.contains_key(&slow_id)
    })
    .await;

    let slow = a
        .st()
        .effects
        .get(&slow_id)
        .copied()
        .expect("slowness active");
    assert_eq!(slow.0, 0, "stray Slowness must be amp 0");
    assert_eq!(
        slow.1, 600,
        "stray Slowness duration must be 600 ticks (Stray.java:62)"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/skeleton/Bogged.java:114-122` (`getArrow` calls
/// `arrow.addEffect(new MobEffectInstance(MobEffects.POISON, 100))`).
/// EXPECT: a `bogged` shooting a survival player at night inflicts `poison`
///   (`UpdateMobEffect`, amp `0`, duration `100`).
/// DETECTS: bogged firing plain arrows without Poison (100t).
#[tokio::test(start_paused = true)]
async fn bogged_arrow_inflicts_poison_for_100_ticks() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("BoggedTarget").await;
    s.fixture_time(18_000, true).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let _bid = s.fixture_mob("bogged", [5.5, 64.0, 0.5]).await;
    let poison_id = vanilla::mob_effect("poison");
    s.until(&a, 160, "bogged arrow hits player with poison", |st| {
        st.effects.contains_key(&poison_id)
    })
    .await;

    let poison = a
        .st()
        .effects
        .get(&poison_id)
        .copied()
        .expect("poison active");
    assert_eq!(poison.0, 0, "bogged Poison must be amp 0");
    assert_eq!(
        poison.1, 100,
        "bogged Poison duration must be 100 ticks (Bogged.java:118)"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/skeleton/WitherSkeleton.java:92-104` (`doHurtTarget` applies
/// `MobEffects.WITHER` for `200` ticks); `world/entity/EntityTypes.java:345` (`.fireImmune()`).
/// EXPECT:
///   (a) `wither_skeleton` melee hit inflicts `wither` (`UpdateMobEffect`, amp `0`, duration `200`).
///   (b) A `wither_skeleton` standing in `lava` takes zero damage.
/// DETECTS: missing Wither effect on melee hit or Wither Skeleton taking fire/lava damage.
#[tokio::test(start_paused = true)]
async fn wither_skeleton_inflicts_wither_200_ticks_and_is_fire_immune() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("WitherTarget").await;
    s.fixture_time(18_000, true).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let _wsid = s.fixture_mob("wither_skeleton", [2.0, 64.0, 0.5]).await;
    let wither_id = vanilla::mob_effect("wither");
    s.until(
        &a,
        80,
        "wither_skeleton melee hits player with wither",
        |st| st.effects.contains_key(&wither_id),
    )
    .await;

    let wither = a
        .st()
        .effects
        .get(&wither_id)
        .copied()
        .expect("wither active");
    assert_eq!(wither.0, 0, "Wither Skeleton Wither must be amp 0");
    assert_eq!(
        wither.1, 200,
        "Wither Skeleton Wither duration must be 200 ticks (WitherSkeleton.java:99)"
    );

    // Part B: fire immunity in lava.
    s.fixture_game_mode(&a, 1).await;
    s.fixture_block([-4, 64, 0], "lava", &[]).await;
    let ws_lava = s.fixture_mob("wither_skeleton", [-3.5, 64.0, 0.5]).await;
    s.tick(2).await;
    let hp_before = entity_health(&a, ws_lava);
    let m_lava = a.mark();
    s.tick(30).await;
    let ev_lava = a.events_since(m_lava);
    assert!(
        !ev_lava
            .iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == ws_lava)),
        "fire-immune wither_skeleton must take no lava damage:\n{}",
        fmt_events(&ev_lava)
    );
    assert_eq!(
        entity_health(&a, ws_lava),
        hp_before,
        "wither_skeleton health must remain unchanged in lava"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/throwableitemprojectile/Snowball.java:58-64`
/// (`int damage = entity instanceof Blaze ? 3 : 0;`);
/// `world/entity/EntityTypes.java:177` (`BLAZE` `.fireImmune()`).
/// EXPECT:
///   (a) Throwing a `snowball` at a `blaze` reduces its health by exact `3.0` (`20.0 -> 17.0`).
///   (b) Standing in `lava` deals `0` damage to a `blaze`.
/// DETECTS: snowball dealing 0 damage to Blaze or Blaze taking lava/fire damage.
#[tokio::test(start_paused = true)]
async fn blaze_takes_3_damage_per_snowball_and_is_fire_immune() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("BlazeBuster").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_inventory(&a, &[(36, "snowball", 16)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let bid = s.fixture_mob("blaze", [3.5, 64.0, 0.5]).await;
    s.tick(2).await;

    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], -90.0, 0.0, true),
        out::use_item(0, 1, -90.0, 0.0),
        out::client_tick_end(),
    ]);
    s.until(&a, 20, "snowball damages blaze by 3.0", |st| {
        st.entities
            .get(&bid)
            .and_then(|e| match e.meta.get(&9) {
                Some(MetaValue::Float(h)) => Some(*h),
                _ => None,
            })
            .is_some_and(|h| h < 20.0)
    })
    .await;
    assert_eq!(
        entity_health(&a, bid),
        Some(17.0),
        "one snowball must deal exact 3.0 damage to blaze"
    );

    // Part B: fire immunity in lava.
    s.fixture_block([-4, 64, 0], "lava", &[]).await;
    let bl_lava = s.fixture_mob("blaze", [-3.5, 64.0, 0.5]).await;
    s.tick(2).await;
    let hp_before = entity_health(&a, bl_lava);
    let m_lava = a.mark();
    s.tick(30).await;
    let ev_lava = a.events_since(m_lava);
    assert!(
        !ev_lava
            .iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == bl_lava)),
        "fire-immune blaze must take no lava damage:\n{}",
        fmt_events(&ev_lava)
    );
    assert_eq!(entity_health(&a, bl_lava), hp_before);
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/Blaze.java:106-108` (`isSensitiveToWater() == true`);
/// `world/entity/LivingEntity.java:3358-3360` (`if (isSensitiveToWater() && isInWaterOrRain())
/// hurtServer(drown(), 1.0F)`).
/// EXPECT: a `blaze` placed inside a `water` pool receives `minecraft:drown` `DamageEvent`
///   and loses health (`< 20.0`).
/// DETECTS: missing `isSensitiveToWater` water damage on Blaze.
#[tokio::test(start_paused = true)]
async fn blaze_takes_drown_damage_in_water() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("WetBlaze").await;
    s.fixture_game_mode(&a, 1).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    for x in 2..=4 {
        for z in -1..=1 {
            s.fixture_block([x, 64, z], "glass", &[]).await;
            s.fixture_block([x, 65, z], "glass", &[]).await;
        }
    }
    s.fixture_block([3, 64, 0], "water", &[]).await;
    s.fixture_block([3, 65, 0], "water", &[]).await;
    s.fixture_block([3, 66, 0], "glass", &[]).await;
    s.tick(2).await;

    let mark = a.mark();
    let bid = s.fixture_mob("blaze", [3.5, 64.0, 0.5]).await;
    s.until(&a, 40, "blaze takes drown damage in water", |st| {
        st.entities
            .get(&bid)
            .and_then(|e| match e.meta.get(&9) {
                Some(MetaValue::Float(h)) => Some(*h),
                _ => None,
            })
            .is_some_and(|h| h < 20.0)
    })
    .await;

    let ev = a.events_since(mark);
    assert!(
        has_damage_type(&a, &ev, bid, "minecraft:drown"),
        "blaze in water must emit minecraft:drown DamageEvent:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/Enderman.java:234-236` (`isSensitiveToWater() == true`);
/// `world/entity/LivingEntity.java:3358-3360` (`hurtServer(drown(), 1.0F)`).
/// EXPECT: an `enderman` spawned in `water` receives `minecraft:drown` `DamageEvent` and
///   loses `1.0` HP per hit (`40.0 -> <= 39.0`).
/// DETECTS: missing water sensitivity on Enderman or wrong damage type.
#[tokio::test(start_paused = true)]
async fn enderman_takes_1_drown_damage_in_water() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("WetEnderman").await;
    s.fixture_game_mode(&a, 1).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    for x in 2..=4 {
        for z in -1..=1 {
            s.fixture_block([x, 64, z], "water", &[]).await;
        }
    }
    s.tick(2).await;

    let mark = a.mark();
    let eid = s.fixture_mob("enderman", [3.5, 64.0, 0.5]).await;
    s.tick(15).await;

    let ev = a.events_since(mark);
    assert!(
        has_damage_type(&a, &ev, eid, "minecraft:drown"),
        "enderman in water must emit minecraft:drown DamageEvent:\n{}",
        fmt_events(&ev)
    );
    let hp = entity_health(&a, eid).expect("enderman health synced");
    assert!(
        hp <= 39.0,
        "enderman in water must drop from 40.0 HP by 1.0/hit, got {hp}"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/Enderman.java:384-386` (`hurtServer`):
/// `if (source.is(DamageTypeTags.IS_PROJECTILE) && !this.isPassenger()) {
/// this.repeatedlyTryToTeleport(); return false; }`.
/// EXPECT: shooting a fully drawn `bow` `arrow` into an `enderman` causes `0` damage
///   (no `DamageEvent`, health stays `40.0`) and teleports the `enderman` away from its
///   initial position (`distance > 1.0`).
/// DETECTS: arrows damaging Enderman or Enderman failing to teleport away from projectiles.
#[tokio::test(start_paused = true)]
async fn enderman_teleports_away_from_arrow_and_takes_no_damage() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("EnderArcher").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_inventory(&a, &[(36, "bow", 1), (9, "arrow", 8)])
        .await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let eid = s.fixture_mob("enderman", [4.5, 64.0, 0.5]).await;
    s.tick(2).await;
    let start_pos = a.st().entities.get(&eid).expect("enderman tracked").pos;

    let mark = a.mark();
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], -90.0, 0.0, true),
        out::use_item(0, 1, -90.0, 0.0),
    ]);
    s.tick(20).await;
    a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2));
    s.tick(15).await;

    let ev = a.events_since(mark);
    assert!(
        !ev.iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == eid)),
        "arrow must NOT damage enderman:\n{}",
        fmt_events(&ev)
    );
    if let Some(hp) = entity_health(&a, eid) {
        assert_eq!(
            hp, 40.0,
            "enderman health must remain 40.0 after arrow dodge"
        );
    }
    let moved_away = match a.st().entities.get(&eid) {
        Some(e) => {
            let dx = e.pos[0] - start_pos[0];
            let dz = e.pos[2] - start_pos[2];
            (dx * dx + dz * dz).sqrt() > 1.0
        }
        // Teleported outside tracking range (> 64 blocks) counts as teleported away.
        None => true,
    };
    assert!(
        moved_away,
        "enderman must teleport away when shot with an arrow (started at {start_pos:?}):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/spider/Spider.java:213-225` (`SpiderTargetGoal.canUse`:
/// `float br = mob.getLightLevelDependentMagicValue(); return br >= 0.5F ? false : super.canUse();`).
/// EXPECT:
///   (a) At midday (`time = 6000`) under open sky, an unprovoked `spider` spawned 3 blocks
///       from a survival player does NOT attack over 80 ticks (`health == 20.0`).
///   (b) At midnight (`time = 18000`), a `spider` spawned 3 blocks from a survival player
///       becomes hostile and damages the player (`health < 20.0`).
/// DETECTS: spiders attacking unprovoked in bright daylight or never turning hostile at night.
#[tokio::test(start_paused = true)]
async fn spider_is_neutral_in_bright_daylight_and_hostile_in_darkness() {
    // Part A: bright midday -> neutral.
    let s_day = Server::start(Spec::survival()).await;
    let a_day = s_day.join("DayWalker").await;
    s_day.fixture_time(6_000, true).await;
    s_day.fixture_vitals(&a_day, 20.0, 17, 0.0, 0.0).await;
    a_day.move_to([0.5, 64.0, 0.5], true);
    s_day.tick(1).await;

    let _sp_day = s_day.fixture_mob("spider", [3.5, 64.0, 0.5]).await;
    s_day.tick(80).await;
    let day_hp = a_day.st().health.expect("health").0;
    assert_eq!(
        day_hp, 20.0,
        "spider must stay neutral in bright daylight (light >= 0.5), got hp={day_hp}"
    );
    a_day.assert_healthy();

    // Part B: midnight -> hostile.
    let s_night = Server::start(Spec::survival()).await;
    let a_night = s_night.join("NightWalker").await;
    s_night.fixture_time(18_000, true).await;
    s_night.fixture_vitals(&a_night, 20.0, 17, 0.0, 0.0).await;
    a_night.move_to([0.5, 64.0, 0.5], true);
    s_night.tick(1).await;

    let _sp_night = s_night.fixture_mob("spider", [3.5, 64.0, 0.5]).await;
    s_night
        .until(
            &a_night,
            100,
            "spider attacks survival player in darkness",
            |st| st.health.is_some_and(|(h, ..)| h < 20.0),
        )
        .await;
    a_night.assert_healthy();
}

/// VANILLA: `data/minecraft/tags/entity_type/burn_in_daylight.json` includes `minecraft:phantom`;
/// `world/entity/Mob.java:508-510,540-568` (`burnUndead` -> `isSunBurnTick` -> `igniteForSeconds(8.0F)`).
/// EXPECT: spawning a `phantom` at midday (`time = 6000`) under open sky sets `FLAG_ONFIRE`
///   (metadata index `0` bit `0x01`) and deals `minecraft:on_fire` damage.
/// DETECTS: phantom failing to burn in daylight.
#[tokio::test(start_paused = true)]
async fn phantom_burns_in_daylight() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("SunWatcher").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_time(6_000, true).await; // midday
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = a.mark();
    let pid = s.fixture_mob("phantom", [2.5, 68.0, 0.5]).await;
    s.until(&a, 120, "phantom catches fire in midday sunlight", |st| {
        st.entities
            .get(&pid)
            .and_then(|e| match e.meta.get(&0) {
                Some(MetaValue::Byte(b)) => Some(b & 0x01 != 0),
                _ => None,
            })
            .unwrap_or(false)
    })
    .await;
    s.tick(25).await;

    let ev = a.events_since(mark);
    assert!(
        has_damage_type(&a, &ev, pid, "minecraft:on_fire"),
        "burning phantom must take minecraft:on_fire damage:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/Creeper.java:49,58,237-250`:
/// `explosionRadius = 3`, `explosionMultiplier = this.isPowered() ? 2.0F : 1.0F`;
/// normal creeper explodes with radius `3.0F`, charged (`DATA_IS_POWERED` index `17 == true`)
/// creeper explodes with radius `6.0F`.
/// EXPECT:
///   (a) Igniting a normal `creeper` with `flint_and_steel` emits `Cb::Explode { radius: 3.0, .. }`.
///   (b) Igniting a powered `creeper` (`{powered:1b}`) has `DATA_IS_POWERED (17) == true` and
///       emits `Cb::Explode { radius: 6.0, .. }`.
/// DETECTS: charged creeper using normal 3.0 radius or missing `DATA_IS_POWERED` multiplier.
#[tokio::test(start_paused = true)]
async fn creeper_normal_radius_3_vs_charged_powered_radius_6() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("BoomProbe").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_inventory(&a, &[(36, "flint_and_steel", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    // Part A: normal creeper -> radius 3.0.
    let c_norm = s.fixture_mob("creeper", [2.5, 64.0, 0.5]).await;
    let m1 = a.mark();
    a.send(out::interact(c_norm, 0, [0.0, 0.5, 0.0], false));
    s.until(&a, 40, "normal creeper explodes", |st| {
        st.events[m1..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::Explode { .. }))
    })
    .await;
    let r_norm = a
        .events_since(m1)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::Explode { radius, .. } => Some(radius),
            _ => None,
        })
        .expect("normal creeper Explode radius");
    assert_eq!(r_norm, 3.0, "normal creeper explosion radius must be 3.0");

    // Part B: charged powered creeper -> radius 6.0.
    s.grant_operator(&a).await;
    let m_spawn = a.mark();
    let c_pow = summon_nbt(&s, &a, "creeper", [2.5, 64.0, 0.5], "{powered:1b}").await;
    let ev_spawn = a.events_since(m_spawn);
    assert_eq!(
        entity_meta_bool(&ev_spawn, c_pow, 17),
        Some(true),
        "powered creeper must set DATA_IS_POWERED (index 17) == true:\n{}",
        fmt_events(&ev_spawn)
    );

    let m2 = a.mark();
    a.send(out::interact(c_pow, 0, [0.0, 0.5, 0.0], false));
    s.until(&a, 40, "charged creeper explodes", |st| {
        st.events[m2..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::Explode { .. }))
    })
    .await;
    let r_pow = a
        .events_since(m2)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::Explode { radius, .. } => Some(radius),
            _ => None,
        })
        .expect("charged creeper Explode radius");
    assert_eq!(
        r_pow, 6.0,
        "charged creeper explosion radius must be 6.0 (3 * 2.0)"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/monster/zombie/Zombie.java:84,104-108,215-221` +
/// `world/entity/ConversionTracker.java:44-68`:
/// while `isEyeInFluid(FluidTags.WATER)`, `inWaterTime` increments to `600` ticks (30s),
/// then sets `DATA_DROWNED_CONVERSION_ID` (index `18`) = `true` and counts down
/// `conversionTime = 300` ticks (15s); when `conversionTime < 0` (~901 ticks total),
/// `convertTo(EntityTypes.DROWNED)` discards the `zombie` and spawns a `drowned`.
/// EXPECT: enclosing a `zombie` submerged in a 2-block-deep water tank at night sets
///   `DATA_DROWNED_CONVERSION_ID (18) == true` at ~600 ticks, and by tick 920 removes
///   the original `zombie` and spawns a `drowned` (`AddEntity`).
/// DETECTS: missing zombie drowning conversion, wrong 600t/300t phase timings, or missing
///   `DATA_DROWNED_CONVERSION_ID` shaking metadata.
#[tokio::test(start_paused = true)]
async fn zombie_submerged_converts_to_drowned_after_600_plus_300_ticks() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("DrownWatcher").await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_time(18_000, true).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    // 3x3 glass-walled tank with 2-deep water column and glass ceiling at y=66 to keep eyes submerged.
    for x in 2..=4 {
        for z in -1..=1 {
            s.fixture_block([x, 64, z], "glass", &[]).await;
            s.fixture_block([x, 65, z], "glass", &[]).await;
            s.fixture_block([x, 66, z], "glass", &[]).await;
        }
    }
    s.fixture_block([3, 64, 0], "water", &[]).await;
    s.fixture_block([3, 65, 0], "water", &[]).await;
    s.tick(2).await;

    let drowned_kind = vanilla::entity_type("drowned");
    let mark = a.mark();
    let zid = s.fixture_mob("zombie", [3.5, 64.0, 0.5]).await;

    // Phase 1: 600 ticks submerged -> DATA_DROWNED_CONVERSION_ID (index 18) becomes true.
    s.until(
        &a,
        620,
        "zombie enters drowned conversion (DATA_DROWNED_CONVERSION_ID=true)",
        |st| {
            st.entities
                .get(&zid)
                .and_then(|e| match e.meta.get(&18) {
                    Some(MetaValue::Bool(b)) => Some(*b),
                    _ => None,
                })
                .unwrap_or(false)
        },
    )
    .await;

    // Phase 2: 300 more ticks -> zombie replaced by drowned.
    s.until(&a, 320, "converting zombie transforms into drowned", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == drowned_kind))
    })
    .await;

    assert!(
        !a.st().entities.contains_key(&zid),
        "original zombie #{zid} must be discarded after converting to drowned"
    );
    a.assert_healthy();
}




