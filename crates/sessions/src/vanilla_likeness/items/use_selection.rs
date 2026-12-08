//! Active shield use and hotbar selection boundaries. Awaiting independent validation.
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
fn flags(c: &Client, id: i32) -> Option<i8> {
    match c.st().entities.get(&id).and_then(|e| e.meta.get(&8)) {
        Some(MetaValue::Byte(x)) => Some(*x),
        _ => None,
    }
}
/// ServerGamePacketListenerImpl.handleSetCarriedItem: signed short, valid 0..8;
/// stopUsingItem only when valid selection changes and used hand is MAIN_HAND.
/// LivingEntity.startUsingItem/stopUsingItem flags: bit 0 active, bit 1 offhand.
/// A witness must first see active use, then the exact persistent/cancelled
/// state, and a real release must clear the active bit in a positive control.
async fn scenario(b: &Backend, off: bool, selected: i16, next: i16) {
    let a = b.join("UseProbe").await;
    let o = b.join("UseWitness").await;
    b.freeze().await;
    b.move_player(&a, "UseProbe", [0.5, 64.0, 0.5], None).await;
    b.move_player(&o, "UseWitness", [3.5, 64.0, 0.5], None)
        .await;
    let slot = if off { 45 } else { 36 + selected as usize };
    let init = [(slot, "shield", 1)];
    match b {
        Backend::SmolMc(s) => s.fixture_inventory(&a, &init).await,
        Backend::Stock(s) => {
            s.clear("UseProbe").await;
            let target = if off {
                "weapon.offhand".into()
            } else {
                format!("hotbar.{selected}")
            };
            s.run(
                &format!("item replace entity UseProbe {target} with minecraft:shield 1"),
                "Replaced ",
            )
            .await;
        }
    }
    a.send(out::set_carried_item(selected));
    b.quiet().await;
    b.tick(2).await;
    b.refresh_inventory(&a).await;
    assert_inv(&a, &init, None, "PRECONDITION shield held");
    let id = a.entity();
    b.until(&o, 10, "PRECONDITION witness paired", |st| {
        st.entities.contains_key(&id)
    })
    .await;
    a.send(out::use_item(if off { 1 } else { 0 }, 1, 0.0, 0.0));
    b.quiet().await;
    b.tick(2).await;
    let active = if off { 3 } else { 1 };
    assert_eq!(
        flags(&o, id).map(|f| f & 3),
        Some(active),
        "PRECONDITION active shield use observed"
    );
    let am = a.mark();
    a.send(out::set_carried_item(next));
    b.quiet().await;
    b.tick(3).await;
    let cancels = (0..9).contains(&next) && next != selected && !off;
    a.assert_healthy();
    o.assert_healthy();
    let state = flags(&o, id).expect(
        "selection must preserve tracked actor and living flags after active-use prerequisite",
    );
    assert_eq!(
        state & 1,
        if cancels { 0 } else { 1 },
        "active use after selection {selected}->{next}, offhand={off}"
    );
    if !cancels {
        assert_eq!(state & 3, active, "used hand preserved");
    }
    assert!(
        !a.events_since(am)
            .iter()
            .any(|e| matches!(e.pkt, Cb::HeldSlot { .. })),
        "selection must not echo held-slot correction"
    );
    b.refresh_inventory(&a).await;
    assert_inv(&a, &init, None, "selection preserves inventory");
    if cancels {
        a.send(out::set_carried_item(selected));
        b.quiet().await;
        b.tick(1).await;
        a.send(out::use_item(0, 2, 0.0, 0.0));
        b.quiet().await;
        b.tick(2).await;
        assert_eq!(
            flags(&o, id).map(|f| f & 3),
            Some(1),
            "positive restart after cancellation"
        );
    }
    a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 3));
    b.quiet().await;
    b.tick(2).await;
    assert_eq!(
        flags(&o, id).map(|f| f & 1),
        Some(0),
        "positive release clears active use"
    );
    a.assert_healthy();
    o.assert_healthy();
}
macro_rules! rows{($(($name:ident,$off:literal,$old:literal,$next:expr)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$off,$old,$next).await;})*};}
rows! {(main_change_0_8,false,0,8),(main_change_8_0,false,8,0),(main_change_4_5,false,4,5),(main_same_0,false,0,0),(main_same_8,false,8,8),(main_invalid_neg,false,4,-1),(main_invalid_min,false,4,i16::MIN),(main_invalid_nine,false,4,9),(main_invalid_max,false,4,i16::MAX),
(off_change_0_8,true,0,8),(off_change_8_0,true,8,0),(off_change_4_5,true,4,5),(off_same_0,true,0,0),(off_same_8,true,8,8),(off_invalid_neg,true,4,-1),(off_invalid_min,true,4,i16::MIN),(off_invalid_nine,true,4,9),(off_invalid_max,true,4,i16::MAX)}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_main_change() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, false, 0, 8).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_off_change() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, true, 8, 0).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_main_same() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, false, 8, 8).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_invalid_short() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, false, 4, i16::MIN).await;
}
