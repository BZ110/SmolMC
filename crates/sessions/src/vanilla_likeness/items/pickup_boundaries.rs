//! Two-pass collection with near-capacity cursors, reverse order and
//! occupied-click gate; Awaiting independent validation.
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
#[derive(Clone, Copy, Debug)]
enum Layout {
    OneFree,
    TwoPass,
    FullCursor,
    UnderCap,
    CrossPartial,
}
/// VANILLA: AbstractContainerMenu.doClick PICKUP_ALL, Slot.safeTake,
/// ItemStack.getMaxStackSize, Items SNOWBALL/ENDER_PEARL stack limit 16.
/// EXPECT: collect partial stacks before full, scan according to button,
/// never collect unrelated items or exceed capacity. Occupied clicked slot
/// must be a no-op, followed by collection on empty slot.
/// LIMITS: plain components, window 0, stable hotbar slots; no craft output.
async fn scenario(
    b: &Backend,
    item: &'static str,
    cap: i32,
    reverse: bool,
    layout: Layout,
    check_gate: bool,
) {
    let a = b.join("CollectTester").await;
    b.freeze().await;
    let (cursor, initial, expected, final_cursor) = match layout {
        Layout::OneFree => (
            cap - 1,
            [2, cap, 3],
            if reverse { [2, cap, 2] } else { [1, cap, 3] },
            cap,
        ),
        Layout::TwoPass => (1, [2, cap, 3], [0, 6, 0], cap),
        Layout::FullCursor => (cap, [2, cap, 3], [2, cap, 3], cap),
        Layout::UnderCap => (1, [2, 0, 3], [0, 0, 0], 6),
        Layout::CrossPartial => (
            cap - 4,
            [3, cap, 3],
            if reverse { [2, cap, 0] } else { [0, cap, 2] },
            cap,
        ),
    };
    let inv = |counts: [i32; 3]| -> Vec<Slot3> {
        let mut v = vec![(40, "dirt", 2)];
        for (i, n) in counts.into_iter().enumerate() {
            if n > 0 {
                v.push((37 + i, item, n));
            }
        }
        v
    };
    let mut setup = inv(initial);
    setup.push((36, item, cursor));
    let slots: Vec<_> = setup
        .iter()
        .map(|&(i, name, n)| (i - 36, name, n))
        .collect();
    b.set_hotbar_slots(&a, "CollectTester", &slots).await;
    b.refresh_inventory(&a).await;
    assert_inv(&a, &setup, None, "PRECONDITION exact initial stacks");
    async fn send(b: &Backend, a: &Client, slot: i16, button: i8, input: i32) {
        let state = a.st().inventory_state;
        let preds: Vec<_> = (0..46).map(|i| (i, Some(bogus()))).collect();
        a.send(out::container_click(
            0,
            state,
            slot,
            button,
            input,
            &preds,
            Some(bogus()),
        ));
        b.quiet().await;
        b.tick(1).await;
    }
    send(b, &a, 36, 0, PICKUP).await;
    assert_inv(
        &a,
        &inv(initial),
        Some((item, cursor)),
        "PRECONDITION picked-up stack",
    );
    if check_gate {
        send(b, &a, 40, reverse as i8, PICKUP_ALL).await;
        assert_inv(
            &a,
            &inv(initial),
            Some((item, cursor)),
            "occupied clickable slot must reject collection",
        );
    }
    send(b, &a, 36, reverse as i8, PICKUP_ALL).await;
    assert_inv(
        &a,
        &inv(expected),
        Some((item, final_cursor)),
        &format!("collection {item} reverse={reverse} {layout:?}"),
    );
    a.assert_healthy();
}
macro_rules! cases {($($name:ident:$item:literal,$cap:literal,$reverse:literal,$layout:ident;)+)=>{
    $(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$item,$cap,$reverse,Layout::$layout,true).await;})+
};}
cases! {
    stone_ascending_onefree: "stone",64,false,OneFree;
    stone_ascending_twopass: "stone",64,false,TwoPass;
    stone_ascending_fullcursor: "stone",64,false,FullCursor;
    stone_ascending_undercap: "stone",64,false,UnderCap;
    stone_ascending_crosspartial: "stone",64,false,CrossPartial;
    stone_descending_onefree: "stone",64,true,OneFree;
    stone_descending_twopass: "stone",64,true,TwoPass;
    stone_descending_fullcursor: "stone",64,true,FullCursor;
    stone_descending_undercap: "stone",64,true,UnderCap;
    stone_descending_crosspartial: "stone",64,true,CrossPartial;
    snowball_ascending_onefree: "snowball",16,false,OneFree;
    snowball_ascending_twopass: "snowball",16,false,TwoPass;
    snowball_ascending_fullcursor: "snowball",16,false,FullCursor;
    snowball_ascending_undercap: "snowball",16,false,UnderCap;
    snowball_ascending_crosspartial: "snowball",16,false,CrossPartial;
    snowball_descending_onefree: "snowball",16,true,OneFree;
    snowball_descending_twopass: "snowball",16,true,TwoPass;
    snowball_descending_fullcursor: "snowball",16,true,FullCursor;
    snowball_descending_undercap: "snowball",16,true,UnderCap;
    snowball_descending_crosspartial: "snowball",16,true,CrossPartial;
    ender_pearl_ascending_onefree: "ender_pearl",16,false,OneFree;
    ender_pearl_ascending_twopass: "ender_pearl",16,false,TwoPass;
    ender_pearl_ascending_fullcursor: "ender_pearl",16,false,FullCursor;
    ender_pearl_ascending_undercap: "ender_pearl",16,false,UnderCap;
    ender_pearl_ascending_crosspartial: "ender_pearl",16,false,CrossPartial;
    ender_pearl_descending_onefree: "ender_pearl",16,true,OneFree;
    ender_pearl_descending_twopass: "ender_pearl",16,true,TwoPass;
    ender_pearl_descending_fullcursor: "ender_pearl",16,true,FullCursor;
    ender_pearl_descending_undercap: "ender_pearl",16,true,UnderCap;
    ender_pearl_descending_crosspartial: "ender_pearl",16,true,CrossPartial;
}
macro_rules! stock {
    ($name:ident,$item:literal,$cap:literal,$reverse:literal,$layout:ident) => {
        #[tokio::test]
        #[ignore = "needs live stock 26.3"]
        async fn $name() {
            let b = Backend::stock("smolmc-flat").await;
            scenario(&b, $item, $cap, $reverse, Layout::$layout, true).await;
        }
    };
}
stock!(stock_snowball_reverse, "snowball", 16, true, CrossPartial);
stock!(stock_stone_two_pass, "stone", 64, false, TwoPass);
stock!(
    stock_pearl_full_cursor,
    "ender_pearl",
    16,
    false,
    FullCursor
);

