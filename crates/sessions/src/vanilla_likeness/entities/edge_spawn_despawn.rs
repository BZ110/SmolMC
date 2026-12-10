//! Despawning and removal: instant despawn by category distance (and its
//! exact boundary), types that never despawn, PersistenceRequired, command
//! names vs name tags vs picked-up items, the noActionTime / 32-block random
//! despawn bound, and Peaceful removal (Awaiting validation).
//!
//! VANILLA (shared): `world/entity/Mob.java` `checkDespawn` (754-781), run
//! for every non-frozen entity at the start of its tick
//! (`server/level/ServerLevel.java` `tick` → `entityx.checkDespawn()`):
//! Peaceful + `!isAllowedInPeaceful` → `discard`; else, with
//! `isPersistent = persistenceRequired || isPassenger || isLeashed` and the
//! nearest non-spectator player at squared 3D distance `d`:
//! `!isPersistent && d > despawnDistance² && removeWhenFarAway(d)` →
//! `discard`; `!isPersistent && noActionTime > 600 && nextInt(800) == 0 &&
//! d > 32² && removeWhenFarAway(d)` → `discard`; `d < 32²` → `noActionTime
//! = 0`. `MobCategory` despawn distance: 128, WATER_AMBIENT 64. A discard
//! is sent at once (`ChunkMap.removeEntity` → `ServerEntity.removePairing`
//! → RemoveEntities), so a mob summoned between ticks disappears exactly
//! one tick after its AddEntity. Entity tracking is horizontal only
//! (`ChunkMap.TrackedEntity.updatePlayer`), so mobs straight above the
//! player stay visible at any height.
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events, last_difficulty};

/// Summons `(kind, pos, nbt)` rows; returns (label, id, add tick).
async fn summon_rows(
    b: &Backend,
    c: &Client,
    rows: &[(&str, [f64; 3], &str)],
) -> Vec<(String, i32, u64)> {
    let mut out = Vec::new();
    for (kind, pos, nbt) in rows {
        let s = summon(b, c, kind, *pos, nbt).await;
        out.push((format!("{kind} {nbt} at {pos:?}"), s.id, s.tick));
    }
    out
}

/// Two single ticks (exact stamps for a removal at +1) and then `rest` in
/// bulk.
async fn watch(b: &Backend, rest: u64) {
    b.tick(2).await;
    b.tick_bulk(rest).await;
}

/// Checks each row: `Some(1)` = removed exactly one tick after its
/// AddEntity, `None` = never removed in the window.
fn check_rows(ev: &[Event], rows: &[(String, i32, u64)], want: &[Option<u64>]) -> Vec<String> {
    rows.iter()
        .zip(want)
        .filter_map(|((label, id, t), w)| {
            let got: Vec<u64> = removed_ticks(ev, *id).into_iter().map(|r| r - t).collect();
            let expect: Vec<u64> = w.iter().copied().collect();
            (got != expect).then(|| format!("{label}: removal after {expect:?} ticks; got {got:?}"))
        })
        .collect()
}

/// EXPECT (player at (0.5, 64.0, 0.5), all NoAI):
///   - at squared distance 4i² + 100² (≈ 100 blocks): zombie (MONSTER),
///     bat (AMBIENT), squid (WATER_CREATURE), glow_squid
///     (UNDERGROUND_WATER_CREATURE), axolotl (AXOLOTLS) stay; cod
///     (WATER_AMBIENT, 64) is removed at +1;
///   - at 4i² + 128² (just beyond 128): zombie, bat, squid, glow_squid and
///     axolotl are removed at +1.
///   `removeWhenFarAway` is the `Mob` default true for zombie, bat, squids;
///   `AbstractFish` / `Axolotl`: `!fromBucket() && !hasCustomName()`.
/// DETECTS: a single despawn distance for every category, horizontal-only
///   distance, despawning only after a delay.
async fn instant_despawn_by_category(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let kinds = ["zombie", "bat", "squid", "glow_squid", "axolotl", "cod"];
    let mut rows = Vec::new();
    let mut want = Vec::new();
    for (i, k) in kinds.iter().enumerate() {
        rows.push((*k, [0.5 + 2.0 * (i + 1) as f64, 164.0, 0.5], "{NoAI:1b}"));
        want.push((*k == "cod").then_some(1));
    }
    for (i, k) in kinds[..5].iter().enumerate() {
        rows.push((*k, [0.5 + 2.0 * (i + 1) as f64, 192.0, 0.5], "{NoAI:1b}"));
        want.push(Some(1));
    }
    let ids = summon_rows(b, &c, &rows).await;
    watch(b, 38).await;
    let wrong = check_rows(&c.events_since(0), &ids, &want);
    assert!(
        wrong.is_empty(),
        "category despawn rows:\n{}",
        wrong.join("\n")
    );
    c.assert_healthy();
}

