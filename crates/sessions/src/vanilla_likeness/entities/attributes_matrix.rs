use super::generated_mobs::{MobSpec, SUMMONABLE_MOBS, mob_spec};
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;
use std::collections::HashSet;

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

fn check_initial_health(spec: &MobSpec, observed: f32) {
    match spec.id {
        // `AbstractCubeMob.setSpawnSize` picks size 1, 2, or 4 -> MAX_HEALTH = size * size.
        "slime" | "magma_cube" => {
            assert!(
                [1.0, 4.0, 16.0].contains(&observed),
                "{} initial DATA_HEALTH_ID must be 1/4/16 (size^2), got {observed}",
                spec.id
            );
        }
        // `SulfurCube` (`MIN_SIZE=1, MAX_SIZE=2`) overrides `setCubeMobHealth` to `4 * actualSize`.
        "sulfur_cube" => {
            assert!(
                [4.0, 8.0].contains(&observed),
                "{} initial DATA_HEALTH_ID must be 4 or 8 (4 * size), got {observed}",
                spec.id
            );
        }
        // `AbstractHorse.randomizeAttributes` rolls MAX_HEALTH in [15, 30].
        "horse" | "donkey" | "mule" | "llama" | "trader_llama" => {
            assert!(
                (15.0..=30.0).contains(&observed),
                "{} initial DATA_HEALTH_ID must be in 15..=30, got {observed}",
                spec.id
            );
        }
        // `Panda` weak gene sets MAX_HEALTH to 10.0 instead of 20.0.
        "panda" => {
            assert!(
                (observed - 20.0).abs() < 1e-4 || (observed - 10.0).abs() < 1e-4,
                "panda initial DATA_HEALTH_ID must be 20.0 (or 10.0 weak), got {observed}"
            );
        }
        _ => {
            assert!(
                (observed - spec.max_health).abs() < 1e-4,
                "{} initial DATA_HEALTH_ID (index 9) expected {}, got {observed}",
                spec.id,
                spec.max_health
            );
        }
    }
}

async fn verify_mob_pairing_and_health(spec: &MobSpec) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let viewer = s.join("Viewer").await;
    s.fixture_game_mode(&viewer, 1).await;
    s.fixture_time(18_000, true).await;

    let spawn = [3.5, 64.0, 0.5];
    let mark = viewer.mark();
    let id = s.fixture_mob(spec.id, spawn).await;
    s.tick(2).await;

    let ev = viewer.events_since(mark);
    let added: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity {
                id: eid,
                kind,
                pos,
                vel,
                data,
                ..
            } if eid == id => Some((e.seq, kind, pos, vel, data)),
            _ => None,
        })
        .collect();
    assert_eq!(
        added.len(),
        1,
        "expected exactly one AddEntity for {} #{id}:\n{}",
        spec.id,
        fmt_events(&ev)
    );
    assert_eq!(
        added[0].1,
        vanilla::entity_type(spec.entity_type),
        "AddEntity kind mismatch for {}",
        spec.id
    );
    assert_eq!(added[0].2, spawn, "AddEntity pos mismatch for {}", spec.id);
    assert_eq!(
        added[0].3, [0.0; 3],
        "AddEntity vel must be zero for {}",
        spec.id
    );
    assert_eq!(added[0].4, 0, "AddEntity data must be 0 for {}", spec.id);

    let health = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: eid, values } if *eid == id => {
                values.iter().find_map(|(k, v)| match (k, v) {
                    (9, MetaValue::Float(h)) => Some((e.seq, *h)),
                    _ => None,
                })
            }
            _ => None,
        })
        .next()
        .unwrap_or_else(|| {
            panic!(
                "missing initial DATA_HEALTH_ID (index 9) for {} #{id}:\n{}",
                spec.id,
                fmt_events(&ev)
            )
        });
    assert!(
        health.0 > added[0].0,
        "EntityData must follow AddEntity for {}",
        spec.id
    );
    check_initial_health(spec, health.1);
    viewer.assert_healthy();
}

