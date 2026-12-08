//! Source-derived drag boundaries; Awaiting independent validation.
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
#[derive(Clone, Copy, Debug)]
struct Case {
    item: &'static str,
    cap: i32,
    count: i32,
    occupied: i32,
    slots: usize,
    right: bool,
}
/// VANILLA: world/inventory/AbstractContainerMenu.java doClick QUICK_CRAFT,
/// getQuickCraftPlaceCount, canItemQuickReplace; Slot.getMaxStackSize;
/// Items.java SNOWBALL and ENDER_PEARL stacksTo(16), default item cap 64.
/// EXPECT: floor(count/n) per left drag slot, one per right; individual cap,
/// full matching slots count toward divisor, unused items remain on cursor.
/// DETECTS: redistribution, loss, duplication, wrong cap, divisor errors.
/// LIMITS: >=2 targets, sufficient cursor count, compatible target stacks.
async fn scenario(b: &Backend, a: &Client, c: Case) {
    let Case {
        item,
        cap,
        count,
        occupied,
        slots,
        right,
    } = c;
    let init = [(36, item, count), (37, item, occupied)];
    b.set_hotbar_slots(a, "DragTester", &[(0, item, count), (1, item, occupied)])
        .await;
    b.refresh_inventory(a).await;
    assert_inv(a, &init, None, &format!("PRECONDITION inventory {c:?}"));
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
    send(b, a, 36, 0, PICKUP).await;
    assert_inv(
        a,
        &init[1..],
        Some((item, count)),
        "PRECONDITION pickup before drag",
    );
    let base = if right { 4 } else { 0 };
    send(b, a, OUTSIDE, base, QUICK_CRAFT).await;
    for i in 0..slots {
        send(b, a, 37 + i as i16, base + 1, QUICK_CRAFT).await;
    }
    assert_inv(
        a,
        &init[1..],
        Some((item, count)),
        "start/add must not change slots or cursor",
    );
    send(b, a, OUTSIDE, base + 2, QUICK_CRAFT).await;
    let share = if right { 1 } else { count / slots as i32 };
    let mut expected = Vec::new();
    let mut remaining = count;
    for i in 0..slots {
        let old = if i == 0 { occupied } else { 0 };
        let new = (old + share).min(cap);
        remaining -= new - old;
        expected.push((37 + i, item, new));
    }
    assert_inv(
        a,
        &expected,
        (remaining > 0).then_some((item, remaining)),
        &format!("drag result {c:?}"),
    );
    a.assert_healthy();
}
macro_rules! case {
    ($name:ident,$item:literal,$cap:literal,$count:literal,$occ:literal,$slots:literal,$right:literal) => {
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let b = Backend::smolmc(Spec::survival()).await;
            let a = b.join("DragTester").await;
            scenario(
                &b,
                &a,
                Case {
                    item: $item,
                    cap: $cap,
                    count: $count,
                    occupied: $occ,
                    slots: $slots,
                    right: $right,
                },
            )
            .await;
        }
    };
}
macro_rules! stock_case {
    ($name:ident,$item:literal,$cap:literal,$count:literal,$occ:literal,$slots:literal,$right:literal) => {
        #[tokio::test]
        #[ignore = "needs live stock 26.3"]
        async fn $name() {
            let b = Backend::stock("smolmc-flat").await;
            let a = b.join("DragTester").await;
            b.freeze().await;
            scenario(
                &b,
                &a,
                Case {
                    item: $item,
                    cap: $cap,
                    count: $count,
                    occupied: $occ,
                    slots: $slots,
                    right: $right,
                },
            )
            .await;
        }
    };
}
case!(
    snowball_5_over_2_occupied_15_left,
    "snowball",
    16,
    5,
    15,
    2,
    false
);
case!(
    snowball_5_over_2_occupied_15_right,
    "snowball",
    16,
    5,
    15,
    2,
    true
);
case!(
    snowball_5_over_2_occupied_16_left,
    "snowball",
    16,
    5,
    16,
    2,
    false
);
case!(
    snowball_5_over_2_occupied_16_right,
    "snowball",
    16,
    5,
    16,
    2,
    true
);
case!(
    snowball_7_over_3_occupied_15_left,
    "snowball",
    16,
    7,
    15,
    3,
    false
);
case!(
    snowball_7_over_3_occupied_15_right,
    "snowball",
    16,
    7,
    15,
    3,
    true
);
case!(
    snowball_7_over_3_occupied_16_left,
    "snowball",
    16,
    7,
    16,
    3,
    false
);
case!(
    snowball_7_over_3_occupied_16_right,
    "snowball",
    16,
    7,
    16,
    3,
    true
);
case!(
    snowball_16_over_4_occupied_15_left,
    "snowball",
    16,
    16,
    15,
    4,
    false
);
case!(
    snowball_16_over_4_occupied_15_right,
    "snowball",
    16,
    16,
    15,
    4,
    true
);
case!(
    snowball_16_over_4_occupied_16_left,
    "snowball",
    16,
    16,
    16,
    4,
    false
);
case!(
    snowball_16_over_4_occupied_16_right,
    "snowball",
    16,
    16,
    16,
    4,
    true
);
case!(
    ender_pearl_5_over_2_occupied_15_left,
    "ender_pearl",
    16,
    5,
    15,
    2,
    false
);
case!(
    ender_pearl_5_over_2_occupied_15_right,
    "ender_pearl",
    16,
    5,
    15,
    2,
    true
);
case!(
    ender_pearl_5_over_2_occupied_16_left,
    "ender_pearl",
    16,
    5,
    16,
    2,
    false
);
case!(
    ender_pearl_5_over_2_occupied_16_right,
    "ender_pearl",
    16,
    5,
    16,
    2,
    true
);
case!(
    ender_pearl_7_over_3_occupied_15_left,
    "ender_pearl",
    16,
    7,
    15,
    3,
    false
);
case!(
    ender_pearl_7_over_3_occupied_15_right,
    "ender_pearl",
    16,
    7,
    15,
    3,
    true
);
case!(
    ender_pearl_7_over_3_occupied_16_left,
    "ender_pearl",
    16,
    7,
    16,
    3,
    false
);
case!(
    ender_pearl_7_over_3_occupied_16_right,
    "ender_pearl",
    16,
    7,
    16,
    3,
    true
);
case!(
    ender_pearl_16_over_4_occupied_15_left,
    "ender_pearl",
    16,
    16,
    15,
    4,
    false
);
case!(
    ender_pearl_16_over_4_occupied_15_right,
    "ender_pearl",
    16,
    16,
    15,
    4,
    true
);
case!(
    ender_pearl_16_over_4_occupied_16_left,
    "ender_pearl",
    16,
    16,
    16,
    4,
    false
);
case!(
    ender_pearl_16_over_4_occupied_16_right,
    "ender_pearl",
    16,
    16,
    16,
    4,
    true
);
case!(
    stone_5_over_2_occupied_63_left,
    "stone",
    64,
    5,
    63,
    2,
    false
);
case!(
    stone_5_over_2_occupied_63_right,
    "stone",
    64,
    5,
    63,
    2,
    true
);
case!(
    stone_5_over_2_occupied_64_left,
    "stone",
    64,
    5,
    64,
    2,
    false
);
case!(
    stone_5_over_2_occupied_64_right,
    "stone",
    64,
    5,
    64,
    2,
    true
);
case!(
    stone_7_over_3_occupied_63_left,
    "stone",
    64,
    7,
    63,
    3,
    false
);
case!(
    stone_7_over_3_occupied_63_right,
    "stone",
    64,
    7,
    63,
    3,
    true
);
case!(
    stone_7_over_3_occupied_64_left,
    "stone",
    64,
    7,
    64,
    3,
    false
);
case!(
    stone_7_over_3_occupied_64_right,
    "stone",
    64,
    7,
    64,
    3,
    true
);
case!(
    stone_64_over_4_occupied_63_left,
    "stone",
    64,
    64,
    63,
    4,
    false
);
case!(
    stone_64_over_4_occupied_63_right,
    "stone",
    64,
    64,
    63,
    4,
    true
);
case!(
    stone_64_over_4_occupied_64_left,
    "stone",
    64,
    64,
    64,
    4,
    false
);
case!(
    stone_64_over_4_occupied_64_right,
    "stone",
    64,
    64,
    64,
    4,
    true
);
stock_case!(stock_snowball_left_full, "snowball", 16, 7, 16, 3, false);
stock_case!(
    stock_pearl_right_partial,
    "ender_pearl",
    16,
    16,
    15,
    4,
    true
);
stock_case!(stock_stone_left_partial, "stone", 64, 64, 63, 4, false);