/// EXPECT: zombies at exactly 128.0 above and below the player (squared
///   distance 16384, not > 16384) and a cod at exactly 64.0 above stay for
///   40 ticks; a cod at squared distance 2² + 64² is removed at +1.
/// DETECTS: `>=` instead of `>` in the despawn comparison.
async fn instant_despawn_exact_boundaries(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let rows = [
        ("zombie", [0.5, 192.0, 0.5], "{NoAI:1b}"),
        ("zombie", [0.5, -64.0, 0.5], "{NoAI:1b}"),
        ("cod", [0.5, 128.0, 0.5], "{NoAI:1b}"),
        ("cod", [2.5, 128.0, 0.5], "{NoAI:1b}"),
    ];
    for (_, p, _) in &rows {
        let d = dist_sq(HOME, *p);
        assert!(
            d == 16384.0 || d == 4096.0 || d == 4100.0,
            "geometry {p:?}: {d}"
        );
    }
    let ids = summon_rows(b, &c, &rows).await;
    watch(b, 38).await;
    let wrong = check_rows(&c.events_since(0), &ids, &[None, None, None, Some(1)]);
    assert!(wrong.is_empty(), "boundary rows:\n{}", wrong.join("\n"));
    c.assert_healthy();
}

/// EXPECT (all just beyond 128 blocks, NoAI): stay: cow (`Animal
///   .removeWhenFarAway` false), iron_golem (`AbstractGolem` false),
///   villager (false), chicken (`Chicken`: only a jockey), zombie with
///   PersistenceRequired, cod and axolotl with a CustomName; removed at +1:
///   chicken with IsChickenJockey, zombie with a CustomName tag (the
///   generic `Mob` ignores names), squid with a CustomName.
/// DETECTS: animals or golems despawning, names protecting every mob,
///   PersistenceRequired ignored.
async fn never_despawning_types_and_persistence(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let table: [(&str, &str, Option<u64>); 10] = [
        ("cow", "{NoAI:1b}", None),
        ("iron_golem", "{NoAI:1b}", None),
        ("villager", "{NoAI:1b}", None),
        ("chicken", "{NoAI:1b}", None),
        ("zombie", "{NoAI:1b,PersistenceRequired:1b}", None),
        ("cod", "{NoAI:1b,CustomName:\"Fin\"}", None),
        ("axolotl", "{NoAI:1b,CustomName:\"Axo\"}", None),
        ("chicken", "{NoAI:1b,IsChickenJockey:1b}", Some(1)),
        ("zombie", "{NoAI:1b,CustomName:\"Named\"}", Some(1)),
        ("squid", "{NoAI:1b,CustomName:\"Sq\"}", Some(1)),
    ];
    let rows: Vec<(&str, [f64; 3], &str)> = table
        .iter()
        .enumerate()
        .map(|(i, (k, n, _))| (*k, [0.5 + 2.0 * (i + 1) as f64, 192.0, 0.5], *n))
        .collect();
    let want: Vec<Option<u64>> = table.iter().map(|r| r.2).collect();
    let ids = summon_rows(b, &c, &rows).await;
    watch(b, 38).await;
    let wrong = check_rows(&c.events_since(0), &ids, &want);
    assert!(wrong.is_empty(), "persistence rows:\n{}", wrong.join("\n"));
    c.assert_healthy();
}

