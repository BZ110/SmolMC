//! Soil transform predicates and boundary controls. Awaiting independent validation.
use super::util::{DOWN, P, STAND, UP, WEST, face_center, use_on};
use crate::vanilla_likeness::{
    combat::slot_damage,
    harness::{Spec, backend::Backend},
    vanilla,
};
#[derive(Clone, Copy)]
enum Gate {
    Open,
    Covered,
    Down,
}
/// VANILLA: data/minecraft/block_transformer/{hoe,shovel}.json and tags
/// turns_into_farmland / turns_into_dirt_path; BlockTransformer.transformBlock.
/// Negative cases verify no wear/state change, then remove only the blocking
/// condition and require the positive action to work. Rooted dirt hoe special
/// rule is positive-only here; its loot/face semantics remain separate gaps.
async fn scenario(b: &Backend, tool: &str, src: &str, dst: &str, gate: Gate) {
    let a = b.join("SoilTester").await;
    b.freeze().await;
    if let Backend::Stock(s) = b {
        let r = s
            .run(
                "gamerule minecraft:random_tick_speed",
                "is currently set to",
            )
            .await;
        if !r.ends_with(" 0") {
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
    b.move_player(&a, "SoilTester", STAND, None).await;
    b.set_hotbar0(&a, "SoilTester", Some((tool, 1))).await;
    b.refresh_inventory(&a).await;
    let above = [2, 65, 0];
    let below = [2, 63, 0];
    b.set_block(above, "air", &[]).await;
    b.set_block(
        below,
        if matches!(gate, Gate::Down) {
            "air"
        } else {
            "stone"
        },
        &[],
    )
    .await;
    b.set_block(P, src, &[]).await;
    if matches!(gate, Gate::Covered) {
        b.set_block(above, "stone", &[]).await;
    }
    b.tick(1).await;
    let initial = vanilla::default_state(src);
    assert_eq!(
        a.st().block(P),
        Some(initial),
        "PRECONDITION soil state {src}"
    );
    assert_eq!(
        a.st().block(above),
        Some(vanilla::default_state(if matches!(gate, Gate::Covered) {
            "stone"
        } else {
            "air"
        })),
        "PRECONDITION above"
    );
    assert_eq!(a.st().inventory[36].name(), tool);
    assert_eq!(slot_damage(&a, 36), Some(0), "PRECONDITION fresh tool");
    let mut seq = 1;
    if !matches!(gate, Gate::Open) {
        let face = if matches!(gate, Gate::Down) {
            DOWN
        } else {
            WEST
        };
        use_on(&a, P, face, face_center(face), seq);
        b.quiet().await;
        b.tick(2).await;
        b.refresh_inventory(&a).await;
        assert_eq!(
            a.st().block(P),
            Some(initial),
            "disallowed transform must preserve exact state"
        );
        assert_eq!(
            slot_damage(&a, 36),
            Some(0),
            "disallowed transform must not wear tool"
        );
        if matches!(gate, Gate::Covered) {
            b.set_block(above, "air", &[]).await;
            b.tick(1).await;
        }
        assert_eq!(
            a.st().block(above),
            Some(vanilla::default_state("air")),
            "PRECONDITION positive control air above"
        );
        assert_eq!(
            a.st().block(P),
            Some(initial),
            "PRECONDITION positive control same soil"
        );
        seq += 1;
    }
    use_on(&a, P, UP, face_center(UP), seq);
    b.quiet().await;
    b.tick(2).await;
    assert_eq!(
        a.st().block(P),
        Some(vanilla::default_state(dst)),
        "allowed transform exact state {src} -> {dst}"
    );
    b.refresh_inventory(&a).await;
    assert_eq!(
        slot_damage(&a, 36),
        Some(1),
        "allowed transform wears tool once"
    );
    a.assert_healthy();
}
macro_rules! cases {($($name:ident:$tool:literal,$src:literal,$dst:literal,$gate:ident;)+)=>{
    $(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$tool,$src,$dst,Gate::$gate).await;})+
};}
cases! {
    hoe_grass_block_open: "diamond_hoe","grass_block","farmland",Open;
    hoe_grass_block_covered: "diamond_hoe","grass_block","farmland",Covered;
    hoe_grass_block_down: "diamond_hoe","grass_block","farmland",Down;
    hoe_dirt_path_open: "diamond_hoe","dirt_path","farmland",Open;
    hoe_dirt_path_down: "diamond_hoe","dirt_path","farmland",Down;
    hoe_dirt_open: "diamond_hoe","dirt","farmland",Open;
    hoe_dirt_covered: "diamond_hoe","dirt","farmland",Covered;
    hoe_dirt_down: "diamond_hoe","dirt","farmland",Down;
    shovel_grass_block_open: "diamond_shovel","grass_block","dirt_path",Open;
    shovel_grass_block_covered: "diamond_shovel","grass_block","dirt_path",Covered;
    shovel_grass_block_down: "diamond_shovel","grass_block","dirt_path",Down;
    shovel_dirt_open: "diamond_shovel","dirt","dirt_path",Open;
    shovel_dirt_covered: "diamond_shovel","dirt","dirt_path",Covered;
    shovel_dirt_down: "diamond_shovel","dirt","dirt_path",Down;
    shovel_podzol_open: "diamond_shovel","podzol","dirt_path",Open;
    shovel_podzol_covered: "diamond_shovel","podzol","dirt_path",Covered;
    shovel_podzol_down: "diamond_shovel","podzol","dirt_path",Down;
    shovel_coarse_dirt_open: "diamond_shovel","coarse_dirt","dirt_path",Open;
    shovel_coarse_dirt_covered: "diamond_shovel","coarse_dirt","dirt_path",Covered;
    shovel_coarse_dirt_down: "diamond_shovel","coarse_dirt","dirt_path",Down;
    shovel_mycelium_open: "diamond_shovel","mycelium","dirt_path",Open;
    shovel_mycelium_covered: "diamond_shovel","mycelium","dirt_path",Covered;
    shovel_mycelium_down: "diamond_shovel","mycelium","dirt_path",Down;
    shovel_rooted_dirt_open: "diamond_shovel","rooted_dirt","dirt_path",Open;
    shovel_rooted_dirt_covered: "diamond_shovel","rooted_dirt","dirt_path",Covered;
    shovel_rooted_dirt_down: "diamond_shovel","rooted_dirt","dirt_path",Down;
    hoe_coarse_dirt_open: "diamond_hoe","coarse_dirt","dirt",Open;
    hoe_coarse_dirt_covered: "diamond_hoe","coarse_dirt","dirt",Covered;
    hoe_coarse_dirt_down: "diamond_hoe","coarse_dirt","dirt",Down;
    hoe_rooted_dirt_open: "diamond_hoe","rooted_dirt","dirt",Open;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_hoe_covered() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "diamond_hoe", "dirt", "farmland", Gate::Covered).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_shovel_down() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "diamond_shovel", "dirt", "dirt_path", Gate::Down).await;
}
