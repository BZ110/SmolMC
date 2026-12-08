//! Helpers for the `world::edge_wres_feat_*` sub-slice (feature-pack
//! worlds, exact End gateway search, command minecart on an activator rail).
//! Status: awaiting independent validation.
//!
//! Nothing here computes an expected value. The helpers drive setup on both
//! backends and decode packets the shared harness leaves untyped, each from
//! the vanilla codec cited (paths relative to `unz/net/minecraft/`).
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;
use std::time::Duration;

use super::edge_cmds_support::{op, wait_events};
use super::edge_session_support::position;

/// `server.properties` `initial-enabled-packs`
/// (`DedicatedServerProperties` 190 → `getDatapackConfig`, comma list of
/// pack ids). Built-in feature pack ids are their directory names under
/// `data/minecraft/datapacks/` (`BuiltInPackSource.discoverPacksInPath` →
/// `pathToId`): `minecart_improvements`, `redstone_experiments`,
/// `trade_rebalance`; the vanilla pack id is `vanilla`
/// (`BuiltInPackSource.VANILLA_ID`).
pub(super) fn packs(list: &str) -> StockOptions {
    StockOptions::default().property("initial-enabled-packs", list)
}

/// Joins `name`, waits for its first position and makes it an operator
/// (stock console `op`; SmolMC `grant_operator`, MISSING FUNCTIONALITY).
pub(super) async fn join_op(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    b.quiet().await;
    position(b, &c).await;
    op(b, &c).await;
    c
}

/// A setup command: console on stock (waits for a line containing one of
/// `expect`, bounded), the harness console on SmolMC (MISSING FUNCTIONALITY
/// until SmolMC has one).
pub(super) async fn console(b: &Backend, cmd: &str, expect: &[&str]) -> String {
    match b {
        Backend::Stock(s) => {
            let m = s.mark();
            s.command(cmd);
            s.wait_line(
                m,
                |l| expect.iter().any(|e| l.contains(e)),
                Duration::from_secs(60),
                cmd,
            )
            .await
        }
        Backend::SmolMc(s) => {
            s.console(cmd).await;
            String::new()
        }
    }
}

/// `/fill` from the console, retried (bounded) while the target chunks are
/// still loading after a `forceload add` (`BlockPosArgument
/// .getLoadedBlockPos` → `argument.pos.unloaded` "That position is not
/// loaded").
pub(super) async fn fill_loaded(b: &Backend, cmd: &str) {
    for _ in 0..40 {
        let line = console(
            b,
            cmd,
            &["Successfully filled", "No blocks were filled", "not loaded"],
        )
        .await;
        if !line.contains("not loaded") {
            return;
        }
        b.quiet().await;
    }
    panic!("ENV: `{cmd}` still reports unloaded chunks after 40 attempts");
}

/// One `NewMinecartBehavior.MinecartStep` (`STREAM_CODEC`: `Vec3.STREAM_CODEC`
/// position (3 doubles), `Vec3.STREAM_CODEC` movement, `ROTATION_BYTE` yRot,
/// `ROTATION_BYTE` xRot, `FLOAT` weight).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Step {
    pub pos: [f64; 3],
    pub movement: [f64; 3],
    pub y_rot: i8,
    pub x_rot: i8,
    pub weight: f32,
}

/// Every `ClientboundMoveMinecartPacket` for `entity` in `ev`, in order:
/// VarInt entity id, then `MinecartStep.STREAM_CODEC.apply(list())`
/// (VarInt count + steps).
pub(super) fn minecart_packets(ev: &[Event], entity: i32) -> Vec<Vec<Step>> {
    ev.iter()
        .filter(|e| e.id == cb::MOVE_MINECART_ALONG_TRACK)
        .filter_map(|e| {
            let mut r = Rd::new(&e.raw);
            let id = r.varint().unwrap();
            if id != entity {
                return None;
            }
            let n = r.varint().unwrap();
            let mut steps = Vec::new();
            for _ in 0..n {
                let pos = [r.f64().unwrap(), r.f64().unwrap(), r.f64().unwrap()];
                let movement = [r.f64().unwrap(), r.f64().unwrap(), r.f64().unwrap()];
                let y_rot = r.i8().unwrap();
                let x_rot = r.i8().unwrap();
                let weight = r.f32().unwrap();
                steps.push(Step {
                    pos,
                    movement,
                    y_rot,
                    x_rot,
                    weight,
                });
            }
            r.finish().unwrap();
            Some(steps)
        })
        .collect()
}

