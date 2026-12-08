//! Candidate wire-level statistics contracts; Awaiting independent validation.
use crate::vanilla_likeness::{
    harness::{
        Client, Spec,
        backend::Backend,
        codec::{DecodeError, R, Rd},
        packets::out,
    },
    vanilla,
};
use std::collections::BTreeMap;
type Stats = BTreeMap<(i32, i32), i32>;
// Stats.java registers stat types in declaration order (mined=0 ... dropped=5 ... custom=8).
// Its makeCustomStat declaration order gives drop=24. BuiltInRegistries bootstraps
// both registries through Stats; MappedRegistry.register assigns by insertion order.
const DROPPED: i32 = 5;
const DROP: (i32, i32) = (8, 24);
// ClientboundAwardStatsPacket.STAT_VALUES_STREAM_CODEC -> map of Stat.STREAM_CODEC
// (registry stat type, type-specific registry value) and VAR_INT count.
fn decode_stats(raw: &[u8]) -> R<Stats> {
    let mut r = Rd::new(raw);
    let n = r.varint()?;
    if n < 0 || n as usize > r.remaining() / 3 {
        return Err(DecodeError(format!("invalid stat map count {n}")));
    }
    let mut result = Stats::new();
    for _ in 0..n {
        let kind = r.varint()?;
        let value = r.varint()?;
        let count = r.varint()?;
        if !(0..=8).contains(&kind) || value < 0 {
            return Err(DecodeError(format!("invalid stat {kind}/{value}={count}")));
        }
        if result.insert((kind, value), count).is_some() {
            return Err(DecodeError("duplicate stat key".into()));
        }
    }
    r.finish()?;
    Ok(result)
}
#[test]
fn candidate_stats_wire_decoder() {
    // Independent hand-encoded example: map size 2, (5,1)=130, (8,24)=2.
    assert_eq!(
        decode_stats(&[2, 5, 1, 0x82, 1, 8, 24, 2]).unwrap(),
        Stats::from([((5, 1), 130), ((8, 24), 2)])
    );
    for invalid in [
        &[0, 0][..],
        &[1, 5, 1][..],
        &[2, 5, 1, 1, 5, 1, 2][..],
        &[0xff, 0xff, 0xff, 0xff, 0x0f][..],
    ] {
        assert!(decode_stats(invalid).is_err());
    }
    assert_eq!(decode_stats(&[0]).unwrap(), Stats::new());
}
async fn request(b: &Backend, a: &Client) -> Stats {
    let mark = a.mark();
    a.send(out::client_command(1));
    b.quiet().await;
    b.tick(2).await;
    let packets: Vec<_> = a
        .events_since(mark)
        .into_iter()
        .filter(|e| e.id == vanilla::play_cb::AWARD_STATS)
        .collect();
    assert_eq!(
        packets.len(),
        1,
        "PRECONDITION: exactly one statistics response to REQUEST_STATS; no downstream stat contents verified if absent"
    );
    decode_stats(&packets[0].raw).expect("exact statistics wire payload")
}
fn relevant(stats: &Stats) -> Stats {
    stats
        .iter()
        .filter(|(key, _)| key.0 == DROPPED || **key == DROP)
        .map(|(k, v)| (*k, *v))
        .collect()
}
async fn drop_action(b: &Backend, a: &Client, item: &str, before: i32, all: bool) {
    a.send(out::player_action(if all { 4 } else { 5 }, [0, 0, 0], 0, 0));
    b.quiet().await;
    b.tick(1).await;
    b.refresh_inventory(a).await;
    let expected = if all { 0 } else { (before - 1).max(0) };
    let held = a.st().inventory[36].clone();
    assert_eq!(
        held.count, expected,
        "PRECONDITION: selected stack after drop"
    );
    if expected > 0 {
        assert_eq!(held.name(), item, "PRECONDITION: remaining item identity");
    }
    // Predicted drop spawn may be suppressed for self; inventory is authoritative.
    // Only an observer can establish the entity spawn (separate tests elsewhere).
}
/// ServerPlayer.drop(boolean) -> Inventory.removeFromSelected -> ServerPlayer.drop
/// awards ITEM_DROPPED by removed count, CUSTOM DROP once per nonempty throw.
/// ServerStatsCounter.sendStats snapshots and clears dirty keys; subsequent
/// requests do not resend unchanged item statistics. Other tick-driven custom
/// stats are intentionally not constrained. Fresh backend/player each case.
async fn scenario(b: &Backend, item: &str, n: i32, all: bool, follow: bool) {
    let a = b.join("StatProbe").await;
    b.freeze().await;
    b.set_hotbar0(&a, "StatProbe", Some((item, n))).await;
    b.refresh_inventory(&a).await;
    {
        let held = a.st().inventory[36].clone();
        assert_eq!(
            (held.name(), held.count),
            (item, n),
            "PRECONDITION: exact selected stack"
        );
    }
    drop_action(b, &a, item, n, all).await;
    let key = (DROPPED, vanilla::item_id(item));
    let removed = if all { n } else { 1 };
    assert_eq!(
        relevant(&request(b, &a).await),
        Stats::from([(key, removed), (DROP, 1)]),
        "drop count and event count are distinct statistics"
    );
    if follow {
        assert!(
            relevant(&request(b, &a).await).is_empty(),
            "unchanged statistics must not be resent"
        );
        if !all && n > 1 {
            drop_action(b, &a, item, n - 1, true).await;
            assert_eq!(
                relevant(&request(b, &a).await),
                Stats::from([(key, n), (DROP, 2)]),
                "dirty statistics transmit cumulative values, not deltas"
            );
        }
        drop_action(b, &a, item, 0, true).await;
        assert!(
            relevant(&request(b, &a).await).is_empty(),
            "empty drop must not dirty either statistic"
        );
    }
    a.assert_healthy();
}
macro_rules! cases {($(($name:ident,$item:literal,$n:literal,$all:literal,$follow:literal)),* $(,)?)=>{$(
#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$item,$n,$all,$follow).await;}
)*};}
cases!(
    (stone_1_one, "stone", 1, false, false),
    (stone_1_all, "stone", 1, true, false),
    (stone_2_one, "stone", 2, false, false),
    (stone_2_all, "stone", 2, true, false),
    (stone_64_one, "stone", 64, false, false),
    (stone_64_all, "stone", 64, true, false),
    (snowball_1_one, "snowball", 1, false, false),
    (snowball_1_all, "snowball", 1, true, false),
    (snowball_2_one, "snowball", 2, false, false),
    (snowball_2_all, "snowball", 2, true, false),
    (snowball_16_one, "snowball", 16, false, false),
    (snowball_16_all, "snowball", 16, true, false),
    (ender_pearl_1_one, "ender_pearl", 1, false, false),
    (ender_pearl_1_all, "ender_pearl", 1, true, false),
    (ender_pearl_2_one, "ender_pearl", 2, false, false),
    (ender_pearl_2_all, "ender_pearl", 2, true, false),
    (ender_pearl_16_one, "ender_pearl", 16, false, false),
    (ender_pearl_16_all, "ender_pearl", 16, true, false),
    (diamond_1_one, "diamond", 1, false, false),
    (diamond_1_all, "diamond", 1, true, false),
    (diamond_2_one, "diamond", 2, false, false),
    (diamond_2_all, "diamond", 2, true, false),
    (diamond_64_one, "diamond", 64, false, false),
    (diamond_64_all, "diamond", 64, true, false),
    (stone_dirty_one, "stone", 64, false, true),
    (stone_dirty_all, "stone", 64, true, true),
    (snowball_dirty_one, "snowball", 16, false, true),
    (snowball_dirty_all, "snowball", 16, true, true),
    (ender_pearl_dirty_one, "ender_pearl", 16, false, true),
    (ender_pearl_dirty_all, "ender_pearl", 16, true, true),
    (diamond_dirty_one, "diamond", 64, false, true),
    (diamond_dirty_all, "diamond", 64, true, true),
);
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_stone_cumulative() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "stone", 64, false, true).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_pearl_all() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "ender_pearl", 16, true, true).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_snowball_one() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "snowball", 1, false, true).await;
}
