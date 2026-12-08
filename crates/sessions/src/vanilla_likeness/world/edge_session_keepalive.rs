//! Keep-alive reply validation and tab-list latency (`edge_session`).
//! Status: awaiting independent validation.
//!
//! VANILLA: `server/network/ServerCommonPacketListenerImpl.java`
//! - `keepConnectionAlive` (123-139): once `now - keepAliveTime >= 15000`,
//!   a still-pending challenge disconnects with `disconnect.timeout`;
//!   otherwise a new challenge (`keepAliveChallenge = now`) is sent.
//! - `handleKeepAlive` (84-94): only a reply while `keepAlivePending` with
//!   the pending id is accepted; it sets
//!   `latency = (latency * 3 + (now - keepAliveTime)) / 4` (int division) and
//!   clears the pending bit. Any other reply disconnects with
//!   `disconnect.timeout` at once (not singleplayer owner).
//! - `server/players/PlayerList.java` `tick` (505-510):
//!   `if (++sendAllPlayerInfoIn > 600)` broadcast
//!   `ClientboundPlayerInfoUpdatePacket(EnumSet.of(UPDATE_LATENCY), players)`
//!   and reset the counter to 0: one broadcast every 601 server ticks, to
//!   every player, listing every player in `players` order (join order).
//! - `ClientboundPlayerInfoUpdatePacket.Entry(ServerPlayer)`: latency is
//!   `player.connection.latency()`, seeded from `CommonListenerCookie`
//!   (`createInitial` latency 0; the configuration phase sends no challenge
//!   in under 15 s).
use super::edge_session_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{AutoReply, Client, Server, Spec, fmt_events};

fn challenges(c: &Client) -> Vec<(u64, i64)> {
    c.events_since(0)
        .into_iter()
        .filter_map(|e| match e.pkt {
            Cb::KeepAlive { id } => Some((e.tick, id)),
            _ => None,
        })
        .collect()
}

/// Disables the automatic keep-alive reply and waits for the first Play
/// challenge (at most 15 s after the reply switch plus slack).
async fn first_challenge(b: &Backend, c: &Client) -> (u64, i64) {
    c.st().auto.keep_alive = false;
    wait_for(b, c, KEEP_ALIVE_TICKS + 40, "first Play keep-alive", |st| {
        st.events
            .iter()
            .any(|e| matches!(e.pkt, Cb::KeepAlive { .. }))
    })
    .await;
    challenges(c)[0]
}

/// VANILLA: `ServerCommonPacketListenerImpl.handleKeepAlive`: a reply whose
/// id differs from the pending challenge takes the `else` branch and
/// disconnects with `disconnect.timeout` immediately, without waiting for
/// the 15 s deadline.
/// EXPECT: reply `challenge ^ 1` while the challenge is pending ->
/// Disconnect(`disconnect.timeout`) and a closed connection (SmolMC: stamped
/// at the tick the reply was sent).
/// DETECTS: ignoring mismatched replies, accepting any id, or only timing
/// out at the next deadline.
async fn wrong_id_reply(b: &Backend) {
    let c = b.join("KaWrong").await;
    let (_, id) = first_challenge(b, &c).await;
    let mark = c.mark();
    let sent_at = smol(b).map(Server::now);
    c.send(out::keep_alive(id ^ 1));
    wait_for(b, &c, 5, "disconnect after mismatched keep-alive", |st| {
        st.closed.is_some()
    })
    .await;
    assert_kicked(&c, mark, TIMEOUT);
    if let Some(t) = sent_at {
        let at: Vec<u64> = c
            .events_since(mark)
            .iter()
            .filter(|e| matches!(e.pkt, Cb::Disconnect { .. }))
            .map(|e| e.tick)
            .collect();
        assert_eq!(at, [t], "disconnect must be immediate");
    }
}

/// VANILLA: `handleKeepAlive`: the first matching reply clears
/// `keepAlivePending`; a second reply with the same id then finds no
/// pending challenge and disconnects with `disconnect.timeout`.
/// EXPECT: first reply keeps the connection; the duplicate disconnects.
/// DETECTS: idempotent acceptance of replayed keep-alive replies.
async fn duplicate_reply(b: &Backend) {
    let c = b.join("KaDup").await;
    let (_, id) = first_challenge(b, &c).await;
    let mark = c.mark();
    c.send(out::keep_alive(id));
    settle(b).await;
    pass(b, 5).await;
    assert_connected(&c, mark);
    c.send(out::keep_alive(id));
    wait_for(b, &c, 5, "disconnect after duplicate keep-alive", |st| {
        st.closed.is_some()
    })
    .await;
    assert_kicked(&c, mark, TIMEOUT);
}

