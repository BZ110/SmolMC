//! Candle registry variants, exact property transitions and survival item costs.
//! Awaiting independent validation. Source: CandleBlock.useItemOn,
//! canBeReplaced/getStateForPlacement, FlintAndSteelItem.useOn,
//! FireChargeItem.useOn, AbstractCandleBlock.extinguish; 26.3 candles tag.
use super::util::{P, STAND, UP, use_on};
use crate::vanilla_likeness::{
    combat::slot_damage,
    harness::{Spec, backend::Backend},
    vanilla,
};
#[derive(Clone, Copy, Debug)]
enum Action {
    Ignite,
    Extinguish,
    Charge,
    Stack,
}
/// EXPECT: ignition only changes lit, extinguish preserves count, same-color
/// placement increments count, and items are consumed/worn exactly once.
/// DETECTS: registry omissions, property resets, duplicate or missing costs.
/// LIMITS: dry candles, supported floor, survival, no secondary use.
async fn scenario(b: &Backend, block: &str, n: u8, action: Action) {
    let a = b.join("CandleTester").await;
    b.freeze().await;
    b.move_player(&a, "CandleTester", STAND, None).await;
    let held = match action {
        Action::Ignite => Some(("flint_and_steel", 1)),
        Action::Charge => Some(("fire_charge", 2)),
        Action::Stack => Some((block, 2)),
        Action::Extinguish => None,
    };
    b.set_hotbar0(&a, "CandleTester", held).await;
    b.refresh_inventory(&a).await;
    match held {
        Some((item, count)) => {
            let st = a.st();
            assert_eq!(
                (st.inventory[36].name(), st.inventory[36].count),
                (item, count),
                "PRECONDITION held stack"
            );
        }
        None => assert!(a.st().inventory[36].is_empty(), "PRECONDITION empty hand"),
    }
    if matches!(action, Action::Ignite) {
        assert_eq!(slot_damage(&a, 36), Some(0), "PRECONDITION fresh flint");
    }
    let count = n.to_string();
    let lit = if matches!(action, Action::Extinguish) {
        "true"
    } else {
        "false"
    };
    let props = [
        ("candles", count.as_str()),
        ("lit", lit),
        ("waterlogged", "false"),
    ];
    b.set_block([2, 63, 0], "stone", &[]).await;
    b.set_block([2, 65, 0], "air", &[]).await;
    b.set_block(P, block, &props).await;
    b.tick(1).await;
    assert_eq!(
        a.st().block(P),
        Some(vanilla::state(block, &props)),
        "PRECONDITION exact candle state {block} {n} {action:?}"
    );
    // Candle shapes all have top y=6/16; click the top, not the full-block top.
    use_on(&a, P, UP, [0.5, 0.375, 0.5], 1);
    b.quiet().await;
    b.tick(2).await;
    let count = if matches!(action, Action::Stack) {
        n + 1
    } else {
        n
    }
    .to_string();
    let lit = if matches!(action, Action::Ignite | Action::Charge) {
        "true"
    } else {
        "false"
    };
    let expected = vanilla::state(
        block,
        &[
            ("candles", count.as_str()),
            ("lit", lit),
            ("waterlogged", "false"),
        ],
    );
    assert_eq!(
        a.st().block(P),
        Some(expected),
        "candle transition {block} {n} {action:?}"
    );
    assert_eq!(
        a.st().block([2, 65, 0]),
        Some(vanilla::default_state("air")),
        "no adjacent placement"
    );
    b.refresh_inventory(&a).await;
    match action {
        Action::Ignite => {
            assert_eq!(a.st().inventory[36].name(), "flint_and_steel");
            assert_eq!(slot_damage(&a, 36), Some(1), "ignition wear");
        }
        Action::Charge | Action::Stack => {
            let st = a.st();
            assert_eq!(
                (st.inventory[36].name(), st.inventory[36].count),
                (held.unwrap().0, 1),
                "one item consumed"
            );
        }
        Action::Extinguish => assert!(
            a.st().inventory[36].is_empty(),
            "extinguishing does not create items"
        ),
    }
    a.assert_healthy();
}
macro_rules! cases {($($name:ident:$block:literal,$n:literal,$act:ident;)+)=>{
    $(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$block,$n,Action::$act).await;})+
};}
include!("candle_matrix_rows.rs");
macro_rules! stock {
    ($name:ident,$block:literal,$n:literal,$act:ident) => {
        #[tokio::test]
        #[ignore = "needs live stock 26.3"]
        async fn $name() {
            let b = Backend::stock("smolmc-flat").await;
            scenario(&b, $block, $n, Action::$act).await;
        }
    };
}
stock!(stock_ignite_blue_four, "blue_candle", 4, Ignite);
stock!(stock_extinguish_candle_one, "candle", 1, Extinguish);
stock!(stock_charge_red_two, "red_candle", 2, Charge);
stock!(stock_stack_white_three, "white_candle", 3, Stack);
