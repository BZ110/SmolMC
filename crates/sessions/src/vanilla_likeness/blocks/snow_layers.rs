//! Snow layer replacement and support rules. Awaiting independent validation.
//! VANILLA: SnowLayerBlock.canBeReplaced/getStateForPlacement/canSurvive,
//! BlockPlaceContext constructor/getClickedPos, BlockItem.place;
//! tags/block/{cannot_support_snow_layer,support_override_snow_layer}.json.
use super::util::{P, STAND, UP, WEST, use_on};
use crate::vanilla_likeness::{
    harness::{Spec, backend::Backend},
    items::assert_inv,
    vanilla,
};
fn snow(n: u8) -> i32 {
    vanilla::state("snow", &[("layers", &n.to_string())])
}
async fn no_random_ticks(b: &Backend) {
    if let Backend::Stock(s) = b {
        let q = s
            .run(
                "gamerule minecraft:random_tick_speed",
                "is currently set to",
            )
            .await;
        if !q.ends_with(" 0") {
            s.run("gamerule minecraft:random_tick_speed 0", "is now set to 0")
                .await;
        }
        assert!(
            s.run(
                "gamerule minecraft:random_tick_speed",
                "is currently set to"
            )
            .await
            .ends_with(" 0")
        );
    }
}
/// EXPECT: top-clicking snow stacks to 8, then starts a new layer above;
/// side-clicking snow always places adjacent, not into the existing stack.
/// Other blocks replace only layer 1, and otherwise place on the clicked face.
/// DETECTS: wrong clicked-pos resolution, layer clamping, placement cost.
/// LIMITS: unobstructed target, stone support, no secondary use, random ticks off.
async fn placement(b: &Backend, n: u8, same: bool, top: bool) {
    let a = b.join("SnowTester").await;
    b.freeze().await;
    no_random_ticks(b).await;
    b.move_player(&a, "SnowTester", STAND, None).await;
    let item = if same { "snow" } else { "stone" };
    b.set_hotbar0(&a, "SnowTester", Some((item, 2))).await;
    b.refresh_inventory(&a).await;
    let adj = if top { [2, 65, 0] } else { [1, 64, 0] };
    b.set_block([2, 63, 0], "stone", &[]).await;
    b.set_block([1, 63, 0], "stone", &[]).await;
    b.set_block(adj, "air", &[]).await;
    b.set_block(P, "snow", &[("layers", &n.to_string())]).await;
    b.tick(1).await;
    assert_eq!(
        a.st().block(P),
        Some(snow(n)),
        "PRECONDITION initial snow layers"
    );
    assert_eq!(a.st().block(adj), Some(0), "PRECONDITION adjacent clear");
    assert_inv(
        &a,
        &[(36, item, 2)],
        None,
        "PRECONDITION held placement item",
    );
    let y = n as f32 / 8.0;
    let face = if top { UP } else { WEST };
    let hit = if top {
        [0.5, y, 0.5]
    } else {
        [0.0, y / 2.0, 0.5]
    };
    use_on(&a, P, face, hit, 1);
    b.quiet().await;
    b.tick(2).await;
    let (want_here, want_adj) = if same && top && n < 8 {
        (snow(n + 1), 0)
    } else if !same && n == 1 {
        (vanilla::default_state("stone"), 0)
    } else {
        (
            snow(n),
            if same {
                snow(1)
            } else {
                vanilla::default_state("stone")
            },
        )
    };
    assert_eq!(
        a.st().block(P),
        Some(want_here),
        "existing layer transition n={n}, same={same}, top={top}"
    );
    assert_eq!(
        a.st().block(adj),
        Some(want_adj),
        "adjacent placement n={n}, same={same}, top={top}"
    );
    b.refresh_inventory(&a).await;
    assert_inv(&a, &[(36, item, 1)], None, "exact placement cost");
    a.assert_healthy();
}
/// EXPECT: disallowed supports refuse a snow placement without consumption;
/// replacing only the support with stone proves the same action is valid.
/// Override supports accept despite non-full collision faces. Also checks
/// loss of support (remove below) removes snow, not only initial placement.
async fn support(b: &Backend, base: &str, base_props: &[(&str, &str)], allowed: bool) {
    let a = b.join("SnowTester").await;
    b.freeze().await;
    no_random_ticks(b).await;
    b.move_player(&a, "SnowTester", STAND, None).await;
    b.set_hotbar0(&a, "SnowTester", Some(("snow", 2))).await;
    b.refresh_inventory(&a).await;
    let below = [2, 63, 0];
    b.set_block(P, "air", &[]).await;
    b.set_block(below, base, base_props).await;
    b.tick(1).await;
    assert_eq!(
        a.st().block(below),
        Some(vanilla::state(base, base_props)),
        "PRECONDITION exact support"
    );
    assert_eq!(a.st().block(P), Some(0), "PRECONDITION air above support");
    assert_inv(&a, &[(36, "snow", 2)], None, "PRECONDITION two snow items");
    // Use exact top of known fixture shapes. For snow support eight layers
    // are visually full; its collision shape is one layer shorter.
    let y = match base {
        "honey_block" => 0.9375,
        "soul_sand" => 0.875,
        "mud" => 0.875,
        "snow" => 1.0,
        _ => 1.0,
    };
    use_on(&a, below, UP, [0.5, y, 0.5], 1);
    b.quiet().await;
    b.tick(2).await;
    b.refresh_inventory(&a).await;
    if !allowed {
        assert_eq!(
            a.st().block(P),
            Some(0),
            "invalid support must reject placement"
        );
        assert_eq!(
            a.st().block(below),
            Some(vanilla::state(base, base_props)),
            "invalid support unchanged"
        );
        assert_inv(
            &a,
            &[(36, "snow", 2)],
            None,
            "rejected placement costs nothing",
        );
        b.set_block(below, "stone", &[]).await;
        b.tick(1).await;
        assert_eq!(
            a.st().block(below),
            Some(vanilla::default_state("stone")),
            "PRECONDITION stone positive control"
        );
        use_on(&a, below, UP, [0.5, 1.0, 0.5], 2);
        b.quiet().await;
        b.tick(2).await;
        b.refresh_inventory(&a).await;
    }
    assert_eq!(
        a.st().block(P),
        Some(snow(1)),
        "valid support permits first layer"
    );
    assert_inv(&a, &[(36, "snow", 1)], None, "one snow consumed");
    b.set_block(below, "air", &[]).await;
    b.tick(2).await;
    assert_eq!(a.st().block(P), Some(0), "loss of support removes layer");
    a.assert_healthy();
}
macro_rules! placements{($($name:ident:$n:literal,$same:literal,$top:literal;)+)=>{$(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;placement(&b,$n,$same,$top).await;})+};}
placements! {
    layer_1_snow_top: 1,true,true;
    layer_1_snow_side: 1,true,false;
    layer_1_stone_top: 1,false,true;
    layer_1_stone_side: 1,false,false;
    layer_2_snow_top: 2,true,true;
    layer_2_snow_side: 2,true,false;
    layer_2_stone_top: 2,false,true;
    layer_2_stone_side: 2,false,false;
    layer_3_snow_top: 3,true,true;
    layer_3_snow_side: 3,true,false;
    layer_3_stone_top: 3,false,true;
    layer_3_stone_side: 3,false,false;
    layer_4_snow_top: 4,true,true;
    layer_4_snow_side: 4,true,false;
    layer_4_stone_top: 4,false,true;
    layer_4_stone_side: 4,false,false;
    layer_5_snow_top: 5,true,true;
    layer_5_snow_side: 5,true,false;
    layer_5_stone_top: 5,false,true;
    layer_5_stone_side: 5,false,false;
    layer_6_snow_top: 6,true,true;
    layer_6_snow_side: 6,true,false;
    layer_6_stone_top: 6,false,true;
    layer_6_stone_side: 6,false,false;
    layer_7_snow_top: 7,true,true;
    layer_7_snow_side: 7,true,false;
    layer_7_stone_top: 7,false,true;
    layer_7_stone_side: 7,false,false;
    layer_8_snow_top: 8,true,true;
    layer_8_snow_side: 8,true,false;
    layer_8_stone_top: 8,false,true;
    layer_8_stone_side: 8,false,false;
}
macro_rules! supports{($($name:ident:$base:literal,$props:expr,$ok:literal;)+)=>{$(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;support(&b,$base,$props,$ok).await;})+};}
supports! {
    support_ice: "ice",&[],false;
    support_packed_ice: "packed_ice",&[],false;
    support_barrier: "barrier",&[],false;
    support_honey: "honey_block",&[],true;
    support_soul_sand: "soul_sand",&[],true;
    support_mud: "mud",&[],true;
    support_stone: "stone",&[],true;
    support_eight_layers: "snow",&[("layers","8")],true;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_snow_eight_top() {
    let b = Backend::stock("smolmc-flat").await;
    placement(&b, 8, true, true).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_snow_one_replace() {
    let b = Backend::stock("smolmc-flat").await;
    placement(&b, 1, false, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_snow_side() {
    let b = Backend::stock("smolmc-flat").await;
    placement(&b, 3, true, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_ice_support() {
    let b = Backend::stock("smolmc-flat").await;
    support(&b, "ice", &[], false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_honey_support() {
    let b = Backend::stock("smolmc-flat").await;
    support(&b, "honey_block", &[], true).await;
}
