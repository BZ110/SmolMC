use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;
use std::collections::{BTreeMap, HashSet};

/// VANILLA: `world/entity/LivingEntity.java` `die` broadcasts entity event 3
/// (`EntityEvent.DEATH`), and `tickDeath` increments `deathTime` once per tick
/// and at `deathTime >= 20` broadcasts entity event 60 (`EntityEvent.POOF`)
/// and calls `remove(Entity.RemovalReason.KILLED)` (`RemoveEntities`).
/// PATH: `ServerPlayer.attack` → `LivingEntity.hurtServer` → `die` →
///   `LivingEntity.tick` → `tickDeath` → `ChunkMap.removeEntity`.
/// EXPECT: killing a cow (`10 HP`) sends `EntityEvent { event: 3 }`, keeps
///   the entity tracked through tick 19, and sends `EntityEvent { event: 60 }`
///   + `RemoveEntities` at tick 20 after death.
/// DETECTS: early/late corpse removal, missing event 3 or 60, instant discard.
#[tokio::test(start_paused = true)]
async fn killed_mob_sends_death_event_3_then_poof_60_and_removal_at_20_ticks() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Slayer").await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let id = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
    s.tick(1).await;
    let mark = a.mark();

    // Diamond sword deals 7.0 base damage; wait 12 ticks (>10 invuln half-window)
    // and full-charge again (or crit) to finish 10 HP cow.
    a.send(out::attack(id));
    s.tick(13).await;
    a.send(out::attack(id));
    s.settle().await;
    s.until(&a, 5, "EntityEvent 3 (death) on killed cow", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id: eid, event: 3 } if eid == id))
    })
    .await;

    let death_tick = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::EntityEvent { id: eid, event: 3 } if eid == id => Some(e.tick),
            _ => None,
        })
        .unwrap();

    // Through death_tick + 19, entity must still be tracked and no event 60 yet.
    let advance_to_19 = (death_tick + 19).saturating_sub(s.now());
    s.tick(advance_to_19).await;
    let ev19 = a.events_since(mark);
    assert!(
        a.st().entities.contains_key(&id),
        "cow removed before deathTime 20:\n{}",
        fmt_events(&ev19)
    );
    assert!(
        !ev19
            .iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id: eid, event: 60 } if eid == id)),
        "poof event 60 emitted before tick 20:\n{}",
        fmt_events(&ev19)
    );

    s.tick(1).await;
    let ev20 = a.events_since(mark);
    assert!(
        ev20.iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id: eid, event: 60 } if eid == id)),
        "expected EntityEvent 60 at death_tick + 20:\n{}",
        fmt_events(&ev20)
    );
    assert!(
        !a.st().entities.contains_key(&id),
        "expected RemoveEntities for cow at death_tick + 20:\n{}",
        fmt_events(&ev20)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/LivingEntity.java` `getDefaultGravity` uses
/// `Attributes.GRAVITY = 0.08` (`world/entity/ai/attributes/Attributes.java`),
/// `travelInAir` applies `yd = (yd - gravity) * 0.98`, and landing triggers
/// `LivingEntity.calculateFallDamage(fallDistance, 1.0F)` (`safe_fall_distance = 3.0`).
/// EXPECT: a cow spawned at y=74.0 (10 blocks above grass y=64.0) falls downward
///   on its first tick, lands on y=64.0, and drops health from 10.0 to 3.0 (`10 - 3 = 7` damage).
/// DETECTS: static floating mobs, missing gravity, missing mob fall damage.
#[tokio::test(start_paused = true)]
async fn mob_spawned_in_midair_falls_under_vanilla_gravity_and_takes_fall_damage() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Observer").await;
    let id = s.fixture_mob("cow", [2.5, 74.0, 0.5]).await;
    let mark = a.mark();
    s.tick(30).await;

    let ev = a.events_since(mark);
    let final_pos = a.st().entities.get(&id).map(|e| e.pos);
    assert!(
        final_pos.is_some_and(|p| (p[1] - 64.0).abs() <= 0.1),
        "expected cow to fall from 74.0 to ground 64.0, got {final_pos:?}\n{}",
        fmt_events(&ev)
    );
    let healths: Vec<f32> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: eid, values } if *eid == id => {
                values.iter().find_map(|(k, v)| match (k, v) {
                    (9, MetaValue::Float(h)) => Some(*h),
                    _ => None,
                })
            }
            _ => None,
        })
        .collect();
    assert!(
        healths.iter().any(|&h| (h - 3.0).abs() <= 0.5),
        "10-block fall should deal ~7 damage to 10 HP cow (expected ~3.0 HP), got metadata healths {healths:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `data/minecraft/loot_table/entities/{cow,pig,sheep,zombie,skeleton,creeper}.json`
/// (un-enchanted, non-burning):
/// - `cow`: `leather` 0..=2, `beef` 1..=3
/// - `pig`: `porkchop` 1..=3
/// - `sheep`: `white_wool` 1, `mutton` 1..=2
/// - `zombie`: `rotten_flesh` 0..=2 (or 2.5% rare iron_ingot/carrot/potato)
/// - `skeleton`: `arrow` 0..=2, `bone` 0..=2
/// - `creeper`: `gunpowder` 0..=2
/// EXPECT: killing each mob spawns item entities whose item types and counts
///   fall within the vanilla loot table ranges (non-empty for guaranteed-drop animals).
/// DETECTS: wrong drop item IDs, out-of-range counts, silent mob deaths with no loot.
#[tokio::test(start_paused = true)]
async fn mob_death_drops_within_vanilla_loot_table_bounds() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Hunter").await;
    // Night time so zombie/skeleton do not burn in sunlight (which would smelt or interfere).
    s.fixture_time(18_000, true).await;
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let item_kind = vanilla::entity_type("item");
    let cases: &[(&str, &[(&str, i32, i32)])] = &[
        ("cow", &[("leather", 0, 2), ("beef", 1, 3)]),
        ("pig", &[("porkchop", 1, 3)]),
        ("sheep", &[("white_wool", 1, 1), ("mutton", 1, 2)]),
        (
            "zombie",
            &[
                ("rotten_flesh", 0, 2),
                ("iron_ingot", 0, 1),
                ("carrot", 0, 1),
                ("potato", 0, 1),
            ],
        ),
        ("skeleton", &[("arrow", 0, 2), ("bone", 0, 2)]),
        ("creeper", &[("gunpowder", 0, 2)]),
    ];

    for (mob, allowed) in cases {
        let id = s.fixture_mob(mob, [2.5, 64.0, 0.5]).await;
        let mark = a.mark();
        for _ in 0..4 {
            if !a.st().entities.contains_key(&id) {
                break;
            }
            a.send(out::attack(id));
            s.tick(13).await;
        }
        // Wait up to 25 ticks for death poof + loot spawn; move away so player doesn't auto-pick-up before observing.
        a.send_all(vec![
            out::move_pos([-5.5, 64.0, 0.5], true),
            out::client_tick_end(),
        ]);
        s.tick(25).await;
        let ev = a.events_since(mark);
        let died = ev
            .iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id: eid, event: 3 } if eid == id))
            || ev
                .iter()
                .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)));
        assert!(
            died,
            "{mob} #{id} did not die after 4 hits; loot check cannot pass vacuously:\n{}",
            fmt_events(&ev)
        );
        let mut counts: BTreeMap<String, i32> = BTreeMap::new();
        for e in &ev {
            if let Cb::AddEntity { id: eid, kind, .. } = e.pkt
                && kind == item_kind
            {
                if let Some((name, n)) = ev.iter().find_map(|d| match &d.pkt {
                    Cb::EntityData { id: did, values } if *did == eid => {
                        values.iter().find_map(|(k, v)| match (k, v) {
                            (8, MetaValue::Stack(st)) => Some((st.name().to_string(), st.count)),
                            _ => None,
                        })
                    }
                    _ => None,
                }) {
                    *counts.entry(name).or_default() += n;
                }
            }
        }
        for (item, n) in &counts {
            let effective_key: &str = if *mob == "sheep" && item.ends_with("_wool") {
                "white_wool"
            } else {
                item.as_str()
            };
            let bounds = allowed
                .iter()
                .find(|(k, _, _)| *k == effective_key)
                .unwrap_or_else(|| {
                    panic!("{mob} dropped unexpected item {item} x{n}; got {counts:?}")
                });
            assert!(
                (*n >= bounds.1 && *n <= bounds.2),
                "{mob} drop {item} count {n} outside vanilla [{}, {}]; got {counts:?}",
                bounds.1,
                bounds.2
            );
        }
        for (item, min, _) in *allowed {
            if *min > 0 {
                let got: i32 = if *mob == "sheep" && *item == "white_wool" {
                    counts
                        .iter()
                        .filter(|(k, _)| k.ends_with("_wool"))
                        .map(|(_, v)| *v)
                        .sum()
                } else {
                    counts.get(*item).copied().unwrap_or(0)
                };
                assert!(
                    got >= *min,
                    "{mob} must drop at least {min} {item}, got {counts:?}\n{}",
                    fmt_events(&ev)
                );
            }
        }
        a.send_all(vec![
            out::move_pos([0.5, 64.0, 0.5], true),
            out::client_tick_end(),
        ]);
        s.tick(2).await;
    }
    a.assert_healthy();
}

/// VANILLA: `Entity.ENTITY_COUNTER` (`AtomicInteger.incrementAndGet`) issues
/// strictly increasing entity IDs and `Mth.createInsecureUUID` issues unique UUIDs.
/// EXPECT: spawning 6 mobs and throwing 4 snowballs allocates 10 pairwise-distinct
///   entity IDs and UUIDs with no reuse after removal.
/// DETECTS: ID collisions or recycled entity IDs causing client tracking corruption.
#[tokio::test(start_paused = true)]
async fn entity_ids_never_collide_across_spawn_and_despawn_cycles() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Tracker").await;
    s.fixture_inventory(&a, &[(36, "snowball", 4)]).await;
    let mark = a.mark();
    let mut ids = HashSet::new();
    let mut uuids = HashSet::new();
    ids.insert(a.entity());

    for i in 0..6 {
        let id = s.fixture_mob("cow", [3.5 + f64::from(i), 64.0, 0.5]).await;
        assert!(ids.insert(id), "duplicate mob entity ID {id}");
    }
    for seq in 1..=4 {
        a.send(out::use_item(0, seq, 0.0, 0.0));
        s.tick(2).await;
    }
    for e in a.events_since(mark) {
        if let Cb::AddEntity { id, uuid, .. } = e.pkt {
            ids.insert(id);
            assert!(uuids.insert(uuid), "duplicate entity UUID {uuid:?}");
        }
    }
    assert!(
        ids.len() >= 11,
        "expected >= 11 unique entity IDs, got {}",
        ids.len()
    );
    a.assert_healthy();
}
