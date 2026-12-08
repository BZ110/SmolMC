//! Awaiting independent validation. Direct creative slot packets are not
//! normal container clicks: no mayPlace gate, no remote slot echo required.
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
async fn mode(b: &Backend, a: &Client, creative: bool) {
    match b {
        Backend::SmolMc(s) => s.fixture_game_mode(a, if creative { 1 } else { 0 }).await,
        Backend::Stock(s) => {
            s.gamemode(if creative { "creative" } else { "survival" }, "SlotProbe")
                .await
        }
    }
    b.quiet().await;
    b.tick(1).await;
    assert_eq!(
        a.st().game_mode,
        Some(if creative { 1 } else { 0 }),
        "PRECONDITION authoritative game mode"
    );
}
async fn snapshot(b: &Backend, a: &Client) {
    let m = a.mark();
    b.refresh_inventory(a).await;
    assert!(
        a.events_since(m)
            .iter()
            .any(|e| matches!(e.pkt, Cb::ContainerContent { window: 0, .. })),
        "PRECONDITION authoritative full inventory snapshot"
    );
    a.assert_healthy();
}
async fn send(b: &Backend, a: &Client, slot: i16, value: Option<(&str, i32)>) {
    a.send(out::creative_slot(
        slot,
        value.map(|(it, n)| (vanilla::item_id(it), n)),
    ));
    b.quiet().await;
    b.tick(2).await;
    snapshot(b, a).await;
}
/// VANILLA: ServerboundSetCreativeModeSlotPacket validates stack codec;
/// ServerGamePacketListenerImpl.handleSetCreativeModeSlot gates infinite
/// materials, valid slot 1..45, validData and enabled item. Slot.setByPlayer
/// updates actual inventory and setRemoteSlot prevents ordinary slot echo.
/// InventoryMenu constructor maps grid 1..4, armor 5..8, inventory 9..35,
/// hotbar 36..44, offhand 45. Inventory.setItem delegates equipment mapping.
/// EXPECT: survival set rejected, creative set then replace then clear,
/// survival clear rejected after mode switch; exact all slots/cursor.
/// Grid uses dirt/cobblestone (no one-slot recipe), armor uses valid piece.
/// Separate valid-data cases avoid codec rejection confounding handler.
async fn scenario(
    b: &Backend,
    slot: i16,
    it: &'static str,
    count: i32,
    alt: &'static str,
    alt_count: i32,
) {
    let a = b.join("SlotProbe").await;
    b.freeze().await;
    let sentinel = if slot == 37 { 38 } else { 37 };
    let initial = [(sentinel as usize, "sand", 3)];
    b.set_hotbar_slots(&a, "SlotProbe", &[((sentinel - 36) as usize, "sand", 3)])
        .await;
    snapshot(b, &a).await;
    assert_eq!(a.st().game_mode, Some(0), "PRECONDITION survival");
    assert_inv(&a, &initial, None, "PRECONDITION slot matrix empty target");
    let m = a.mark();
    send(b, &a, slot, Some((it, count))).await;
    assert_inv(&a, &initial, None, "survival raw slot set rejected");
    assert!(
        item_spawns(&a.events_since(m)).is_empty(),
        "survival nonnegative slot no drop"
    );
    mode(b, &a, true).await;
    send(b, &a, slot, Some((it, count))).await;
    assert_inv(
        &a,
        &[initial[0], (slot as usize, it, count)],
        None,
        "creative direct slot exact set",
    );
    send(b, &a, slot, Some((alt, alt_count))).await;
    let expected = [initial[0], (slot as usize, alt, alt_count)];
    assert_inv(
        &a,
        &expected,
        None,
        "creative replaces exact slot without merging",
    );
    mode(b, &a, false).await;
    snapshot(b, &a).await;
    assert_inv(
        &a,
        &expected,
        None,
        "PRECONDITION mode switch preserves inventory",
    );
    send(b, &a, slot, None).await;
    assert_inv(&a, &expected, None, "survival raw clear rejected");
    mode(b, &a, true).await;
    send(b, &a, slot, None).await;
    assert_inv(
        &a,
        &initial,
        None,
        "creative empty stack clears target only",
    );
    a.assert_healthy();
}
macro_rules! rows{($(($name:ident,$slot:literal,$it:literal,$count:literal,$alt:literal,$alt_count:literal)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$slot,$it,$count,$alt,$alt_count).await;})*};}
include!("creative_slot_rows.rs");
async fn outside(b: &Backend, slot: i16) {
    let a = b.join("SlotProbe").await;
    b.freeze().await;
    b.set_hotbar_slots(&a, "SlotProbe", &[(1, "sand", 3)]).await;
    mode(b, &a, true).await;
    snapshot(b, &a).await;
    let init = [(37, "sand", 3)];
    assert_inv(&a, &init, None, "PRECONDITION outside slot fixture");
    let m = a.mark();
    send(b, &a, slot, Some(("dirt", 64))).await;
    assert_inv(&a, &init, None, "invalid nonnegative creative slot ignored");
    assert!(
        item_spawns(&a.events_since(m)).is_empty(),
        "invalid nonnegative slot must not drop"
    );
    send(b, &a, 36, Some(("dirt", 64))).await;
    assert_inv(
        &a,
        &[init[0], (36, "dirt", 64)],
        None,
        "positive valid creative slot control",
    );
    a.assert_healthy();
}
macro_rules! outside_rows{($(($name:ident,$slot:expr)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;outside(&b,$slot).await;})*};}
outside_rows! {(outside_result,0),(outside_46,46),(outside_47,47),(outside_max,i16::MAX)}
/// Negative slot is a drop regardless of exact signed-short value. LivingEntity
/// drop returns null on empty, otherwise spawns once and does not consume a
/// held stack (the packet supplies its own stack). Witness/actor tracked items
/// must agree, survival and empty packet produce no entity.
async fn drop_slot(b: &Backend, slot: i16) {
    let a = b.join("SlotProbe").await;
    let o = b.join("SlotWitness").await;
    b.freeze().await;
    b.move_player(&a, "SlotProbe", [0.5, 64., 0.5], None).await;
    b.move_player(&o, "SlotWitness", [3.5, 64., 0.5], None)
        .await;
    b.set_hotbar_slots(&a, "SlotProbe", &[(0, "stone", 2)])
        .await;
    snapshot(b, &a).await;
    let init = [(36, "stone", 2)];
    assert_inv(&a, &init, None, "PRECONDITION drop fixture");
    assert!(
        item_entities(&a).is_empty() && item_entities(&o).is_empty(),
        "PRECONDITION no prior item entities"
    );
    let am = a.mark();
    let om = o.mark();
    send(b, &a, slot, Some(("snowball", 16))).await;
    assert!(
        item_spawns(&a.events_since(am)).is_empty() && item_spawns(&o.events_since(om)).is_empty(),
        "survival negative slot ignored"
    );
    assert_inv(
        &a,
        &init,
        None,
        "survival negative slot preserves inventory",
    );
    mode(b, &a, true).await;
    let am = a.mark();
    let om = o.mark();
    send(b, &a, slot, None).await;
    assert!(
        item_spawns(&a.events_since(am)).is_empty() && item_spawns(&o.events_since(om)).is_empty(),
        "empty creative drop spawns nothing"
    );
    let am = a.mark();
    let om = o.mark();
    send(b, &a, slot, Some(("snowball", 16))).await;
    b.until(&o,5,"creative negative slot exact dropped stack",|s|s.entities.values().any(|e|matches!(e.meta.get(&ITEM_DATA_INDEX),Some(MetaValue::Stack(st)) if st.name()=="snowball"&&st.count==16))).await;
    let ae = item_spawns(&a.events_since(am));
    let oe = item_spawns(&o.events_since(om));
    assert_eq!(ae.len(), 1, "creative drop actor single spawn");
    assert_eq!(oe.len(), 1, "creative drop witness single spawn");
    assert_eq!(ae[0].1, oe[0].1, "same entity id");
    let expected = vec![(ae[0].1, "snowball".to_string(), 16)];
    assert_eq!(item_entities(&a), expected, "actor exact dropped stack");
    assert_eq!(item_entities(&o), expected, "witness exact dropped stack");
    assert_inv(&a, &init, None, "creative drop independent of held stack");
    a.assert_healthy();
    o.assert_healthy();
}
macro_rules! drops{($(($name:ident,$slot:expr)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;drop_slot(&b,$slot).await;})*};}
drops! {(drop_minus_one,-1),(drop_outside,-999),(drop_min,i16::MIN)}
macro_rules! stock{($(($name:ident,$slot:literal,$it:literal,$n:literal,$alt:literal,$m:literal)),* $(,)?)=>{$(#[tokio::test]#[ignore="needs live stock 26.3"]async fn $name(){let b=Backend::stock("smolmc-flat").await;scenario(&b,$slot,$it,$n,$alt,$m).await;})*};}
stock! {(stock_grid_1,1,"dirt",64,"cobblestone",2),(stock_armor_5,5,"iron_helmet",1,"diamond_helmet",1),(stock_main_35,35,"dirt",64,"cobblestone",2),(stock_offhand_45,45,"dirt",64,"cobblestone",2)}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_outside_max() {
    let b = Backend::stock("smolmc-flat").await;
    outside(&b, i16::MAX).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_negative_min() {
    let b = Backend::stock("smolmc-flat").await;
    drop_slot(&b, i16::MIN).await;
}
