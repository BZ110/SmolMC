use std::collections::HashSet;

use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{AutoReply, Client, Server, Spec};

fn sent_batches(client: &Client) -> usize {
    client.st().batches
}

/// VANILLA: `server/network/PlayerChunkSender.java` `sendNextChunks`
/// sends Start, the nearest ready chunks in nondecreasing squared
/// distance, then Finished with the actual count. An unacknowledged
/// first batch uses the initial 9.0 quota. `ChunkMap.updateChunkTracking`
/// announces the center before its new chunks are sent.
/// EXPECT: initial center matches the join position and precedes one
/// well-formed batch with at most nine distinct chunks.
/// DETECTS: missing center, unsorted chunks, duplicates, incorrect count or
/// background quota applied to the first batch.
/// LIMITS: the source does not specify a tie break for equal distances or
/// guarantee readiness of every pending chunk on the first send.
#[tokio::test(start_paused = true)]
async fn first_chunk_batch_has_vanilla_quota_order_and_framing() {
    let server = Server::start(Spec::survival()).await;
    let client = server
        .join_with(
            "View",
            AutoReply {
                chunk_batch: false,
                ..AutoReply::default()
            },
        )
        .await;
    let [x, _, z] = client.position();
    let center = (x.floor() as i32 >> 4, z.floor() as i32 >> 4);
    let mut announced_center = None;
    let mut batches = 0;
    let mut pending = None;
    let mut seen = HashSet::new();
    for event in client.events_since(0) {
        match event.pkt {
            Cb::ChunkCacheCenter { x, z } => announced_center = Some((x, z)),
            Cb::ChunkBatchStart => {
                assert_eq!(announced_center, Some(center), "cache center before batch");
                assert!(
                    pending.replace(Vec::new()).is_none(),
                    "nested ChunkBatchStart"
                );
            }
            Cb::Chunk { x, z, .. } => {
                assert!(seen.insert((x, z)), "duplicate chunk ({x}, {z})");
                let (dx, dz) = (x - center.0, z - center.1);
                pending
                    .as_mut()
                    .expect("chunk before ChunkBatchStart")
                    .push(dx * dx + dz * dz);
            }
            Cb::ChunkBatchFinished { size } => {
                let distances = pending.take().expect("ChunkBatchFinished before Start");
                assert_eq!(size as usize, distances.len(), "batch size and chunk count");
                assert!(
                    (1..=9).contains(&size),
                    "expected at most nine initial chunks, got {size}"
                );
                assert!(
                    distances.is_sorted(),
                    "distance order from {center:?}: {distances:?}"
                );
                batches += 1;
            }
            _ => {}
        }
    }
    assert!(pending.is_none(), "unterminated chunk batch");
    assert_eq!(batches, 1, "exactly one initial batch without feedback");
    client.assert_healthy();
}

/// VANILLA: `server/network/PlayerChunkSender.java` starts with an
/// unacknowledged window of one and switches to ten after the first reply.
/// At desiredChunksPerTick=1, a ready chunk uses the entire tick's quota.
/// EXPECT: holding the reply leaves one outstanding batch. After releasing
/// it, ten single-chunk batches arrive and sending stops until an ACK frees
/// one slot. There are more eligible chunks than the window can hold.
/// DETECTS: no backpressure, keeping the one-batch cap after feedback, wrong
/// quota, or treating one reply as acknowledgment of every pending batch.
#[tokio::test(start_paused = true)]
async fn chunk_ack_opens_ten_slots_and_subsequent_ack_frees_one() {
    let server = Server::start(Spec::survival()).await;
    let client = server
        .join_with(
            "View",
            AutoReply {
                chunk_batch: false,
                ..AutoReply::default()
            },
        )
        .await;
    server.tick(20).await;
    assert_eq!(sent_batches(&client), 1, "initial unacknowledged batch cap");

    let mark = client.mark();
    client.send(out::chunk_batch_received(1.0));
    server.tick(30).await;
    assert_eq!(
        sent_batches(&client),
        11,
        "ten additional batches after first acknowledgment"
    );
    let batches: Vec<_> = client
        .events_since(mark)
        .iter()
        .filter_map(|event| match event.pkt {
            Cb::ChunkBatchFinished { size } => Some((event.tick, size)),
            _ => None,
        })
        .collect();
    assert!(
        batches.iter().all(|(_, size)| *size == 1),
        "quota 1.0: {batches:?}"
    );
    assert!(
        batches.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "one send per tick: {batches:?}"
    );

    client.send(out::chunk_batch_received(1.0));
    server.tick(6).await;
    assert_eq!(
        sent_batches(&client),
        12,
        "one acknowledgment must free exactly one slot"
    );
    client.assert_healthy();
}

/// VANILLA: `ChunkMap.move` detects when the player's `SectionPos` changes
/// and `updateChunkTracking` announces the new center. `SectionPos.blockToSectionCoord`
/// floors the block coordinate before its arithmetic shift by four.
/// EXPECT: crossing x=0 from 0.5 to -0.25 announces chunk -1 once. The origin
/// chunk is still in view, so it must not be forgotten.
/// DETECTS: truncation of negative positions, stale center, and wholesale
/// unload of chunks in both the old and new view.
#[tokio::test(start_paused = true)]
async fn small_negative_x_crossing_updates_center_and_keeps_overlap() {
    let server = Server::start(Spec::survival()).await;
    let client = server.join("View").await;
    assert!(
        client.st().chunks.contains_key(&(0, 0)),
        "initial origin chunk loaded"
    );
    let y = client.position()[1];
    let mark = client.mark();
    client.send_all(vec![
        out::move_pos([-0.25, y, 0.5], true),
        out::client_tick_end(),
    ]);
    server.settle().await;
    server.tick(5).await;
    let events = client.events_since(mark);
    let centers: Vec<_> = events
        .iter()
        .filter_map(|event| match event.pkt {
            Cb::ChunkCacheCenter { x, z } => Some((x, z)),
            _ => None,
        })
        .collect();
    assert_eq!(centers, [(-1, 0)], "center packets after crossing x=0");
    assert!(
        !events
            .iter()
            .any(|event| matches!(event.pkt, Cb::ForgetChunk { x: 0, z: 0 })),
        "origin chunk left the view after a one-chunk shift"
    );
    assert!(client.st().chunks.contains_key(&(0, 0)));
    client.assert_healthy();
}
