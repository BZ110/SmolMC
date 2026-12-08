//! Runners for the generated smelting and fuel cases (doc blocks on
//! `smelt_tests!` and `fuel_tests!` in `mod.rs`).
use super::kit::{FURNACE, Kit, Win, assert_stack, show_all};
use super::{FuelCase, SmeltCase};
use crate::vanilla_likeness::harness::packets::{Cb, Stack};

/// AbstractFurnaceBlockEntity data slot indices (`dataAccess.get`).
pub const LIT_TIME: i16 = 0;
pub const LIT_DURATION: i16 = 1;
pub const COOKING_PROGRESS: i16 = 2;
pub const COOKING_TOTAL: i16 = 3;
/// AbstractFurnaceMenu slots.
pub const INGREDIENT: i16 = 0;
pub const FUEL: i16 = 1;
pub const RESULT: i16 = 2;

pub fn is_fast(block: &str) -> bool {
    // data/minecraft/predicate/block/fast_cooking.json
    matches!(block, "blast_furnace" | "smoker")
}
/// `getTotalCookTime`: `ceil(cookingTime / speedMultiplier)` (float math).
pub fn total_cook(cook: i32, speed: f32) -> i32 {
    ((cook as f32 / speed) as f64).ceil() as i32
}

/// First (tick, value) of ContainerSetData `prop` for `window` after `mark`
/// with a value satisfying `pred`.
pub fn first_data(
    k: &Kit,
    mark: usize,
    window: i32,
    prop: i16,
    pred: impl Fn(i16) -> bool,
) -> Option<(u64, i16)> {
    k.c.events_since(mark).iter().find_map(|e| match e.pkt {
        Cb::ContainerData {
            window: w,
            prop: p,
            value,
        } if w == window && p == prop && pred(value) => Some((e.tick, value)),
        _ => None,
    })
}
/// First tick after `mark` at which the server reported a non-empty stack
/// in `slot` of `window`.
pub fn first_filled(k: &Kit, mark: usize, window: i32, slot: i16) -> Option<(u64, Stack)> {
    k.c.events_since(mark).iter().find_map(|e| match &e.pkt {
        Cb::ContainerSlot {
            window: w,
            slot: s,
            item,
            ..
        } if *w == window && *s == slot && !item.is_empty() => Some((e.tick, item.clone())),
        Cb::ContainerContent {
            window: w, items, ..
        } if *w == window && items.get(slot as usize).is_some_and(|i| !i.is_empty()) => {
            Some((e.tick, items[slot as usize].clone()))
        }
        _ => None,
    })
}

/// Places `block` at FURNACE and opens it. Inventory is replaced by `give`.
pub async fn furnace_with(block: &str, give: &[(usize, &str, i32)]) -> (Kit, Win) {
    let k = Kit::new().await;
    k.place_block_item(block, FURNACE).await;
    k.give(give).await;
    let w = k.open_furnace().await;
    (k, w)
}

