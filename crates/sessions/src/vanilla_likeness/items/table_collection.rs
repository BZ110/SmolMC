//! Awaiting independent validation. Collection across the 3x3 grid and
//! inventory, including direction, cap, full-stack priority and occupied gate.
use super::*;
use crate::vanilla_likeness::{
    blocks::util::{P, STAND, UP, use_on},
    harness::backend::Backend,
};
#[derive(Clone, Copy, Debug)]
enum Layout {
    CrossPartial,
    TwoPass,
    FullCursor,
    UnderCap,
    Occupied,
}
fn assert_menu(a: &Client, win: i32, item: &str, counts: [i32; 3], cursor: i32, ctx: &str) {
    let st = a.st();
    assert_eq!(
        st.window,
        Some((win, vanilla::menu("crafting"))),
        "{ctx}: crafting menu remains open"
    );
    assert_eq!(st.window_items.len(), 46, "{ctx}: 46 slots");
    let mut expected = vec![(41, "dirt", 2)];
    for (slot, n) in [1, 39, 40].into_iter().zip(counts) {
        if n > 0 {
            expected.push((slot, item, n));
        }
    }
    expected.sort_unstable();
    let got: Vec<_> = st
        .window_items
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, s)| (i, s.name(), s.count))
        .collect();
    assert_eq!(
        got, expected,
        "{ctx}: exact grid, result and inventory slots"
    );
    if cursor == 0 {
        assert!(st.cursor.is_empty(), "{ctx}: empty cursor");
    } else {
        assert_eq!(
            (st.cursor.name(), st.cursor.count),
            (item, cursor),
            "{ctx}: cursor"
        );
    }
}
async fn send(b: &Backend, a: &Client, win: i32, slot: i16, button: i8, input: i32) {
    let m = a.mark();
    let state = a.st().window_state;
    let preds: Vec<_> = (0..46).map(|i| (i, Some(bogus()))).collect();
    a.send(out::container_click(
        win,
        state,
        slot,
        button,
        input,
        &preds,
        Some(bogus()),
    ));
    b.quiet().await;
    b.tick(2).await;
    a.assert_healthy();
    assert!(
        a.events_since(m)
            .iter()
            .any(|e| matches!(e.pkt, Cb::CursorItem { .. })
                || matches!(e.pkt,Cb::ContainerContent{window,..} if window==win)),
        "PRECONDITION fresh authoritative cursor response; slot={slot} button={button} input={input}"
    );
}
/// VANILLA: world/inventory/AbstractContainerMenu.java doClick PICKUP_ALL,
/// Slot.safeTake, CraftingMenu.canTakeItemForPickAll (excludes result),
/// CraftingMenu constructor (grid 1..9; hotbar 37..45); ItemStack caps.
/// EXPECT: one or two passes across grid and player slots, button==0 asc,
/// every other signed button desc; partial stacks before full; no action if
/// clicked slot occupied or carried full. Preserve unrelated stack.
/// DETECTS: wrong shared-menu traversal, cap, gate, inventory/grid aliasing.
/// LIMITS: no result recipe for single cobblestone/snowball/pearl grid;
/// separate result-exclusion scenario below; no offhand slot in table menu.
async fn scenario(b: &Backend, item: &'static str, cap: i32, button: i8, layout: Layout) {
    let name = "TableCollect";
    let a = b.join(name).await;
    b.freeze().await;
    b.move_player(&a, name, STAND, None).await;
    let (cursor, initial, expected, after) = match layout {
        Layout::CrossPartial => (
            cap - 4,
            [3, cap, 3],
            if button == 0 {
                [0, cap, 2]
            } else {
                [2, cap, 0]
            },
            cap,
        ),
        Layout::TwoPass => (1, [2, cap, 3], [0, 6, 0], cap),
        Layout::FullCursor => (cap, [2, cap, 3], [2, cap, 3], cap),
        Layout::UnderCap => (1, [2, 0, 3], [0, 0, 0], 6),
        Layout::Occupied => (
            cap - 4,
            [3, cap, 3],
            if button == 0 {
                [0, cap, 2]
            } else {
                [2, cap, 0]
            },
            cap,
        ),
    };
    let mut hotbar = vec![(0, item, cursor), (1, item, initial[0]), (4, "dirt", 2)];
    for (i, n) in initial[1..].iter().enumerate() {
        if *n > 0 {
            hotbar.push((2 + i, item, *n));
        }
    }
    b.set_hotbar_slots(&a, name, &hotbar).await;
    b.refresh_inventory(&a).await;
    let init: Vec<_> = hotbar.iter().map(|&(i, it, n)| (36 + i, it, n)).collect();
    assert_inv(&a, &init, None, "PRECONDITION inventory before table");
    b.set_block(P, "crafting_table", &[]).await;
    b.tick(1).await;
    assert_eq!(
        a.st().block(P),
        Some(vanilla::default_state("crafting_table")),
        "PRECONDITION table state"
    );
    let m = a.mark();
    use_on(&a, P, UP, [0.5, 1.0, 0.5], 1);
    b.quiet().await;
    b.until(&a,8,"PRECONDITION crafting menu and authoritative 46 slots",|s|s.window.is_some_and(|(_,kind)|kind==vanilla::menu("crafting"))&&s.events[m..].iter().any(|e|matches!(&e.pkt,Cb::ContainerContent{window,items,..} if *window!=0&&items.len()==46))).await;
    let win = a.st().window.unwrap().0;
    send(b, &a, win, 38, 0, PICKUP).await;
    send(b, &a, win, 1, 0, PICKUP).await;
    send(b, &a, win, 37, 0, PICKUP).await;
    assert_menu(
        &a,
        win,
        item,
        initial,
        cursor,
        "PRECONDITION grid, cursor and full inventory layout",
    );
    if matches!(layout, Layout::Occupied) {
        send(b, &a, win, 41, button, PICKUP_ALL).await;
        assert_menu(&a, win, item, initial, cursor, "occupied click gate");
    }
    send(b, &a, win, 37, button, PICKUP_ALL).await;
    assert_menu(
        &a,
        win,
        item,
        expected,
        after,
        &format!("table collection {item} {layout:?} button={button}"),
    );
    a.assert_healthy();
}
macro_rules! cases {($($name:ident:$item:literal,$cap:literal,$button:expr,$layout:ident;)+)=>{
    $(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$item,$cap,$button,Layout::$layout).await;})+
};}
include!("table_collection_rows.rs");
macro_rules! stock {
    ($name:ident,$item:literal,$cap:literal,$button:expr,$layout:ident) => {
        #[tokio::test]
        #[ignore = "needs live stock 26.3"]
        async fn $name() {
            let b = Backend::stock("smolmc-flat").await;
            scenario(&b, $item, $cap, $button, Layout::$layout).await;
        }
    };
}
stock!(stock_cobblestone_two_pass, "cobblestone", 64, 0, TwoPass);
stock!(stock_snowball_reverse, "snowball", 16, 1, CrossPartial);
stock!(stock_pearl_negative_gate, "ender_pearl", 16, -1, Occupied);
stock!(
    stock_cobblestone_full_cursor,
    "cobblestone",
    64,
    0,
    FullCursor
);