// Isolate collection behavior from the separate occupied-click gate; that
// gate remains asserted above. Full cursor cases already reach this path.
macro_rules! positive {($($name:ident:$item:literal,$cap:literal,$reverse:literal,$layout:ident;)+)=>{
    $(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$item,$cap,$reverse,Layout::$layout,false).await;})+
};}
positive! {
    positive_stone_ascending_onefree: "stone",64,false,OneFree;
    positive_stone_ascending_twopass: "stone",64,false,TwoPass;
    positive_stone_ascending_undercap: "stone",64,false,UnderCap;
    positive_stone_ascending_crosspartial: "stone",64,false,CrossPartial;
    positive_stone_descending_onefree: "stone",64,true,OneFree;
    positive_stone_descending_twopass: "stone",64,true,TwoPass;
    positive_stone_descending_undercap: "stone",64,true,UnderCap;
    positive_stone_descending_crosspartial: "stone",64,true,CrossPartial;
    positive_snowball_ascending_onefree: "snowball",16,false,OneFree;
    positive_snowball_ascending_twopass: "snowball",16,false,TwoPass;
    positive_snowball_ascending_undercap: "snowball",16,false,UnderCap;
    positive_snowball_ascending_crosspartial: "snowball",16,false,CrossPartial;
    positive_snowball_descending_onefree: "snowball",16,true,OneFree;
    positive_snowball_descending_twopass: "snowball",16,true,TwoPass;
    positive_snowball_descending_undercap: "snowball",16,true,UnderCap;
    positive_snowball_descending_crosspartial: "snowball",16,true,CrossPartial;
    positive_ender_pearl_ascending_onefree: "ender_pearl",16,false,OneFree;
    positive_ender_pearl_ascending_twopass: "ender_pearl",16,false,TwoPass;
    positive_ender_pearl_ascending_undercap: "ender_pearl",16,false,UnderCap;
    positive_ender_pearl_ascending_crosspartial: "ender_pearl",16,false,CrossPartial;
    positive_ender_pearl_descending_onefree: "ender_pearl",16,true,OneFree;
    positive_ender_pearl_descending_twopass: "ender_pearl",16,true,TwoPass;
    positive_ender_pearl_descending_undercap: "ender_pearl",16,true,UnderCap;
    positive_ender_pearl_descending_crosspartial: "ender_pearl",16,true,CrossPartial;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_positive_two_pass() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "stone", 64, false, Layout::TwoPass, false).await;
}