/// VANILLA: `PlayerList.tick` latency broadcast and `createPlayerInitializing`.
/// EXPECT: (1) each joiner's own initializing entry carries latency 0;
/// (2) the periodic packet's action set is exactly `{UPDATE_LATENCY}`
/// (byte 0x10, ordinal 4), it reaches both players, and lists both players
/// in join order with one VarInt latency each and nothing else.
/// DETECTS: no periodic latency refresh, a full re-add instead of an
/// UPDATE_LATENCY-only update, partial entry lists, wrong entry order.
/// LIMITS: stock latency values depend on real loopback timing, so the
/// periodic values themselves are asserted only by the SmolMC-only test
/// below.
async fn latency_broadcast_shape(b: &Backend) {
    let a = b.join("LatA").await;
    let c = b.join("LatB").await;
    let (ua, ub) = (a.uuid(), c.uuid());
    for (who, uuid) in [(&a, ua), (&c, ub)] {
        let own: Vec<_> = info_updates(&who.events_since(0))
            .into_iter()
            .flat_map(|(_, _, u)| u.entries)
            .filter(|e| e.uuid == uuid && e.name.is_some())
            .map(|e| e.latency)
            .collect();
        assert_eq!(own, [Some(0)], "initial latency of own entry");
    }
    let marks = (a.mark(), c.mark());
    let latency_only = |events: &[crate::vanilla_likeness::harness::Event]| {
        info_updates(events)
            .into_iter()
            .filter(|(_, _, u)| u.actions == 0x10)
            .collect::<Vec<_>>()
    };
    wait_for(b, &a, 640, "periodic UPDATE_LATENCY broadcast", |st| {
        st.events[marks.0..].iter().any(|e| {
            e.id == crate::vanilla_likeness::vanilla::play_cb::PLAYER_INFO_UPDATE
                && e.raw.first() == Some(&0x10)
        })
    })
    .await;
    settle(b).await;
    for (who, mark) in [(&a, marks.0), (&c, marks.1)] {
        let events = who.events_since(mark);
        let got = latency_only(&events);
        assert!(
            !got.is_empty(),
            "{} received no UPDATE_LATENCY broadcast:\n{}",
            who.st().name,
            fmt_events(&events)
        );
        let (_, _, u) = &got[0];
        let ids: Vec<_> = u.entries.iter().map(|e| e.uuid).collect();
        assert_eq!(ids, [ua, ub], "entries in PlayerList.players order");
        for e in &u.entries {
            assert!(
                e.latency.is_some()
                    && e.name.is_none()
                    && e.game_mode.is_none()
                    && e.listed.is_none()
                    && e.hat.is_none(),
                "latency-only entry: {e:?}"
            );
        }
    }
    a.assert_healthy();
    c.assert_healthy();
}

dual! {
    keep_alive_wrong_id_while_pending_disconnects_immediately
        / stock_keep_alive_wrong_id_while_pending_disconnects_immediately => wrong_id_reply();
    keep_alive_duplicate_reply_after_acceptance_disconnects
        / stock_keep_alive_duplicate_reply_after_acceptance_disconnects => duplicate_reply();
    latency_broadcast_is_update_latency_only_for_every_player_in_join_order
        / stock_latency_broadcast_is_update_latency_only_for_every_player_in_join_order => latency_broadcast_shape();
}

/// VANILLA: `keepConnectionAlive` checks `now - keepAliveTime >= 15000`
/// once per tick; a reply handled before that tick clears the pending bit.
/// EXPECT: a reply sent 299 ticks (14,950 ms) after the challenge keeps the
/// connection; the next challenge arrives exactly 300 ticks after the first
/// (cadence is measured from the send time, not the reply).
/// DETECTS: a deadline shorter than 15,000 ms (e.g. `>` vs `>=` on a
/// tick-rounded clock) or rebasing on the late reply.
/// LIMITS: SmolMC only (virtual clock); stock measures the deadline with
/// `Util.getMillis()` in real time. The unanswered case (disconnect at
/// exactly +300) is `world::session::unanswered_keep_alive_times_out_after_second_period`.
#[tokio::test(start_paused = true)]
async fn keep_alive_reply_on_last_tick_before_deadline_keeps_connection() {
    let server = Server::start(Spec::survival()).await;
    let c = server
        .join_with(
            "KaLate",
            AutoReply {
                keep_alive: false,
                ..AutoReply::default()
            },
        )
        .await;
    server
        .until(&c, KEEP_ALIVE_TICKS + 20, "first challenge", |st| {
            st.events
                .iter()
                .any(|e| matches!(e.pkt, Cb::KeepAlive { .. }))
        })
        .await;
    let (first, id) = challenges(&c)[0];
    server
        .tick(first + KEEP_ALIVE_TICKS - 1 - server.now())
        .await;
    let mark = c.mark();
    c.send(out::keep_alive(id));
    server.settle().await;
    server.tick(1).await;
    assert_connected(&c, mark);
    let ticks: Vec<u64> = challenges(&c).iter().map(|(t, _)| *t).collect();
    assert_eq!(
        ticks,
        [first, first + KEEP_ALIVE_TICKS],
        "challenge ticks after a reply on the last legal tick"
    );
}

