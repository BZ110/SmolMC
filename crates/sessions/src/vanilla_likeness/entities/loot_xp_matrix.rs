//! Death loot & experience matrices: per-species player-kill drop ranges from
//! the vanilla loot tables, deterministic negatives for condition-gated pools,
//! and the XP reward / orb-splitting matrix.
//!
//! Status: Awaiting validation.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - Loot tables (`unz/data/minecraft/loot_table/entities/`): `cow.json`,
//!   `pig.json`, `sheep.json` (+ `sheep/white.json`), `chicken.json`,
//!   `zombie.json`, `skeleton.json`, `creeper.json`, `spider.json`,
//!   `enderman.json`; gated pools: zombie rare drops (pool 2, condition
//!   `killed_by_player` + `random_chance_with_enchanted_bonus` unenchanted
//!   0.025), spider eye (pool 1, `killed_by_player`, count uniform [-1..1]),
//!   creeper music disc (pool 1, condition `entity_properties attacker
//!   #minecraft:skeletons`, tag `#creeper_drop_music_discs` =
//!   `unz/data/minecraft/tags/item/creeper_drop_music_discs.json`).
//! - `world/entity/LivingEntity.java`: `die` (1581-1618) -> `dropAllDeathLoot`
//!   (1649-1660): `playerKilled = lastHurtByPlayerMemoryTime > 0`;
//!   `shouldDropExperience` (588-590) and `shouldDropLoot` (592-594) are both
//!   `!isBaby()` (+ `MOB_DROPS` gamerule for loot); `dropExperience`
//!   (1663-1668) gates orbs on `lastHurtByPlayerMemoryTime > 0`; the memory is
//!   set to 100 only by `resolvePlayerResponsibleForDamage` (1480-1497, player
//!   or tamed-wolf owner) and decremented per tick (480-481), so environmental
//!   deaths (fall damage, no source entity) drop neither gated pools nor XP.
//! - Fall damage: `calculateFallDamage` (1962-1970) =
//!   `floor(calculateFallPower(dist) * modifier * FALL_DAMAGE_MULTIPLIER)`;
//!   `calculateFallPower` (1972-1974) = `dist + 1e-6 - SAFE_FALL_DISTANCE(3.0)`.
//! - XP rewards: `world/entity/monster/Monster.java:34` (`xpReward = 5` for
//!   zombie/skeleton/creeper/spider/enderman); `world/entity/animal/Animal.java:137-138`
//!   (`1 + random.nextInt(3)` = 1..=3 for cow/pig/sheep/chicken;
//!   `Chicken.java:204-205` jockey override 10, else super);
//!   `world/entity/Mob.java:346-368` (`getBaseExperienceReward`: xpReward +
//!   `1 + random.nextInt(3)` per non-saddle equipment slot holding a non-empty
//!   item whose `dropChances.byEquipment(slot) <= 1.0F`;
//!   `EquipmentSlot.java:80-82` `canIncreaseExperience` = type != SADDLE;
//!   `DropChances.java:15-17` DEFAULT = 0.085 for every slot);
//!   `LivingEntity.java:613-615` `getExperienceReward` ->
//!   `EnchantmentHelper.processMobExperience` (unenchanted sword: unchanged).
//! - Orb splitting: `world/entity/ExperienceOrb.java` `awardWithDirection`
//!   (210-219) greedily spawns orbs of `getExperienceValue(amount)`
//!   (357-358, thresholds {2477,1237,617,307,149,73,37,17,7,3,else 1});
//!   `tryMergeToExisting`/`canMerge` (223-245) merge an equal-value orb only
//!   when a random id in [0,40) is congruent to the orb id mod 40 (p = 1/40);
//!   `playerTouch` (305-325) awards `getValue()` per touch while `count > 0`,
//!   so collected totals equal the full reward regardless of merges. The orb
//!   value is synched at metadata index 8: `Entity.java:257-271` declares the
//!   eight base accessors and `ExperienceOrb.java:33` defines `DATA_VALUE`
//!   after them.
//! - Summon equipment NBT: `LivingEntity.java:788` stores `"equipment"` with
//!   `EntityEquipment.CODEC`; `EntityEquipment.java:14` is an unbounded map of
//!   slot name -> `ItemStack.CODEC`; `ItemStack.java:108-114` MAP_CODEC fields
//!   are `id` (item), optional `count` (default 1) and `components`. Loaded
//!   back at `LivingEntity.java:856`. `SummonCommand.java:47-52`: with an NBT
//!   argument the entity is created with `finalize = false`, so only the given
//!   equipment exists.
//! - Attack charge (why every kill loop waits before swinging): 26.3 scales
//!   melee damage by `baseDamageScaleFactor() = 0.2 + scale^2 * 0.8`
//!   (`Player.java:1168-1171`) with `scale = clamp((attackStrengthTicker+0.5) /
//!   delay, 0, 1)` (`Player.java:1801-1803`); the ticker increments per tick
//!   (`Player.java:267`), resets on item change (`Player.java:271-274`) and in
//!   `onAttack` after each swing (`Player.java:928, 1815-1822`). A diamond
//!   sword (baseline 3.0 + DIAMOND bonus 3.0 = 7.0 base damage,
//!   `Items.java:1322`, `ToolMaterial.java:26,50-52`; attack speed delay
//!   12.5 ticks) therefore deals the full 7.0 only at ticker >= 12; an early
//!   swing is proportionally weaker (observed 1.83904 = 7 * (0.2 + 0.28^2*0.8)
//!   at ticker 3). Every kill loop below charges for 14 ticks after the sword
//!   fixture and swings every 15 ticks so each hit is a full-damage hit.
//! - Creeper fuse safety in the matrix rows: `SwellGoal.canUse`
//!   (`world/entity/ai/goal/SwellGoal.java`) requires a non-null target within
//!   3 blocks; mobs never target an invulnerable (creative) player because
//!   `Player.canBeSeenAsEnemy` is false when `abilities.invulnerable`
//!   (`Player.java:722-723`, set by `GameType.java:67-72`) and both targeting
//!   paths run it through `TargetingConditions.test` / `LivingEntity.canAttack`
//!   (`LivingEntity.java:989-995`). The creeper rows therefore use creative mode
//!   so the scenario is a pure sword kill with no explosion confound; an
//!   exploding creeper would also destroy blocks whose drops (dirt) are
//!   vanilla-legal under `mob_griefing` (`GameRules.java:56`, default true),
//!   which would mask the loot-table behaviour under test.

