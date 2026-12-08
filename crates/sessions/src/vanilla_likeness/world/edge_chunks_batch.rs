//! Chunk batch pacing: `ServerboundChunkBatchReceivedPacket` rate clamping,
//! quota flooring, the unacknowledged-batch window and pending-chunk drops
//! (Awaiting validation).
//!
//! All expected batch sizes come from `SenderModel`, a float-exact port of
//! `server/network/PlayerChunkSender.java` (`sendNextChunks`,
//! `collectChunksToSend`, `onChunkBatchReceivedByClient`).

use super::edge_chunks_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{AutoReply, Client, Spec, fmt_events};

/// Joins and waits for the initial load with automatic acknowledgements,
/// then stops acknowledging. Afterwards `unacknowledgedBatches` is 0.
async fn joined_idle(b: &Backend, name: &str) -> Client {
    let a = b.join(name).await;
    match b {
        Backend::SmolMc(s) => s.tick(40).await,
        Backend::Stock(s) => {
            for _ in 0..12 {
                s.quiet().await;
            }
        }
    }
    a.st().auto.chunk_batch = false;
    for _ in 0..3 {
        pace(b).await;
    }
    a
}

fn sizes(ev: &[crate::vanilla_likeness::harness::Event]) -> Vec<usize> {
    batches(ev)
        .iter()
        .map(|(_, chunks, size)| {
            assert_eq!(
                *size as usize,
                chunks.len(),
                "ChunkBatchFinished.batchSize vs chunks"
            );
            chunks.len()
        })
        .collect()
}