/// VANILLA: `EntityTypes.java` + `DefaultAttributes.java` + `LivingEntity.DATA_HEALTH_ID` (index 9):
/// every summonable mob in `generated_mobs::SUMMONABLE_MOBS` pairs via `AddEntity` with its
/// registered entity type ID, unique entity ID/UUID, and `DATA_HEALTH_ID` equal to its
/// `createAttributes()` `MAX_HEALTH`.
/// EXPECT: all 90 generated summonable mobs spawn with valid pairing packets, distinct IDs/UUIDs,
///   and vanilla initial health metadata.
/// DETECTS: unimplemented mobs (`MISSING FUNCTIONALITY`), wrong protocol kind IDs, ID/UUID reuse,
///   or wrong initial max health.
#[tokio::test(start_paused = true)]
async fn all_summonable_mobs_pairing_and_initial_health_matrix() {
    let mut ids = HashSet::new();
    let mut uuids = HashSet::new();
    for chunk in SUMMONABLE_MOBS.chunks(8) {
        let s = Server::start(Spec::survival()).await;
        s.service.enable_control().expect("enable_control");
        let viewer = s.join("MatrixViewer").await;
        s.fixture_game_mode(&viewer, 1).await;
        s.fixture_time(18_000, true).await;

        for (i, spec) in chunk.iter().enumerate() {
            let spawn = [4.5 + (i as f64) * 5.0, 64.0, 0.5];
            let mark = viewer.mark();
            let id = s.fixture_mob(spec.id, spawn).await;
            assert!(ids.insert(id), "reused entity ID {id} for {}", spec.id);
            s.tick(2).await;

            let ev = viewer.events_since(mark);
            let add = ev.iter().find_map(|e| match e.pkt {
                Cb::AddEntity {
                    id: eid,
                    uuid,
                    kind,
                    pos,
                    ..
                } if eid == id => Some((uuid, kind, pos)),
                _ => None,
            });
            let (uuid, kind, pos) = add.unwrap_or_else(|| {
                panic!(
                    "missing AddEntity for {} #{id}:\n{}",
                    spec.id,
                    fmt_events(&ev)
                )
            });
            assert!(
                uuids.insert(uuid),
                "duplicate UUID {uuid:?} for {}",
                spec.id
            );
            assert_eq!(
                kind,
                vanilla::entity_type(spec.entity_type),
                "wrong kind for {}",
                spec.id
            );
            assert_eq!(pos, spawn, "wrong pos for {}", spec.id);

            let hp = ev
                .iter()
                .find_map(|e| match &e.pkt {
                    Cb::EntityData { id: eid, values } if *eid == id => {
                        values.iter().find_map(|(k, v)| match (k, v) {
                            (9, MetaValue::Float(h)) => Some(*h),
                            _ => None,
                        })
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing DATA_HEALTH_ID index 9 for {}", spec.id));
            check_initial_health(spec, hp);
        }
        viewer.assert_healthy();
    }
}

macro_rules! parameterized_mob_pairing {
    ($($name:ident => $id:literal),* $(,)?) => {
        $(
            /// VANILLA: `EntityTypes` + `DefaultAttributes` + `LivingEntity.DATA_HEALTH_ID` (index 9).
            /// EXPECT: `AddEntity` and `DATA_HEALTH_ID` match the derived vanilla `MobSpec` for `$id`.
            /// DETECTS: missing species support, wrong `entity_type` ID, or wrong initial `MAX_HEALTH`.
            #[tokio::test(start_paused = true)]
            async fn $name() {
                verify_mob_pairing_and_health(mob_spec($id)).await;
            }
        )*
    };
}

parameterized_mob_pairing!(
    pairing_cow => "cow",
    pairing_pig => "pig",
    pairing_sheep => "sheep",
    pairing_chicken => "chicken",
    pairing_villager => "villager",
    pairing_iron_golem => "iron_golem",
    pairing_zombie => "zombie",
    pairing_skeleton => "skeleton",
    pairing_creeper => "creeper",
    pairing_spider => "spider",
    pairing_enderman => "enderman",
    pairing_blaze => "blaze",
    pairing_magma_cube => "magma_cube",
    pairing_wither_skeleton => "wither_skeleton",
    pairing_zombified_piglin => "zombified_piglin",
    pairing_slime => "slime",
);

/// VANILLA: `Mob.checkDespawn` (`unz/net/minecraft/world/entity/Mob.java:755-757`):
/// `if (level.getDifficulty() == Difficulty.PEACEFUL && !getType().isAllowedInPeaceful()) this.discard();`.
/// EXPECT: switching difficulty to `peaceful` discards every spawned mob with
///   `allowed_in_peaceful == false` while keeping `allowed_in_peaceful == true` mobs alive.
/// DETECTS: monsters persisting in peaceful difficulty or passive mobs wrongly despawning.
#[tokio::test(start_paused = true)]
async fn peaceful_difficulty_despawns_disallowed_monsters_and_keeps_allowed_mobs() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let viewer = s.join("Peacekeeper").await;
    s.fixture_game_mode(&viewer, 1).await;
    s.fixture_time(18_000, true).await;

    let sample_ids = [
        "cow",
        "pig",
        "sheep",
        "villager",
        "iron_golem",
        "zombie",
        "skeleton",
        "creeper",
        "spider",
        "blaze",
        "slime",
        "enderman",
    ];
    let mut spawned = Vec::new();
    for (i, id) in sample_ids.iter().enumerate() {
        let spec = mob_spec(id);
        let eid = s
            .fixture_mob(spec.id, [4.5 + (i as f64) * 3.0, 64.0, 0.5])
            .await;
        spawned.push((spec, eid));
    }
    s.tick(2).await;

    s.service
        .invoke_command("difficulty peaceful")
        .expect("invoke difficulty peaceful");
    s.tick(5).await;

    let st = viewer.st();
    for (spec, eid) in spawned {
        let alive = st.entities.contains_key(&eid);
        if spec.allowed_in_peaceful {
            assert!(
                alive,
                "{} (allowed_in_peaceful=true) must survive peaceful difficulty",
                spec.id
            );
        } else {
            assert!(
                !alive,
                "{} (allowed_in_peaceful=false) must despawn in peaceful difficulty",
                spec.id
            );
        }
    }
    drop(st);
    viewer.assert_healthy();
}

async fn check_lava_immunity(spec: &MobSpec) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let viewer = s.join("LavaWatcher").await;
    s.fixture_game_mode(&viewer, 1).await;
    s.fixture_time(18_000, true).await;

    // 1x1 contained stone pit with lava source at [4, 64, 0] so mob cannot walk out.
    for (x, z) in [(3, 0), (5, 0), (4, -1), (4, 1)] {
        for y in 64..=66 {
            s.fixture_block([x, y, z], "stone", &[]).await;
        }
    }
    s.fixture_block([4, 64, 0], "lava", &[("level", "0")]).await;

    let mark = viewer.mark();
    let id = s.fixture_mob(spec.id, [4.5, 64.2, 0.5]).await;
    s.tick(25).await;

    let ev = viewer.events_since(mark);
    let took_damage = ev
        .iter()
        .any(|e| matches!(e.pkt, Cb::DamageEvent { id: eid, .. } if eid == id));
    let on_fire = ev.iter().any(|e| {
        matches!(&e.pkt, Cb::EntityData { id: eid, values } if *eid == id && values.iter().any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 0x01 != 0)))
    });

    if spec.fire_immune {
        assert!(
            !took_damage && !on_fire,
            "fire-immune {} #{id} must take 0 lava/fire damage and not ignite:\n{}",
            spec.id,
            fmt_events(&ev)
        );
    } else {
        assert!(
            took_damage || on_fire,
            "non-fire-immune {} #{id} must take lava damage or ignite in lava:\n{}",
            spec.id,
            fmt_events(&ev)
        );
    }
    viewer.assert_healthy();
}

