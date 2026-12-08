//! Runner for the generated per-recipe crafting cases (doc block on
//! `craft_tests!` in `mod.rs`).
use super::CraftCase;
use super::kit::{Kit, Win, assert_stack, show_all, stack};
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::vanilla;

pub async fn run_craft(case: &CraftCase) {
    let k = Kit::new().await;
    let cells: Vec<(usize, &str)> = case
        .grid
        .iter()
        .enumerate()
        .filter(|(_, n)| !n.is_empty())
        .map(|(i, n)| (i, *n))
        .collect();
    let give: Vec<(usize, &str, i32)> = cells
        .iter()
        .enumerate()
        .map(|(j, (_, n))| (9 + j, *n, 1))
        .collect();
    k.give(&give).await;
    let w = if case.width == 3 {
        k.open_table().await
    } else {
        Win::inventory()
    };
    let m = k.c.mark();
    for (j, (cell, _)) in cells.iter().enumerate() {
        k.move_stack(&w, w.inv(9 + j), w.cell(*cell)).await;
    }
    let ctx = |k: &Kit| {
        let (slots, cursor) = k.view(&w);
        // Read each piece with its own short lock: holding `k.c.st()` as a
        // format argument while `k.events(m)` locks again deadlocks.
        let decode_errors = k.c.st().decode_errors.clone();
        let events = k.events(m);
        format!(
            "recipe data/minecraft/recipe/{}.json ({}), grid {:?}\nview: [{}] cursor {}\ndecode errors: {:?}\nevents:\n{}",
            case.recipe,
            case.variant,
            case.grid,
            show_all(&slots),
            cursor.show(),
            decode_errors,
            events
        )
    };
    // Grid as the server reported it (sanity: every cell holds its item).
    for (cell, name) in &cells {
        assert_stack(
            &format!("grid cell {cell} after placement"),
            &k.slot(&w, w.cell(*cell)),
            name,
            1,
            &ctx(&k),
        );
    }
    let result = k.slot(&w, 0);
    if case.components.is_empty() {
        assert_stack("result slot 0", &result, case.result, case.count, &ctx(&k));
    } else {
        let names: Vec<&str> = result
            .components
            .iter()
            .map(|(t, _)| vanilla::DATA_COMPONENT_TYPES[*t as usize])
            .collect();
        assert!(
            result.item == vanilla::item_id(case.result)
                && result.count == case.count
                && names == case.components,
            "result slot 0: vanilla expects {}x{} with components {:?}, got {}\n{}",
            case.count,
            case.result,
            case.components,
            result.show(),
            ctx(&k)
        );
    }
    // Take the result without predictions.
    k.click(&w, 0, 0, out::PICKUP, false).await;
    let (slots, cursor) = k.view(&w);
    if case.components.is_empty() {
        assert_stack(
            "cursor after taking the result",
            &cursor,
            case.result,
            case.count,
            &ctx(&k),
        );
    } else {
        assert!(
            cursor.item == vanilla::item_id(case.result) && cursor.count == case.count,
            "cursor after take: {}\n{}",
            cursor.show(),
            ctx(&k)
        );
    }
    let n = w.width() * w.width();
    for i in 0..n {
        let rem = case.remainders[i];
        let want = if rem.is_empty() {
            stack("", 0)
        } else {
            stack(rem, 1)
        };
        assert_eq!(
            slots[w.cell(i) as usize],
            want,
            "grid cell {i} after the take: vanilla expects {} (ResultSlot.onTake removes one, craftRemainder {:?})\n{}",
            want.show(),
            rem,
            ctx(&k)
        );
    }
    for j in 0..cells.len() {
        assert!(
            slots[w.inv(9 + j) as usize].is_empty(),
            "source slot {} must stay empty\n{}",
            9 + j,
            ctx(&k)
        );
    }
    match case.after {
        None => assert_stack("result slot 0 after the take", &slots[0], "", 0, &ctx(&k)),
        Some((item, count)) => assert_stack(
            "result slot 0 after the take (remainders form a recipe)",
            &slots[0],
            item,
            count,
            &ctx(&k),
        ),
    }
    let others: Vec<String> = (0..slots.len())
        .filter(|&i| i != 0 && !(1..=n).contains(&i) && !slots[i].is_empty())
        .map(|i| format!("{i}:{}", slots[i].show()))
        .collect();
    assert!(
        others.is_empty(),
        "no other slot may change: {others:?}\n{}",
        ctx(&k)
    );
    k.c.assert_healthy();
}