/// VANILLA: `PlayerChunkSender.onChunkBatchReceivedByClient(rate)`:
///   `unacknowledgedBatches` decremented and floored at 0, `desiredChunksPerTick
///   = clamp(rate, 0.01, 64)` (NaN → 0.01), `batchQuota = 1` when nothing is
///   outstanding. `sendNextChunks`: `batchQuota = min(batchQuota + desired,
///   max(1, desired))`, then `collectChunksToSend` takes `Mth.floor(batchQuota)`
///   nearest pending chunks (`Comparators.least` / sorted by
///   `ChunkPos.distanceSquared` to the player chunk) and subtracts the count.
/// PATH: unsolicited ack (nothing outstanding) → step into chunk 1 →
///   `ChunkMap.move` marks the entered column pending → one batch per tick.
/// EXPECT: batch sizes equal `SenderModel` (rate 4.99 → floor 4 each,
///   rate 5.0 → 5 each, remainder last), never acknowledged, and chunk
///   distances nondecreasing across the sequence.
/// DETECTS: rounding instead of flooring, ignoring the requested rate, unsorted
///   batches, a quota that is not capped at max(1, rate).
async fn rate_floors_batch_quota(b: &Backend, rate: f32) {
    let a = joined_idle(b, "A").await;
    let vd = player_view_distance(HARNESS_REQUESTED_VIEW, server_view_distance(&a));
    walk(b, &a, [8.0, 64.0, 0.5], 8.0).await;
    let (entered, _) = view_difference(((0, 0), vd), ((1, 0), vd));
    let mut model = SenderModel {
        desired: 64.0,
        quota: 64.0,
        unack: 0,
        max_unack: 10,
    };
    model.ack(rate);
    let want: Vec<usize> = model
        .run(entered.len(), 40)
        .into_iter()
        .filter(|n| *n > 0)
        .collect();
    let m = a.mark();
    a.send_all(vec![
        out::chunk_batch_received(rate),
        out::move_pos([16.0, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    a.st().position = Some([16.0, 64.0, 0.5]);
    wait_until(b, &a, 40, |st| {
        entered.iter().all(|p| st.chunks.contains_key(p))
    })
    .await;
    pace(b).await;
    let ev = a.events_since(m);
    assert_eq!(
        sizes(&ev),
        want,
        "rate {rate}: batch sizes for {} entered chunks\n{}",
        entered.len(),
        fmt_events(&ev)
    );
    let d: Vec<i32> = chunks_sent(&ev)
        .iter()
        .map(|(x, z)| (x - 1) * (x - 1) + z * z)
        .collect();
    assert!(
        d.is_sorted(),
        "rate {rate}: distance order across batches {d:?}"
    );
    a.assert_healthy();
}

/// VANILLA: as above with a rate below one: `max(1, desired) = 1` caps the
///   quota at 1.0, so one chunk goes out whenever the accumulated quota reaches
///   1.0 again. Rates 0, negative and NaN clamp to 0.01.
/// EXPECT (per driven tick after the ack and step): 0.5 → [1,0,1,0,1,0,1,0];
///   0.25 → [1,0,0,0,1,0,0,0]; 0.0 / -3.0 / NaN → [1,0,0,0,0,0,0,0].
/// WHY: quota after the ack is 1.0; 0.5 and 0.25 accumulate exactly in binary
///   floating point; 0.01 needs 100 ticks.
/// DETECTS: unclamped zero/negative/NaN rates (stall forever or divide), a
///   minimum batch above one, sending every tick regardless of rate.
async fn sub_unit_rate_cadence(b: &Backend, rate: f32) {
    let a = joined_idle(b, "A").await;
    walk(b, &a, [8.0, 64.0, 0.5], 8.0).await;
    pace(b).await;
    let mut model = SenderModel {
        desired: 64.0,
        quota: 64.0,
        unack: 0,
        max_unack: 10,
    };
    model.ack(rate);
    let want = model.run(64, 8);
    begin_exact(b).await;
    send_exact(
        b,
        &a,
        vec![
            out::chunk_batch_received(rate),
            out::move_pos([16.0, 64.0, 0.5], true),
            out::client_tick_end(),
        ],
    )
    .await;
    a.st().position = Some([16.0, 64.0, 0.5]);
    let ticks = drive(b, &[&a], 8).await.remove(0);
    end_exact(b).await;
    let got: Vec<usize> = ticks.iter().map(|ev| sizes(ev).iter().sum()).collect();
    assert_eq!(
        got,
        want,
        "rate {rate}: chunks per driven tick\n{}",
        fmt_ticks(&ticks)
    );
    a.assert_healthy();
}

/// VANILLA: `onChunkBatchReceivedByClient` clamps the rate to at most 64.0;
///   `sendNextChunks` caps the quota at `max(1, desired)`.
/// PATH: request view 2 (forget the ring), unsolicited ack at `rate`, request
///   view 8 again: `ChunkMap.tick` marks `set(vd) - set(2)` pending at once.
/// EXPECT: batch sizes equal `SenderModel` for that many pending chunks: 63.5
///   → 63 per batch; 64, 65 and 1000 → 64 per batch (stock: 280 chunks).
/// DETECTS: no upper clamp, rounding 63.5 up.
/// LIMITS: with an advertised server view of 2 no chunk re-enters and the
///   model expects no batch at all.
async fn rate_clamped_to_sixty_four(b: &Backend, rate: f32) {
    let a = joined_idle(b, "A").await;
    let sv = server_view_distance(&a);
    let vd = player_view_distance(HARNESS_REQUESTED_VIEW, sv);
    a.send(client_information(2));
    for _ in 0..4 {
        pace(b).await;
    }
    let (entered, _) = view_difference(((0, 0), player_view_distance(2, sv)), ((0, 0), vd));
    let mut model = SenderModel {
        desired: 64.0,
        quota: 64.0,
        unack: 0,
        max_unack: 10,
    };
    model.ack(rate);
    let want: Vec<usize> = model
        .run(entered.len(), 40)
        .into_iter()
        .filter(|n| *n > 0)
        .collect();
    let m = a.mark();
    a.send_all(vec![
        out::chunk_batch_received(rate),
        client_information(HARNESS_REQUESTED_VIEW as i8),
    ]);
    wait_until(b, &a, 40, |st| {
        entered.iter().all(|p| st.chunks.contains_key(p))
    })
    .await;
    pace(b).await;
    let ev = a.events_since(m);
    assert_eq!(
        sizes(&ev),
        want,
        "rate {rate}: batch sizes for {} chunks\n{}",
        entered.len(),
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `onChunkBatchReceivedByClient` floors `unacknowledgedBatches` at
///   0 and sets `maxUnacknowledgedBatches = 10`; `sendNextChunks` sends only
///   while `unacknowledgedBatches < maxUnacknowledgedBatches`.
/// PATH: SmolMC joins without acknowledging (one batch outstanding); stock
///   joins normally, stops acknowledging and re-requests view 8 after view 2
///   (nothing outstanding). Then four acks at rate 1.0 arrive at once.
/// EXPECT: exactly ten single-chunk batches, then nothing for ten more
///   ticks; one further ack releases exactly one more batch.
/// DETECTS: negative outstanding counts that widen the window to 13, a
///   window other than ten, or acknowledgements that free every slot.
async fn surplus_acks_do_not_widen_window(b: &Backend) {
    let a = match b {
        Backend::SmolMc(s) => {
            let a = s
                .join_with(
                    "A",
                    AutoReply {
                        chunk_batch: false,
                        ..AutoReply::default()
                    },
                )
                .await;
            s.tick(5).await;
            a
        }
        Backend::Stock(_) => {
            let a = joined_idle(b, "A").await;
            a.send(client_information(2));
            for _ in 0..4 {
                pace(b).await;
            }
            a
        }
    };
    let m = a.mark();
    let mut burst = vec![out::chunk_batch_received(1.0); 4];
    if b.is_stock() {
        burst.push(client_information(HARNESS_REQUESTED_VIEW as i8));
    }
    a.send_all(burst);
    enough(b).await;
    let ev = a.events_since(m);
    assert_eq!(
        sizes(&ev),
        vec![1; 10],
        "window after surplus acks\n{}",
        fmt_events(&ev)
    );
    let m2 = a.mark();
    a.send(out::chunk_batch_received(1.0));
    enough(b).await;
    assert_eq!(
        sizes(&a.events_since(m2)),
        vec![1],
        "one ack frees one slot"
    );
    a.assert_healthy();
}

/// Enough time for ten one-per-tick batches plus ten idle ticks.
async fn enough(b: &Backend) {
    for _ in 0..if b.is_stock() { 12 } else { 25 } {
        pace(b).await;
    }
}

/// VANILLA: `PlayerChunkSender.dropChunk`: `if (!pendingChunks.remove(pos) &&
///   player.isAlive()) send(ClientboundForgetLevelChunkPacket)`. A chunk that
///   left the view while still pending is removed silently and never sent.
/// PATH: rate 0.01 (one chunk, then ~100 ticks of stall), step into chunk 1,
///   step back into chunk 0, then acknowledge at 64.
/// EXPECT: the step back forgets exactly the chunks that were actually sent
///   from the entered column; after the ack the client receives exactly the
///   column that re-entered and none of the dropped pending chunks.
/// DETECTS: Forget packets for never-sent chunks, pending chunks that leak
///   out after leaving the view, re-entered chunks that are not resent.
async fn pending_chunks_leave_without_forget(b: &Backend) {
    let a = joined_idle(b, "A").await;
    let vd = player_view_distance(HARNESS_REQUESTED_VIEW, server_view_distance(&a));
    walk(b, &a, [8.0, 64.0, 0.5], 8.0).await;
    let (entered, left) = view_difference(((0, 0), vd), ((1, 0), vd));
    let m1 = a.mark();
    a.send_all(vec![
        out::chunk_batch_received(0.0),
        out::move_pos([16.0, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    a.st().position = Some([16.0, 64.0, 0.5]);
    for _ in 0..3 {
        pace(b).await;
    }
    let sent_out = chunks_sent(&a.events_since(m1));
    assert_eq!(sent_out.len(), 1, "rate 0.01: one chunk then stall");
    assert!(
        entered.contains(&sent_out[0]),
        "sent chunk {sent_out:?} from the entered set"
    );
    let m2 = a.mark();
    send_move(&a, [8.0, 64.0, 0.5], true);
    for _ in 0..3 {
        pace(b).await;
    }
    let back = a.events_since(m2);
    assert_eq!(
        forgets(&back),
        sent_out,
        "only the sent chunk is forgotten\n{}",
        fmt_events(&back)
    );
    let m3 = a.mark();
    a.send(out::chunk_batch_received(64.0));
    wait_until(b, &a, 40, |st| {
        left.iter().all(|p| st.chunks.contains_key(p))
    })
    .await;
    for _ in 0..3 {
        pace(b).await;
    }
    let mut got = chunks_sent(&a.events_since(m3));
    got.sort();
    let mut want = left.clone();
    want.sort();
    assert_eq!(got, want, "after the ack: exactly the re-entered column");
    a.assert_healthy();
}

dual! {
    ack_rate_4_99_floors_each_batch_to_4: rate_floors_batch_quota(4.99);
    ack_rate_5_sends_batches_of_5: rate_floors_batch_quota(5.0);
    ack_rate_0_5_sends_one_chunk_every_second_tick: sub_unit_rate_cadence(0.5);
    ack_rate_0_25_sends_one_chunk_every_fourth_tick: sub_unit_rate_cadence(0.25);
    ack_rate_zero_clamps_to_0_01: sub_unit_rate_cadence(0.0);
    ack_rate_negative_clamps_to_0_01: sub_unit_rate_cadence(-3.0);
    ack_rate_nan_clamps_to_0_01: sub_unit_rate_cadence(f32::NAN);
    ack_rate_63_5_floors_to_63: rate_clamped_to_sixty_four(63.5);
    ack_rate_64_sends_64: rate_clamped_to_sixty_four(64.0);
    ack_rate_65_clamps_to_64: rate_clamped_to_sixty_four(65.0);
    ack_rate_1000_clamps_to_64: rate_clamped_to_sixty_four(1000.0);
    surplus_acks_keep_outstanding_at_zero_and_window_at_ten: surplus_acks_do_not_widen_window();
    pending_chunk_leaving_view_is_dropped_without_forget: pending_chunks_leave_without_forget();
}