macro_rules! lava_immunity_tests {
    ($($name:ident => $id:literal),* $(,)?) => {
        $(
            /// VANILLA: `Entity.fireImmune()` (`EntityTypes.Builder.fireImmune()`),
            /// `Entity.lavaIgnite()` & `Entity.lavaHurt()` (`unz/net/minecraft/world/entity/Entity.java:660-679`).
            /// EXPECT: `fire_immune` mobs (`blaze`, `magma_cube`, `zombified_piglin`, `wither_skeleton`)
            ///   take 0 lava/fire damage; non-immune mobs ignite and take 4.0 lava damage.
            /// DETECTS: missing `fireImmune` flag or lava ignoring fire immunity.
            #[tokio::test(start_paused = true)]
            async fn $name() {
                check_lava_immunity(mob_spec($id)).await;
            }
        )*
    };
}

lava_immunity_tests!(
    fire_immune_blaze_takes_no_lava_damage => "blaze",
    fire_immune_magma_cube_takes_no_lava_damage => "magma_cube",
    fire_immune_zombified_piglin_takes_no_lava_damage => "zombified_piglin",
    fire_immune_wither_skeleton_takes_no_lava_damage => "wither_skeleton",
    non_immune_cow_takes_lava_damage => "cow",
    non_immune_zombie_takes_lava_damage => "zombie",
    non_immune_skeleton_takes_lava_damage => "skeleton",
    non_immune_creeper_takes_lava_damage => "creeper",
);