/// VANILLA: `handleKeepAlive` latency smoothing and `PlayerList.tick`
/// period (see module doc).
/// EXPECT: the client answers its first challenge 7 ticks (350 ms) late and
/// every later challenge on arrival (0 ms). Each UPDATE_LATENCY broadcast
/// carries `latency` = the vanilla model over the replies handled before
/// that tick: 0 -> (0*3+350)/4 = 87 -> (87*3+0)/4 = 65 -> 48 -> 36 ...; the
/// first broadcast comes within 601 ticks of server start and the next
/// exactly 601 ticks later; the auto-replying peer stays at 0.
/// DETECTS: latency never measured, unsmoothed RTT, float rounding instead
/// of int division, a 600-tick (off-by-one) or wall-clock broadcast period.
/// LIMITS: SmolMC only: exact milliseconds need the virtual clock.
#[tokio::test(start_paused = true)]
async fn latency_is_smoothed_quarter_weight_and_broadcast_every_601_ticks() {
    let server = Server::start(Spec::survival()).await;
    let a = server
        .join_with(
            "LatSlow",
            AutoReply {
                keep_alive: false,
                ..AutoReply::default()
            },
        )
        .await;
    let peer = server.join("LatPeer").await;
    let (ua, up) = (a.uuid(), peer.uuid());
    // Replies handled so far: (tick handled, model latency after it).
    let mut model: Vec<(u64, i32)> = vec![(0, 0)];
    let mut answered = 0usize;
    let mut pending: Option<(u64, i64)> = None;
    let mut broadcasts: Vec<(u64, i32, i32)> = Vec::new();
    let mut seen = 0usize;
    while broadcasts.len() < 2 && server.now() < 1400 {
        server.tick(1).await;
        let now = server.now();
        let cs = challenges(&a);
        if pending.is_none() && cs.len() > answered {
            pending = Some(cs[answered]);
        }
        if let Some((sent, id)) = pending {
            let delay = if answered == 0 { 7 } else { 0 };
            if now >= sent + delay {
                a.send(out::keep_alive(id));
                server.settle().await;
                let last = model.last().unwrap().1;
                let ms = ((now - sent) * 50) as i32;
                model.push((now, (last * 3 + ms) / 4));
                answered += 1;
                pending = None;
            }
        }
        let ups = info_updates(&a.events_since(0));
        for (_, tick, u) in ups
            .into_iter()
            .filter(|(_, _, u)| u.actions == 0x10)
            .skip(seen)
        {
            seen += 1;
            let lat = |uuid| {
                u.entries
                    .iter()
                    .find(|e| e.uuid == uuid)
                    .and_then(|e| e.latency)
                    .unwrap_or(i32::MIN)
            };
            broadcasts.push((tick, lat(ua), lat(up)));
        }
    }
    assert!(
        broadcasts.len() >= 2,
        "fewer than two UPDATE_LATENCY broadcasts by tick {}: {broadcasts:?}",
        server.now()
    );
    let expect = |tick: u64| {
        model
            .iter()
            .rev()
            .find(|(t, _)| *t < tick)
            .map_or(0, |(_, l)| *l)
    };
    let want: Vec<(u64, i32, i32)> = broadcasts
        .iter()
        .map(|(t, _, _)| (*t, expect(*t), 0))
        .collect();
    assert_eq!(
        broadcasts, want,
        "(tick, slow latency, peer latency); replies model {model:?}"
    );
    assert!(broadcasts[0].0 <= 601, "first broadcast {broadcasts:?}");
    assert_eq!(
        broadcasts[1].0 - broadcasts[0].0,
        601,
        "PlayerList.tick period: ++counter > 600"
    );
    assert!(
        broadcasts.iter().any(|(_, l, _)| *l != 0),
        "test design: a non-zero smoothed latency must be broadcast: {broadcasts:?} {model:?}"
    );
    a.assert_healthy();
    peer.assert_healthy();
}