/// Teleports every zombie to (2.5, 192.0, 0.5) (squared distance 16388)
/// with the operator's `/tp` and returns the reply tick.
async fn tp_zombie_beyond_128(b: &Backend, c: &Client) -> u64 {
    let m = c.mark();
    ok(
        b,
        c,
        "tp @e[type=minecraft:zombie] 2.5 192.0 0.5",
        "commands.teleport.success.location.single",
    )
    .await;
    msgs_at(&c.events_since(m))
        .first()
        .map(|(t, _)| *t)
        .unwrap()
}

/// VANILLA: `world/item/NameTagItem.java` `interactLivingEntity`: a name tag
///   with `custom_name` sets the custom name and, for a `Mob`,
///   `setPersistenceRequired()`; reached through `Mob.interact` →
///   `checkAndHandleImportantInteractions`. A `CustomName` given by NBT only
///   sets the name (`Entity.load`).
/// EXPECT: name-tagging a NoAI zombie sends its name (data 2 "Rex"); after
///   `/tp` beyond 128 blocks it stays for 40 ticks.
/// DETECTS: name tags not making mobs persistent.
async fn name_tag_makes_mob_persistent(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let z = summon(b, &c, "zombie", [0.5, 64.0, 2.5], "{NoAI:1b}").await;
    ok(
        b,
        &c,
        "item replace entity @s hotbar.0 with minecraft:name_tag[minecraft:custom_name=\"Rex\"]",
        "commands.item.entity.replace.success.single.known_item",
    )
    .await;
    c.send(out::set_carried_item(0));
    b.quiet().await;
    let m = c.mark();
    c.send_all(vec![
        out::interact(z.id, 0, [0.0, 1.0, 0.0], false),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(2).await;
    let named = data_values(&c.events_since(m), z.id, 2);
    assert!(
        named
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::OptText(Some(t)) if flat(&t.0) == "Rex")),
        "PRECONDITION: the name tag names the zombie (data 2 = Rex); got {named:?}\n{}",
        fmt_events(&c.events_since(m))
    );
    let m = c.mark();
    tp_zombie_beyond_128(b, &c).await;
    watch(b, 38).await;
    let ev = c.events_since(m);
    assert!(
        removed_ticks(&ev, z.id).is_empty(),
        "a name-tagged zombie is persistent: not removed beyond 128 blocks\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// EXPECT: a NoAI zombie summoned with `CustomName:"Rex"` and then teleported
///   beyond 128 blocks is removed exactly one tick after the `/tp` reply.
/// DETECTS: NBT custom names treated as name tags.
async fn command_name_does_not_make_mob_persistent(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let z = summon(
        b,
        &c,
        "zombie",
        [0.5, 64.0, 2.5],
        "{NoAI:1b,CustomName:\"Rex\"}",
    )
    .await;
    let m = c.mark();
    let t = tp_zombie_beyond_128(b, &c).await;
    watch(b, 8).await;
    let got: Vec<u64> = removed_ticks(&c.events_since(m), z.id)
        .into_iter()
        .map(|r| r - t)
        .collect();
    assert_eq!(got, vec![1], "removal one tick after /tp beyond 128 blocks");
    c.assert_healthy();
}

/// VANILLA: `Mob.aiStep` (runs without AI): with `CanPickUpLoot`, mob
///   griefing on and no pickup delay, `pickUpItem` → `equipItemIfPossible`
///   → `setItemSlotAndDropWhenKilled` and `persistenceRequired = true`;
///   `take` sends `ClientboundTakeItemEntityPacket(item, mob, count)`.
///   `Zombie.wantsToPickUp` accepts a sword into the empty main hand.
/// EXPECT: an iron sword item summoned on a NoAI `CanPickUpLoot` zombie is
///   taken (TakeItemEntity item → zombie, amount 1; SetEquipment main hand
///   iron_sword) within 5 ticks; after `/tp` beyond 128 blocks the zombie
///   stays for 40 ticks.
/// DETECTS: no loot pickup, pickup without persistence.
async fn picked_up_item_makes_mob_persistent(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let z = summon(
        b,
        &c,
        "zombie",
        [0.5, 64.0, 2.5],
        "{NoAI:1b,CanPickUpLoot:1b}",
    )
    .await;
    let item = summon(
        b,
        &c,
        "item",
        [0.5, 64.0, 2.5],
        "{Item:{id:\"minecraft:iron_sword\",count:1},PickupDelay:0s}",
    )
    .await;
    // From the start: on SmolMC the summon's reply wait may already tick.
    let mark = 0;
    step_until(b, &c, mark, 5, "TakeItemEntity sword → zombie", |ev| {
        take_items(ev).iter().any(|t| t.1 == item.id)
    })
    .await;
    b.tick(1).await;
    let ev = c.events_since(0);
    let takes: Vec<(i32, i32, i32)> = take_items(&ev)
        .into_iter()
        .map(|t| (t.1, t.2, t.3))
        .collect();
    let main = equipment(&ev, z.id);
    assert!(
        takes == vec![(item.id, z.id, 1)] && main == vec![(0, "iron_sword".to_string())],
        "zombie takes the sword: TakeItemEntity (item, zombie, 1) and main hand iron_sword; got {takes:?} / {main:?}"
    );
    let m = c.mark();
    tp_zombie_beyond_128(b, &c).await;
    watch(b, 38).await;
    let ev = c.events_since(m);
    assert!(
        removed_ticks(&ev, z.id).is_empty(),
        "a zombie that picked up loot is persistent\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `Mob.serverAiStep` increments `noActionTime` (only with AI:
///   `LivingEntity.aiStep` calls it when `isEffectiveAi()`); `checkDespawn`
///   runs before it in each tick, so at the k-th tick after the summon
///   `noActionTime = k - 1` and the random despawn (`> 600`) is impossible
///   through tick 601; `d < 32²` resets it every tick; NoAI never raises
///   it.
/// EXPECT: night, creative operator: an AI zombie in a glass cell 40 blocks
///   above (d² 1600), an AI zombie in a cell at d² 970 (< 1024) and a NoAI
///   zombie at d² 1636: none removed through tick 601 after its AddEntity;
///   the d² 970 and NoAI zombies are still present after 1000 ticks.
/// DETECTS: random despawn without the 600-tick idle rule, within 32
///   blocks, or for NoAI mobs.
/// LIMITS: whether the d² 1600 AI zombie despawns after tick 601 is random
///   (1/800 per tick) and not asserted.
async fn random_despawn_bounds(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let mut cells = glass_cell([0, 104, 0]);
    cells.extend(glass_cell([3, 95, 0]));
    blocks(b, &cells, "glass").await;
    let rows = [
        ("zombie", [0.5, 104.0, 0.5], "{}"),
        ("zombie", [3.5, 95.0, 0.5], "{}"),
        ("zombie", [6.5, 104.0, 0.5], "{NoAI:1b}"),
    ];
    assert_eq!(
        rows.map(|r| dist_sq(HOME, r.1)),
        [1600.0, 970.0, 1636.0],
        "geometry"
    );
    let ids = summon_rows(b, &c, &rows).await;
    b.tick_bulk(601).await;
    let ev = c.events_since(0);
    let early: Vec<String> = ids
        .iter()
        .filter(|(_, id, t)| removed_ticks(&ev, *id).iter().any(|r| *r <= t + 601))
        .map(|(l, ..)| l.clone())
        .collect();
    b.tick_bulk(399).await;
    let ev = c.events_since(0);
    let late: Vec<String> = ids[1..]
        .iter()
        .filter(|(_, id, _)| !removed_ticks(&ev, *id).is_empty())
        .map(|(l, ..)| l.clone())
        .collect();
    assert!(
        early.is_empty() && late.is_empty(),
        "removed through tick 601: {early:?}; removed in 1000 ticks although within 32 blocks or NoAI: {late:?}"
    );
    c.assert_healthy();
}

/// VANILLA: `Mob.checkDespawn`: on PEACEFUL a type with
///   `!isAllowedInPeaceful()` is discarded before any persistence check
///   (no death: RemoveEntities without EntityEvent 3);
///   `DifficultyCommand` → `MinecraftServer.setDifficulty` sends
///   ChangeDifficulty(0) at once; the next entity tick discards.
/// EXPECT: removed exactly one tick after ChangeDifficulty(0): zombie (plain,
///   PersistenceRequired, CustomName), skeleton, creeper, slime,
///   piglin_brute, hoglin; staying 20 ticks: piglin, shulker, zombie_horse,
///   camel_husk, cow. No EntityEvent 3 for any.
/// DETECTS: persistence or names protecting monsters in Peaceful, the
///   allowed MONSTER types being removed, delayed or killing removal.
async fn peaceful_removes_not_in_peaceful_mobs(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let table: [(&str, &str, bool); 13] = [
        ("zombie", "{NoAI:1b}", true),
        ("zombie", "{NoAI:1b,PersistenceRequired:1b}", true),
        ("zombie", "{NoAI:1b,CustomName:\"Z\"}", true),
        ("skeleton", "{NoAI:1b}", true),
        ("creeper", "{NoAI:1b}", true),
        ("slime", "{NoAI:1b,Size:0}", true),
        ("piglin_brute", "{NoAI:1b}", true),
        ("hoglin", "{NoAI:1b}", true),
        ("piglin", "{NoAI:1b}", false),
        ("shulker", "{NoAI:1b}", false),
        ("zombie_horse", "{NoAI:1b}", false),
        ("camel_husk", "{NoAI:1b}", false),
        ("cow", "{NoAI:1b}", false),
    ];
    let rows: Vec<(&str, [f64; 3], &str)> = table
        .iter()
        .enumerate()
        .map(|(i, (k, n, _))| {
            (
                *k,
                [
                    -12.5 + 3.0 * (i % 7) as f64,
                    64.0,
                    5.5 + 5.0 * (i / 7) as f64,
                ],
                *n,
            )
        })
        .collect();
    let ids = summon_rows(b, &c, &rows).await;
    let m = c.mark();
    ok(b, &c, "difficulty peaceful", "commands.difficulty.success").await;
    wait_events(b, &c, m, 5, "ChangeDifficulty(0)", |ev| {
        last_difficulty(ev) == Some(0)
    })
    .await;
    let ev = c.events_since(m);
    let t_d = ev
        .iter()
        .find(|e| e.id == crate::vanilla_likeness::vanilla::play_cb::CHANGE_DIFFICULTY)
        .map(|e| e.tick)
        .unwrap();
    watch(b, 18).await;
    let ev = c.events_since(m);
    let mut wrong = Vec::new();
    for ((label, id, _), (_, _, removed)) in ids.iter().zip(table.iter()) {
        let got: Vec<u64> = removed_ticks(&ev, *id)
            .into_iter()
            .map(|r| r - t_d)
            .collect();
        let want: Vec<u64> = if *removed { vec![1] } else { vec![] };
        let died = entity_events(&ev, *id).iter().any(|(_, e)| *e == 3);
        if got != want || died {
            wrong.push(format!(
                "{label}: removal after ChangeDifficulty {want:?} without EntityEvent 3; got {got:?}, death event {died}"
            ));
        }
    }
    assert!(wrong.is_empty(), "peaceful rows:\n{}", wrong.join("\n"));
    c.assert_healthy();
}

dual! {
    instant_despawn_distance_depends_on_mob_category => instant_despawn_by_category();
    instant_despawn_needs_distance_strictly_above_the_limit => instant_despawn_exact_boundaries();
    animals_golems_villagers_and_persistent_mobs_never_despawn => never_despawning_types_and_persistence();
    name_tag_makes_a_mob_persistent => name_tag_makes_mob_persistent();
    command_custom_name_does_not_make_a_mob_persistent => command_name_does_not_make_mob_persistent();
    picked_up_item_makes_a_mob_persistent => picked_up_item_makes_mob_persistent();
    random_despawn_needs_600_idle_ticks_and_32_blocks => random_despawn_bounds();
    peaceful_removes_every_not_in_peaceful_mob_next_tick => peaceful_removes_not_in_peaceful_mobs();
}