/// VANILLA: `ChunkMap.TrackedEntity.updatePlayer` (`unz/net/minecraft/server/level/ChunkMap.java:1605-1628`):
/// `visibleRange = min(type.clientTrackingRange() * 16, playerViewDistance * 16)`.
/// For `bat` (`clientTrackingRange = 5` -> `80` blocks), horizontal distance `84 > 80` is outside
/// tracking range, whereas `72 <= 80` is inside; for `cow` (`clientTrackingRange = 10` -> `min(160, 128)`),
/// `84` blocks is inside tracking range.
/// EXPECT: `bat` at `x=84.5` is untracked from `[0.5, 64.0, 0.5]`, pairs when viewer moves to `x=12.5`,
///   and unpairs again when returning to `x=0.5`, while `cow` at `x=84.5` remains tracked at `x=0.5`.
/// DETECTS: hardcoded tracking distance ignoring `EntityType.clientTrackingRange()`.
#[tokio::test(start_paused = true)]
async fn client_tracking_range_boundary_pairs_inside_and_untracks_outside() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let viewer = s.join("RangeScout").await;
    s.fixture_game_mode(&viewer, 1).await;
    viewer.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;

    let bat_spec = mob_spec("bat");
    let cow_spec = mob_spec("cow");
    assert_eq!(bat_spec.client_tracking_range, 5);
    assert_eq!(cow_spec.client_tracking_range, 10);

    let bat_id = s.fixture_mob(bat_spec.id, [84.5, 66.0, 0.5]).await;
    let cow_id = s.fixture_mob(cow_spec.id, [84.5, 64.0, 2.5]).await;
    s.tick(3).await;

    {
        let st = viewer.st();
        assert!(
            st.entities.contains_key(&cow_id),
            "cow (range 10 -> 128 capped) at 84 blocks must be paired"
        );
        assert!(
            !st.entities.contains_key(&bat_id),
            "bat (range 5 -> 80 blocks) at 84 blocks must NOT be paired"
        );
    }

    // Move within 80 blocks of [84.5, 66.0, 0.5] (to x=12.5 -> distance 72 <= 80).
    walk_to(&s, &viewer, [12.5, 64.0, 0.5]).await;
    s.until(
        &viewer,
        10,
        "bat paired inside 80-block tracking range",
        |st| st.entities.contains_key(&bat_id),
    )
    .await;

    // Move back to [0.5, 64.0, 0.5] (distance 84 > 80) and verify bat is untracked.
    walk_to(&s, &viewer, [0.5, 64.0, 0.5]).await;
    s.until(
        &viewer,
        10,
        "bat untracked outside 80-block tracking range",
        |st| !st.entities.contains_key(&bat_id),
    )
    .await;

    viewer.assert_healthy();
}