/// `util/debug/DebugSubscriptions.java` registration order (registry id):
/// `redstone_wire_orientations` is the 10th entry (id 9).
pub(super) const SUB_REDSTONE_WIRE_ORIENTATIONS: i32 = 9;

/// `ClientboundDebugBlockValuePacket`: `BlockPos` (long), then
/// `DebugSubscription.Update` (registry VarInt, optional value: bool +
/// value bytes). Returns (pos, subscription, value bytes if present).
pub(super) fn block_values(ev: &[Event]) -> Vec<([i32; 3], i32, Option<Vec<u8>>)> {
    ev.iter()
        .filter(|e| e.id == cb::DEBUG_BLOCK_VALUE)
        .map(|e| {
            let mut rd = Rd::new(&e.raw);
            let pos = rd.block_pos().unwrap();
            let sub = rd.varint().unwrap();
            let v = if rd.bool().unwrap() {
                Some(rd.rest().to_vec())
            } else {
                None
            };
            (pos, sub, v)
        })
        .collect()
}

/// Waits (bounded) for `pred` over the events since `mark` and returns
/// them; failure shows the events.
pub(super) async fn wait_ev(
    b: &Backend,
    c: &Client,
    mark: usize,
    max: u64,
    what: &str,
    pred: impl Fn(&[Event]) -> bool,
) -> Vec<Event> {
    wait_events(b, c, mark, max, what, pred).await
}

/// Waits (bounded) until `pred(client state)` holds without stepping a
/// frozen stock level: stock polls quiet periods (players and the network
/// keep running), SmolMC advances its virtual clock.
pub(super) async fn wait_state(
    b: &Backend,
    c: &Client,
    max: u64,
    what: &str,
    pred: impl Fn(&crate::vanilla_likeness::harness::ClientState) -> bool,
) {
    for _ in 0..max {
        if pred(&c.st()) {
            return;
        }
        match b {
            Backend::SmolMc(s) => s.tick(1).await,
            Backend::Stock(s) => s.quiet().await,
        }
    }
    let ok = pred(&c.st());
    if !ok {
        let ev = c.events_since(0);
        fail(
            &format!("`{what}` not reached within {max} polls"),
            &ev[ev.len().saturating_sub(30)..],
        );
    }
}

/// Failure helper with packet context.
pub(super) fn fail(what: &str, ev: &[Event]) -> ! {
    panic!("{what}\n{}", fmt_events(ev))
}

#[test]
fn edge_wres_feat_support_self_check() {
    use crate::vanilla_likeness::harness::codec::Wr;
    use crate::vanilla_likeness::harness::packets::Cb;
    let mut w = Wr(Vec::new());
    w.varint(7).varint(1);
    for v in [1.5f64, 64.1, 5.5, 0.4, 0.0, 0.0] {
        w.f64(v);
    }
    w.u8(0x80).u8(0).f32(0.4);
    let e = Event {
        tick: 0,
        seq: 0,
        id: cb::MOVE_MINECART_ALONG_TRACK,
        pkt: Cb::Other {
            id: cb::MOVE_MINECART_ALONG_TRACK,
            len: 0,
        },
        raw: w.0.clone(),
    };
    let got = minecart_packets(&[e], 7);
    assert_eq!(
        got,
        vec![vec![Step {
            pos: [1.5, 64.1, 5.5],
            movement: [0.4, 0.0, 0.0],
            y_rot: -128,
            x_rot: 0,
            weight: 0.4,
        }]]
    );
    assert!(
        packs("vanilla,minecart_improvements").properties
            == vec![(
                "initial-enabled-packs".to_owned(),
                "vanilla,minecart_improvements".to_owned()
            )]
    );
}