use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;
use std::collections::BTreeMap;

/// Item drops since `mark`: item name -> total count. Reads each
/// `AddEntity(item)`'s `EntityData` index 8 (`MetaValue::Stack`), the same
/// wire position `lifecycle.rs::mob_death_drops_within_vanilla_loot_table_bounds`
/// uses (vanilla `ItemEntity` declares its stack accessor after `Entity`'s
/// eight base accessors, `Entity.java:257-271`).
fn item_drops(ev: &[Event], item_kind: i32) -> BTreeMap<String, i32> {
    let mut counts: BTreeMap<String, i32> = BTreeMap::new();
    for e in ev {
        if let Cb::AddEntity { id: eid, kind, .. } = e.pkt
            && kind == item_kind
            && let Some((name, n)) = ev.iter().find_map(|d| match &d.pkt {
                Cb::EntityData { id: did, values } if *did == eid => {
                    values.iter().find_map(|(k, v)| match (k, v) {
                        (8, MetaValue::Stack(st)) => Some((st.name().to_string(), st.count)),
                        _ => None,
                    })
                }
                _ => None,
            })
        {
            *counts.entry(name).or_default() += n;
        }
    }
    counts
}

/// `experience_orb` DATA_VALUE (metadata index 8, `ExperienceOrb.java:33`
/// after `Entity`'s eight base accessors) of every orb `AddEntity` in `ev`.
fn orb_values(ev: &[Event], orb_kind: i32) -> Vec<i32> {
    let mut values = Vec::new();
    for e in ev {
        if let Cb::AddEntity { id: eid, kind, .. } = e.pkt
            && kind == orb_kind
            && let Some(v) = ev.iter().find_map(|d| match &d.pkt {
                Cb::EntityData { id: did, values } if *did == eid => {
                    values.iter().find_map(|(k, val)| match (k, val) {
                        (8, MetaValue::Int(v)) => Some(*v),
                        _ => None,
                    })
                }
                _ => None,
            })
        {
            values.push(v);
        }
    }
    values
}

fn saw_death(ev: &[Event], id: i32) -> bool {
    ev.iter()
        .any(|e| matches!(e.pkt, Cb::EntityEvent { id: eid, event: 3 } if eid == id))
        || ev
            .iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)))
}

/// Kills `id` with the held diamond sword using only full-damage swings.
///
/// The caller must have charged >= 14 ticks since the last item change or swing
/// (see the module doc's charge citation); each swing is followed by a 15-tick
/// wait so the next one is also fully charged. Before every swing the player
/// re-approaches to 1 block from the mob's current position: knockback and AI
/// movement can otherwise drift the mob past the attack-range check
/// (`Player.isWithinAttackRange`, `Player.java:1990-1992`, buffer 3.0 in
/// `ServerGamePacketListenerImpl.handleAttack:2091`), which silently drops the
/// swing. Mirrors the `lifecycle.rs` attack cadence otherwise.
async fn kill_with_sword(s: &Server, a: &Client, id: i32, max_hits: u32) {
    for _ in 0..max_hits {
        // Read into a local first: never hold the st() guard across helpers.
        let pos = {
            let st = a.st();
            match st.entities.get(&id) {
                Some(e) => Some(e.pos),
                None => None,
            }
        };
        let Some(p) = pos else { break };
        a.move_to([p[0] - 1.0, p[1], p[2]], true);
        s.tick(1).await;
        a.send(out::attack(id));
        s.tick(13).await;
    }
}

