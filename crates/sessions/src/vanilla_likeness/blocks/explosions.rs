use super::util::*;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Server};
use crate::vanilla_likeness::vanilla;

const TNT_CENTER: [f64; 3] = [2.5, 64.0, 0.5];

async fn prime_with(item: &str) -> (Server, Client, usize, u64) {
    let (server, client) = setup(item).await;
    server
        .fixture_block(P, "tnt", &[("unstable", "false")])
        .await;
    server.tick(1).await;
    let mark = client.mark();
    use_on(&client, P, WEST, face_center(WEST), 1);
    server.settle().await;
    let tick = server.now();
    (server, client, mark, tick)
}

/// VANILLA: `world/level/block/TntBlock.java` `useItemOn` and `prime`.
/// Flint and steel and fire charges both remove the block, spawn PrimedTnt,
/// and play TNT_PRIMED through `SoundSource.BLOCKS` at volume and pitch 1.
/// `PrimedTnt` constructs the initial velocity with horizontal magnitude
/// 0.02 at a random angle, and `0.2F` upward.
/// EXPECT: one entity at the block center, the block becomes air, the sound
/// reaches the player and the tool takes one wear point or consumes a charge.
/// DETECTS: missing state, animation/sound input, motion or incorrect item cost.
async fn priming(item: &str) {
    let (server, client, mark, _) = prime_with(item).await;
    server.tick(1).await;
    let events = client.events_since(mark);
    let tnt: Vec<_> = events
        .iter()
        .filter_map(|event| match event.pkt {
            Cb::AddEntity { kind, pos, vel, .. } if kind == vanilla::entity_type("tnt") => {
                Some((pos, vel))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        tnt.len(),
        1,
        "one primed TNT for {item}:\n{}",
        show(&events)
    );
    let (position, [x, y, z]) = tnt[0];
    assert_eq!(position, TNT_CENTER);
    // The vector's largest component is < 1. LpVec3 rounds each axis at
    // scale 1, with error <= 1/32766. The horizontal norm error is bounded by
    // the Euclidean norm of the two horizontal quantization errors.
    let q = 1.0 / 32766.0;
    assert!(
        (x.hypot(z) - 0.02).abs() <= 2.0f64.sqrt() * q,
        "TNT launch velocity {:?}",
        tnt[0].1
    );
    assert!(
        (y - f64::from(0.2_f32)).abs() <= q,
        "vertical TNT launch velocity {y}"
    );
    assert_eq!(block_at(&client, P), vanilla::default_state("air"));

    let sound: Vec<_> = events
        .iter()
        .filter_map(|event| match &event.pkt {
            Cb::Sound {
                sound,
                inline,
                source,
                volume,
                pitch,
                ..
            } if inline.as_deref() == Some("minecraft:entity.tnt.primed")
                || *sound == vanilla::sound("entity.tnt.primed") =>
            {
                Some((*source, *volume, *pitch))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        sound,
        [(SOURCE_BLOCKS, 1.0, 1.0)],
        "TNT prime feedback:\n{}",
        show(&events)
    );
    let held = client.st().inventory[36].clone();
    if item == "flint_and_steel" {
        assert_eq!((held.name(), held.count, held.damage()), (item, 1, Some(1)));
    } else {
        assert!(held.is_empty(), "one fire charge consumed");
    }
    client.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn flint_primes_tnt_with_launch_sound_and_tool_wear() {
    priming("flint_and_steel").await;
}

#[tokio::test(start_paused = true)]
async fn fire_charge_primes_tnt_with_launch_sound_and_consumption() {
    priming("fire_charge").await;
}

/// VANILLA: `world/entity/item/PrimedTnt.java` starts the fuse at 80,
/// decrements once per entity tick, then discards and calls `explode`.
/// `ServerLevel.explode` sends an explosion packet to nearby players.
/// EXPECT: no explosion through tick 79, precisely one at 80, and the
/// original primed entity no longer tracked. Random blast ray outcomes are
/// outside this case.
/// DETECTS: early or late fuse, duplicate explosion, lingering entity.
#[tokio::test(start_paused = true)]
async fn directly_primed_tnt_explodes_at_eighty_ticks() {
    let (server, client, mark, primed) = prime_with("flint_and_steel").await;
    server.tick(79).await;
    let events = client.events_since(mark);
    let entity = events
        .iter()
        .find_map(|event| match event.pkt {
            Cb::AddEntity { kind, id, .. } if kind == vanilla::entity_type("tnt") => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("primed TNT required for fuse check:\n{}", show(&events)));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event.pkt, Cb::Explode { .. })),
        "explosion before tick 80:\n{}",
        show(&events)
    );
    assert!(
        client.st().entities.contains_key(&entity),
        "TNT removed before the fuse reached zero"
    );
    server.tick(1).await;
    let events = client.events_since(mark);
    let explosions: Vec<_> = events
        .iter()
        .filter(|event| matches!(event.pkt, Cb::Explode { .. }))
        .map(|event| event.tick)
        .collect();
    assert_eq!(
        explosions,
        [primed + 80],
        "fuse outcome:\n{}",
        show(&events)
    );
    assert!(
        !client.st().entities.contains_key(&entity),
        "TNT still tracked after explosion"
    );
    client.assert_healthy();
}