/// VANILLA: CraftingMenu.canTakeItemForPickAll excludes resultSlots;
/// oak_planks.json: one oak log -> four oak planks. AbstractContainerMenu
/// PICKUP_ALL must collect only genuine matching inventory stacks.
/// EXPECT: output remains 4 and log remains 1 even when cursor has room;
/// occupied result clicked gate also does nothing. Independent of main
/// matrix (which has no recipe output). DETECTS: free craft/ingredient loss.
async fn result_exclusion(b: &Backend, cursor: i32, button: i8, occupied: bool) {
    let name = "ResultCollect";
    let a = b.join(name).await;
    b.freeze().await;
    b.move_player(&a, name, STAND, None).await;
    b.set_hotbar_slots(
        &a,
        name,
        &[
            (0, "oak_planks", cursor),
            (1, "oak_log", 1),
            (2, "oak_planks", 3),
        ],
    )
    .await;
    b.refresh_inventory(&a).await;
    assert_inv(
        &a,
        &[
            (36, "oak_planks", cursor),
            (37, "oak_log", 1),
            (38, "oak_planks", 3),
        ],
        None,
        "PRECONDITION result exclusion initial inventory",
    );
    b.set_block(P, "crafting_table", &[]).await;
    b.tick(1).await;
    assert_eq!(
        a.st().block(P),
        Some(vanilla::default_state("crafting_table")),
        "PRECONDITION crafting table"
    );
    let m = a.mark();
    use_on(&a, P, UP, [0.5, 1.0, 0.5], 1);
    b.quiet().await;
    b.until(&a,8,"PRECONDITION crafting menu",|s|s.window.is_some_and(|(_,k)|k==vanilla::menu("crafting"))&&s.events[m..].iter().any(|e|matches!(&e.pkt,Cb::ContainerContent{window,items,..} if *window!=0&&items.len()==46))).await;
    let win = a.st().window.unwrap().0;
    send(b, &a, win, 38, 0, PICKUP).await;
    send(b, &a, win, 1, 0, PICKUP).await;
    send(b, &a, win, 37, 0, PICKUP).await;
    let check = |remaining: i32, carry: i32, ctx: &str| {
        let s = a.st();
        assert_eq!(
            s.window,
            Some((win, vanilla::menu("crafting"))),
            "{ctx}: same menu"
        );
        let mut expected = vec![(0, "oak_planks", 4), (1, "oak_log", 1)];
        if remaining > 0 {
            expected.push((39, "oak_planks", remaining));
        }
        let got: Vec<_> = s
            .window_items
            .iter()
            .enumerate()
            .filter(|(_, x)| !x.is_empty())
            .map(|(i, x)| (i, x.name(), x.count))
            .collect();
        assert_eq!(got, expected, "{ctx}: result, ingredient, inventory");
        assert_eq!(
            (s.cursor.name(), s.cursor.count),
            ("oak_planks", carry),
            "{ctx}: carried"
        );
    };
    check(
        3,
        cursor,
        "PRECONDITION result, ingredient and matching cursor",
    );
    if occupied {
        send(b, &a, win, 0, button, PICKUP_ALL).await;
        check(3, cursor, "occupied result gate");
    }
    send(b, &a, win, 37, button, PICKUP_ALL).await;
    let n = (64 - cursor).min(3);
    check(
        3 - n,
        cursor + n,
        "result excluded; real inventory collected",
    );
    a.assert_healthy();
}
macro_rules! exclusion {($($name:ident:$cursor:literal,$button:expr,$gate:literal;)+)=>{
    $(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;result_exclusion(&b,$cursor,$button,$gate).await;})+
};}
exclusion! {
    output_asc_room:1,0,false; output_asc_nearcap:60,0,false; output_asc_onefree:63,0,false; output_asc_full:64,0,false;
    output_desc_room:1,1,false; output_desc_nearcap:60,1,false; output_desc_onefree:63,1,false; output_desc_full:64,1,false;
    output_asc_occupied_gate:1,0,true; output_desc_occupied_gate:1,1,true;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_output_asc_room() {
    let b = Backend::stock("smolmc-flat").await;
    result_exclusion(&b, 1, 0, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_output_desc_occupied() {
    let b = Backend::stock("smolmc-flat").await;
    result_exclusion(&b, 60, 1, true).await;
}
