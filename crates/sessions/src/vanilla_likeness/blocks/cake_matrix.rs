//! Source-derived cake boundary matrix; Awaiting independent validation.
use crate::vanilla_likeness::{
    harness::{Server, Spec, packets::out},
    vanilla,
};
/// VANILLA: world/level/block/CakeBlock.java eat, MAX_BITES=6;
/// Player.canEat(false); world/food/FoodData.java add; FoodConstants.saturationByModifier.
/// PATH: handleUseItemOn -> ServerPlayerGameMode.useItemOn -> CakeBlock.eat.
/// EXPECT: hungry player gains 2 food capped at 20 and 0.4 saturation;
/// bite increments or final bite removes cake; full hunger rejects use.
/// DETECTS: off-by-one bites, nutrition, saturation, unconditional eating.
/// LIMITS: survival, full health, initial saturation/exhaustion zero.
async fn check(bites: i32, food: i32) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("CakeTester").await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;
    s.fixture_inventory(&a, &[]).await;
    let p = [2, 64, 0];
    s.fixture_block([2, 63, 0], "stone", &[]).await;
    let initial = vanilla::state("cake", &[("bites", &bites.to_string())]);
    s.fixture_block(p, "cake", &[("bites", &bites.to_string())])
        .await;
    s.fixture_vitals(&a, 20.0, food, 0.0, 0.0).await;
    assert_eq!(a.st().block(p), Some(initial), "PRECONDITION cake state");
    assert_eq!(
        a.st().health,
        Some((20.0, food, 0.0)),
        "PRECONDITION initial vitals"
    );
    assert!(a.st().inventory[36].is_empty(), "PRECONDITION empty hand");
    a.send(out::use_item_on(0, p, 1, [0.9, 0.5, 0.5], false, 1));
    s.tick(2).await;
    let expected = if food == 20 {
        initial
    } else if bites == 6 {
        vanilla::default_state("air")
    } else {
        vanilla::state("cake", &[("bites", &(bites + 1).to_string())])
    };
    assert_eq!(
        a.st().block(p),
        Some(expected),
        "cake bites={bites}, food={food}: expected {}",
        vanilla::describe_state(expected)
    );
    let (hp, f, sat) = a.st().health.expect("observed health");
    assert_eq!((hp, f), (20.0, (food + 2).min(20)), "cake nutrition");
    let want = if food == 20 { 0.0 } else { 0.4_f32 };
    assert!(
        (sat - want).abs() <= f32::EPSILON,
        "cake saturation expected {want}, got {sat}"
    );
    // A rejection alone cannot distinguish correct full-food gating from an ignored click.
    if food == 20 {
        s.fixture_vitals(&a, 20.0, 19, 0.0, 0.0).await;
        assert_eq!(
            a.st().health,
            Some((20.0, 19, 0.0)),
            "PRECONDITION positive control hunger"
        );
        a.send(out::use_item_on(0, p, 1, [0.9, 0.5, 0.5], false, 2));
        s.tick(2).await;
        let bitten = if bites == 6 {
            vanilla::default_state("air")
        } else {
            vanilla::state("cake", &[("bites", &(bites + 1).to_string())])
        };
        assert_eq!(
            a.st().block(p),
            Some(bitten),
            "positive control after full-food rejection"
        );
        let (hp, f, sat) = a.st().health.expect("positive control health");
        assert_eq!((hp, f), (20.0, 20));
        assert!((sat - 0.4).abs() <= f32::EPSILON);
    }
    a.assert_healthy();
}
macro_rules! case {
    ($name:ident,$b:expr,$f:expr) => {
        #[tokio::test(start_paused = true)]
        async fn $name() {
            check($b, $f).await;
        }
    };
}
case!(bite_0_food_17, 0, 17);
case!(bite_0_food_19, 0, 19);
case!(bite_0_food_20, 0, 20);
case!(bite_1_food_17, 1, 17);
case!(bite_1_food_19, 1, 19);
case!(bite_1_food_20, 1, 20);
case!(bite_2_food_17, 2, 17);
case!(bite_2_food_19, 2, 19);
case!(bite_2_food_20, 2, 20);
case!(bite_3_food_17, 3, 17);
case!(bite_3_food_19, 3, 19);
case!(bite_3_food_20, 3, 20);
case!(bite_4_food_17, 4, 17);
case!(bite_4_food_19, 4, 19);
case!(bite_4_food_20, 4, 20);
case!(bite_5_food_17, 5, 17);
case!(bite_5_food_19, 5, 19);
case!(bite_5_food_20, 5, 20);
case!(bite_6_food_17, 6, 17);
case!(bite_6_food_19, 6, 19);
case!(bite_6_food_20, 6, 20);