/// Shared body of the loot-matrix rows: kill `mob` with an unenchanted diamond
/// sword at night, then check every dropped item against the vanilla loot-table
/// ranges in `allowed` (name, min, max) and require every `min > 0` entry.
/// `creative` runs the row as a creative player: mobs never target one
/// (`Player.canBeSeenAsEnemy`, see module doc), which keeps a creeper from
/// swelling and exploding mid-row; such a row additionally asserts that no
/// `Explode` packet was sent.
async fn loot_matrix_row(mob: &str, hits: u32, allowed: &[(&str, i32, i32)], creative: bool) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("LootRow").await;
    // Night so zombie/skeleton do not burn (Mob.isSunBurnTick); burning would
    // smelt drops and change the loot outcome.
    s.fixture_time(18_000, true).await;
    if creative {
        s.fixture_game_mode(&a, 1).await;
    }
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    // Charge the first swing to full damage (module doc: charge citation).
    s.tick(14).await;

    let item_kind = vanilla::entity_type("item");
    let id = s.fixture_mob(mob, [2.5, 64.0, 0.5]).await;
    let mark = a.mark();
    kill_with_sword(&s, &a, id, hits).await;
    // Move away so drops are not picked up before observation (lifecycle.rs pattern).
    a.send_all(vec![
        out::move_pos([-5.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.tick(25).await;
    let ev = a.events_since(mark);
    assert!(
        saw_death(&ev, id),
        "{mob} #{id} did not die after {hits} sword hits; the loot row cannot be evaluated:\n{}",
        fmt_events(&ev)
    );
    if creative {
        assert!(
            !ev.iter().any(|e| matches!(e.pkt, Cb::Explode { .. })),
            "a creative player is never a mob target (Player.canBeSeenAsEnemy false via \
             abilities.invulnerable, GameType.java:67-72), so the creeper must not swell or \
             explode; an Explode packet means it targeted an invulnerable player:\n{}",
            fmt_events(&ev)
        );
    }
    let counts = item_drops(&ev, item_kind);
    for (item, n) in &counts {
        let bounds = allowed.iter().find(|(k, _, _)| *k == item.as_str()).unwrap_or_else(|| {
            panic!(
                "{mob} dropped unexpected item {item} x{n}; the vanilla loot table allows only {:?}\ngot drops {counts:?}\n{}",
                allowed.iter().map(|a| a.0).collect::<Vec<_>>(),
                fmt_events(&ev)
            )
        });
        assert!(
            *n >= bounds.1 && *n <= bounds.2,
            "{mob} drop {item} x{n} outside the vanilla loot-table range [{}, {}]; got {counts:?}",
            bounds.1,
            bounds.2
        );
    }
    for (item, min, _) in allowed {
        if *min > 0 {
            let got = counts.get(*item).copied().unwrap_or(0);
            assert!(
                got >= *min,
                "{mob} must drop at least {min} {item} on a player kill; got {counts:?}\n{}",
                fmt_events(&ev)
            );
        }
    }
    a.assert_healthy();
}

// ============================================================================
// 1. Loot table matrix: player-kill drops within exact vanilla ranges.
// ============================================================================

/// VANILLA: `unz/data/minecraft/loot_table/entities/cow.json`: pool 0
/// `leather` count uniform [0..2] (+ looting [0..1], none here); pool 1
/// `beef` count uniform [1..3]. EXPECT: a player-killed cow drops leather
/// 0..=2 and at least 1 beef, nothing else. DETECTS: wrong drop ids,
/// out-of-range counts, missing guaranteed beef. LIMITS: unenchanted sword,
/// not on fire (no `furnace_smelt`), no looting; zero leather is legal vanilla.
#[tokio::test(start_paused = true)]
async fn loot_matrix_cow_player_kill_drops_leather_0_to_2_and_beef_1_to_3() {
    loot_matrix_row("cow", 4, &[("leather", 0, 2), ("beef", 1, 3)], false).await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/pig.json`: pool 0
/// `porkchop` count uniform [1..3]. EXPECT: a player-killed pig drops at
/// least 1 porkchop, at most 3. DETECTS: wrong drop id or out-of-range count.
#[tokio::test(start_paused = true)]
async fn loot_matrix_pig_player_kill_drops_porkchop_1_to_3() {
    loot_matrix_row("pig", 4, &[("porkchop", 1, 3)], false).await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/sheep.json`: pool 0
/// `mutton` count uniform [1..2]; pool 1 alternatives select
/// `entities/sheep/white` for an unsheared white sheep
/// (`sheep/white.json`: `white_wool` x1, no count modifier). EXPECT: a
/// player-killed fresh white sheep drops mutton 1..=2 and exactly 1
/// `white_wool`. DETECTS: missing wool pool, wrong mutton range. LIMITS:
/// summoned sheep defaults to white and unsheared.
#[tokio::test(start_paused = true)]
async fn loot_matrix_sheep_player_kill_drops_mutton_1_to_2_and_one_white_wool() {
    loot_matrix_row("sheep", 4, &[("mutton", 1, 2), ("white_wool", 1, 1)], false).await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/chicken.json`: pool 0
/// `feather` count uniform [0..2]; pool 1 `minecraft:chicken` with no
/// `set_count` modifier (base stack size 1) and a `furnace_smelt` modifier
/// whose condition (on fire / smelting attacker) is false here. EXPECT: a
/// player-killed chicken drops exactly 1 raw `chicken` plus feather 0..=2.
/// DETECTS: missing guaranteed chicken drop, cooked chicken instead of raw,
/// out-of-range feathers. LIMITS: SmolMC's `MobKind::from_name`
/// (crates/sessions/src/replication/mobs.rs) knows only cow/pig/sheep/zombie/
/// skeleton/creeper, so this row is expected to fail with MISSING FUNCTIONALITY
/// until chickens become spawnable; that failure is the report.
#[tokio::test(start_paused = true)]
async fn loot_matrix_chicken_player_kill_drops_one_raw_chicken_and_feathers_0_to_2() {
    loot_matrix_row("chicken", 4, &[("feather", 0, 2), ("chicken", 1, 1)], false).await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/zombie.json`: pool 0
/// `rotten_flesh` count uniform [0..2]; pool 2 (rare) is gated by
/// `killed_by_player` + 2.5% chance and yields one of iron_ingot/carrot/potato
/// x1. EXPECT: a player-killed zombie drops only rotten_flesh 0..=2 plus at
/// most one rare item each in 0..=1 (2.5% gate, usually absent). DETECTS:
/// wrong drop ids or out-of-range counts. LIMITS: zero drops is legal vanilla
/// (rotten_flesh min is 0), so this row detects wrong items/counts, not absence.
#[tokio::test(start_paused = true)]
async fn loot_matrix_zombie_player_kill_drops_rotten_flesh_0_to_2() {
    loot_matrix_row(
        "zombie",
        5,
        &[
            ("rotten_flesh", 0, 2),
            ("iron_ingot", 0, 1),
            ("carrot", 0, 1),
            ("potato", 0, 1),
        ],
        false,
    )
    .await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/skeleton.json`: pool 0
/// `arrow` count uniform [0..2]; pool 1 `bone` count uniform [0..2]. EXPECT: a
/// player-killed skeleton drops only arrow and bone, each 0..=2. DETECTS: wrong
/// drop ids or out-of-range counts. LIMITS: zero drops is legal vanilla.
#[tokio::test(start_paused = true)]
async fn loot_matrix_skeleton_player_kill_drops_arrow_and_bone_0_to_2() {
    loot_matrix_row("skeleton", 5, &[("arrow", 0, 2), ("bone", 0, 2)], false).await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/creeper.json`: pool 0
/// `gunpowder` count uniform [0..2]; pool 1 (music disc) is gated on the
/// attacker being `#minecraft:skeletons`, false for a player. EXPECT: a
/// player-killed creeper drops only gunpowder 0..=2 and never a music disc,
/// and no explosion occurs (creative killer is never targeted, so SwellGoal
/// never starts). DETECTS: wrong drop ids, ungated music-disc pool, creeper
/// swelling at an invulnerable player. LIMITS: run in creative mode so the
/// 30-tick fuse cannot confound the loot outcome; zero gunpowder is legal
/// vanilla.
#[tokio::test(start_paused = true)]
async fn loot_matrix_creeper_player_kill_drops_gunpowder_0_to_2() {
    loot_matrix_row("creeper", 5, &[("gunpowder", 0, 2)], true).await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/spider.json`: pool 0
/// `string` count uniform [0..2]; pool 1 `spider_eye` gated by
/// `killed_by_player`, count uniform [-1..1] (`Mth.nextInt` inclusive,
/// `util/Mth.java:140-142`; only count 1 materialises). EXPECT: a
/// player-killed spider drops string 0..=2 and spider_eye 0 or 1. DETECTS:
/// wrong drop ids or out-of-range counts. LIMITS: zero drops is legal vanilla;
/// SmolMC cannot spawn spiders (`MobKind::from_name`), so this row is expected
/// to fail with MISSING FUNCTIONALITY until spiders become spawnable.
#[tokio::test(start_paused = true)]
async fn loot_matrix_spider_player_kill_drops_string_0_to_2_and_maybe_eye() {
    loot_matrix_row(
        "spider",
        5,
        &[("string", 0, 2), ("spider_eye", 0, 1)],
        false,
    )
    .await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/enderman.json`: pool 0
/// `ender_pearl` count uniform [0..1]. EXPECT: a player-killed enderman drops
/// only ender_pearl, 0 or 1. DETECTS: wrong drop ids or out-of-range counts.
/// LIMITS: zero pearls is legal vanilla; the enderman has 40 HP so the row
/// allows up to 9 sword hits (7 damage each). SmolMC cannot spawn endermen
/// (`MobKind::from_name`), so this row is expected to fail with MISSING
/// FUNCTIONALITY until they become spawnable.
#[tokio::test(start_paused = true)]
async fn loot_matrix_enderman_player_kill_drops_ender_pearl_0_to_1() {
    loot_matrix_row("enderman", 9, &[("ender_pearl", 0, 1)], false).await;
}

// ============================================================================
// 2. Gated-pool negatives: environmental death never produces gated items.
// ============================================================================

/// VANILLA: `spider.json` pool 1 (`spider_eye`) is conditioned on
/// `minecraft:killed_by_player`; `LivingEntity.dropAllDeathLoot` (1649-1653)
/// passes `playerKilled = lastHurtByPlayerMemoryTime > 0`, and fall damage has
/// no source entity, so `resolvePlayerResponsibleForDamage` (1480-1497) never
/// sets the memory (it decrements from 0 every tick, 480-481). EXPECT: a
/// spider killed by fall damage (spawned at y=90, ~26 blocks onto ground y=64;
/// `calculateFallPower` = dist + 1e-6 - 3.0 >= 23 >= 16 HP, LivingEntity.java
/// 1962-1974) drops no `spider_eye`. DETECTS: ungated eye pool on environmental
/// death. LIMITS: the precondition (the spider actually dies from the fall) is
/// asserted first; SmolMC currently applies no mob fall damage (ENT-02 class)
/// and cannot spawn spiders at all, so this test is expected to fail with a
/// MISSING FUNCTIONALITY panic until both gaps close. String (ungated, 0..=2)
/// may or may not drop.
#[tokio::test(start_paused = true)]
async fn fall_killed_spider_never_drops_gated_spider_eye() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("FallSpider").await;
    s.fixture_time(18_000, true).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let item_kind = vanilla::entity_type("item");
    let id = s.fixture_mob("spider", [2.5, 90.0, 0.5]).await;
    // Move away so any drops cannot be picked up before observation.
    a.send_all(vec![
        out::move_pos([-8.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    let mark = a.mark();
    // Precondition: the fall itself must kill the 16 HP spider (23 damage).
    s.until(
        &a,
        150,
        "spider killed by fall damage from y=90 (EntityEvent 3)",
        |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::EntityEvent { id: eid, event: 3 } if eid == id))
        },
    )
    .await;
    s.tick(25).await;
    let ev = a.events_since(mark);
    let counts = item_drops(&ev, item_kind);
    assert!(
        !counts.contains_key("spider_eye"),
        "environmental (fall) death must not drop the killed_by_player-gated spider_eye \
         (spider.json pool 1; LivingEntity.java:1649-1653 playerKilled=false); got {counts:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `zombie.json` pool 2 (iron_ingot/carrot/potato) is conditioned on
/// `killed_by_player` + 2.5% chance, and `LivingEntity.dropExperience`
/// (1663-1668) gates orbs on `lastHurtByPlayerMemoryTime > 0`; fall damage has
/// no source entity so the memory stays 0 (`resolvePlayerResponsibleForDamage`
/// 1480-1497 sets it only for a player or tamed-wolf owner; 480-481 decrements).
/// EXPECT: a zombie killed by fall damage (y=90, ~26 blocks onto y=64;
/// `calculateFallPower` >= 23 >= 20 HP) drops ZERO `experience_orb` packets and
/// no iron_ingot/carrot/potato. DETECTS: XP on environmental death, ungated rare
/// pool. LIMITS: the fall-death precondition is asserted first; SmolMC currently
/// applies no mob fall damage (observed 2026-12-10: the zombie survived y=90 and
/// attacked the player for 150 ticks -- ENT-02 class), so this test fails at the
/// precondition until that closes. Rotten flesh (ungated 0..=2) may drop.
#[tokio::test(start_paused = true)]
async fn fall_killed_zombie_drops_no_player_gated_loot_or_experience() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("FallZombie").await;
    s.fixture_time(18_000, true).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let item_kind = vanilla::entity_type("item");
    let orb_kind = vanilla::entity_type("experience_orb");
    let id = s.fixture_mob("zombie", [2.5, 90.0, 0.5]).await;
    a.send_all(vec![
        out::move_pos([-8.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    let mark = a.mark();
    s.until(
        &a,
        150,
        "zombie killed by fall damage from y=90 (EntityEvent 3)",
        |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::EntityEvent { id: eid, event: 3 } if eid == id))
        },
    )
    .await;
    s.tick(25).await;
    let ev = a.events_since(mark);

    let orbs: Vec<&Event> = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == orb_kind))
        .collect();
    assert!(
        orbs.is_empty(),
        "environmental (fall) death must drop ZERO experience_orb: LivingEntity.dropExperience \
         (1663-1668) requires lastHurtByPlayerMemoryTime > 0, which fall damage never sets \
         (resolvePlayerResponsibleForDamage 1480-1497); got {} orb packet(s)\n{}",
        orbs.len(),
        fmt_events(&ev)
    );
    let counts = item_drops(&ev, item_kind);
    for gated in ["iron_ingot", "carrot", "potato"] {
        assert!(
            !counts.contains_key(gated),
            "environmental (fall) death must not drop the killed_by_player-gated rare drop \
             {gated} (zombie.json pool 2); got {counts:?}\n{}",
            fmt_events(&ev)
        );
    }
    a.assert_healthy();
}

/// VANILLA: `creeper.json` pool 1 drops one item of tag
/// `#minecraft:creeper_drop_music_discs` only when the loot `attacker` is of
/// entity type `#minecraft:skeletons` (`unz/data/minecraft/tags/entity_type/skeletons.json`).
/// A player attacker fails that predicate, so the pool is skipped with p = 0.
/// EXPECT: a creeper killed by a player never drops any `music_disc_*`. DETECTS:
/// an ungated or wrongly-conditioned music-disc pool. LIMITS: deterministic
/// negative (p = 0), one kill suffices; run in creative mode so the fuse cannot
/// confound the scenario (module doc); gunpowder (ungated) may drop.
#[tokio::test(start_paused = true)]
async fn creeper_killed_by_player_never_drops_music_disc() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("DiscGuard").await;
    s.fixture_time(18_000, true).await;
    s.fixture_game_mode(&a, 1).await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(14).await;

    let item_kind = vanilla::entity_type("item");
    let id = s.fixture_mob("creeper", [2.5, 64.0, 0.5]).await;
    let mark = a.mark();
    kill_with_sword(&s, &a, id, 5).await;
    a.send_all(vec![
        out::move_pos([-5.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.tick(25).await;
    let ev = a.events_since(mark);
    assert!(
        saw_death(&ev, id),
        "creeper #{id} did not die after 5 sword hits:\n{}",
        fmt_events(&ev)
    );
    let counts = item_drops(&ev, item_kind);
    for item in counts.keys() {
        assert!(
            !item.starts_with("music_disc"),
            "a player-killed creeper must never drop a music disc: creeper.json pool 1 is \
             conditioned on attacker entity_type #minecraft:skeletons; dropped {counts:?}\n{}",
            fmt_events(&ev)
        );
    }
    a.assert_healthy();
}

/// VANILLA: `spider.json` pool 1 rolls once per death gated by
/// `killed_by_player`: a player-killed spider drops `spider_eye` with count
/// uniform [-1..1] (`UniformGenerator.java` -> `Mth.nextInt(rand, -1, 1)`
/// inclusive, `util/Mth.java:140-142`: outcomes {-1, 0, 1} each p = 1/3; only
/// count 1 materialises as an item), and melee kills satisfy the gate
/// (`resolvePlayerResponsibleForDamage` sets the 100-tick memory). EXPECT:
/// across 15 player-kill spider cycles at least one `spider_eye` drops. DETECTS:
/// a spider-eye pool that never drops on player kills. LIMITS: per-kill p = 1/3,
/// so P(no eye in 15 kills) = (2/3)^15 ~= 0.23%; night spiders are hostile and
/// retaliate, so health is restored between cycles with `fixture_vitals` (setup
/// only; the drops are the behaviour under test). SmolMC cannot spawn spiders
/// (`MobKind::from_name`), so this test is expected to fail with MISSING
/// FUNCTIONALITY on the first cycle until spiders become spawnable.
#[tokio::test(start_paused = true)]
async fn player_killed_spiders_drop_spider_eye_within_vanilla_chance() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("EyeHunter").await;
    s.fixture_time(18_000, true).await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(14).await;

    let item_kind = vanilla::entity_type("item");
    const KILLS: u32 = 15;
    let mut eyes = 0i32;
    for i in 0..KILLS {
        // Restore health between cycles: retaliating spiders are environmental
        // noise, not the behaviour under test (the eye drops are).
        s.fixture_vitals(&a, 20.0, 20, 5.0, 0.0).await;
        let id = s.fixture_mob("spider", [2.5, 64.0, 0.5]).await;
        let mark = a.mark();
        kill_with_sword(&s, &a, id, 5).await;
        a.send_all(vec![
            out::move_pos([-5.5, 64.0, 0.5], true),
            out::client_tick_end(),
        ]);
        s.tick(25).await;
        let ev = a.events_since(mark);
        assert!(
            saw_death(&ev, id),
            "spider cycle {i} (#{id}) did not die after 5 sword hits:\n{}",
            fmt_events(&ev)
        );
        eyes += item_drops(&ev, item_kind)
            .get("spider_eye")
            .copied()
            .unwrap_or(0);
    }
    assert!(
        eyes >= 1,
        "expected at least one spider_eye across {KILLS} player-kill spiders \
         (per-kill p = 1/3 from the uniform [-1..1] count; P(miss all) = (2/3)^{KILLS} ~= 0.23%), got {eyes}"
    );
    a.assert_healthy();
}

// ============================================================================
// 3. XP matrix: orb splitting, environmental zero-XP, baby gates, equipment bonus.
// ============================================================================

/// VANILLA: an adult zombie has `xpReward = 5` (`Monster.java:34`); on death
/// `ExperienceOrb.awardWithDirection` (210-219) splits 5 XP greedily via
/// `getExperienceValue` (357-358): first orb 3 (`5 >= 3`), then 1, then 1 --
/// the third orb merges into the second only when a random id in [0,40) is
/// congruent to its id mod 40 (`tryMergeToExisting`/`canMerge`, 223-245; p = 1/40),
/// so vanilla itself yields either {3,1} or {3,1,1}. The orb value is synched at
/// metadata index 8 (`Entity.java:257-271` eight base accessors + `ExperienceOrb.java:33`).
/// EXPECT: killing a zombie spawns 2 or 3 `experience_orb` entities whose idx-8
/// Int values are exactly {3,1} or {3,1,1}. DETECTS: missing orbs (ENT-03),
/// wrong XP reward, non-greedy splitting, wrong metadata index. LIMITS: the
/// authoring brief's "exactly {3,1}" is not what the source guarantees -- the
/// 1/40 merge makes {3,1,1} the typical outcome; asserting one exact multiset
/// would be a seed-dependent assertion (AUTHORING §3), so both legal outcomes
/// are accepted.
#[tokio::test(start_paused = true)]
async fn zombie_death_experience_orbs_follow_vanilla_greedy_split() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("OrbSplit").await;
    s.fixture_time(18_000, true).await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(14).await;

    let orb_kind = vanilla::entity_type("experience_orb");
    let id = s.fixture_mob("zombie", [2.5, 64.0, 0.5]).await;
    let mark = a.mark();
    kill_with_sword(&s, &a, id, 5).await;
    a.send_all(vec![
        out::move_pos([-5.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.tick(25).await;
    let ev = a.events_since(mark);
    assert!(
        saw_death(&ev, id),
        "zombie #{id} did not die after 5 sword hits:\n{}",
        fmt_events(&ev)
    );
    let mut values = orb_values(&ev, orb_kind);
    values.sort_unstable();
    assert!(
        !values.is_empty(),
        "the killed zombie (xpReward = 5, Monster.java:34) must spawn experience_orb \
         entities via LivingEntity.dropExperience (1663-1668) -> ExperienceOrb.award; \
         no orb AddEntity with an idx-8 Int value arrived within 25 ticks of death \
         (vanilla synches DATA_VALUE at index 8: Entity.java:257-271 + ExperienceOrb.java:33)\n{}",
        fmt_events(&ev)
    );
    assert!(
        values.len() == 2 || values.len() == 3,
        "5 XP must split into 2 or 3 orbs (greedy getExperienceValue; the third orb \
         merges with p = 1/40), got {values:?}\n{}",
        fmt_events(&ev)
    );
    assert!(
        values.iter().all(|&v| v == 1 || v == 3) && *values.last().unwrap() == 3,
        "5 XP must split greedily into orbs of value 3 then 1s (ExperienceOrb.java:210-219, \
         357-358): expected [3,1] or [3,1,1], got {values:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `LivingEntity.shouldDropExperience` (588-590) and `shouldDropLoot`
/// (592-594) both return `!isBaby()` (+ the `MOB_DROPS` gamerule for loot), and
/// `dropAllDeathLoot` (1649-1660) consults them, so a baby mob drops neither
/// loot-table items nor experience orbs. EXPECT: a baby cow (bred from two
/// adults with wheat, the `mobs_deep.rs` pattern; `DATA_BABY_ID` index 16 =
/// true) killed by a player spawns no item and no `experience_orb` entities.
/// DETECTS: loot or XP from babies, missing baby gate. LIMITS: breeding itself
/// awards parent XP orbs before the mark, so they are excluded; the baby does
/// not grow up within the ~60-tick window (growth is 24000 ticks). SmolMC's
/// production replication code currently contains no love/breeding implementation
/// (verified 2026-12-10: no `love`/`baby`/`breed` symbols under
/// crates/sessions/src/replication/), so feeding wheat never emits EntityEvent(18)
/// and this test is expected to fail at the breeding precondition -- a MISSING
/// report that also blocks verifying the baby loot/XP gate.
#[tokio::test(start_paused = true)]
async fn baby_cow_killed_drops_no_loot_and_no_experience() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("BabyGate").await;
    s.fixture_inventory(&a, &[(36, "wheat", 16)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let cow_kind = vanilla::entity_type("cow");
    let c1 = s.fixture_mob("cow", [2.0, 64.0, 0.5]).await;
    let c2 = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
    s.tick(2).await;

    // Breed: feed both adults wheat (mobs_deep.rs breeding pattern).
    let breed_mark = a.mark();
    a.send(out::interact(c1, 0, [0.0, 0.5, 0.0], false));
    a.send(out::interact(c2, 0, [0.0, 0.5, 0.0], false));
    s.settle().await;
    s.until(&a, 120, "two cows breed and spawn a baby cow", |st| {
        st.events[breed_mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { id, kind, .. } if kind == cow_kind && id != c1 && id != c2))
    })
    .await;
    s.tick(3).await;
    let baby_id = a
        .events_since(breed_mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == cow_kind && id != c1 && id != c2 => Some(id),
            _ => None,
        })
        .expect("baby cow must spawn");

    // Swap to the sword and kill the baby.
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    s.tick(14).await;
    let mark = a.mark();
    kill_with_sword(&s, &a, baby_id, 5).await;
    a.send_all(vec![
        out::move_pos([-5.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.tick(25).await;
    let ev = a.events_since(mark);
    assert!(
        saw_death(&ev, baby_id),
        "baby cow #{baby_id} did not die after 5 sword hits:\n{}",
        fmt_events(&ev)
    );

    let item_kind = vanilla::entity_type("item");
    let orb_kind = vanilla::entity_type("experience_orb");
    let counts = item_drops(&ev, item_kind);
    assert!(
        counts.is_empty(),
        "a baby cow must drop no loot (LivingEntity.shouldDropLoot 592-594 is !isBaby()); \
         got {counts:?}\n{}",
        fmt_events(&ev)
    );
    let orbs: Vec<&Event> = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == orb_kind))
        .collect();
    assert!(
        orbs.is_empty(),
        "a baby cow must drop no experience (LivingEntity.shouldDropExperience 588-590 is \
         !isBaby()); got {} orb packet(s)\n{}",
        orbs.len(),
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `Mob.getBaseExperienceReward` (346-368) adds `1 + random.nextInt(3)`
/// per equipment slot that `canIncreaseExperience` (all but SADDLE,
/// `EquipmentSlot.java:80-82`) and holds a non-empty item whose drop chance is
/// <= 1.0 (`DropChances.DEFAULT` = 0.085 for every slot, `DropChances.java:15-17`).
/// An adult zombie has `xpReward = 5` (`Monster.java:34`), so a zombie summoned
/// with `{equipment:{mainhand:{id:"minecraft:iron_sword"}}}` (NBT shape:
/// `LivingEntity.java:788` + `EntityEquipment.java:14` slot-name map +
/// `ItemStack.java:108-114` `id`/`count` fields) rewards 6..=8 XP. Collected
/// totals equal the full reward regardless of orb merges (`ExperienceOrb.playerTouch`
/// 305-325 awards `getValue()` per touch while `count > 0`). EXPECT: killing the
/// equipped summoned zombie and collecting its orbs yields a final
/// `Cb::Experience` total in [6, 8]. DETECTS: missing equipment-NBT loading on
/// `/summon`, missing per-slot bonus XP. LIMITS: SmolMC's `/summon` handler
/// (`crates/sessions/src/commands/handlers.rs` `summon`) parses no mob NBT tags;
/// if it silently drops the equipment the observed total will be 5, reporting
/// both gaps at once (and with ENT-03 open -- no orbs spawn at all -- this test
/// fails earlier at the orb precondition). Night time prevents sunburn death
/// (environmental death would drop no XP at all).
#[tokio::test(start_paused = true)]
async fn summoned_zombie_with_iron_sword_drops_six_to_eight_xp() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("GearXp").await;
    s.fixture_time(18_000, true).await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(14).await;

    s.grant_operator(&a).await;
    let zombie_kind = vanilla::entity_type("zombie");
    let orb_kind = vanilla::entity_type("experience_orb");
    let summon_mark = a.mark();
    // Vanilla 26.3 NBT: LivingEntity stores "equipment" as an EntityEquipment
    // map (slot name -> ItemStack{id,count}); SummonCommand loads it with
    // finalize=false, so only this sword exists.
    s.command_feedback(
        &a,
        "summon minecraft:zombie 2.5 64.0 0.5 {equipment:{mainhand:{id:\"minecraft:iron_sword\"}}}",
        "commands.summon.success[",
        5,
    )
    .await;
    let zid = a
        .events_since(summon_mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == zombie_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("`/summon minecraft:zombie` with equipment NBT succeeded without an AddEntity for zombie"));

    let mark = a.mark();
    kill_with_sword(&s, &a, zid, 6).await;
    s.tick(25).await;
    let ev0 = a.events_since(mark);
    assert!(
        saw_death(&ev0, zid),
        "the summoned zombie #{zid} did not die after 6 sword hits:\n{}",
        fmt_events(&ev0)
    );
    let orbs0: Vec<&Event> = ev0
        .iter()
        .filter(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == orb_kind))
        .collect();
    assert!(
        !orbs0.is_empty(),
        "the killed equipped zombie must spawn experience_orb entities \
         (LivingEntity.dropExperience 1663-1668); no orb AddEntity arrived within 25 ticks \
         of death. Note: SmolMC's /summon handler parses no mob NBT, so the equipment may \
         also have been silently dropped (see doc block)\n{}",
        fmt_events(&ev0)
    );

    // Walk to the death site to collect every orb.
    a.send_all(vec![
        out::move_pos([2.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.until(
        &a,
        30,
        "SetExperience after collecting equipped-zombie orbs",
        |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::Experience { total, .. } if total > 0))
        },
    )
    .await;
    s.tick(5).await;
    let ev = a.events_since(mark);
    let xp = ev
        .iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience { total, .. } => Some(total),
            _ => None,
        })
        .unwrap();
    assert!(
        (6..=8).contains(&xp),
        "an adult zombie with one non-saddle equipment item must reward 5 + (1..3) = 6..8 XP \
         (Mob.java:346-368, EquipmentSlot.canIncreaseExperience, DropChances.DEFAULT 0.085); \
         got total {xp} XP\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}