pub async fn run_smelt(case: &SmeltCase) {
    let (k, w) = furnace_with(case.block, &[(9, case.input, 1), (10, "coal", 1)]).await;
    let m = k.c.mark();
    let ctx = |k: &Kit| {
        // One short lock per value (see recipes.rs: no guard held across a re-lock).
        let view = show_all(&k.view(&w).0);
        let data = k.c.st().window_data.clone();
        let events = k.events(m);
        format!(
            "recipe data/minecraft/recipe/{}.json in {}: {} -> {}x{} cookingtime {}\nview [{}] data {:?}\nevents:\n{}",
            case.recipe,
            case.block,
            case.input,
            case.count,
            case.result,
            case.cook,
            view,
            data,
            events
        )
    };
    k.move_stack(&w, w.inv(9), INGREDIENT).await;
    assert_stack(
        "ingredient slot",
        &k.slot(&w, INGREDIENT),
        case.input,
        1,
        &ctx(&k),
    );
    // setItem(0): cookingTotalTime = getTotalCookTime with speedMultiplier 1.0.
    let total0 = total_cook(case.cook, 1.0);
    let cooking_total = k.c.st().window_data.get(&COOKING_TOTAL).copied();
    assert_eq!(
        cooking_total,
        Some(total0 as i16),
        "cookingTotalTime after inserting the input\n{}",
        ctx(&k)
    );
    let mf = k.c.mark();
    k.move_stack(&w, w.inv(10), FUEL).await;
    k.s.until(&k.c, 10, "furnace lit (data 0 > 0)", |s| {
        s.window_data.get(&LIT_TIME).is_some_and(|v| *v > 0)
    })
    .await;
    let (lit_tick, _) = first_data(&k, mf, w.id, LIT_TIME, |v| v > 0).expect("lit data event");
    let speed = if is_fast(case.block) { 2.0 } else { 1.0 };
    let total = total_cook(case.cook, speed);
    let max = total as u64 + 20;
    k.s.until(&k.c, max, "result in slot 2", |s| {
        s.window_items
            .get(RESULT as usize)
            .is_some_and(|i| !i.is_empty())
    })
    .await;
    let (done_tick, item) = first_filled(&k, mf, w.id, RESULT).expect("result event");
    assert_stack(
        "furnace result slot 2",
        &item,
        case.result,
        case.count,
        &ctx(&k),
    );
    assert_eq!(
        done_tick - lit_tick,
        total as u64 - 1,
        "vanilla completes the item cookingTotalTime ({total}) lit ticks after lighting, the lighting tick being tick 1 (lit at t{lit_tick}, result at t{done_tick})\n{}",
        ctx(&k)
    );
    assert!(
        k.slot(&w, INGREDIENT).is_empty(),
        "input must be consumed (burn shrinks it by one)\n{}",
        ctx(&k)
    );
    k.c.assert_healthy();
}

/// Smeltable input used to light each furnace type (one vanilla recipe per
/// type): `stone.json` (smelting cobblestone), `iron_ingot_from_blasting_raw_iron.json`,
/// `cooked_beef_from_smoking.json`.
pub fn lighting_input(block: &str) -> &'static str {
    match block {
        "furnace" => "cobblestone",
        "blast_furnace" => "raw_iron",
        "smoker" => "beef",
        b => panic!("no furnace type {b}"),
    }
}

pub async fn run_fuel(case: &FuelCase, block: &str) {
    let (k, w) = furnace_with(block, &[(9, lighting_input(block), 1), (10, case.item, 1)]).await;
    let m = k.c.mark();
    let want = if is_fast(block) {
        case.burn_fast
    } else {
        case.burn
    };
    let ctx = |k: &Kit| {
        let view = show_all(&k.view(&w).0);
        let data = k.c.st().window_data.clone();
        let events = k.events(m);
        format!(
            "fuel {} (context_int_provider/{}.json) in {block}: vanilla burn time {want}\nview [{}] data {:?}\nevents:\n{}",
            case.item, case.provider, view, data, events
        )
    };
    k.move_stack(&w, w.inv(9), INGREDIENT).await;
    k.move_stack(&w, w.inv(10), FUEL).await;
    k.s.until(&k.c, 10, "litTotalTime reported (data 1 > 0)", |s| {
        s.window_data.get(&LIT_DURATION).is_some_and(|v| *v != 0)
    })
    .await;
    let dur = first_data(&k, m, w.id, LIT_DURATION, |v| v != 0).map(|x| x.1);
    let lit = first_data(&k, m, w.id, LIT_TIME, |v| v != 0).map(|x| x.1);
    assert_eq!(
        dur,
        Some(want as i16),
        "first nonzero litTotalTime (data 1)\n{}",
        ctx(&k)
    );
    assert_eq!(
        lit,
        Some(want as i16),
        "first nonzero litTimeRemaining (data 0)\n{}",
        ctx(&k)
    );
    match case.remainder {
        Some(r) => assert_stack(
            "fuel slot after consumeFuel (empty stack replaced by craftRemainder)",
            &k.slot(&w, FUEL),
            r,
            1,
            &ctx(&k),
        ),
        None => assert_stack(
            "fuel slot after consumeFuel",
            &k.slot(&w, FUEL),
            "",
            0,
            &ctx(&k),
        ),
    }
    k.c.assert_healthy();
}
