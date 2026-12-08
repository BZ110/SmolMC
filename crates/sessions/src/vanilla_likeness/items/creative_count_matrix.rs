//! Awaiting independent validation. Separate packet decode bounds from
//! handler bounds; source: ItemStack.MAP_CODEC/createOptionalStreamCodec,
//! validatedStreamCodec, ServerboundSetCreativeModeSlotPacket,
//! ServerGamePacketListenerImpl.handleSetCreativeModeSlot, Connection.exceptionCaught.
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
async fn mode(b: &Backend, a: &Client, creative: bool) {
    if creative {
        match b {
            Backend::SmolMc(s) => s.fixture_game_mode(a, 1).await,
            Backend::Stock(s) => s.gamemode("creative", "CountProbe").await,
        }
    }
    b.quiet().await;
    b.tick(1).await;
    assert_eq!(
        a.st().game_mode,
        Some(i8::from(creative)),
        "PRECONDITION mode"
    );
}
async fn snapshot(b: &Backend, a: &Client) {
    let m = a.mark();
    b.refresh_inventory(a).await;
    assert!(
        a.events_since(m)
            .iter()
            .any(|e| matches!(e.pkt, Cb::ContainerContent { window: 0, .. })),
        "PRECONDITION authoritative inventory snapshot"
    );
    a.assert_healthy();
}
/// Count 1..99 is valid CODEC data; item-specific maximum is a separate
/// handler check. A count above item cap but <=99 must not disconnect or
/// mutate the target or spawn a drop. Use a positive same-item at-cap
/// creative control so the no-op check cannot pass on a dropped handler.
async fn over_cap(b: &Backend, item: &'static str, cap: i32, n: i32, drop: bool) {
    let a = b.join("CountProbe").await;
    b.freeze().await;
    mode(b, &a, true).await;
    b.set_hotbar_slots(&a, "CountProbe", &[(0, "stone", 3)])
        .await;
    snapshot(b, &a).await;
    let initial = [(36, "stone", 3)];
    assert_inv(&a, &initial, None, "PRECONDITION cap fixture");
    assert!(
        item_entities(&a).is_empty(),
        "PRECONDITION no item entities"
    );
    let slot = if drop { -1 } else { 36 };
    let m = a.mark();
    a.send(out::creative_slot(slot, Some((vanilla::item_id(item), n))));
    b.quiet().await;
    b.tick(2).await;
    snapshot(b, &a).await;
    assert_inv(
        &a,
        &initial,
        None,
        "over-cap valid-codec packet rejected without inventory mutation",
    );
    assert!(
        item_spawns(&a.events_since(m)).is_empty(),
        "over-cap valid-codec packet no drop"
    );
    let m = a.mark();
    a.send(out::creative_slot(
        slot,
        Some((vanilla::item_id(item), cap)),
    ));
    b.quiet().await;
    b.tick(2).await;
    snapshot(b, &a).await;
    if drop {
        b.until(&a,4,"at-cap positive item drop",|s|s.entities.values().any(|e|matches!(e.meta.get(&ITEM_DATA_INDEX),Some(MetaValue::Stack(st))if st.name()==item&&st.count==cap))).await;
        let drops = item_spawns(&a.events_since(m));
        assert_eq!(drops.len(), 1, "at-cap one drop");
        assert_eq!(
            item_entities(&a),
            vec![(drops[0].1, item.to_string(), cap)],
            "at-cap exact stack"
        );
        assert_inv(
            &a,
            &initial,
            None,
            "at-cap negative slot preserves inventory",
        );
    } else {
        assert_inv(&a, &[(36, item, cap)], None, "at-cap positive direct write");
    }
    a.assert_healthy();
}
macro_rules! cap_rows{($(($name:ident,$it:literal,$cap:literal,$n:literal,$drop:literal)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;over_cap(&b,$it,$cap,$n,$drop).await;})*};}
cap_rows! {(one_2_set,"diamond_sword",1,2,false),(one_99_set,"diamond_sword",1,99,false),(one_2_drop,"diamond_sword",1,2,true),(one_99_drop,"diamond_sword",1,99,true),
(sixteen_17_set,"snowball",16,17,false),(sixteen_99_set,"snowball",16,99,false),(sixteen_17_drop,"snowball",16,17,true),(sixteen_99_drop,"snowball",16,99,true),
(sixtyfour_65_set,"dirt",64,65,false),(sixtyfour_99_set,"dirt",64,99,false),(sixtyfour_65_drop,"dirt",64,65,true),(sixtyfour_99_drop,"dirt",64,99,true)}
/// Optional stream codec interprets ALL signed count<=0 as empty, reading
/// no item or patch bytes. Raw packet deliberately ends after count. This
/// is not a malformed-packet case. Creative clears, survival preserves.
async fn empty_count(b: &Backend, n: i32, creative: bool) {
    let a = b.join("CountProbe").await;
    b.freeze().await;
    mode(b, &a, creative).await;
    b.set_hotbar_slots(&a, "CountProbe", &[(0, "stone", 3), (1, "sand", 2)])
        .await;
    snapshot(b, &a).await;
    let initial = [(36, "stone", 3), (37, "sand", 2)];
    assert_inv(&a, &initial, None, "PRECONDITION nonempty slot");
    let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
    w.i16(36).varint(n);
    a.send(w.finish());
    b.quiet().await;
    b.tick(2).await;
    snapshot(b, &a).await;
    assert_inv(
        &a,
        if creative {
            &initial[1..]
        } else {
            &initial[..]
        },
        None,
        "nonpositive count decodes empty with exact mode gate",
    );
    a.assert_healthy();
}
macro_rules! empty_rows{($(($name:ident,$n:expr,$creative:literal)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;empty_count(&b,$n,$creative).await;})*};}
empty_rows! {(zero_survival,0,false),(minus_one_survival,-1,false),(min_survival,i32::MIN,false),(zero_creative,0,true),(minus_one_creative,-1,true),(min_creative,i32::MIN,true)}
/// Count>99 is rejected by validatedStreamCodec before mode/slot handler.
/// The stock decoder reports genericReason and closes the offending
/// connection; do not constrain JVM-specific exception string formatting.
/// A fresh authoritative peer inventory response establishes server remains
/// responsive after disconnect, independently of the separate ping contract.
async fn invalid_count(b: &Backend, n: i32, creative: bool, slot: i16) {
    let a = b.join("CountProbe").await;
    let o = b.join("CountWitness").await;
    b.freeze().await;
    mode(b, &a, creative).await;
    b.set_hotbar_slots(&o, "CountWitness", &[(0, "sand", 2)])
        .await;
    snapshot(b, &o).await;
    assert_inv(&o, &[(36, "sand", 2)], None, "PRECONDITION peer inventory");
    let m = a.mark();
    a.send(out::creative_slot(
        slot,
        Some((vanilla::item_id("dirt"), n)),
    ));
    b.quiet().await;
    for _ in 0..5 {
        if a.events_since(m)
            .iter()
            .any(|e| matches!(e.pkt, Cb::Disconnect { .. }))
        {
            break;
        }
        b.tick(1).await;
    }
    {
        let events = a.events_since(m);
        let st = a.st();
        assert!(
            events
                .iter()
                .any(|e| matches!(e.pkt, Cb::Disconnect { .. })),
            "count codec rejected with disconnect: closed={:?}, decode_errors={:?}, events={:?}",
            st.closed,
            st.decode_errors,
            events
        );
    }
    let reasons: Vec<_> = a
        .events_since(m)
        .into_iter()
        .filter_map(|e| match e.pkt {
            Cb::Disconnect { reason } => Some(reason.plain()),
            _ => None,
        })
        .collect();
    assert_eq!(reasons.len(), 1, "single disconnect reason");
    assert!(
        reasons[0].starts_with("disconnect.genericReason"),
        "codec exception genericReason: {reasons:?}"
    );
    b.until(&a, 5, "offender transport closed", |s| s.closed.is_some())
        .await;
    assert!(a.st().decode_errors.is_empty(), "client disconnect decoded");
    snapshot(b, &o).await;
    assert_inv(
        &o,
        &[(36, "sand", 2)],
        None,
        "peer inventory remains responsive and unchanged",
    );
}
macro_rules! invalid_rows{($(($name:ident,$n:expr,$creative:literal,$slot:literal)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;invalid_count(&b,$n,$creative,$slot).await;})*};}
invalid_rows! {(hundred_survival_set,100,false,36),(hundred_creative_set,100,true,36),(hundred_survival_drop,100,false,-1),(hundred_creative_drop,100,true,-1),(max_survival_set,i32::MAX,false,36),(max_creative_set,i32::MAX,true,36),(max_survival_drop,i32::MAX,false,-1),(max_creative_drop,i32::MAX,true,-1)}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_over_cap_set() {
    let b = Backend::stock("smolmc-flat").await;
    over_cap(&b, "diamond_sword", 1, 99, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_over_cap_drop() {
    let b = Backend::stock("smolmc-flat").await;
    over_cap(&b, "snowball", 16, 17, true).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_negative_empty() {
    let b = Backend::stock("smolmc-flat").await;
    empty_count(&b, i32::MIN, true).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_invalid_survival() {
    let b = Backend::stock("smolmc-flat").await;
    invalid_count(&b, 100, false, 36).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_invalid_creative() {
    let b = Backend::stock("smolmc-flat").await;
    invalid_count(&b, i32::MAX, true, -1).await;
}
