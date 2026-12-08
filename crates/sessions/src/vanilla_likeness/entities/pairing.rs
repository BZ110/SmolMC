use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const SPAWN: [f64; 3] = [3.5, 68.0, 0.5];

/// VANILLA: `server/commands/SummonCommand.java` `createEntity` and `summon`
/// load the mob at the specified position and add it to `ServerLevel`.
/// PATH: `ServerLevel.EntityCallbacks.onTrackingStart` → `ChunkMap.addEntity`
/// → `ServerEntity.sendPairingData` → `Entity.getAddEntityPacket`.
/// EXPECT: the first AddEntity for the new mob carries the requested double
/// coordinates, the registered entity type, zero motion and default data 0.
/// DETECTS: wrong wire type, delayed tracking after gravity moves the mob,
/// float-truncated coordinates or velocity erroneously present on pairing.
/// LIMITS: the specimen is summoned without explicit motion or mounting.
async fn pairing_packet(mob: &str) {
    let server = Server::start(Spec::survival()).await;
    let viewer = server.join("Viewer").await;
    let mark = viewer.mark();
    let id = server.fixture_mob(mob, SPAWN).await;
    server.tick(2).await;
    let events = viewer.events_since(mark);
    let packets: Vec<_> = events
        .iter()
        .filter_map(|event| match event.pkt {
            Cb::AddEntity {
                id: target,
                kind,
                pos,
                vel,
                data,
                ..
            } if target == id => Some((kind, pos, vel, data)),
            _ => None,
        })
        .collect();
    assert_eq!(
        packets,
        [(vanilla::entity_type(mob), SPAWN, [0.0; 3], 0)],
        "AddEntity for {mob} #{id}:\n{}",
        fmt_events(&events)
    );
    viewer.assert_healthy();
}

/// VANILLA: `LivingEntity` defines `DATA_LIVING_ENTITY_FLAGS` then health
/// (float index 9 after `Entity`'s eight accessors). The constructor sets
/// health to MAX_HEALTH, replacing the tracked default 1.0.
/// PATH: `ServerEntity` snapshots `SynchedEntityData.getNonDefaultValues()`
/// and `sendPairingData` emits AddEntity followed by this snapshot.
/// EXPECT: initial metadata contains current max health once, after the spawn.
/// WHY: `AbstractCow.createAttributes` and `Pig.createAttributes` set 10,
/// `Sheep.createAttributes` sets 8, and `Zombie`, `AbstractSkeleton` and
/// `Creeper` inherit the 20 defined by `Attributes.MAX_HEALTH`.
/// DETECTS: omitted pairing metadata, wrong field index or serializer, and
/// starting health inconsistent with the vanilla species.
async fn full_health_in_pairing(mob: &str, health: f32) {
    let server = Server::start(Spec::survival()).await;
    let viewer = server.join("Viewer").await;
    let mark = viewer.mark();
    let id = server.fixture_mob(mob, SPAWN).await;
    server.tick(2).await;
    let events = viewer.events_since(mark);
    let added = events
        .iter()
        .find(|event| matches!(event.pkt, Cb::AddEntity { id: target, .. } if target == id))
        .unwrap_or_else(|| {
            panic!(
                "missing AddEntity for {mob} #{id}:\n{}",
                fmt_events(&events)
            )
        });
    let metadata = events.iter().find_map(|event| match &event.pkt {
        Cb::EntityData { id: target, values } if *target == id => Some((event.seq, values)),
        _ => None,
    });
    let (sequence, values) = metadata.unwrap_or_else(|| {
        panic!(
            "missing initial metadata for {mob} #{id}:\n{}",
            fmt_events(&events)
        )
    });
    assert!(
        sequence > added.seq,
        "metadata must follow AddEntity:\n{}",
        fmt_events(&events)
    );
    let entries: Vec<_> = values
        .iter()
        .filter(|(index, _)| *index == 9)
        .map(|(_, value)| value)
        .collect();
    assert_eq!(
        entries,
        [&MetaValue::Float(health)],
        "initial health index 9 for {mob} #{id}:\n{}",
        fmt_events(&events)
    );
    viewer.assert_healthy();
}

macro_rules! mob_pairing {
    ($species:ident, $health:expr) => {
        mod $species {
            /// See `pairing_packet` for the source and wire invariants.
            #[tokio::test(start_paused = true)]
            async fn add_entity_fields() {
                super::pairing_packet(stringify!($species)).await;
            }

            /// See `full_health_in_pairing` for the source and field index.
            #[tokio::test(start_paused = true)]
            async fn initial_health_metadata() {
                super::full_health_in_pairing(stringify!($species), $health).await;
            }
        }
    };
}

mob_pairing!(cow, 10.0);
mob_pairing!(pig, 10.0);
mob_pairing!(sheep, 8.0);
mob_pairing!(zombie, 20.0);
mob_pairing!(skeleton, 20.0);
mob_pairing!(creeper, 20.0);

/// VANILLA: `world/entity/Entity.java` initializes IDs from the static
/// `ENTITY_COUNTER` and initializes each instance's UUID independently.
/// EXPECT: two live specimens of one type receive different wire IDs and
/// UUIDs. A newly tracked specimen cannot overwrite the first on the client.
/// DETECTS: per-species or per-spawn ID reuse and reused UUIDs.
#[tokio::test(start_paused = true)]
async fn simultaneous_same_type_mobs_have_distinct_wire_identities() {
    let server = Server::start(Spec::survival()).await;
    let viewer = server.join("Viewer").await;
    let mark = viewer.mark();
    let a = server.fixture_mob("cow", SPAWN).await;
    let b = server.fixture_mob("cow", [3.5, 68.0, 3.5]).await;
    server.tick(2).await;
    let events = viewer.events_since(mark);
    let identity = |id| {
        events
            .iter()
            .find_map(|Event { pkt, .. }| match pkt {
                Cb::AddEntity {
                    id: target,
                    uuid,
                    kind,
                    ..
                } if *target == id && *kind == vanilla::entity_type("cow") => Some(*uuid),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing cow #{id}:\n{}", fmt_events(&events)))
    };
    assert_ne!(a, b, "two live cows shared an entity ID");
    assert_ne!(identity(a), identity(b), "two live cows shared a UUID");
    {
        let state = viewer.st();
        assert!(state.entities.contains_key(&a) && state.entities.contains_key(&b));
    }
    viewer.assert_healthy();
}
